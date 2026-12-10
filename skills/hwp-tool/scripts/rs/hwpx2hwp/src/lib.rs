pub mod zipr;

pub use hwpa_out::Outcome;

use roxmltree::{Document, Node, ParsingOptions};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;
use zipr::Zip;

const HH: &str = "http://www.hancom.co.kr/hwpml/2011/head";
const HP: &str = "http://www.hancom.co.kr/hwpml/2011/paragraph";
const HC: &str = "http://www.hancom.co.kr/hwpml/2011/core";
const HA: &str = "http://www.hancom.co.kr/hwpml/2011/app";
const OPF: &str = "http://www.idpf.org/2007/opf/";
const CFG: &str = "urn:oasis:names:tc:opendocument:xmlns:config:1.0";
const HP16: &str = "http://www.hancom.co.kr/hwpml/2016/paragraph";

type M = &'static [(&'static str, i64)];
type L = &'static [&'static str];

const LANGS: L = &["HANGUL", "LATIN", "HANJA", "JAPANESE", "OTHER", "SYMBOL", "USER"];
const LANG_ATTR: L = &["hangul", "latin", "hanja", "japanese", "other", "symbol", "user"];
const BORDER_TYPE: M = &[("NONE", 0), ("SOLID", 1), ("DOT", 2), ("DASH", 3), ("DASH_DOT", 4), ("DASH_DOT_DOT", 5),
    ("LONG_DASH", 6), ("CIRCLE", 7), ("DOUBLE_SLIM", 8), ("SLIM_THICK", 9), ("THICK_SLIM", 10), ("SLIM_THICK_SLIM", 11),
    ("WAVE", 12), ("DOUBLE_WAVE", 13), ("THICK_3D", 14), ("THICK_3D_REVERSE_LIGHTING", 15), ("3D", 16),
    ("3D_REVERSE_LIGHTING", 17)];
const LINE_SHAPE: M = &[("SOLID", 0), ("DOT", 1), ("DASH", 2), ("DASH_DOT", 3), ("DASH_DOT_DOT", 4), ("LONG_DASH", 5),
    ("CIRCLE", 6), ("DOUBLE_SLIM", 7), ("SLIM_THICK", 8), ("THICK_SLIM", 9), ("SLIM_THICK_SLIM", 10), ("WAVE", 11),
    ("3D", 15)];
const WIDTHS: L = &["0.1 mm", "0.12 mm", "0.15 mm", "0.2 mm", "0.25 mm", "0.3 mm", "0.4 mm", "0.5 mm", "0.6 mm",
    "0.7 mm", "1.0 mm", "1.5 mm", "2.0 mm", "3.0 mm", "4.0 mm", "5.0 mm"];
const FCAT: L = &["FCAT_UNKNOWN", "FCAT_MYUNGJO", "FCAT_GOTHIC", "FCAT_SSERIF", "FCAT_BRUSHSCRIPT", "FCAT_DECORATIVE",
    "FCAT_NONRECTMJ", "FCAT_NONRECTGT"];
const FONT_TYPE: M = &[("REP", 0), ("TTF", 1), ("HFT", 2)];
const NUMFMT: M = &[("DIGIT", 0), ("CIRCLED_DIGIT", 1), ("ROMAN_CAPITAL", 2), ("ROMAN_SMALL", 3), ("LATIN_CAPITAL", 4),
    ("LATIN_SMALL", 5), ("CIRCLED_LATIN_CAPITAL", 6), ("CIRCLED_LATIN_SMALL", 7), ("HANGUL_SYLLABLE", 8),
    ("CIRCLED_HANGUL_SYLLABLE", 9), ("HANGUL_JAMO", 10), ("CIRCLED_HANGUL_JAMO", 11), ("HANGUL_PHONETIC", 12),
    ("IDEOGRAPH", 13), ("CIRCLED_IDEOGRAPH", 14), ("DECAGON_CIRCLE", 15), ("DECAGON_CIRCLE_HANJA", 16),
    ("SYMBOL", 0x80), ("USER_CHAR", 0x81)];
const ALIGN_H: M = &[("JUSTIFY", 0), ("LEFT", 1), ("RIGHT", 2), ("CENTER", 3), ("DISTRIBUTE", 4), ("DISTRIBUTE_SPACE", 5)];
const ALIGN_V: M = &[("BASELINE", 0), ("TOP", 1), ("CENTER", 2), ("BOTTOM", 3)];
const BREAK_LATIN: M = &[("KEEP_WORD", 0), ("HYPHENATION", 1), ("BREAK_WORD", 2)];
const BREAK_NONLATIN: M = &[("BREAK_WORD", 0), ("KEEP_WORD", 1)];
const HEADING: M = &[("NONE", 0), ("OUTLINE", 1), ("NUMBER", 2), ("BULLET", 3)];
const LINE_SPACING: M = &[("PERCENT", 0), ("FIXED", 1), ("BETWEEN_LINES", 2), ("AT_LEAST", 3)];
const LINE_WRAP: M = &[("BREAK", 0), ("SQUEEZE", 1), ("KEEP", 2)];
const TEXT_DIR: M = &[("AUTO", 2), ("RTL", 1), ("LTR", 2)];
const TAB_TYPE: M = &[("LEFT", 0), ("RIGHT", 1), ("CENTER", 2), ("DECIMAL", 3)];
const HEAD_ALIGN: M = &[("LEFT", 0), ("CENTER", 1), ("RIGHT", 2)];
const UNDERLINE: M = &[("NONE", 0), ("BOTTOM", 1), ("CENTER", 2), ("TOP", 3)];
const OUTLINE: M = &[("NONE", 0), ("SOLID", 1), ("DOT", 2), ("BOLD", 3), ("DASH", 4), ("DASH_DOT", 5), ("DASH_DOT_DOT", 6)];
const SHADOW: M = &[("NONE", 0), ("DROP", 1), ("CONTINUOUS", 2)];
const SYMMARK: L = &["NONE", "DOT_ABOVE", "RING_ABOVE", "TILDE", "CARON", "SIDE", "COLON", "GRAVE_ACCENT", "ACUTE_ACCENT",
    "CIRCUMFLEX", "MACRON", "HOOK_ABOVE", "DOT_BELOW"];
const SLASH: M = &[("NONE", 0), ("CENTER", 2), ("CENTER_BELOW", 3), ("CENTER_ABOVE", 6), ("ALL", 7)];
const HATCH: M = &[("HORIZONTAL", 0), ("VERTICAL", 1), ("BACK_SLASH", 2), ("SLASH", 3), ("CROSS", 4), ("CROSS_DIAGONAL", 5)];
const GRAD: M = &[("LINEAR", 1), ("RADIAL", 2), ("CONICAL", 3), ("SQUARE", 4)];
const IMG_MODE: L = &["TILE", "TILE_HORZ_TOP", "TILE_HORZ_BOTTOM", "TILE_VERT_LEFT", "TILE_VERT_RIGHT", "TOTAL", "CENTER",
    "CENTER_TOP", "CENTER_BOTTOM", "LEFT_CENTER", "LEFT_TOP", "LEFT_BOTTOM", "RIGHT_CENTER", "RIGHT_TOP", "RIGHT_BOTTOM",
    "ZOOM"];
const IMG_EFFECT: M = &[("REAL_PIC", 0), ("GRAY_SCALE", 1), ("BLACK_WHITE", 2), ("PATTERN8x8", 4)];
const STYLE_TYPE: M = &[("PARA", 0), ("CHAR", 1)];
const VERT_REL: M = &[("PAPER", 0), ("PAGE", 1), ("PARA", 2)];
const HORZ_REL: M = &[("PAPER", 0), ("PAGE", 1), ("COLUMN", 2), ("PARA", 3)];
const POS_ALIGN: M = &[("TOP", 0), ("LEFT", 0), ("CENTER", 1), ("BOTTOM", 2), ("RIGHT", 2), ("INSIDE", 3), ("OUTSIDE", 4)];
const WIDTH_REL: M = &[("PAPER", 0), ("PAGE", 1), ("COLUMN", 2), ("PARA", 3), ("ABSOLUTE", 4)];
const HEIGHT_REL: M = &[("PAPER", 0), ("PAGE", 1), ("ABSOLUTE", 2)];
const TEXT_WRAP: M = &[("SQUARE", 0), ("TIGHT", 0), ("THROUGH", 0), ("TOP_AND_BOTTOM", 1), ("BEHIND_TEXT", 2),
    ("IN_FRONT_OF_TEXT", 3)];
const TEXT_FLOW: M = &[("BOTH_SIDES", 0), ("LEFT_ONLY", 1), ("RIGHT_ONLY", 2), ("LARGEST_ONLY", 3)];
const NUMBERING_TYPE: M = &[("NONE", 0), ("PICTURE", 1), ("TABLE", 2), ("EQUATION", 3)];
const LIST_DIR: M = &[("HORIZONTAL", 0), ("VERTICAL", 1), ("VERTICALALL", 2)];
const LIST_VALIGN: M = &[("TOP", 0), ("CENTER", 1), ("BOTTOM", 2)];
const TBL_BREAK: M = &[("NONE", 0), ("TABLE", 1), ("CELL", 2)];
const CAPTION_SIDE: M = &[("LEFT", 0), ("RIGHT", 1), ("TOP", 2), ("BOTTOM", 3)];
const APPLY_PAGE: M = &[("BOTH", 0), ("EVEN", 1), ("ODD", 2)];
const NUM_TYPE: M = &[("PAGE", 0), ("FOOTNOTE", 1), ("ENDNOTE", 2), ("PICTURE", 3), ("TABLE", 4), ("EQUATION", 5)];
const PAGENUM_POS: L = &["NONE", "TOP_LEFT", "TOP_CENTER", "TOP_RIGHT", "BOTTOM_LEFT", "BOTTOM_CENTER", "BOTTOM_RIGHT",
    "OUTSIDE_TOP", "OUTSIDE_BOTTOM", "INSIDE_TOP", "INSIDE_BOTTOM"];
const NOTE_NUMBERING: M = &[("CONTINUOUS", 0), ("ON_SECTION", 1), ("ON_PAGE", 2)];
const NOTE_PLACE: M = &[("EACH_COLUMN", 0), ("MERGED_COLUMN", 1), ("RIGHT_MOST_COLUMN", 2), ("END_OF_DOCUMENT", 0),
    ("END_OF_SECTION", 1)];
const GUTTER: M = &[("LEFT_ONLY", 0), ("LEFT_RIGHT", 1), ("TOP_BOTTOM", 2)];
const COL_TYPE: M = &[("NEWSPAPER", 0), ("BALANCED_NEWSPAPER", 1), ("PARALLEL", 2)];
const COL_LAYOUT: M = &[("LEFT", 0), ("RIGHT", 1), ("MIRROR", 2)];
const FIELD_ID: &[(&str, &str)] = &[("UNKNOWN", "%unk"), ("DATE", "%dte"), ("DOC_DATE", "%ddt"), ("PATH", "%pat"),
    ("BOOKMARK", "%bmk"), ("MAILMERGE", "%mmg"), ("CROSSREF", "%xrf"), ("FORMULA", "%fmu"), ("CLICK_HERE", "%clk"),
    ("SUMMARY", "%smr"), ("USER_INFO", "%usr"), ("HYPERLINK", "%hlk"), ("MEMO", "%unk"),
    ("PRIVATE_INFO_SECURITY", "%cpr"), ("TABLEOFCONTENTS", "%toc")];
const CODE: M = &[("secd", 2), ("cold", 2), ("tbl ", 11), ("gso ", 11), ("eqed", 11), ("tcmt", 23), ("head", 16),
    ("foot", 16), ("fn  ", 17), ("en  ", 17), ("atno", 18), ("nwno", 21), ("pgct", 21), ("form", 11), ("pghd", 21),
    ("pgnp", 21), ("idxm", 22), ("bokm", 22), ("tcps", 23), ("tdut", 23)];
const CHAR_CODE: M = &[("lineBreak", 10), ("hyphen", 24), ("nbSpace", 30), ("fwSpace", 31)];
const SHAPE_TAGS: L = &["pic", "rect", "line", "ellipse", "arc", "polygon", "curve", "container", "ole", "connectLine",
    "textart", "video", "chart"];
const DRAW_TAGS: L = &["pic", "rect", "line", "ellipse", "arc", "polygon", "curve", "container"];
const SC_ID: &[(&str, &str)] = &[("pic", "$pic"), ("rect", "$rec"), ("line", "$lin"), ("ellipse", "$ell"),
    ("arc", "$arc"), ("polygon", "$pol"), ("curve", "$cur"), ("container", "$con"), ("ole", "$ole")];
const ARROW: L = &["NORMAL", "ARROW", "CONCAVE_ARROW", "EMPTY_DIAMOND", "EMPTY_CIRCLE", "EMPTY_BOX", "FILLED_DIAMOND",
    "FILLED_CIRCLE", "FILLED_BOX", "SPEAR"];
const ARROW_SZ: L = &["SMALL_SMALL", "SMALL_MEDIUM", "SMALL_LARGE", "MEDIUM_SMALL", "MEDIUM_MEDIUM", "MEDIUM_LARGE",
    "LARGE_SMALL", "LARGE_MEDIUM", "LARGE_LARGE"];
const OUTLINE_STYLE: M = &[("NORMAL", 0), ("OUTER", 1), ("INNER", 2)];
const SHAPE_SHADOW: L = &["NONE", "PARELLEL_LEFTTOP", "PARELLEL_RIGHTTOP", "PARELLEL_LEFTBOTTOM", "PARELLEL_RIGHTBOTTOM",
    "SHEAR_LEFTTOP", "SHEAR_RIGHTTOP", "SHEAR_LEFTBOTTOM", "SHEAR_RIGHTBOTTOM", "SHEAR_LEFT", "SHEAR_RIGHT", "SHEAR_TOP",
    "SHEAR_BOTTOM", "SCALE_LEFTTOP", "SCALE_RIGHTTOP", "SCALE_LEFTBOTTOM", "SCALE_RIGHTBOTTOM", "SCALE_NARROW",
    "SCALE_ENLARGE"];
const ARC_TYPE: M = &[("NORMAL", 0), ("PIE", 1), ("CHORD", 2)];
const COMPOSE_CIRCLE: L = &["CHAR", "SHAPE_CIRCLE", "SHAPE_REVERSAL_CIRCLE", "SHAPE_RECTANGLE", "SHAPE_REVERSAL_RECTANGLE",
    "SHAPE_TRIANGLE", "SHAPE_REVERSAL_TIRANGLE", "SHAPE_LIGHT", "SHAPE_RHOMBUS", "SHAPE_REVERSAL_RHOMBUS",
    "SHAPE_ROUNDED_RECTANGLE", "SHAPE_EMPTY_CIRCULATE_TRIANGLE", "SHAPE_THIN_CIRCULATE_TRIANGLE"];
const FORM_ID: &[(&str, &str)] = &[("+cbt", "checkBtn"), ("+edt", "edit"), ("+rbt", "radioBtn"), ("+pbt", "btn"),
    ("+cmb", "comboBox"), ("+lbx", "listBox"), ("+sbr", "scrollBar")];
type FormItem = (&'static str, &'static str, Option<&'static str>);
const FORM_COMMON: &[FormItem] = &[("Name", "wstring", Some("name")), ("GroupName", "wstring", Some("groupName")),
    ("TabStop", "bool", Some("tabStop")), ("TabOrder", "int", Some("tabOrder")), ("Command", "wstring", Some("command")),
    ("Editable", "bool", Some("editable")), ("ForeColor", "int", Some("foreColor")), ("BackColor", "int", Some("backColor")),
    ("Enabled", "bool", Some("enabled")), ("BorderType", "int", Some("borderTypeIDRef")),
    ("DrawFrame", "bool", Some("drawFrame")), ("Printable", "bool", Some("printable"))];
const FORM_CHAR: &[FormItem] = &[("CharShapeID", "int", Some("charPrIDRef")), ("FollowContext", "bool", Some("followContext")),
    ("AutoSize", "bool", Some("autoSz")), ("WordWrap", "bool", Some("wordWrap"))];
const FORM_BUTTON: &[FormItem] = &[("Caption", "wstring", Some("caption")), ("Value", "int", Some("value")),
    ("RadioGroupName", "wstring", Some("radioGroupName")), ("TriState", "bool", Some("triState")),
    ("BackStyle", "int", Some("backStyle"))];
const FORM_EDIT: &[FormItem] = &[("Text", "wstring", None), ("MultiLine", "bool", Some("multiLine")),
    ("PasswordChar", "wstring", Some("passwordChar")), ("MaxLength", "int", Some("maxLength")),
    ("ScrollBars", "int", Some("scrollBars")), ("TabKeyBehavior", "int", Some("tabKeyBehavior")),
    ("Number", "bool", Some("numOnly")), ("ReadOnly", "bool", Some("readOnly")), ("AlignText", "int", Some("alignText"))];
const FORM_ENUM: &[(&str, L)] = &[("value", &["UNCHECKED", "CHECKED", "INDETERMINATE"]),
    ("backStyle", &["TRANSPARENT", "OPAQUE"]), ("scrollBars", &["NONE", "VERTICAL", "HORIZONTAL", "BOTH"]),
    ("tabKeyBehavior", &["NEXT_OBJECT", "INSERT_TAB"]), ("alignText", &["LEFT", "CENTER", "RIGHT"])];

const JS_VERSION: [u8; 13] = [0x63, 0x64, 0x80, 0x00, 0x00, 0xf7, 0xdf, 0x88, 0xa9, 0x08, 0x00, 0x00, 0x00];
const JS_DEFAULT: [u8; 16] = [0x63, 0x60, 0x40, 0x05, 0xff, 0x81, 0x00, 0x00, 0x6e, 0xbb, 0x6e, 0xd1, 0x14, 0x00, 0x00, 0x00];
const IDENT: [f64; 6] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0];

thread_local! {
    static BAD: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn bail(msg: String) {
    BAD.with(|b| {
        let mut b = b.borrow_mut();
        if b.is_none() {
            *b = Some(msg);
        }
    });
}

fn g(map: M, k: Option<&str>, d: i64) -> i64 {
    k.and_then(|k| map.iter().find(|e| e.0 == k)).map(|e| e.1).unwrap_or(d)
}

fn gd(map: M, n: Option<Node>, name: &str, dk: &str, d: i64) -> i64 {
    g(map, Some(at(n, name).unwrap_or(dk)), d)
}

fn gl(list: L, k: Option<&str>, d: i64) -> i64 {
    k.and_then(|k| list.iter().position(|e| *e == k)).map(|p| p as i64).unwrap_or(d)
}

fn gld(list: L, n: Option<Node>, name: &str, dk: &str, d: i64) -> i64 {
    gl(list, Some(at(n, name).unwrap_or(dk)), d)
}

fn at<'a>(n: Option<Node<'a, '_>>, name: &str) -> Option<&'a str> {
    n.and_then(|n| n.attribute(name))
}

fn ad<'a>(n: Option<Node<'a, '_>>, name: &str, d: &'a str) -> &'a str {
    at(n, name).unwrap_or(d)
}

fn pint(v: &str) -> i64 {
    match v.trim().parse::<f64>() {
        Ok(f) if f.is_finite() => f as i64,
        _ => {
            bail(format!("숫자로 읽지 못한 값: {v}"));
            0
        }
    }
}

fn ii(n: Option<Node>, name: &str, d: i64) -> i64 {
    match at(n, name) {
        None | Some("") => d,
        Some(v) => pint(v),
    }
}

fn i0(n: Option<Node>, name: &str) -> i64 {
    ii(n, name, 0)
}

fn bb(n: Option<Node>, name: &str) -> i64 {
    matches!(at(n, name), Some("1") | Some("true")) as i64
}

fn num(s: Option<&str>) -> f64 {
    let s = s.unwrap_or("0").trim();
    let s = if s.is_empty() { "0" } else { s };
    if s.contains("nan") {
        return f64::from_bits(0xfff8000000000000);
    }
    match s.parse::<f64>() {
        Ok(v) => v,
        Err(_) => {
            bail(format!("실수로 읽지 못한 값: {s}"));
            0.0
        }
    }
}

fn color(s: Option<&str>, none: i64) -> i64 {
    let s = match s {
        None | Some("") => return none,
        Some("none") => return 0xFFFFFFFF,
        Some(s) => s.trim_start_matches('#'),
    };
    if s.len() < 6 || !s.is_ascii() {
        bail(format!("색 값을 읽지 못함: {s}"));
        return 0;
    }
    let n = s.len();
    let hex = |t: &str| i64::from_str_radix(t, 16).unwrap_or_else(|_| {
        bail(format!("색 값을 읽지 못함: {s}"));
        0
    });
    let a = if n > 6 { hex(&s[..n - 6]) } else { 0 };
    let (r, gg, b) = (hex(&s[n - 6..n - 4]), hex(&s[n - 4..n - 2]), hex(&s[n - 2..]));
    (a << 24) | (b << 16) | (gg << 8) | r
}

fn wchar(s: Option<&str>) -> i64 {
    s.and_then(|s| s.chars().next()).map(|c| c as i64).unwrap_or(0)
}

fn is_el(n: &Node, ns: &str, name: &str) -> bool {
    n.is_element() && n.tag_name().name() == name && n.tag_name().namespace() == Some(ns)
}

fn kid<'a, 'i>(n: Option<Node<'a, 'i>>, ns: &str, name: &str) -> Option<Node<'a, 'i>> {
    n?.children().find(|c| is_el(c, ns, name))
}

fn kids<'a, 'i>(n: Node<'a, 'i>, ns: &str, name: &str) -> Vec<Node<'a, 'i>> {
    n.children().filter(|c| is_el(c, ns, name)).collect()
}

fn elems<'a, 'i>(n: Node<'a, 'i>) -> Vec<Node<'a, 'i>> {
    n.children().filter(|c| c.is_element()).collect()
}

fn desc<'a, 'i>(n: Node<'a, 'i>, ns: &str, name: &str) -> Vec<Node<'a, 'i>> {
    n.descendants().filter(|c| is_el(c, ns, name)).collect()
}

fn txt(n: Option<Node>) -> String {
    n.and_then(|n| n.text()).unwrap_or("").to_string()
}

fn ctrl_value(name: &str) -> i64 {
    let b = name.as_bytes();
    u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as i64
}

fn width(s: Option<&str>) -> i64 {
    let s = match s {
        Some(x) if !x.is_empty() => x,
        _ => "0.1 mm",
    }
    .trim();
    if let Some(p) = WIDTHS.iter().position(|w| *w == s) {
        return p as i64;
    }
    match s.split_whitespace().next().and_then(|t| t.parse::<f64>().ok()) {
        Some(v) => {
            let mut best = (0usize, f64::INFINITY);
            for (i, w) in WIDTHS.iter().enumerate() {
                let d = (w.split(' ').next().unwrap().parse::<f64>().unwrap() - v).abs();
                if d < best.1 {
                    best = (i, d);
                }
            }
            best.0 as i64
        }
        None => 0,
    }
}

fn parse(s: &str) -> Option<Document<'_>> {
    let o = ParsingOptions { allow_dtd: true, ..ParsingOptions::default() };
    match Document::parse_with_options(s, o) {
        Ok(d) => Some(d),
        Err(e) => {
            bail(format!("XML을 읽지 못함: {e}"));
            None
        }
    }
}

#[derive(Default)]
struct W(Vec<u8>);

impl W {
    fn u8(&mut self, v: i64) -> &mut Self {
        self.0.push(v as u8);
        self
    }
    fn u16(&mut self, v: i64) -> &mut Self {
        self.0.extend_from_slice(&(v as u16).to_le_bytes());
        self
    }
    fn u32(&mut self, v: i64) -> &mut Self {
        self.0.extend_from_slice(&(v as u32).to_le_bytes());
        self
    }
    fn f64(&mut self, v: f64) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn raw(&mut self, v: &[u8]) -> &mut Self {
        self.0.extend_from_slice(v);
        self
    }
    fn zeros(&mut self, n: usize) -> &mut Self {
        self.0.extend(std::iter::repeat_n(0u8, n));
        self
    }
    fn wstr(&mut self, s: &str) -> &mut Self {
        let u: Vec<u16> = s.encode_utf16().collect();
        self.u16(u.len() as i64);
        for c in u {
            self.0.extend_from_slice(&c.to_le_bytes());
        }
        self
    }
    fn u32s(&mut self, v: &[i64]) -> &mut Self {
        for x in v {
            self.u32(*x);
        }
        self
    }
    fn u16s(&mut self, v: &[i64]) -> &mut Self {
        for x in v {
            self.u16(*x);
        }
        self
    }
    fn u8s(&mut self, v: &[i64]) -> &mut Self {
        for x in v {
            self.u8(*x);
        }
        self
    }
}

fn head_w(name: &str) -> W {
    let mut w = W::default();
    w.u32(ctrl_value(name));
    w
}

struct Rec {
    tag: u32,
    lv: i64,
    data: Vec<u8>,
}

fn rec(tag: u32, lv: i64, w: W) -> Rec {
    Rec { tag, lv, data: w.0 }
}

fn write_records(recs: &[Rec]) -> Vec<u8> {
    let mut out = Vec::new();
    for r in recs {
        let n = r.data.len();
        let lv = (r.lv as u32) << 10;
        if n >= 0xFFF {
            out.extend_from_slice(&(r.tag | lv | (0xFFF << 20)).to_le_bytes());
            out.extend_from_slice(&(n as u32).to_le_bytes());
        } else {
            out.extend_from_slice(&(r.tag | lv | ((n as u32) << 20)).to_le_bytes());
        }
        out.extend_from_slice(&r.data);
    }
    out
}

fn name_set(w: &mut W, name: &str) {
    w.u16(0x021B).u16(1).u16(0).u16(0x4000).u16(1).wstr(name);
}

fn ctrl_chars(code: i64, name: &str) -> [i64; 8] {
    let v = ctrl_value(name);
    [code, v & 0xFFFF, v >> 16, 0, 0, 0, 0, code]
}

fn push_ctrl(text: &mut Vec<i64>, ctrls: &mut Vec<Rec>, name: &str, recs: Vec<Rec>) -> i64 {
    let code = g(CODE, Some(name), 0);
    text.extend_from_slice(&ctrl_chars(code, name));
    ctrls.extend(recs);
    1 << code
}

fn run_at(runs: &mut Vec<[i64; 2]>, pos: i64, cp: i64) {
    let n = runs.len();
    if n > 0 && runs[n - 1][0] == pos {
        runs[n - 1][1] = cp;
        if n > 1 && runs[n - 2][1] == cp {
            runs.pop();
        }
    } else if n == 0 || runs[n - 1][1] != cp {
        runs.push([pos, cp]);
    }
}

fn line_attr(ls: Option<Node>) -> i64 {
    let mut a = gd(BORDER_TYPE, ls, "style", "SOLID", 1) & 0x3F | ((ad(ls, "endCap", "FLAT") == "FLAT") as i64) << 6;
    a |= gld(ARROW, ls, "headStyle", "NORMAL", 0) << 10 | gld(ARROW, ls, "tailStyle", "NORMAL", 0) << 16;
    a |= gld(ARROW_SZ, ls, "headSz", "MEDIUM_MEDIUM", 4) << 22 | gld(ARROW_SZ, ls, "tailSz", "MEDIUM_MEDIUM", 4) << 26;
    a |= bb(ls, "headfill") << 30 | bb(ls, "tailfill") << 31;
    a
}

fn switched<'a, 'i>(el: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    if let Some(x) = kid(Some(el), HH, name) {
        return Some(x);
    }
    for sw in kids(el, HP, "switch") {
        for case in kids(sw, HP, "case") {
            if case.attribute((HP, "required-namespace")) == Some(HP16) {
                if let Some(x) = kid(Some(case), HH, name) {
                    return Some(x);
                }
            }
        }
        if let Some(x) = kid(kid(Some(sw), HP, "default"), HH, name) {
            return Some(x);
        }
    }
    None
}

fn summary_info() -> Vec<u8> {
    let mut w = W::default();
    w.u16(0xFFFE).u16(0).u32(0x00020A00).zeros(16).u32(1);
    w.raw(&[0x60, 0xB6, 0xA2, 0x9F, 0x61, 0x10, 0xD4, 0x11, 0xB4, 0xC6, 0x00, 0x60, 0x97, 0xC0, 0x9D, 0x8C]);
    w.u32(48).u32(24).u32(1).u32(1).u32(16).u16(2).u16(0).u16(1200).u16(0);
    w.0
}

fn file_header() -> Vec<u8> {
    let mut w = W::default();
    w.raw(b"HWP Document File").zeros(32 - 17).u32(0x05010100).u32(1).u32(0).u32(4);
    w.0.resize(256, 0);
    w.0
}

fn deflate(b: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec(b, 9)
}

fn ext_of(href: &str) -> String {
    let base = href.rsplit('/').next().unwrap_or(href);
    let stripped = base.trim_start_matches('.');
    match stripped.rfind('.') {
        Some(p) => stripped[p + 1..].to_uppercase(),
        None => String::new(),
    }
}

fn is_section(h: &str) -> bool {
    let Some(stem) = h.strip_suffix(".xml") else { return false };
    let digits = stem.len() - stem.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    digits > 0 && stem[..stem.len() - digits].ends_with("section")
}

struct Conv {
    z: Zip,
    warnings: Vec<String>,
    fields: HashMap<Option<String>, (String, i64, i64, i64)>,
    memos: Vec<Rec>,
    unit2: bool,
    items: HashMap<String, String>,
    section_files: Vec<String>,
    bins: Vec<(String, String)>,
    bin_id: HashMap<String, i64>,
}

impl Conv {
    fn new(z: Zip) -> Result<Conv, String> {
        let hpf_raw = String::from_utf8(z.read("Contents/content.hpf")?).map_err(|_| "content.hpf 글자 깨짐")?;
        let hpf = parse(&hpf_raw).ok_or("content.hpf를 읽지 못함")?;
        let mut order: Vec<String> = Vec::new();
        let mut items: HashMap<String, String> = HashMap::new();
        for it in desc(hpf.root_element(), OPF, "item") {
            let id = it.attribute("id").unwrap_or("").to_string();
            if !items.contains_key(&id) {
                order.push(id.clone());
            }
            items.insert(id, it.attribute("href").unwrap_or("").to_string());
        }
        let mut section_files: Vec<String> = desc(hpf.root_element(), OPF, "itemref")
            .iter()
            .filter_map(|r| items.get(r.attribute("idref").unwrap_or("")))
            .filter(|h| is_section(h))
            .cloned()
            .collect();
        if section_files.is_empty() {
            let mut v: Vec<(i64, String)> = z
                .names
                .iter()
                .filter(|n| n.starts_with("Contents/") && !n[9..].contains('/') && is_section(n) && n[9..].starts_with("section"))
                .map(|n| (n[16..n.len() - 4].parse::<i64>().unwrap_or(0), n.clone()))
                .collect();
            v.sort_by_key(|x| x.0);
            section_files = v.into_iter().map(|x| x.1).collect();
        }
        let bins: Vec<(String, String)> = order
            .iter()
            .filter(|id| items[*id].starts_with("BinData/"))
            .map(|id| (id.clone(), items[id].clone()))
            .collect();
        let bin_id = bins.iter().enumerate().map(|(i, b)| (b.0.clone(), i as i64 + 1)).collect();
        Ok(Conv { z, warnings: vec![], fields: HashMap::new(), memos: vec![], unit2: false, items, section_files, bins, bin_id })
    }

    fn warn(&mut self, m: String) {
        if !self.warnings.contains(&m) {
            self.warnings.push(m);
        }
    }

    fn bin(&self, n: Option<Node>, name: &str) -> i64 {
        at(n, name).and_then(|k| self.bin_id.get(k)).copied().unwrap_or(0)
    }

    fn unit_factor(&self, el: Option<Node>, owner: Node, holder: Option<Node>) -> i64 {
        let Some(e) = el else { return 1 };
        if e.attribute("unit") != Some("HWPUNIT") || !self.unit2 {
            return 1;
        }
        if holder.unwrap_or(e).parent() == Some(owner) { 2 } else { 1 }
    }

    fn docinfo(&mut self, h: Node) -> Vec<Rec> {
        let rf = kid(Some(h), HH, "refList");
        let mut recs = Vec::new();
        let bn = kid(Some(h), HH, "beginNum");
        let settings = if self.z.has("settings.xml") { self.z.read("settings.xml").ok() } else { None };
        let settings = settings.map(|b| String::from_utf8_lossy(&b).into_owned());
        let sdoc = settings.as_deref().and_then(parse);
        let caret = sdoc.as_ref().and_then(|d| d.root_element().descendants().skip(1).find(|n| is_el(n, HA, "CaretPosition")));
        let mut w = W::default();
        w.u16(ii(Some(h), "secCnt", self.section_files.len() as i64)).u16(ii(bn, "page", 1)).u16(ii(bn, "footnote", 1))
            .u16(ii(bn, "endnote", 1)).u16(ii(bn, "pic", 1)).u16(ii(bn, "tbl", 1)).u16(ii(bn, "equation", 1))
            .u32((i0(caret, "listIDRef") - 1).max(0)).u32(i0(caret, "paraIDRef")).u32(i0(caret, "pos"));
        recs.push(rec(16, 0, w));
        let items = |group: &str, item: &str| -> Vec<Node> {
            let mut v = match kid(rf, HH, group) {
                Some(g) => kids(g, HH, item),
                None => vec![],
            };
            v.sort_by_key(|e| i0(Some(*e), "id"));
            v
        };
        let mut faces: Vec<Vec<Node>> = vec![vec![]; 7];
        if let Some(g) = kid(rf, HH, "fontfaces") {
            for ff in kids(g, HH, "fontface") {
                if let Some(p) = LANGS.iter().position(|l| Some(*l) == ff.attribute("lang")) {
                    let mut v = kids(ff, HH, "font");
                    v.sort_by_key(|e| i0(Some(*e), "id"));
                    faces[p] = v;
                }
            }
        }
        let (borders, chars, tabs) = (items("borderFills", "borderFill"), items("charProperties", "charPr"), items("tabProperties", "tabPr"));
        let (numberings, bullets) = (items("numberings", "numbering"), items("bullets", "bullet"));
        let (paras, styles, memos) = (items("paraProperties", "paraPr"), items("styles", "style"), items("memoProperties", "memoPr"));
        let (tcs, tcas) = (items("trackChanges", "trackChange"), items("trackChangeAuthors", "trackChangeAuthor"));
        let mut w = W::default();
        w.u32(self.bins.len() as i64);
        for f in &faces {
            w.u32(f.len() as i64);
        }
        for n in [&borders, &chars, &tabs, &numberings, &bullets, &paras, &styles, &memos, &tcs, &tcas] {
            w.u32(n.len() as i64);
        }
        recs.push(rec(17, 0, w));
        for (iid, href) in self.bins.clone() {
            let mut w = W::default();
            w.u16(1).u16(self.bin_id[&iid]).wstr(&ext_of(&href));
            recs.push(rec(18, 1, w));
        }
        for lang in &faces {
            for f in lang {
                recs.push(rec(19, 1, self.face(*f)));
            }
        }
        for e in &borders {
            let w = self.border_fill(*e);
            recs.push(rec(20, 1, w));
        }
        for e in &chars {
            recs.push(rec(21, 1, self.char_shape(*e)));
        }
        for e in &tabs {
            recs.push(rec(22, 1, self.tab_def(*e)));
        }
        for e in &numberings {
            recs.push(rec(23, 1, self.numbering(*e)));
        }
        for e in &bullets {
            recs.push(rec(24, 1, self.bullet(*e)));
        }
        for e in &paras {
            let w = self.para_shape(*e);
            recs.push(rec(25, 1, w));
        }
        for e in &styles {
            let e = Some(*e);
            let mut w = W::default();
            w.wstr(ad(e, "name", "")).wstr(ad(e, "engName", ""))
                .u8(g(STYLE_TYPE, at(e, "type"), 0) | bb(e, "lockForm") << 2).u8(i0(e, "nextStyleIDRef"))
                .u16(ii(e, "langID", 1042)).u16(i0(e, "paraPrIDRef")).u16(i0(e, "charPrIDRef")).zeros(2);
            recs.push(rec(26, 1, w));
        }
        for e in &memos {
            let e = Some(*e);
            let mut w = W::default();
            w.u32(i0(e, "width")).u8(i0(e, "lineWidth")).u8(g(BORDER_TYPE, at(e, "lineType"), 1))
                .u32(color(at(e, "lineColor"), 0xFFFFFFFF)).u32(color(at(e, "fillColor"), 0xFFFFFFFF))
                .u32(color(at(e, "activeColor"), 0xFFFFFFFF)).u32(0);
            recs.push(rec(92, 1, w));
        }
        for e in &tcas {
            let mut w = W::default();
            let name: Vec<u16> = ad(Some(*e), "name", "").encode_utf16().collect();
            w.u32(name.len() as i64);
            for c in name {
                w.u16(c as i64);
            }
            w.u32(ii(Some(*e), "mark", 1)).u32(0);
            recs.push(rec(97, 1, w));
        }
        if !tcs.is_empty() {
            bail("변경 추적 기록이 있는 문서".into());
        }
        if let Some(w) = sdoc.as_ref().and_then(|d| self.print_info(d.root_element())) {
            recs.push(rec(27, 0, w));
        }
        let mut w = W::default();
        w.zeros(16);
        recs.push(rec(94, 1, w));
        let cd = kid(Some(h), HH, "compatibleDocument");
        let mut w = W::default();
        w.u32(g(&[("HWP201X", 0), ("HWP200X", 1), ("MS_WORD", 2)], at(cd, "targetProgram"), 0));
        recs.push(rec(30, 0, w));
        if let Some(lc) = kid(cd, HH, "layoutCompatibility") {
            let n = lc.children().filter(|c| c.is_element() || c.is_comment() || c.is_pi()).count();
            if n > 0 {
                self.warn(format!("레이아웃 호환 항목 {n}개는 아직 옮기지 않음"));
            }
        }
        let mut w = W::default();
        w.zeros(20);
        recs.push(rec(31, 1, w));
        let tc = kid(Some(h), HH, "trackchageConfig");
        let mut w = W::default();
        w.u32(ii(tc, "flags", 56)).zeros(257 * 4);
        recs.push(rec(32, 1, w));
        recs
    }

    fn print_info(&self, root: Node) -> Option<W> {
        let bx = root.descendants().find(|e| is_el(e, CFG, "config-item-set") && e.attribute("name") == Some("PrintInfo"))?;
        let mut v: HashMap<&str, i64> = HashMap::new();
        for it in desc(bx, CFG, "config-item") {
            let t = it.text().unwrap_or("0").trim();
            let x = match t {
                "true" => 1,
                "false" => 0,
                _ => pint(t),
            };
            v.insert(it.attribute("name").unwrap_or(""), x);
        }
        let order = [(0x4006, 6, "PrintMethod"), (0x400E, 6, "PrintAutoFootNote"), (0x400A, 6, "PrintAutoHeadNote"),
            (0x401F, 7, "ZoomX"), (0x401D, 6, "PrintCropMark"), (0x401A, 6, "BinderHoleType"), (0x4010, 7, "OverlapSize"),
            (0x4020, 7, "ZoomY")];
        let present: Vec<_> = order.iter().filter(|o| v.contains_key(o.2)).collect();
        let mut w = W::default();
        w.u16(540).u16(1).u16(0).u16(519).u16(0x8000);
        w.u16(519).u16(present.len() as i64).u16(0);
        for (id, t, n) in present {
            w.u16(*id).u16(*t).u32(v[n] & 0xFFFFFFFF);
        }
        Some(w)
    }

    fn face(&self, f: Node) -> W {
        let fe = Some(f);
        let mut attr = g(FONT_TYPE, at(fe, "type"), 1);
        let sub = kid(fe, HH, "substFont");
        let ti = kid(fe, HH, "typeInfo");
        if sub.is_some() {
            attr |= 0x80;
        }
        if ti.is_some() {
            attr |= 0x40;
        }
        let mut w = W::default();
        w.u8(attr).wstr(ad(fe, "face", ""));
        if sub.is_some() {
            w.u8(g(FONT_TYPE, at(sub, "type"), 1)).wstr(ad(sub, "face", ""));
        }
        if ti.is_some() {
            w.u8(gl(FCAT, at(ti, "familyType"), 0)).u8(0);
            for k in ["weight", "proportion", "contrast", "strokeVariation", "armStyle", "letterform", "midline", "xHeight"] {
                w.u8(i0(ti, k) & 0xFF);
            }
        }
        w
    }

    fn fill(&mut self, w: &mut W, fb: Option<Node>) {
        let Some(fb) = fb else {
            w.u32(0).u32(0);
            return;
        };
        let (wb, gr, ib) = (kid(Some(fb), HC, "winBrush"), kid(Some(fb), HC, "gradation"), kid(Some(fb), HC, "imgBrush"));
        let mut typ = 0;
        let mut alphas = vec![];
        if wb.is_some() {
            typ |= 1;
        }
        if gr.is_some() {
            typ |= 4;
        }
        if ib.is_some() {
            typ |= 2;
        }
        w.u32(typ);
        if wb.is_some() {
            let hs = at(wb, "hatchStyle");
            let pt = match hs {
                Some(h) if !h.is_empty() => g(HATCH, Some(h), -1),
                _ => -1,
            };
            w.u32(color(at(wb, "faceColor"), 0xFFFFFFFF)).u32(color(at(wb, "hatchColor"), 0)).u32(pt);
            alphas.push(num(Some(ad(wb, "alpha", "0"))) as i64);
        }
        let mut extra: Vec<u8> = vec![];
        if let Some(gn) = gr {
            let cols: Vec<i64> = kids(gn, HC, "color").iter().map(|c| color(c.attribute("value"), 0)).collect();
            w.u8(g(GRAD, at(gr, "type"), 1)).u32(i0(gr, "angle")).u32(i0(gr, "centerX")).u32(i0(gr, "centerY"))
                .u32(i0(gr, "step")).u32(cols.len() as i64);
            if cols.len() > 2 {
                self.warn("색 세 개 이상 그러데이션의 위치는 아직 옮기지 않음(0으로)".into());
                w.zeros(4 * cols.len());
            }
            w.u32s(&cols);
            extra = vec![(ii(gr, "stepCenter", 50) & 0xFF) as u8];
            alphas.push(num(Some(ad(gr, "alpha", "0"))) as i64);
        }
        if ib.is_some() {
            let img = kid(ib, HC, "img");
            let (c, b) = (i0(img, "contrast"), i0(img, "bright"));
            if !(-128..=127).contains(&c) || !(-128..=127).contains(&b) {
                bail("그림 밝기·대비 값이 범위를 벗어남".into());
            }
            w.u8(gld(IMG_MODE, ib, "mode", "", 5)).u8(c).u8(b).u8(g(IMG_EFFECT, at(img, "effect"), 0))
                .u16(self.bin(img, "binaryItemIDRef"));
            alphas.push(num(Some(ad(img, "alpha", "0"))) as i64);
        }
        w.u32(extra.len() as i64).raw(&extra);
        let ordered: Vec<i64> = alphas.into_iter().map(|a| a & 0xFF).collect();
        w.u8s(&ordered);
    }

    fn border_fill(&mut self, e: Node) -> W {
        let ee = Some(e);
        let (sl, bs) = (kid(ee, HH, "slash"), kid(ee, HH, "backSlash"));
        let mut attr = bb(ee, "threeD") | bb(ee, "shadow") << 1;
        attr |= gd(SLASH, sl, "type", "NONE", 0) << 2 | gd(SLASH, bs, "type", "NONE", 0) << 5;
        attr |= (i0(sl, "Crooked") & 3) << 8 | (i0(bs, "Crooked") & 1) << 10;
        attr |= bb(sl, "isCounter") << 11 | bb(bs, "isCounter") << 12;
        attr |= ((ad(ee, "centerLine", "NONE") != "NONE") as i64) << 13;
        if bb(ee, "breakCellSeparateLine") != 0 {
            self.warn("테두리 breakCellSeparateLine 자리 미확인 — 옮기지 않음".into());
        }
        let mut w = W::default();
        w.u16(attr);
        for n in ["leftBorder", "rightBorder", "topBorder", "bottomBorder"] {
            let s = kid(ee, HH, n);
            w.u8(gd(BORDER_TYPE, s, "type", "NONE", 0)).u8(width(at(s, "width"))).u32(color(at(s, "color"), 0));
        }
        let dg = kid(ee, HH, "diagonal");
        if dg.is_some() {
            w.u8(gd(BORDER_TYPE, dg, "type", "SOLID", 1)).u8(width(at(dg, "width"))).u32(color(at(dg, "color"), 0));
        } else {
            w.u8(0).u8(1).u32(0);
        }
        self.fill(&mut w, kid(ee, HC, "fillBrush"));
        w
    }

    fn char_shape(&self, e: Node) -> W {
        let ee = Some(e);
        let seven = |name: &str, d: i64| -> Vec<i64> {
            let el = kid(ee, HH, name);
            LANG_ATTR.iter().map(|k| ii(el, k, d)).collect()
        };
        let (ul, so, ol, sh) = (kid(ee, HH, "underline"), kid(ee, HH, "strikeout"), kid(ee, HH, "outline"), kid(ee, HH, "shadow"));
        let has = |n: &str| kid(ee, HH, n).is_some() as i64;
        let mut attr = has("italic") | has("bold") << 1;
        attr |= gd(UNDERLINE, ul, "type", "NONE", 0) << 2 | gd(LINE_SHAPE, ul, "shape", "SOLID", 15) << 4;
        attr |= gd(OUTLINE, ol, "type", "NONE", 0) << 8 | gd(SHADOW, sh, "type", "NONE", 0) << 11;
        attr |= has("emboss") << 13 | has("engrave") << 14;
        attr |= has("supscript") << 15 | has("subscript") << 16;
        let sshape = ad(so, "shape", "NONE");
        if let Some(ls) = LINE_SHAPE.iter().find(|x| x.0 == sshape).map(|x| x.1) {
            attr |= 1 << 18 | ls << 26;
            if gd(UNDERLINE, ul, "type", "NONE", 0) == 0 {
                attr = attr & !0xFC | 2 << 2 | ls << 4;
            }
        }
        attr |= gld(SYMMARK, ee, "symMark", "NONE", 0) << 21;
        attr |= bb(ee, "useFontSpace") << 25 | bb(ee, "useKerning") << 30;
        let mut w = W::default();
        w.u16s(&seven("fontRef", 0)).u8s(&seven("ratio", 100)).u8s(&seven("spacing", 0)).u8s(&seven("relSz", 100))
            .u8s(&seven("offset", 0)).u32(ii(ee, "height", 1000)).u32(attr).u8(ii(sh, "offsetX", 10)).u8(ii(sh, "offsetY", 10))
            .u32(color(at(ee, "textColor"), 0)).u32(color(at(ul, "color"), 0)).u32(color(at(ee, "shadeColor"), 0xFFFFFFFF))
            .u32(color(Some(ad(sh, "color", "#C0C0C0")), 0)).u16(i0(ee, "borderFillIDRef")).u32(color(at(so, "color"), 0));
        w
    }

    fn tab_def(&self, e: Node) -> W {
        let mut its = vec![];
        for t in desc(e, HH, "tabItem") {
            if t.parent().map(|p| is_el(&p, HP, "case")).unwrap_or(false) {
                continue;
            }
            let pos = i0(Some(t), "pos").max(0) * self.unit_factor(Some(t), e, None);
            its.push([pos, g(TAB_TYPE, at(Some(t), "type"), 0), gd(BORDER_TYPE, Some(t), "leader", "NONE", 0)]);
        }
        let mut w = W::default();
        w.u32(bb(Some(e), "autoTabLeft") | bb(Some(e), "autoTabRight") << 1).u32(its.len() as i64);
        for t in its {
            w.u32(t[0]).u8(t[1]).u8(t[2]).u16(0);
        }
        w
    }

    fn head(w: &mut W, ph: Option<Node>) {
        let mut attr = gd(HEAD_ALIGN, ph, "align", "LEFT", 0) | bb(ph, "useInstWidth") << 2;
        attr |= (if ph.is_some() { bb(ph, "autoIndent") } else { 1 }) << 3;
        attr |= ((ad(ph, "textOffsetType", "PERCENT") == "HWPUNIT") as i64) << 4
            | (gd(NUMFMT, ph, "numFormat", "DIGIT", 0) & 0xFF) << 5;
        w.u32(attr).u16(i0(ph, "widthAdjust")).u16(ii(ph, "textOffset", 50)).u32(ii(ph, "charPrIDRef", 0xFFFFFFFF) & 0xFFFFFFFF);
    }

    fn numbering(&self, e: Node) -> W {
        let mut heads: HashMap<i64, Node> = HashMap::new();
        for ph in kids(e, HH, "paraHead") {
            heads.insert(i0(Some(ph), "level"), ph);
        }
        let lv: Vec<Option<Node>> = (1..11).map(|i| heads.get(&i).copied()).collect();
        let mut w = W::default();
        for ph in &lv[..7] {
            Self::head(&mut w, *ph);
            w.wstr(&txt(*ph));
        }
        w.u16(i0(Some(e), "start"));
        for ph in &lv[..7] {
            w.u32(ii(*ph, "start", 1));
        }
        for ph in &lv[7..] {
            Self::head(&mut w, *ph);
            w.wstr(&txt(*ph));
        }
        for ph in &lv[7..] {
            w.u32(ii(*ph, "start", 1));
        }
        w
    }

    fn bullet(&self, e: Node) -> W {
        let ee = Some(e);
        let ph = kid(ee, HH, "paraHead");
        let img = kid(ee, HC, "img");
        let mut w = W::default();
        Self::head(&mut w, ph);
        w.u16(wchar(Some(ad(ee, "char", "")))).u32(if bb(ee, "useImage") != 0 { self.bin(img, "binaryItemIDRef") } else { 0 });
        if img.is_some() {
            w.u8(i0(img, "contrast")).u8(i0(img, "bright")).u8(g(IMG_EFFECT, at(img, "effect"), 0)).u8(0);
        } else {
            w.zeros(4);
        }
        w.u16(wchar(Some(ad(ee, "checkedChar", "")))).zeros(1);
        w
    }

    fn para_shape(&mut self, e: Node) -> W {
        let ee = Some(e);
        let (al, hd, bk, sp, bd) = (switched(e, "align"), switched(e, "heading"), switched(e, "breakSetting"), switched(e, "autoSpacing"), switched(e, "border"));
        let (mg, ls) = (switched(e, "margin"), switched(e, "lineSpacing"));
        let lst = gd(LINE_SPACING, ls, "type", "PERCENT", 0);
        let mut a1 = lst.min(2) | gd(ALIGN_H, al, "horizontal", "JUSTIFY", 0) << 2;
        a1 |= gd(BREAK_LATIN, bk, "breakLatinWord", "KEEP_WORD", 0) << 5;
        a1 |= gd(BREAK_NONLATIN, bk, "breakNonLatinWord", "KEEP_WORD", 1) << 7;
        a1 |= bb(ee, "snapToGrid") << 8 | (i0(ee, "condense") & 0x7F) << 9;
        a1 |= bb(bk, "widowOrphan") << 16 | bb(bk, "keepWithNext") << 17 | bb(bk, "keepLines") << 18;
        a1 |= bb(bk, "pageBreakBefore") << 19 | gd(ALIGN_V, al, "vertical", "BASELINE", 0) << 20;
        a1 |= bb(ee, "fontLineHeight") << 22 | gd(HEADING, hd, "type", "NONE", 0) << 23;
        a1 |= i0(hd, "level").min(6) << 25 | bb(bd, "connect") << 28 | bb(bd, "ignoreMargin") << 29;
        let mut a2 = gd(LINE_WRAP, bk, "lineWrap", "BREAK", 0) | gd(TEXT_DIR, ee, "textDir", "LTR", 2) << 2;
        a2 |= bb(sp, "eAsianEng") << 4 | bb(sp, "eAsianNum") << 5;
        if bb(ee, "suppressLineNumbers") != 0 || bb(ee, "checked") != 0 {
            self.warn("문단 suppressLineNumbers·checked 자리 미확인 — 옮기지 않음".into());
        }
        let m = |name: &str| -> i64 {
            let el = kid(mg, HC, name);
            if el.is_some() && at(el, "unit") == Some("CHAR") && self.unit2 && mg.and_then(|m| m.parent()) == Some(e) {
                return i0(el, "value") * 2 + 1;
            }
            i0(el, "value") * if el.is_some() { self.unit_factor(el, e, mg) } else { 1 }
        };
        let spacing = {
            let v = ii(ls, "value", 160);
            if ad(ls, "type", "PERCENT") == "PERCENT" || ls.is_none() { v } else { v * self.unit_factor(ls, e, None) }
        };
        let mut w = W::default();
        w.u32(a1).u32(m("left")).u32(m("right")).u32(m("intent")).u32(m("prev")).u32(m("next")).u32(spacing)
            .u16(i0(ee, "tabPrIDRef")).u16(i0(hd, "idRef")).u16(i0(bd, "borderFillIDRef"))
            .u16(i0(bd, "offsetLeft")).u16(i0(bd, "offsetRight")).u16(i0(bd, "offsetTop")).u16(i0(bd, "offsetBottom"))
            .u32(a2).u32(lst).u32(spacing).u32(i0(hd, "level"));
        w
    }

    fn section(&mut self, root: Node) -> Vec<Rec> {
        let ps = kids(root, HP, "p");
        let mut recs = Vec::new();
        for (i, p) in ps.iter().enumerate() {
            recs.extend(self.para(*p, 0, i == ps.len() - 1));
        }
        recs.append(&mut self.memos);
        recs
    }

    fn para_list(&mut self, parent: Option<Node>, level: i64) -> (Vec<Rec>, i64) {
        let Some(parent) = parent else {
            bail("subList가 없는 목록".into());
            return (vec![], 0);
        };
        let ps = kids(parent, HP, "p");
        let mut out = Vec::new();
        for (i, p) in ps.iter().enumerate() {
            out.extend(self.para(*p, level, i == ps.len() - 1));
        }
        (out, ps.len() as i64)
    }

    fn list_header(sub: Option<Node>, n: i64, extra_attr: i64) -> W {
        let mut attr = gd(LIST_DIR, sub, "textDirection", "HORIZONTAL", 0) | gd(LINE_WRAP, sub, "lineWrap", "BREAK", 0) << 3;
        attr |= gd(LIST_VALIGN, sub, "vertAlign", "TOP", 0) << 5;
        let mut w = W::default();
        w.u16(n).u16(0).u32(attr | extra_attr);
        w
    }

    fn header_list(&mut self, sub: Option<Node>, lv: i64) -> Vec<Rec> {
        let (body, n) = self.para_list(sub, lv + 1);
        let mut lh = Self::list_header(sub, n, 0);
        lh.u32(i0(sub, "textWidth")).u32(i0(sub, "textHeight")).u8(bb(sub, "hasTextRef")).u8(bb(sub, "hasNumRef")).zeros(16);
        let mut out = vec![rec(72, lv + 1, lh)];
        out.extend(body);
        out
    }

    fn plain_list(&mut self, sub: Option<Node>, lv: i64) -> Vec<Rec> {
        let (body, n) = self.para_list(sub, lv);
        let mut lh = Self::list_header(sub, n, 0);
        lh.zeros(8);
        let mut out = vec![rec(72, lv, lh)];
        out.extend(body);
        out
    }

    fn para(&mut self, p: Node, lv: i64, last: bool) -> Vec<Rec> {
        let mut text: Vec<i64> = vec![];
        let mut runs: Vec<[i64; 2]> = vec![];
        let mut ctrls: Vec<Rec> = vec![];
        let mut tags: Vec<[i64; 3]> = vec![];
        let mut mask: i64 = 0;
        let mut pen: Vec<(i64, i64)> = vec![];
        let mut track: HashMap<Option<String>, (i64, i64, i64)> = HashMap::new();
        let put = |text: &mut Vec<i64>, s: Option<&str>| {
            if let Some(s) = s {
                text.extend(s.encode_utf16().map(|c| c as i64));
            }
        };
        for run in kids(p, HP, "run") {
            run_at(&mut runs, text.len() as i64, i0(Some(run), "charPrIDRef"));
            for el in elems(run) {
                let tag = el.tag_name().name();
                match tag {
                    "secPr" => {
                        let r = self.secd(el, lv + 1);
                        mask |= push_ctrl(&mut text, &mut ctrls, "secd", r);
                    }
                    "ctrl" => {
                        for c in elems(el) {
                            mask |= self.ctrl(c, lv + 1, &mut text, &mut ctrls);
                        }
                    }
                    "t" => {
                        put(&mut text, el.text());
                        for c in elems(el) {
                            let ct = c.tag_name().name();
                            let len = text.len() as i64;
                            if ct == "tab" {
                                let wd = i0(Some(c), "width");
                                text.extend_from_slice(&[9, wd & 0xFFFF, wd >> 16 & 0xFFFF,
                                    (i0(Some(c), "leader") & 0xFF) | (i0(Some(c), "type") & 0xFF) << 8, 0x20, 0x20, 0x20, 9]);
                                mask |= 1 << 9;
                            } else if let Some(code) = CHAR_CODE.iter().find(|x| x.0 == ct).map(|x| x.1) {
                                text.push(code);
                                mask |= 1 << code;
                            } else if ct == "markpenBegin" {
                                pen.push((len, color(Some(ad(Some(c), "color", "#FFFF00")), 0)));
                            } else if ct == "markpenEnd" {
                                if let Some((st, col)) = pen.pop() {
                                    tags.push([st, len, 0x02000000 | (col & 0xFFFFFF)]);
                                }
                            } else if ct == "titleMark" {
                                text.extend_from_slice(&[8, 0x6974, 0x4D74, 0x20, 0x20, 0x20, 0x20, 8]);
                                mask |= 1 << 8;
                            } else if ct == "insertBegin" || ct == "deleteBegin" {
                                track.insert(c.attribute("Id").map(String::from),
                                    (len, if ct == "insertBegin" { 0x10 } else { 0x11 }, i0(Some(c), "TcId")));
                            } else if ct == "insertEnd" || ct == "deleteEnd" {
                                if let Some(st0) = track.remove(&c.attribute("Id").map(String::from)) {
                                    tags.push([st0.0, len, st0.1 << 24 | (st0.2 & 0xFFFFFF)]);
                                }
                            } else {
                                self.warn(format!("글 안의 {ct}는 아직 옮기지 않음"));
                            }
                            put(&mut text, c.tail());
                        }
                    }
                    "tbl" => {
                        let r = self.table(el, lv + 1);
                        mask |= push_ctrl(&mut text, &mut ctrls, "tbl ", r);
                    }
                    "equation" => {
                        let r = self.equation(el, lv + 1);
                        mask |= push_ctrl(&mut text, &mut ctrls, "eqed", r);
                    }
                    _ if FORM_ID.iter().any(|f| f.1 == tag) => {
                        let r = self.form(el, lv + 1);
                        mask |= push_ctrl(&mut text, &mut ctrls, "form", r);
                    }
                    _ if DRAW_TAGS.contains(&tag) => {
                        let r = self.gso(el, lv + 1);
                        mask |= push_ctrl(&mut text, &mut ctrls, "gso ", r);
                    }
                    _ if SHAPE_TAGS.contains(&tag) => self.warn(format!("개체 {tag}는 아직 옮기지 않음(빠짐)")),
                    "compose" => {
                        let ee = Some(el);
                        let mut ids: Vec<i64> = kids(el, HP, "charPr").iter().map(|x| i0(Some(*x), "prIDRef") & 0xFFFFFFFF).collect();
                        let want = ii(ee, "charPrCnt", ids.len() as i64);
                        while (ids.len() as i64) < want {
                            ids.push(0xFFFFFFFF);
                        }
                        let mut w = head_w("tcps");
                        w.wstr(ad(ee, "composeText", "")).u8(gld(COMPOSE_CIRCLE, ee, "circleType", "CHAR", 0)).u8(i0(ee, "charSz"))
                            .u8((ad(ee, "composeType", "SPREAD") == "OVERLAP") as i64).u8(ids.len() as i64).u32s(&ids);
                        mask |= push_ctrl(&mut text, &mut ctrls, "tcps", vec![rec(71, lv + 1, w)]);
                    }
                    "dutmal" => {
                        let ee = Some(el);
                        let mut w = head_w("tdut");
                        w.wstr(&txt(kid(ee, HP, "mainText"))).wstr(&txt(kid(ee, HP, "subText")))
                            .u32(g(&[("TOP", 0), ("BOTTOM", 1), ("CENTER", 2)], Some(ad(ee, "posType", "TOP")), 0))
                            .u32(i0(ee, "szRatio")).u32(i0(ee, "option")).u32(i0(ee, "styleIDRef"))
                            .u32(gd(ALIGN_H, ee, "align", "CENTER", 3));
                        mask |= push_ctrl(&mut text, &mut ctrls, "tdut", vec![rec(71, lv + 1, w)]);
                    }
                    _ => self.warn(format!("run 안의 {tag}는 아직 옮기지 않음")),
                }
            }
        }
        text.push(13);
        let tl = text.len() as i64;
        let pe = Some(p);
        let mut segs: Vec<[i64; 9]> = vec![];
        if let Some(la) = kid(pe, HP, "linesegarray") {
            for s in kids(la, HP, "lineseg") {
                let s = Some(s);
                segs.push([i0(s, "textpos"), i0(s, "vertpos"), i0(s, "vertsize"), i0(s, "textheight"), i0(s, "baseline"),
                    i0(s, "spacing"), i0(s, "horzpos"), i0(s, "horzsize"), i0(s, "flags") & 0xFFFFFFFF]);
            }
        }
        if runs.is_empty() {
            runs.push([0, 0]);
        }
        let first = runs[0][1];
        runs.retain(|r| r[0] < tl);
        if runs.is_empty() {
            runs.push([0, first]);
        }
        let npens = tags.iter().filter(|t| t[2] >> 24 == 2).count();
        if npens > 0 {
            let mut v: Vec<[i64; 3]> = (0..npens).map(|_| [0, tl - 1, 0]).collect();
            v.extend(tags);
            tags = v;
        }
        let mut brk = bb(pe, "pageBreak") << 2 | bb(pe, "columnBreak") << 3;
        for c in &ctrls {
            if c.tag == 71 && c.lv == lv + 1 && c.data.len() >= 4 {
                let v = u32::from_le_bytes([c.data[0], c.data[1], c.data[2], c.data[3]]) as i64;
                if v == ctrl_value("secd") {
                    brk |= 1;
                }
                if v == ctrl_value("cold") {
                    brk |= 2;
                }
            }
        }
        let mut w = W::default();
        w.u32(tl | if last { 0x80000000 } else { 0 }).u32(mask).u16(i0(pe, "paraPrIDRef")).u8(i0(pe, "styleIDRef")).u8(brk)
            .u16(runs.len() as i64).u16(tags.len() as i64).u16(segs.len() as i64).u32(i0(pe, "id") & 0xFFFFFFFF)
            .u16(bb(pe, "merged"));
        let mut out = vec![rec(66, lv, w)];
        if tl > 1 {
            let mut w = W::default();
            w.u16s(&text);
            out.push(rec(67, lv + 1, w));
        }
        let mut w = W::default();
        for r in &runs {
            w.u32(r[0]).u32(r[1]);
        }
        out.push(rec(68, lv + 1, w));
        if !segs.is_empty() {
            let mut w = W::default();
            for s in &segs {
                w.u32s(s);
            }
            out.push(rec(69, lv + 1, w));
        }
        if !tags.is_empty() {
            let mut w = W::default();
            for t in &tags {
                w.u32s(t);
            }
            out.push(rec(70, lv + 1, w));
        }
        out.extend(ctrls);
        out
    }

    fn ctrl(&mut self, c: Node, lv: i64, text: &mut Vec<i64>, ctrls: &mut Vec<Rec>) -> i64 {
        let tag = c.tag_name().name();
        let ce = Some(c);
        match tag {
            "colPr" => {
                let w = self.cold(c);
                push_ctrl(text, ctrls, "cold", vec![rec(71, lv, w)])
            }
            "header" | "footer" => {
                let name = if tag == "header" { "head" } else { "foot" };
                let sub = kid(ce, HP, "subList");
                let mut h = head_w(name);
                h.u32(g(APPLY_PAGE, at(ce, "applyPageType"), 0)).u32(i0(ce, "id"));
                let mut recs = vec![rec(71, lv, h)];
                recs.extend(self.header_list(sub, lv));
                push_ctrl(text, ctrls, name, recs)
            }
            "footNote" | "endNote" => {
                let name = if tag == "footNote" { "fn  " } else { "en  " };
                let sub = kid(ce, HP, "subList");
                let mut h = head_w(name);
                h.u16(i0(ce, "number")).u16(0).u16(0).u16(i0(ce, "suffixChar")).u32(0).u32(i0(ce, "instId") & 0xFFFFFFFF);
                let mut recs = vec![rec(71, lv, h)];
                recs.extend(self.plain_list(sub, lv + 1));
                push_ctrl(text, ctrls, name, recs)
            }
            "autoNum" => {
                let f = kid(ce, HP, "autoNumFormat");
                let mut h = head_w("atno");
                h.u32(g(NUM_TYPE, at(ce, "numType"), 0) | (gd(NUMFMT, f, "type", "DIGIT", 0) & 0xFF) << 4 | bb(f, "supscript") << 12)
                    .u16(i0(ce, "num")).u16(wchar(Some(ad(f, "userChar", "")))).u16(wchar(Some(ad(f, "prefixChar", ""))))
                    .u16(wchar(Some(ad(f, "suffixChar", ""))));
                push_ctrl(text, ctrls, "atno", vec![rec(71, lv, h)])
            }
            "newNum" => {
                let mut h = head_w("nwno");
                h.u32(g(NUM_TYPE, at(ce, "numType"), 0)).u16(i0(ce, "num"));
                push_ctrl(text, ctrls, "nwno", vec![rec(71, lv, h)])
            }
            "pageNum" => {
                let mut h = head_w("pgnp");
                h.u32(gd(NUMFMT, ce, "formatType", "DIGIT", 0) & 0xFF | gl(PAGENUM_POS, at(ce, "pos"), 0) << 8)
                    .u16(0).u16(0).u16(0).u16(wchar(Some(ad(ce, "sideChar", ""))));
                push_ctrl(text, ctrls, "pgnp", vec![rec(71, lv, h)])
            }
            "pageHiding" => {
                let mut attr = 0;
                for (i, k) in ["hideHeader", "hideFooter", "hideMasterPage", "hideBorder", "hideFill", "hidePageNum"].iter().enumerate() {
                    attr |= bb(ce, k) << i;
                }
                let mut h = head_w("pghd");
                h.u32(attr);
                push_ctrl(text, ctrls, "pghd", vec![rec(71, lv, h)])
            }
            "pageNumCtrl" => {
                let mut h = head_w("pgct");
                h.u32(g(APPLY_PAGE, at(ce, "pageStartsOn"), 0));
                push_ctrl(text, ctrls, "pgct", vec![rec(71, lv, h)])
            }
            "bookmark" => {
                let mut ns = W::default();
                name_set(&mut ns, ad(ce, "name", ""));
                push_ctrl(text, ctrls, "bokm", vec![rec(71, lv, head_w("bokm")), rec(87, lv + 1, ns)])
            }
            "fieldBegin" => self.field_begin(c, lv, text, ctrls),
            "hiddenComment" => {
                let sub = kid(ce, HP, "subList");
                let mut recs = vec![rec(71, lv, head_w("tcmt"))];
                recs.extend(self.plain_list(sub, lv + 1));
                push_ctrl(text, ctrls, "tcmt", recs)
            }
            "indexmark" => {
                let mut h = head_w("idxm");
                h.wstr(&txt(kid(ce, HP, "firstKey"))).wstr(&txt(kid(ce, HP, "secondKey"))).u16(0).zeros(2);
                push_ctrl(text, ctrls, "idxm", vec![rec(71, lv, h)])
            }
            "fieldEnd" => {
                let info = self.fields.get(&at(ce, "beginIDRef").map(String::from)).cloned().unwrap_or(("%unk".into(), 0, 0, 0));
                let v = (ctrl_value(&info.0) & 0xFFFFFF) | (info.1 & 0xFF) << 24;
                text.extend_from_slice(&[4, v & 0xFFFF, v >> 16, info.2 & 0xFFFF, 0, info.3 & 0xFFFF, 0, 4]);
                1 << 4
            }
            _ => {
                self.warn(format!("컨트롤 {tag}는 아직 옮기지 않음(빠짐)"));
                0
            }
        }
    }

    fn field_begin(&mut self, c: Node, lv: i64, text: &mut Vec<i64>, ctrls: &mut Vec<Rec>) -> i64 {
        let ce = Some(c);
        let typ = ad(ce, "type", "UNKNOWN");
        let name = FIELD_ID.iter().find(|x| x.0 == typ).map(|x| x.1).unwrap_or("%unk");
        let text_id = if typ == "MEMO" { "%%me" } else { name };
        let mut params: HashMap<&str, String> = HashMap::new();
        for pp in c.descendants().filter(|n| n.is_element()) {
            if matches!(pp.tag_name().name(), "stringParam" | "integerParam" | "booleanParam") {
                params.insert(pp.attribute("name").unwrap_or(""), pp.text().unwrap_or("").to_string());
            }
        }
        let pnum = |k: &str| -> i64 {
            match params.get(k).map(|s| s.as_str()) {
                None | Some("") => 0,
                Some(s) => s.trim().parse::<i64>().unwrap_or_else(|_| {
                    bail(format!("필드 값 {k}을 정수로 읽지 못함"));
                    0
                }),
            }
        };
        let prop = pnum("Prop");
        let attr = bb(ce, "editable") | bb(ce, "dirty") << 15 | ((typ == "CROSSREF") as i64) << 1;
        let memo = if typ == "MEMO" { pnum("Number") } else { 0 };
        self.fields.insert(at(ce, "id").map(String::from), (text_id.to_string(), prop, bb(ce, "editable"), memo));
        let mut h = head_w(name);
        h.u32(attr).u8(prop & 0xFF).wstr(params.get("Command").map(|s| s.as_str()).unwrap_or("")).u32(i0(ce, "id") & 0xFFFFFFFF)
            .u32(memo);
        text.extend_from_slice(&ctrl_chars(3, text_id));
        ctrls.push(rec(71, lv, h));
        if let Some(n) = at(ce, "name").filter(|n| !n.is_empty()) {
            let mut ns = W::default();
            name_set(&mut ns, n);
            ctrls.push(rec(87, lv + 1, ns));
        }
        let sub = kid(ce, HP, "subList");
        if typ == "MEMO" && sub.is_some() {
            let mut w = W::default();
            w.u32(memo);
            let list = self.plain_list(sub, 1);
            self.memos.push(rec(93, 1, w));
            self.memos.extend(list);
        } else if sub.is_some() {
            self.warn(format!("필드 {typ}의 subList는 아직 옮기지 않음"));
        }
        1 << 3
    }

    fn secd(&mut self, s: Node, lv: i64) -> Vec<Rec> {
        let se = Some(s);
        let (vis, st, grid) = (kid(se, HP, "visibility"), kid(se, HP, "startNum"), kid(se, HP, "grid"));
        let mut attr = bb(vis, "hideFirstHeader") | bb(vis, "hideFirstFooter") << 1 | bb(vis, "hideFirstMasterPage") << 2;
        let (border, fill) = (ad(vis, "border", "SHOW_ALL"), ad(vis, "fill", "SHOW_ALL"));
        attr |= ((border == "HIDE_FIRST") as i64) << 3 | ((fill == "HIDE_FIRST") as i64) << 4 | bb(vis, "hideFirstPageNum") << 5;
        attr |= ((border == "SHOW_FIRST") as i64) << 8 | ((fill == "SHOW_FIRST") as i64) << 9;
        attr |= gd(LIST_DIR, se, "textDirection", "HORIZONTAL", 0) << 16 | bb(vis, "hideFirstEmptyLine") << 19;
        attr |= gd(APPLY_PAGE, st, "pageStartsOn", "BOTH", 0) << 20 | bb(grid, "wonggojiFormat") << 22;
        attr |= (kid(se, HP, "masterPage").is_some() as i64) << 29;
        let mut w = head_w("secd");
        w.u32(attr).u16(i0(se, "spaceColumns")).u16(i0(grid, "lineGrid")).u16(i0(grid, "charGrid")).u32(ii(se, "tabStop", 8000))
            .u16(i0(se, "outlineShapeIDRef")).u16(i0(st, "page")).u16(i0(st, "pic")).u16(i0(st, "tbl")).u16(i0(st, "equation"))
            .u16(0).zeros(4).u32(i0(se, "memoShapeIDRef")).zeros(9);
        let mut recs = vec![rec(71, lv, w)];
        let pp = kid(se, HP, "pagePr");
        let mg = kid(pp, HP, "margin");
        let mut w = W::default();
        w.u32(i0(pp, "width")).u32(i0(pp, "height")).u32(i0(mg, "left")).u32(i0(mg, "right")).u32(i0(mg, "top"))
            .u32(i0(mg, "bottom")).u32(i0(mg, "header")).u32(i0(mg, "footer")).u32(i0(mg, "gutter"))
            .u32((at(pp, "landscape") == Some("NARROWLY")) as i64 | gd(GUTTER, pp, "gutterType", "LEFT_ONLY", 0) << 1);
        recs.push(rec(73, lv + 1, w));
        for name in ["footNotePr", "endNotePr"] {
            recs.push(rec(74, lv + 1, Self::note_shape(kid(se, HP, name))));
        }
        for pb in kids(s, HP, "pageBorderFill") {
            let pb = Some(pb);
            let off = kid(pb, HP, "offset");
            let mut attr = (ad(pb, "textBorder", "PAPER") == "PAPER") as i64 | bb(pb, "headerInside") << 1 | bb(pb, "footerInside") << 2;
            attr |= g(&[("PAPER", 0), ("PAGE", 1), ("BORDER", 2)], Some(ad(pb, "fillArea", "PAPER")), 0) << 3;
            let mut w = W::default();
            w.u32(attr).u16(i0(off, "left")).u16(i0(off, "right")).u16(i0(off, "top")).u16(i0(off, "bottom"))
                .u16(i0(pb, "borderFillIDRef"));
            recs.push(rec(75, lv + 1, w));
        }
        for mp in kids(s, HP, "masterPage") {
            let idr = mp.attribute("idRef");
            let Some(href) = idr.and_then(|k| self.items.get(k)).cloned() else {
                self.warn(format!("바탕쪽 파일을 찾지 못함: {}", idr.unwrap_or("None")));
                continue;
            };
            let raw = match self.z.read(&href) {
                Ok(b) => String::from_utf8_lossy(&b).into_owned(),
                Err(e) => {
                    bail(e);
                    continue;
                }
            };
            let Some(doc) = parse(&raw) else { continue };
            let root = Some(doc.root_element());
            if ad(root, "type", "BOTH") != "BOTH" || ["pageNumber", "pageDuplicate", "pageFront"].iter().any(|k| i0(root, k) != 0) {
                self.warn("바탕쪽 종류·쪽 번호 설정은 아직 옮기지 않음(양쪽 바탕쪽으로)".into());
            }
            let sub = kid(root, HP, "subList");
            recs.extend(self.header_list(sub, lv));
        }
        recs
    }

    fn note_shape(n: Option<Node>) -> W {
        let (f, nl, ns, nb, pl) = (kid(n, HP, "autoNumFormat"), kid(n, HP, "noteLine"), kid(n, HP, "noteSpacing"), kid(n, HP, "numbering"), kid(n, HP, "placement"));
        let mut attr = gd(NUMFMT, f, "type", "DIGIT", 0) & 0xFF | g(NOTE_PLACE, at(pl, "place"), 0) << 8;
        attr |= gd(NOTE_NUMBERING, nb, "type", "CONTINUOUS", 0) << 10 | bb(f, "supscript") << 12;
        attr |= bb(pl, "beneathText") << 13;
        let mut w = W::default();
        w.u32(attr).u16(wchar(Some(ad(f, "userChar", "")))).u16(wchar(Some(ad(f, "prefixChar", ""))))
            .u16(wchar(Some(ad(f, "suffixChar", "")))).u16(ii(nb, "newNum", 1)).u32(i0(nl, "length"))
            .u16(i0(ns, "aboveLine")).u16(i0(ns, "belowLine")).u16(i0(ns, "betweenNotes"))
            .u8(gd(BORDER_TYPE, nl, "type", "SOLID", 1)).u8(width(at(nl, "width"))).u32(color(at(nl, "color"), 0));
        w
    }

    fn cold(&self, c: Node) -> W {
        let ce = Some(c);
        let cnt = ii(ce, "colCount", 1);
        let same = if at(ce, "sameSz").is_some() { bb(ce, "sameSz") } else { 1 };
        let mut attr = gd(COL_TYPE, ce, "type", "NEWSPAPER", 0) | (cnt & 0xFF) << 2;
        attr |= gd(COL_LAYOUT, ce, "layout", "LEFT", 0) << 10 | same << 12;
        let mut gap = i0(ce, "sameGap");
        let mut widths = vec![];
        if same == 0 {
            let szs = kids(c, HP, "colSz");
            widths = szs.iter().map(|x| i0(Some(*x), "width")).take(cnt.max(0) as usize).collect();
            if let Some(f) = szs.first() {
                gap = i0(Some(*f), "gap");
            }
        }
        let ln = kid(ce, HP, "colLine");
        let mut w = head_w("cold");
        w.u16(attr).u16(gap).u16s(&widths).u16(0).u8(gd(BORDER_TYPE, ln, "type", "NONE", 0)).u8(width(at(ln, "width")))
            .u32(color(at(ln, "color"), 0));
        w
    }

    fn obj_common(&mut self, el: Node, name: &str, shadow: Option<(i64, i64, i64)>) -> W {
        let ee = Some(el);
        let (pos, sz, om) = (kid(ee, HP, "pos"), kid(ee, HP, "sz"), kid(ee, HP, "outMargin"));
        let mut attr = bb(pos, "treatAsChar") | bb(pos, "affectLSpacing") << 2 | gd(VERT_REL, pos, "vertRelTo", "PARA", 2) << 3;
        attr |= gd(POS_ALIGN, pos, "vertAlign", "TOP", 0) << 5 | gd(HORZ_REL, pos, "horzRelTo", "PARA", 3) << 8;
        attr |= gd(POS_ALIGN, pos, "horzAlign", "LEFT", 0) << 10 | bb(pos, "flowWithText") << 13;
        attr |= bb(pos, "allowOverlap") << 14 | gd(WIDTH_REL, sz, "widthRelTo", "ABSOLUTE", 4) << 15;
        attr |= gd(HEIGHT_REL, sz, "heightRelTo", "ABSOLUTE", 2) << 18 | bb(sz, "protect") << 20;
        attr |= gd(TEXT_WRAP, ee, "textWrap", "TOP_AND_BOTTOM", 3) << 21;
        attr |= gd(TEXT_FLOW, ee, "textFlow", "BOTH_SIDES", 0) << 24;
        attr |= gd(NUMBERING_TYPE, ee, "numberingType", "NONE", 0) << 26 | bb(ee, "lock") << 30;
        attr |= (kid(ee, HP, "caption").is_some() as i64) << 29;
        let mut m: Vec<i64> = ["left", "right", "top", "bottom"].iter().map(|k| i0(om, k)).collect();
        if let Some((kind, ox, oy)) = shadow {
            let (h, v) = match kind {
                1 => (0, 2),
                2 => (1, 2),
                3 => (0, 3),
                _ => (1, 3),
            };
            for x in m.iter_mut() {
                if *x >= 1 << 31 {
                    *x -= 1 << 32;
                }
            }
            m[h] += 600 + ox;
            m[v] += 600 + oy;
        }
        let id = i0(ee, "id");
        if id == 0 {
            bail(format!("개체 {}에 id가 없음(Python이 XML 직렬화로 id를 만듦)", el.tag_name().name()));
        }
        let desc = txt(kid(ee, HP, "shapeComment")).replace('\n', "\r\n");
        let mut w = head_w(name);
        w.u32(attr).u32(i0(pos, "vertOffset")).u32(i0(pos, "horzOffset")).u32(i0(sz, "width")).u32(i0(sz, "height"))
            .u32(i0(ee, "zOrder")).u16s(&m).u32(id & 0xFFFFFFFF).u32(0).wstr(&desc).zeros(2);
        w
    }

    fn caption(&mut self, e: Node, lv: i64) -> Vec<Rec> {
        let Some(cap) = kid(Some(e), HP, "caption") else { return vec![] };
        let ce = Some(cap);
        let sub = kid(ce, HP, "subList");
        let (body, n) = self.para_list(sub, lv + 1);
        let mut lh = Self::list_header(sub, n, 0);
        lh.u32(gd(CAPTION_SIDE, ce, "side", "BOTTOM", 3) | bb(ce, "fullSz") << 2).u32(i0(ce, "width")).u16(i0(ce, "gap"))
            .u32(i0(ce, "lastWidth")).zeros(8);
        let mut out = vec![rec(72, lv + 1, lh)];
        out.extend(body);
        out
    }

    fn table(&mut self, t: Node, lv: i64) -> Vec<Rec> {
        let te = Some(t);
        let w = self.obj_common(t, "tbl ", None);
        let mut recs = vec![rec(71, lv, w)];
        recs.extend(self.caption(t, lv));
        let rows = kids(t, HP, "tr");
        let im = kid(te, HP, "inMargin");
        let attr = gd(TBL_BREAK, te, "pageBreak", "CELL", 2) | bb(te, "repeatHeader") << 2 | bb(te, "noAdjust") << 3;
        let zones: Vec<Node> = desc(t, HP, "cellzone").into_iter().filter(|z| z.parent().and_then(|p| p.parent()) == Some(t)).collect();
        let mut w = W::default();
        w.u32(attr).u16(rows.len() as i64).u16(i0(te, "colCnt")).u16(i0(te, "cellSpacing"));
        for k in ["left", "right", "top", "bottom"] {
            w.u16(i0(im, k));
        }
        for r in &rows {
            w.u16(kids(*r, HP, "tc").len() as i64);
        }
        w.u16(i0(te, "borderFillIDRef")).u16(zones.len() as i64);
        for z in &zones {
            let z = Some(*z);
            w.u16(i0(z, "startRowAddr")).u16(i0(z, "startColAddr")).u16(i0(z, "endRowAddr")).u16(i0(z, "endColAddr"))
                .u16(i0(z, "borderFillIDRef"));
        }
        recs.push(rec(77, lv + 1, w));
        for r in &rows {
            for tc in kids(*r, HP, "tc") {
                let tce = Some(tc);
                let sub = kid(tce, HP, "subList");
                let (body, n) = self.para_list(sub, lv + 1);
                let (ad_, sp, sz, mg) = (kid(tce, HP, "cellAddr"), kid(tce, HP, "cellSpan"), kid(tce, HP, "cellSz"), kid(tce, HP, "cellMargin"));
                let extra = bb(tce, "hasMargin") << 16 | bb(tce, "protect") << 17 | bb(tce, "header") << 18
                    | bb(tce, "editable") << 19 | bb(tce, "dirty") << 20;
                let mut lh = Self::list_header(sub, n, extra);
                lh.u16(i0(ad_, "colAddr")).u16(i0(ad_, "rowAddr")).u16(ii(sp, "colSpan", 1)).u16(ii(sp, "rowSpan", 1))
                    .u32(i0(sz, "width")).u32(i0(sz, "height"));
                for k in ["left", "right", "top", "bottom"] {
                    lh.u16(i0(mg, k));
                }
                lh.u16(i0(tce, "borderFillIDRef")).u32(i0(sz, "width"));
                match at(tce, "name").filter(|n| !n.is_empty()) {
                    Some(nm) => {
                        lh.u8(0xFF);
                        name_set(&mut lh, nm);
                    }
                    None => {
                        lh.u8(0);
                    }
                }
                lh.zeros(8);
                recs.push(rec(72, lv + 1, lh));
                recs.extend(body);
            }
        }
        recs
    }

    fn equation(&mut self, e: Node, lv: i64) -> Vec<Rec> {
        let ee = Some(e);
        let w = self.obj_common(e, "eqed", None);
        let mut recs = vec![rec(71, lv, w)];
        recs.extend(self.caption(e, lv));
        let script = txt(kid(ee, HP, "script")).replace("\r\n", "\n").replace('\n', "\r\n");
        let mut w = W::default();
        w.u32((ad(ee, "lineMode", "CHAR") == "LINE") as i64).wstr(&script).u32(ii(ee, "baseUnit", 1000))
            .u32(color(at(ee, "textColor"), 0)).u16(i0(ee, "baseLine")).u16(0).wstr(ad(ee, "version", "")).wstr(ad(ee, "font", ""));
        recs.push(rec(88, lv + 1, w));
        recs
    }

    fn form(&mut self, e: Node, lv: i64) -> Vec<Rec> {
        let ee = Some(e);
        let tag = e.tag_name().name();
        let items = |table: &[FormItem], is_char: bool| -> Vec<(String, String, String)> {
            let mut out = vec![];
            for (n, t, a) in table {
                let Some(a) = a else {
                    if *n == "Text" {
                        out.push((n.to_string(), t.to_string(), txt(kid(ee, HP, "text"))));
                    }
                    continue;
                };
                let el = if is_char { kid(ee, HP, "formCharPr") } else { ee };
                let Some(v) = at(el, a) else { continue };
                let v = if *a == "foreColor" || *a == "backColor" {
                    color(Some(v), 0).to_string()
                } else if let Some((_, list)) = FORM_ENUM.iter().find(|x| x.0 == *a) {
                    list.iter().position(|x| *x == v).map(|p| p.to_string()).unwrap_or_else(|| "0".into())
                } else {
                    v.to_string()
                };
                out.push((n.to_string(), t.to_string(), v));
            }
            out
        };
        let mut sets = vec![("CommonSet", items(FORM_COMMON, false)), ("CharShapeSet", items(FORM_CHAR, true))];
        if matches!(tag, "checkBtn" | "radioBtn" | "btn") {
            let v = items(FORM_BUTTON, false).into_iter().filter(|it| !(it.0 == "RadioGroupName" && tag == "checkBtn")).collect();
            sets.push(("ButtonSet", v));
        } else if tag == "edit" {
            sets.push(("EditSet", items(FORM_EDIT, false)));
        } else {
            self.warn(format!("양식 개체 {tag}의 고유 속성은 아직 옮기지 않음"));
        }
        let mut props = String::new();
        for (name, its) in &sets {
            let mut body = String::new();
            for (n, t, v) in its {
                if t == "wstring" {
                    body += &format!("{n}:wstring:{}:{v}", v.chars().count());
                } else {
                    body += &format!("{n}:{t}:{v}");
                }
                body.push(' ');
            }
            props += &format!("{name}:set:{}:{body} ", body.chars().count());
        }
        let tid = ctrl_value(FORM_ID.iter().find(|f| f.1 == tag).unwrap().0);
        let w = self.obj_common(e, "form", None);
        let mut w2 = W::default();
        w2.u32(tid).u32(tid).u32(props.chars().count() as i64).wstr(&props);
        vec![rec(71, lv, w), rec(91, lv + 1, w2)]
    }

    fn gso(&mut self, e: Node, lv: i64) -> Vec<Rec> {
        let sh = kid(Some(e), HP, "shadow");
        let kind = if sh.is_some() { gld(SHAPE_SHADOW, sh, "type", "NONE", 0) } else { 0 };
        let shadow = if (1..=4).contains(&kind) { Some((kind, i0(sh, "offsetX"), i0(sh, "offsetY"))) } else { None };
        if kind != 0 && shadow.is_none() {
            self.warn("기울어진 그림자 개체의 바깥 여백 규칙은 아직 모름 — 값 그대로".into());
        }
        let w = self.obj_common(e, "gso ", shadow);
        let mut recs = vec![rec(71, lv, w)];
        recs.extend(self.caption(e, lv));
        recs.extend(self.shape_component(e, lv + 1, true));
        recs
    }

    fn shape_component(&mut self, e: Node, lv: i64, top: bool) -> Vec<Rec> {
        let ee = Some(e);
        let tag = e.tag_name().name();
        let name = SC_ID.iter().find(|x| x.0 == tag).unwrap().1;
        let (off, org, cur, flip, rot) = (kid(ee, HP, "offset"), kid(ee, HP, "orgSz"), kid(ee, HP, "curSz"), kid(ee, HP, "flip"), kid(ee, HP, "rotationInfo"));
        let ri = kid(ee, HP, "renderingInfo");
        let mats: Vec<[f64; 6]> = ri.map(elems).unwrap_or_default().iter()
            .map(|m| {
                let mut a = [0.0; 6];
                for (i, x) in a.iter_mut().enumerate() {
                    *x = num(m.attribute(format!("e{}", i + 1).as_str()));
                }
                a
            })
            .collect();
        let trans = mats.first().copied().unwrap_or(IDENT);
        let mut pairs: Vec<[[f64; 6]; 2]> = vec![];
        let mut i = 1;
        while i + 1 < mats.len() {
            pairs.push([mats[i], mats[i + 1]]);
            i += 2;
        }
        if pairs.is_empty() {
            pairs.push([IDENT, IDENT]);
        }
        let mut a = bb(flip, "horizontal") | bb(flip, "vertical") << 1 | bb(rot, "rotateimage") << 19;
        let gl_ = i0(ee, "groupLevel");
        if tag == "container" || gl_ != 0 {
            a |= 1 << 16;
        }
        if gl_ != 0 && tag != "container" {
            a |= 1 << 17;
        }
        if kid(ee, HP, "drawText").is_some() {
            a |= 1 << 24;
        }
        if tag == "pic" {
            a |= 1 << 26 | 1 << 29;
        }
        let mut w = W::default();
        w.u32(ctrl_value(name));
        if top {
            w.u32(ctrl_value(name));
        }
        let cw = i0(cur, "width");
        let ch = i0(cur, "height");
        w.u32(i0(off, "x")).u32(i0(off, "y")).u16(gl_).u16(1).u32(i0(org, "width")).u32(i0(org, "height"))
            .u32(if cw != 0 { cw } else { i0(org, "width") }).u32(if ch != 0 { ch } else { i0(org, "height") })
            .u32(a).u16(i0(rot, "angle")).u32(i0(rot, "centerX")).u32(i0(rot, "centerY")).u16(pairs.len() as i64);
        for x in trans {
            w.f64(x);
        }
        for p in &pairs {
            for m in p {
                for x in m {
                    w.f64(*x);
                }
            }
        }
        let mut kids_: Vec<Rec> = vec![];
        if matches!(tag, "rect" | "line" | "ellipse" | "arc" | "polygon" | "curve") {
            let (ls, sh) = (kid(ee, HP, "lineShape"), kid(ee, HP, "shadow"));
            w.u32(color(at(ls, "color"), 0)).u32(i0(ls, "width")).u32(line_attr(ls)).u8(gd(OUTLINE_STYLE, ls, "outlineStyle", "NORMAL", 0));
            self.fill(&mut w, kid(ee, HC, "fillBrush"));
            w.u32(gld(SHAPE_SHADOW, sh, "type", "NONE", 0)).u32(color(Some(ad(sh, "color", "#B2B2B2")), 0))
                .u32(i0(sh, "offsetX")).u32(i0(sh, "offsetY")).u32(i0(ee, "instid") & 0xFFFFFFFF).zeros(2);
            if let Some(dt) = kid(ee, HP, "drawText") {
                let dte = Some(dt);
                let sub = kid(dte, HP, "subList");
                let (body, n) = self.para_list(sub, lv + 1);
                let mut lh = Self::list_header(sub, n, 0);
                let tm = kid(dte, HP, "textMargin");
                for k in ["left", "right", "top", "bottom"] {
                    lh.u16(i0(tm, k));
                }
                lh.u32(i0(dte, "lastWidth")).zeros(12).u8(0);
                kids_.push(rec(72, lv + 1, lh));
                kids_.extend(body);
            }
            kids_.push(self.shape_body(e, tag, lv + 1));
        } else if tag == "container" {
            let members: Vec<Node> = elems(e).into_iter().filter(|c| DRAW_TAGS.contains(&c.tag_name().name())).collect();
            w.u16(members.len() as i64);
            for c in &members {
                w.u32(ctrl_value(SC_ID.iter().find(|x| x.0 == c.tag_name().name()).unwrap().1));
            }
            w.u32(i0(ee, "instid") & 0xFFFFFFFF);
            for c in members {
                kids_.extend(self.shape_component(c, lv + 1, false));
            }
        } else if tag == "pic" {
            kids_.push(self.picture(e, lv + 1));
        }
        let mut out = vec![rec(76, lv, w)];
        out.extend(kids_);
        out
    }

    fn shape_body(&self, e: Node, tag: &str, lv: i64) -> Rec {
        let ee = Some(e);
        let pt = |name: &str| -> [i64; 2] {
            let p = kid(ee, HC, name);
            [i0(p, "x"), i0(p, "y")]
        };
        let mut w = W::default();
        let t = match tag {
            "rect" => {
                w.u8(i0(ee, "ratio"));
                for i in 0..4 {
                    let p = pt(&format!("pt{i}"));
                    w.u32(p[0]).u32(p[1]);
                }
                79
            }
            "line" => {
                let (a, b) = (pt("startPt"), pt("endPt"));
                w.u32(a[0]).u32(a[1]).u32(b[0]).u32(b[1]).u32(bb(ee, "isReverseHV"));
                78
            }
            "ellipse" => {
                w.u32(bb(ee, "intervalDirty") | bb(ee, "hasArcPr") << 1 | gd(ARC_TYPE, ee, "arcType", "NORMAL", 0) << 2);
                for nm in ["center", "ax1", "ax2", "start1", "end1", "start2", "end2"] {
                    let p = pt(nm);
                    w.u32(p[0]).u32(p[1]);
                }
                80
            }
            "arc" => {
                w.u8(gd(ARC_TYPE, ee, "type", "NORMAL", 0));
                for nm in ["center", "ax1", "ax2"] {
                    let p = pt(nm);
                    w.u32(p[0]).u32(p[1]);
                }
                81
            }
            "polygon" => {
                let pts = kids(e, HC, "pt");
                w.u32(pts.len() as i64);
                for p in pts {
                    w.u32(i0(Some(p), "x")).u32(i0(Some(p), "y"));
                }
                w.zeros(4);
                82
            }
            _ => {
                let segs = kids(e, HP, "seg");
                let mut pts: Vec<[i64; 2]> = segs.iter().map(|s| [i0(Some(*s), "x1"), i0(Some(*s), "y1")]).collect();
                if let Some(l) = segs.last() {
                    pts.push([i0(Some(*l), "x2"), i0(Some(*l), "y2")]);
                }
                w.u32(pts.len() as i64);
                for p in &pts {
                    w.u32(p[0]).u32(p[1]);
                }
                for s in &segs {
                    w.u8((s.attribute("type") == Some("CURVE")) as i64);
                }
                w.zeros(4);
                83
            }
        };
        rec(t, lv, w)
    }

    fn picture(&mut self, e: Node, lv: i64) -> Rec {
        let ee = Some(e);
        let (ls, img, rect, clip, im, dim) = (kid(ee, HP, "lineShape"), kid(ee, HC, "img"), kid(ee, HP, "imgRect"), kid(ee, HP, "imgClip"), kid(ee, HP, "inMargin"), kid(ee, HP, "imgDim"));
        let mut w = W::default();
        w.u32(color(at(ls, "color"), 0)).u32(i0(ls, "width")).u32(if ls.is_some() { line_attr(ls) } else { 0 });
        for i in 0..4 {
            let p = kid(rect, HC, &format!("pt{i}"));
            w.u32(i0(p, "x")).u32(i0(p, "y"));
        }
        if kid(ee, HP, "effects").map(|x| x.children().any(|c| c.is_element())).unwrap_or(false) {
            self.warn("그림 효과(그림자·네온 등)는 아직 옮기지 않음".into());
        }
        for k in ["left", "top", "right", "bottom"] {
            w.u32(i0(clip, k));
        }
        for k in ["left", "right", "top", "bottom"] {
            w.u16(i0(im, k));
        }
        w.u8(i0(img, "contrast")).u8(i0(img, "bright")).u8(g(IMG_EFFECT, at(img, "effect"), 0)).u16(self.bin(img, "binaryItemIDRef"))
            .u8(num(Some(ad(ls, "alpha", "0"))) as i64).u32(i0(ee, "instid") & 0xFFFFFFFF).u32(0)
            .u32(i0(dim, "dimwidth")).u32(i0(dim, "dimheight")).u8(num(Some(ad(img, "alpha", "0"))) as i64);
        rec(85, lv, w)
    }

    fn build(&mut self) -> Result<Vec<(String, Vec<u8>)>, String> {
        let raw = self.z.read("Contents/header.xml")?;
        self.unit2 = raw.windows(11).any(|w| w == b"HwpUnitChar");
        let hs = String::from_utf8(raw).map_err(|_| "header.xml 글자 깨짐")?;
        let hd = parse(&hs).ok_or("header.xml을 읽지 못함")?;
        let h = hd.root_element();
        if h.descendants().any(|n| is_el(&n, HH, "trackChange")) {
            bail("변경 추적 기록이 있는 문서".into());
        }
        let docinfo = write_records(&self.docinfo(h));
        let mut streams: Vec<(String, Vec<u8>)> = vec![("FileHeader".into(), file_header()), ("DocInfo".into(), deflate(&docinfo))];
        for (i, n) in self.section_files.clone().iter().enumerate() {
            let path = if n.starts_with("Contents/") { n.clone() } else { format!("Contents/{}", n.rsplit('/').next().unwrap()) };
            let s = String::from_utf8_lossy(&self.z.read(&path)?).into_owned();
            let doc = parse(&s).ok_or("구역 XML을 읽지 못함")?;
            let recs = self.section(doc.root_element());
            streams.push((format!("BodyText/Section{i}"), deflate(&write_records(&recs))));
        }
        for (iid, href) in self.bins.clone() {
            let data = self.z.read(&href)?;
            streams.push((format!("BinData/BIN{:04X}.{}", self.bin_id[&iid], ext_of(&href)), deflate(&data)));
        }
        if self.z.has("Preview/PrvText.txt") {
            let t = String::from_utf8_lossy(&self.z.read("Preview/PrvText.txt")?).into_owned();
            let mut w = W::default();
            w.u16s(&t.encode_utf16().map(|c| c as i64).collect::<Vec<_>>());
            streams.push(("PrvText".into(), w.0));
        }
        if self.z.has("Preview/PrvImage.png") {
            streams.push(("PrvImage".into(), self.z.read("Preview/PrvImage.png")?));
        }
        streams.push(("DocOptions/_LinkDoc".into(), vec![0; 524]));
        streams.push(("Scripts/DefaultJScript".into(), JS_DEFAULT.to_vec()));
        streams.push(("Scripts/JScriptVersion".into(), JS_VERSION.to_vec()));
        streams.push(("\u{5}HwpSummaryInformation".into(), summary_info()));
        Ok(streams)
    }
}

fn write_cfb(out: &str, streams: &[(String, Vec<u8>)]) -> Result<(), String> {
    let tmp = format!("{out}.rs-tmp");
    let f = std::fs::File::create(&tmp).map_err(|e| format!("{out}을 만들지 못함: {e}"))?;
    let mut comp = cfb::CompoundFile::create_with_version(cfb::Version::V3, f).map_err(|e| e.to_string())?;
    for (path, data) in streams {
        let full = format!("/{path}");
        if let Some(p) = full.rfind('/').filter(|p| *p > 0) {
            let parent = &full[..p];
            if !comp.exists(parent) {
                comp.create_storage_all(parent).map_err(|e| e.to_string())?;
            }
        }
        let mut s = comp.create_stream(&full).map_err(|e| format!("{path}: {e}"))?;
        s.write_all(data).map_err(|e| e.to_string())?;
    }
    comp.flush().map_err(|e| e.to_string())?;
    drop(comp);
    let _ = std::fs::remove_file(out);
    std::fs::rename(&tmp, out).map_err(|e| format!("{out}로 옮기지 못함: {e}"))
}

fn run_inner(src: &str, out: &str) -> Result<Vec<String>, String> {
    let buf = std::fs::read(src).map_err(|e| format!("{src}를 읽지 못함: {e}"))?;
    let mut c = Conv::new(Zip::open(buf)?)?;
    let streams = c.build()?;
    if let Some(m) = BAD.with(|b| b.borrow().clone()) {
        return Err(m);
    }
    write_cfb(out, &streams)?;
    Ok(c.warnings)
}

pub fn convert(src: &str, out: &str) -> Result<Vec<String>, String> {
    BAD.with(|b| *b.borrow_mut() = None);
    run_inner(src, out).or_else(|e| match BAD.with(|b| b.borrow().clone()) {
        Some(m) => Err(m),
        None => Err(e),
    })
}

pub fn cli(argv: &[String]) -> Outcome {
    let [src, dst] = argv else { return Outcome::fail(2, "쓰는 법: hwpx2hwp <in.hwpx> <out.hwp>") };
    match convert(src, dst) {
        Ok(ws) => {
            let mut o = Outcome::default();
            for w in ws {
                o.print(&w);
            }
            o
        }
        Err(e) => Outcome::fail(3, e),
    }
}
