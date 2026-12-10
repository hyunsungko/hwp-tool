use std::fmt::Display;

pub const NSDECL: &str = concat!(
    r#"xmlns:ha="http://www.hancom.co.kr/hwpml/2011/app" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" "#,
    r#"xmlns:hp10="http://www.hancom.co.kr/hwpml/2016/paragraph" xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" "#,
    r#"xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core" xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head" "#,
    r#"xmlns:hhs="http://www.hancom.co.kr/hwpml/2011/history" xmlns:hm="http://www.hancom.co.kr/hwpml/2011/master-page" "#,
    r#"xmlns:hpf="http://www.hancom.co.kr/schema/2011/hpf" xmlns:dc="http://purl.org/dc/elements/1.1/" "#,
    r#"xmlns:opf="http://www.idpf.org/2007/opf/" xmlns:ooxmlchart="http://www.hancom.co.kr/hwpml/2016/ooxmlchart" "#,
    r#"xmlns:hwpunitchar="http://www.hancom.co.kr/hwpml/2016/HwpUnitChar" xmlns:epub="http://www.idpf.org/2007/ops" "#,
    r#"xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0""#
);
pub const XMLHEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>"#;
pub const CASE_UNIT: &str = r#"<hp:switch><hp:case hp:required-namespace="http://www.hancom.co.kr/hwpml/2016/HwpUnitChar">"#;
pub const CASE_PARA: &str = r#"<hp:switch><hp:case hp:required-namespace="http://www.hancom.co.kr/hwpml/2016/paragraph">"#;

pub fn esc_into(s: &mut String, v: &str, attr: bool) {
    for c in v.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '"' if attr => s.push_str("&quot;"),
            _ => s.push(c),
        }
    }
}

pub fn text(v: &str) -> String {
    let mut s = String::with_capacity(v.len());
    esc_into(&mut s, v, false);
    s
}

pub struct T<'a>(pub &'a mut String);

impl<'a> T<'a> {
    pub fn a(&mut self, k: &str, v: impl Display) -> &mut Self {
        self.0.push(' ');
        self.0.push_str(k);
        self.0.push_str("=\"");
        esc_into(self.0, &v.to_string(), true);
        self.0.push('"');
        self
    }
    pub fn o(&mut self, k: &str, v: Option<impl Display>) -> &mut Self {
        if let Some(v) = v {
            self.a(k, v);
        }
        self
    }
    pub fn end(&mut self) {
        self.0.push_str("/>");
    }
    pub fn gt(&mut self) {
        self.0.push('>');
    }
}

pub fn tag<'a>(s: &'a mut String, name: &str) -> T<'a> {
    s.push('<');
    s.push_str(name);
    T(s)
}

pub fn color(c: u32, allow_none: bool) -> String {
    if allow_none && c == 0xFFFF_FFFF {
        return "none".into();
    }
    let a = c >> 24 & 0xFF;
    let (r, g, b) = (c & 0xFF, c >> 8 & 0xFF, c >> 16 & 0xFF);
    if a != 0 {
        format!("#{a:02X}{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}")
    }
}

pub fn num(v: f64) -> String {
    if v.is_nan() {
        return "-nan(ind)".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if v == v.trunc() && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    py_repr(v)
}

fn py_repr(v: f64) -> String {
    let e = format!("{:e}", v);
    let (mant, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let neg = mant.starts_with('-');
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    let sign = if neg { "-" } else { "" };
    if exp < -4 || exp >= 16 {
        let m = if digits.len() > 1 { format!("{}.{}", &digits[..1], &digits[1..]) } else { digits.clone() };
        let es = if exp < 0 { format!("-{:02}", -exp) } else { format!("+{:02}", exp) };
        format!("{sign}{m}e{es}")
    } else if exp < 0 {
        format!("{sign}0.{}{}", "0".repeat((-exp - 1) as usize), digits)
    } else {
        let p = (exp + 1) as usize;
        if digits.len() > p {
            format!("{sign}{}.{}", &digits[..p], &digits[p..])
        } else {
            format!("{sign}{}{}.0", digits, "0".repeat(p - digits.len()))
        }
    }
}

pub fn fix(s: String) -> String {
    if !s.chars().any(bad) {
        return s;
    }
    s.chars().map(|c| if bad(c) { '\u{FFFD}' } else { c }).collect()
}

fn bad(c: char) -> bool {
    let u = c as u32;
    !(u == 9 || u == 10 || u == 13 || (0x20..=0xD7FF).contains(&u) || (0xE000..=0xFFFD).contains(&u) || u >= 0x10000)
}

pub fn ch(v: u16) -> String {
    if v == 0 {
        String::new()
    } else {
        crate::rec::u16s_to_string(&[v])
    }
}

pub fn py_repr_str(b: &[u8; 4]) -> String {
    let s: String = b.iter().map(|&c| c as char).collect();
    let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut o = String::new();
    o.push(q);
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if c == q => {
                o.push('\\');
                o.push(c);
            }
            c if (c as u32) < 0x20 || (0x7F..0xA1).contains(&(c as u32)) || c as u32 == 0xAD => o.push_str(&format!("\\x{:02x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push(q);
    o
}

pub const WIDTHS: [&str; 16] = [
    "0.1 mm", "0.12 mm", "0.15 mm", "0.2 mm", "0.25 mm", "0.3 mm", "0.4 mm", "0.5 mm", "0.6 mm", "0.7 mm", "1.0 mm", "1.5 mm", "2.0 mm",
    "3.0 mm", "4.0 mm", "5.0 mm",
];

pub fn width(i: i64) -> &'static str {
    if (0..16).contains(&i) {
        WIDTHS[i as usize]
    } else {
        "0.1 mm"
    }
}

pub type Tbl = &'static [(i64, &'static str)];

pub fn get(t: Tbl, v: i64, d: &'static str) -> &'static str {
    t.iter().find(|x| x.0 == v).map(|x| x.1).unwrap_or(d)
}

pub fn get_opt(t: Tbl, v: i64) -> Option<&'static str> {
    t.iter().find(|x| x.0 == v).map(|x| x.1)
}

macro_rules! seq {
    ($name:ident, [$($s:expr),* $(,)?]) => {
        pub const $name: Tbl = &{
            const L: &[&str] = &[$($s),*];
            let mut a = [(0i64, ""); L.len()];
            let mut i = 0;
            while i < L.len() {
                a[i] = (i as i64, L[i]);
                i += 1;
            }
            a
        };
    };
}

seq!(BORDER, ["NONE", "SOLID", "DOT", "DASH", "DASH_DOT", "DASH_DOT_DOT", "LONG_DASH", "CIRCLE", "DOUBLE_SLIM", "SLIM_THICK", "THICK_SLIM", "SLIM_THICK_SLIM", "WAVE", "DOUBLE_WAVE", "THICK_3D", "THICK_3D_REVERSE_LIGHTING", "3D", "3D_REVERSE_LIGHTING"]);
pub const SHAPE: Tbl = &[(0, "SOLID"), (1, "DOT"), (2, "DASH"), (3, "DASH_DOT"), (4, "DASH_DOT_DOT"), (5, "LONG_DASH"), (6, "CIRCLE"), (7, "DOUBLE_SLIM"), (8, "SLIM_THICK"), (9, "THICK_SLIM"), (10, "SLIM_THICK_SLIM"), (11, "WAVE"), (15, "3D")];
seq!(FCAT, ["FCAT_UNKNOWN", "FCAT_MYUNGJO", "FCAT_GOTHIC", "FCAT_SSERIF", "FCAT_BRUSHSCRIPT", "FCAT_DECORATIVE", "FCAT_NONRECTMJ", "FCAT_NONRECTGT"]);
pub const FONT_TYPE: Tbl = &[(0, "REP"), (1, "TTF"), (2, "HFT")];
pub const NUMFMT: Tbl = &[(0, "DIGIT"), (1, "CIRCLED_DIGIT"), (2, "ROMAN_CAPITAL"), (3, "ROMAN_SMALL"), (4, "LATIN_CAPITAL"), (5, "LATIN_SMALL"), (6, "CIRCLED_LATIN_CAPITAL"), (7, "CIRCLED_LATIN_SMALL"), (8, "HANGUL_SYLLABLE"), (9, "CIRCLED_HANGUL_SYLLABLE"), (10, "HANGUL_JAMO"), (11, "CIRCLED_HANGUL_JAMO"), (12, "HANGUL_PHONETIC"), (13, "IDEOGRAPH"), (14, "CIRCLED_IDEOGRAPH"), (15, "DECAGON_CIRCLE"), (16, "DECAGON_CIRCLE_HANJA"), (0x80, "SYMBOL"), (0x81, "USER_CHAR")];
seq!(ALIGN_H, ["JUSTIFY", "LEFT", "RIGHT", "CENTER", "DISTRIBUTE", "DISTRIBUTE_SPACE"]);
seq!(ALIGN_V, ["BASELINE", "TOP", "CENTER", "BOTTOM"]);
seq!(BREAK_LATIN, ["KEEP_WORD", "HYPHENATION", "BREAK_WORD"]);
seq!(BREAK_NONLATIN, ["BREAK_WORD", "KEEP_WORD"]);
seq!(HEADING, ["NONE", "OUTLINE", "NUMBER", "BULLET"]);
seq!(LINE_SPACING, ["PERCENT", "FIXED", "BETWEEN_LINES", "AT_LEAST"]);
seq!(LINE_WRAP, ["BREAK", "SQUEEZE", "KEEP"]);
seq!(TEXT_DIR, ["AUTO", "RTL", "LTR"]);
seq!(TAB_TYPE, ["LEFT", "RIGHT", "CENTER", "DECIMAL"]);
seq!(HEAD_ALIGN, ["LEFT", "CENTER", "RIGHT"]);
seq!(UNDERLINE, ["NONE", "BOTTOM", "CENTER", "TOP"]);
seq!(OUTLINE, ["NONE", "SOLID", "DOT", "BOLD", "DASH", "DASH_DOT", "DASH_DOT_DOT"]);
seq!(SHADOW, ["NONE", "DROP", "CONTINUOUS"]);
seq!(SYMMARK, ["NONE", "DOT_ABOVE", "RING_ABOVE", "TILDE", "CARON", "SIDE", "COLON", "GRAVE_ACCENT", "ACUTE_ACCENT", "CIRCUMFLEX", "MACRON", "HOOK_ABOVE", "DOT_BELOW"]);
pub const SLASH: Tbl = &[(0, "NONE"), (2, "CENTER"), (3, "CENTER_BELOW"), (6, "CENTER_ABOVE"), (7, "ALL")];
seq!(HATCH, ["HORIZONTAL", "VERTICAL", "BACK_SLASH", "SLASH", "CROSS", "CROSS_DIAGONAL"]);
pub const GRAD: Tbl = &[(1, "LINEAR"), (2, "RADIAL"), (3, "CONICAL"), (4, "SQUARE")];
seq!(IMG_MODE, ["TILE", "TILE_HORZ_TOP", "TILE_HORZ_BOTTOM", "TILE_VERT_LEFT", "TILE_VERT_RIGHT", "TOTAL", "CENTER", "CENTER_TOP", "CENTER_BOTTOM", "LEFT_CENTER", "LEFT_TOP", "LEFT_BOTTOM", "RIGHT_CENTER", "RIGHT_TOP", "RIGHT_BOTTOM", "ZOOM"]);
pub const IMG_EFFECT: Tbl = &[(0, "REAL_PIC"), (1, "GRAY_SCALE"), (2, "BLACK_WHITE"), (4, "PATTERN8x8")];
seq!(STYLE_TYPE, ["PARA", "CHAR"]);
seq!(VERT_REL, ["PAPER", "PAGE", "PARA"]);
seq!(HORZ_REL, ["PAPER", "PAGE", "COLUMN", "PARA"]);
seq!(WIDTH_REL, ["PAPER", "PAGE", "COLUMN", "PARA", "ABSOLUTE"]);
seq!(HEIGHT_REL, ["PAPER", "PAGE", "ABSOLUTE"]);
seq!(VALIGN, ["TOP", "CENTER", "BOTTOM", "INSIDE", "OUTSIDE"]);
seq!(HALIGN, ["LEFT", "CENTER", "RIGHT", "INSIDE", "OUTSIDE"]);
seq!(TEXT_WRAP, ["SQUARE", "TOP_AND_BOTTOM", "BEHIND_TEXT", "IN_FRONT_OF_TEXT"]);
seq!(TEXT_FLOW, ["BOTH_SIDES", "LEFT_ONLY", "RIGHT_ONLY", "LARGEST_ONLY"]);
seq!(NUMBERING_TYPE, ["NONE", "PICTURE", "TABLE", "EQUATION"]);
seq!(LIST_DIR, ["HORIZONTAL", "VERTICAL", "VERTICALALL"]);
seq!(LIST_VALIGN, ["TOP", "CENTER", "BOTTOM"]);
seq!(TBL_BREAK, ["NONE", "TABLE", "CELL"]);
seq!(CAPTION_SIDE, ["LEFT", "RIGHT", "TOP", "BOTTOM"]);
seq!(APPLY_PAGE, ["BOTH", "EVEN", "ODD"]);
seq!(NUM_TYPE, ["PAGE", "FOOTNOTE", "ENDNOTE", "PICTURE", "TABLE", "EQUATION"]);
seq!(PAGENUM_POS, ["NONE", "TOP_LEFT", "TOP_CENTER", "TOP_RIGHT", "BOTTOM_LEFT", "BOTTOM_CENTER", "BOTTOM_RIGHT", "OUTSIDE_TOP", "OUTSIDE_BOTTOM", "INSIDE_TOP", "INSIDE_BOTTOM"]);
seq!(NOTE_NUMBERING, ["CONTINUOUS", "ON_SECTION", "ON_PAGE"]);
seq!(GUTTER, ["LEFT_ONLY", "LEFT_RIGHT", "TOP_BOTTOM"]);
seq!(COL_TYPE, ["NEWSPAPER", "BALANCED_NEWSPAPER", "PARALLEL"]);
seq!(COL_LAYOUT, ["LEFT", "RIGHT", "MIRROR"]);
seq!(ARROW, ["NORMAL", "ARROW", "CONCAVE_ARROW", "EMPTY_DIAMOND", "EMPTY_CIRCLE", "EMPTY_BOX", "FILLED_DIAMOND", "FILLED_CIRCLE", "FILLED_BOX", "SPEAR"]);
seq!(ARROW_SZ, ["SMALL_SMALL", "SMALL_MEDIUM", "SMALL_LARGE", "MEDIUM_SMALL", "MEDIUM_MEDIUM", "MEDIUM_LARGE", "LARGE_SMALL", "LARGE_MEDIUM", "LARGE_LARGE"]);
seq!(OUTLINE_STYLE, ["NORMAL", "OUTER", "INNER"]);
seq!(SHAPE_SHADOW, ["NONE", "PARELLEL_LEFTTOP", "PARELLEL_RIGHTTOP", "PARELLEL_LEFTBOTTOM", "PARELLEL_RIGHTBOTTOM", "SHEAR_LEFTTOP", "SHEAR_RIGHTTOP", "SHEAR_LEFTBOTTOM", "SHEAR_RIGHTBOTTOM", "SHEAR_LEFT", "SHEAR_RIGHT", "SHEAR_TOP", "SHEAR_BOTTOM", "SCALE_LEFTTOP", "SCALE_RIGHTTOP", "SCALE_LEFTBOTTOM", "SCALE_RIGHTBOTTOM", "SCALE_NARROW", "SCALE_ENLARGE"]);
seq!(ARC_TYPE, ["NORMAL", "PIE", "CHORD"]);
seq!(COMPOSE_CIRCLE, ["CHAR", "SHAPE_CIRCLE", "SHAPE_REVERSAL_CIRCLE", "SHAPE_RECTANGLE", "SHAPE_REVERSAL_RECTANGLE", "SHAPE_TRIANGLE", "SHAPE_REVERSAL_TIRANGLE", "SHAPE_LIGHT", "SHAPE_RHOMBUS", "SHAPE_REVERSAL_RHOMBUS", "SHAPE_ROUNDED_RECTANGLE", "SHAPE_EMPTY_CIRCULATE_TRIANGLE", "SHAPE_THIN_CIRCULATE_TRIANGLE"]);

pub const LANGS: [&str; 7] = ["HANGUL", "LATIN", "HANJA", "JAPANESE", "OTHER", "SYMBOL", "USER"];
pub const LANG_ATTR: [&str; 7] = ["hangul", "latin", "hanja", "japanese", "other", "symbol", "user"];

pub fn field_type(c: &[u8; 4]) -> &'static str {
    match c {
        b"%unk" => "UNKNOWN",
        b"%dte" => "DATE",
        b"%ddt" => "DOC_DATE",
        b"%pat" => "PATH",
        b"%bmk" => "BOOKMARK",
        b"%mmg" => "MAILMERGE",
        b"%xrf" => "CROSSREF",
        b"%fmu" => "FORMULA",
        b"%clk" => "CLICK_HERE",
        b"%smr" => "SUMMARY",
        b"%usr" => "USER_INFO",
        b"%hlk" => "HYPERLINK",
        b"%cpr" => "PRIVATE_INFO_SECURITY",
        b"%toc" => "TABLEOFCONTENTS",
        _ => "UNKNOWN",
    }
}

pub fn sc_tag(c: &[u8; 4]) -> Option<&'static str> {
    Some(match c {
        b"$pic" => "pic",
        b"$rec" => "rect",
        b"$lin" => "line",
        b"$ell" => "ellipse",
        b"$arc" => "arc",
        b"$pol" => "polygon",
        b"$cur" => "curve",
        b"$con" => "container",
        b"$ole" => "ole",
        _ => return None,
    })
}
