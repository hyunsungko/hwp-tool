pub type R<T> = Result<T, String>;

pub fn records(buf: &[u8]) -> Vec<(u16, u16, Vec<u8>)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 4 <= buf.len() {
        let h = u32::from_le_bytes([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]);
        i += 4;
        let tag = (h & 0x3FF) as u16;
        let level = ((h >> 10) & 0x3FF) as u16;
        let mut size = (h >> 20) as usize;
        if size == 0xFFF {
            if i + 4 > buf.len() {
                size = 0;
            } else {
                size = u32::from_le_bytes([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]) as usize;
                i += 4;
            }
        }
        let end = (i + size).min(buf.len());
        out.push((tag, level, buf[i.min(buf.len())..end].to_vec()));
        i += size;
    }
    out
}

pub fn u16s_to_string(w: &[u16]) -> String {
    char::decode_utf16(w.iter().copied()).map(|r| r.unwrap_or('\u{FFFD}')).collect()
}

pub fn bytes_utf16(b: &[u8]) -> R<String> {
    if b.len() % 2 != 0 {
        return Err("UTF-16 길이가 홀수".into());
    }
    let w: Vec<u16> = b.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Ok(u16s_to_string(&w))
}

pub struct Rd<'a> {
    pub b: &'a [u8],
    pub i: usize,
}

macro_rules! take {
    ($name:ident, $t:ty, $n:expr) => {
        pub fn $name(&mut self) -> R<$t> {
            if self.left() < $n {
                return Err(concat!("레코드가 짧음: ", stringify!($name)).into());
            }
            let mut a = [0u8; $n];
            a.copy_from_slice(&self.b[self.i..self.i + $n]);
            self.i += $n;
            Ok(<$t>::from_le_bytes(a))
        }
    };
}

impl<'a> Rd<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Rd { b, i: 0 }
    }
    pub fn left(&self) -> usize {
        self.b.len().saturating_sub(self.i)
    }
    take!(u8, u8, 1);
    take!(i8, i8, 1);
    take!(u16, u16, 2);
    take!(i16, i16, 2);
    take!(u32, u32, 4);
    take!(i32, i32, 4);
    take!(f64, f64, 8);
    pub fn raw(&mut self, n: usize) -> &'a [u8] {
        let s = self.i.min(self.b.len());
        let e = self.i.saturating_add(n).min(self.b.len());
        self.i = self.i.saturating_add(n);
        &self.b[s..e]
    }
    pub fn wstr(&mut self) -> R<String> {
        let n = self.u16()? as usize;
        bytes_utf16(self.raw(2 * n))
    }
    pub fn rest(&mut self) -> Vec<u8> {
        let n = self.left();
        self.raw(n).to_vec()
    }
    pub fn n<T, F: FnMut(&mut Self) -> R<T>>(&mut self, n: usize, mut f: F) -> R<Vec<T>> {
        let mut v = Vec::with_capacity(n.min(4096));
        for _ in 0..n {
            v.push(f(self)?);
        }
        Ok(v)
    }
    pub fn opt<T, F: FnOnce(&mut Self) -> R<T>>(&mut self, size: usize, f: F) -> Option<T> {
        if self.left() < size {
            None
        } else {
            f(self).ok()
        }
    }
    pub fn opt_wstr(&mut self) -> R<Option<String>> {
        if self.left() < 2 {
            Ok(None)
        } else {
            Ok(Some(self.wstr()?))
        }
    }
}

pub fn ctrl_name(v: u32) -> [u8; 4] {
    v.to_be_bytes()
}

#[derive(Clone, Debug)]
pub enum PVal {
    Str(String),
    Set(PSet),
    Arr(Vec<(u16, PVal)>),
    U16(u16),
    U32(u32),
}

#[derive(Clone, Debug)]
pub struct PSet {
    pub id: u16,
    pub items: Vec<(u16, u16, PVal)>,
}

fn pval(r: &mut Rd, t: u16) -> R<PVal> {
    Ok(match t {
        1 => PVal::Str(r.wstr()?),
        0x8000 => PVal::Set(pset(r)?),
        0x8001 => {
            let n = r.i16()?;
            r.u16()?;
            let mut items = Vec::new();
            for _ in 0..n.max(0) {
                let et = r.u16()?;
                items.push((et, pval(r, et)?));
            }
            PVal::Arr(items)
        }
        0x8002 => PVal::U16(r.u16()?),
        _ => PVal::U32(r.u32()?),
    })
}

pub fn pset(r: &mut Rd) -> R<PSet> {
    let id = r.u16()?;
    let n = r.i16()?;
    r.u16()?;
    let mut items = Vec::new();
    for _ in 0..n.max(0) {
        let iid = r.u16()?;
        let t = r.u16()?;
        items.push((iid, t, pval(r, t)?));
    }
    Ok(PSet { id, items })
}

#[derive(Clone, Debug, Default)]
pub struct Fill {
    pub typ: u32,
    pub bg_color: u32,
    pub pat_color: u32,
    pub pat_type: i32,
    pub grad_type: u8,
    pub grad: [i32; 5],
    pub grad_colors: Vec<u32>,
    pub img_type: u8,
    pub img_info: Vec<u8>,
    pub extra: Vec<u8>,
    pub alphas: Vec<u8>,
}

fn fill(r: &mut Rd) -> R<Fill> {
    let mut f = Fill { typ: r.u32()?, ..Default::default() };
    let t = f.typ;
    if t & 1 != 0 {
        f.bg_color = r.u32()?;
        f.pat_color = r.u32()?;
        f.pat_type = r.i32()?;
    }
    if t & 4 != 0 {
        f.grad_type = r.u8()?;
        for k in 0..5 {
            f.grad[k] = r.i32()?;
        }
        let n = f.grad[4];
        if n > 2 {
            r.n(n as usize, |r| r.i32())?;
        }
        f.grad_colors = r.n(n.max(0) as usize, |r| r.u32())?;
    }
    if t & 2 != 0 {
        f.img_type = r.u8()?;
        f.img_info = r.raw(5).to_vec();
    }
    let es = r.u32()? as usize;
    f.extra = r.raw(es).to_vec();
    for bit in [1u32, 4, 2] {
        if t & bit != 0 && r.left() >= 1 {
            f.alphas.push(r.u8()?);
        }
    }
    Ok(f)
}

pub struct DocProps {
    pub sections: u16,
    pub start: [u16; 6],
    pub caret: [u32; 3],
}
pub struct Face {
    pub attr: u8,
    pub name: String,
    pub alt_type: Option<u8>,
    pub alt_name: Option<String>,
    pub type_info: Option<Vec<u8>>,
}
pub struct BorderFill {
    pub attr: u16,
    pub sides: Vec<(u8, u8, u32)>,
    pub diag: (u8, u8, u32),
    pub fill: Fill,
}
pub struct CharShape {
    pub face_ids: Vec<u16>,
    pub ratios: Vec<u8>,
    pub spacings: Vec<i8>,
    pub rel_sizes: Vec<u8>,
    pub offsets: Vec<i8>,
    pub base_size: i32,
    pub attr: u32,
    pub shadow_x: i8,
    pub shadow_y: i8,
    pub text_color: u32,
    pub underline_color: u32,
    pub shade_color: u32,
    pub shadow_color: u32,
    pub border_fill_id: Option<u16>,
    pub strike_color: Option<u32>,
}
pub struct TabDef {
    pub attr: u32,
    pub tabs: Vec<(i32, u8, u8)>,
}
pub type Head = (u32, i16, i16, u32);
pub struct Numbering {
    pub levels: Vec<(Head, String)>,
    pub start: u16,
    pub level_starts: Option<Vec<u32>>,
    pub ext_starts: Option<Vec<u32>>,
}
pub struct Bullet {
    pub head: Head,
    pub ch: u16,
    pub image_id: i32,
}
pub struct ParaShape {
    pub attr1: u32,
    pub left: i32,
    pub right: i32,
    pub indent: i32,
    pub prev: i32,
    pub next: i32,
    pub line_spacing_old: i32,
    pub tab_def_id: u16,
    pub numbering_id: u16,
    pub border_fill_id: u16,
    pub border: [i16; 4],
    pub attr2: Option<u32>,
    pub attr3: Option<u32>,
    pub line_spacing: Option<u32>,
    pub rest: Vec<u8>,
}
pub struct Style {
    pub name: String,
    pub eng_name: String,
    pub attr: u8,
    pub next_id: u8,
    pub lang: i16,
    pub para_shape_id: u16,
    pub char_shape_id: u16,
}
pub struct MemoShape {
    pub width: u32,
    pub line_width: u8,
    pub line_type: u8,
    pub line_color: u32,
    pub fill_color: u32,
    pub active_color: u32,
}
pub struct ParaHead {
    pub para_shape_id: u16,
    pub style_id: u8,
    pub break_type: u8,
    pub instance_id: u32,
    pub track_merge: Option<u16>,
}

#[derive(Clone)]
pub struct ObjCommon {
    pub attr: u32,
    pub v_offset: i32,
    pub h_offset: i32,
    pub width: i32,
    pub height: i32,
    pub z_order: i32,
    pub margins: [i64; 4],
    pub instance_id: u32,
    pub description: Option<String>,
}

pub enum CtrlBody {
    Obj(ObjCommon),
    Field { attr: u32, extra_attr: u8, command: String, field_id: u32, memo_index: Option<u32> },
    Cold { attr: u16, gap: i16, widths: Vec<u16>, line_type: u8, line_width: u8, line_color: u32 },
    Tcps { text: String, border_type: u8, inner_size: i8, expand: u8, ids: Vec<u32> },
    Secd { attr: u32, column_gap: i16, vert_grid: i16, horz_grid: i16, default_tab: i32, num_para_shape: u16, starts: [u16; 4] },
    Attr(u32),
    Note { number: u16, user: u16, prefix: u16, suffix: u16, instance_id: Option<u32> },
    Atno { attr: u32, number: u16, user: u16, prefix: u16, suffix: u16 },
    Nwno { attr: u32, number: u16 },
    Pgnp { attr: u32, dash: u16 },
    Idxm { k1: String, k2: String },
    Tdut { main: String, sub: String, position: u32, size_ratio: u32, option: u32, style_id: u32, align: u32 },
    Empty,
}

pub struct Ctrl {
    pub id: [u8; 4],
    pub body: CtrlBody,
    pub rest: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ListKind {
    Plain,
    Cell,
    Caption,
    Textbox,
    Header,
}

#[derive(Clone)]
pub struct List {
    pub kind: ListKind,
    pub para_count: i16,
    pub attr: u32,
    pub cell: Option<(u16, u16, u16, u16, i32, i32, [i64; 4], u16)>,
    pub caption: Option<(u32, i32, i16, i32)>,
    pub textbox: Option<([i16; 4], i32)>,
    pub header: Option<(i32, i32, u8, u8)>,
    pub name_flag: Option<u8>,
    pub name_set: Option<PSet>,
}

pub struct ShapeComp {
    pub ctrl_id: [u8; 4],
    pub x: i32,
    pub y: i32,
    pub group_level: u16,
    pub init_width: u32,
    pub init_height: u32,
    pub width: u32,
    pub height: u32,
    pub attr: u32,
    pub rotation: i16,
    pub rot_cx: i32,
    pub rot_cy: i32,
    pub translation: [f64; 6],
    pub matrices: Vec<([f64; 6], [f64; 6])>,
    pub draw: Option<Draw>,
    pub con_instance: Option<u32>,
}

pub struct Draw {
    pub line_color: u32,
    pub line_width: i32,
    pub line_attr: u32,
    pub outline_style: u8,
    pub fill: Fill,
    pub shadow: Option<(u32, u32, i32, i32)>,
    pub instance_id: Option<u32>,
}

pub struct Table {
    pub attr: u32,
    pub cols: u16,
    pub spacing: i16,
    pub margins: [i16; 4],
    pub rows: Vec<u16>,
    pub border_fill_id: u16,
    pub zones: Vec<[u16; 5]>,
}

pub struct Pic {
    pub border_color: u32,
    pub border_width: i32,
    pub border_attr: u32,
    pub points: [i32; 8],
    pub crop: [i32; 4],
    pub margins: [i16; 4],
    pub contrast: i8,
    pub brightness: i8,
    pub effect: u8,
    pub bin_id: u16,
    pub border_alpha: u8,
    pub instance_id: u32,
    pub orig: Option<(i32, i32)>,
    pub alpha: Option<u8>,
}

pub enum Body {
    Line { p: [i32; 4], attr: Option<u32> },
    Rect { round: u8, points: [i32; 8] },
    Ellipse { attr: u32, p: [i32; 14] },
    Arc { arc_type: u8, p: [i32; 6] },
    Poly { points: Vec<(i32, i32)>, segments: Option<Vec<u8>> },
    Pic(Pic),
}

pub struct Eq {
    pub attr: u32,
    pub script: String,
    pub size: u32,
    pub color: u32,
    pub baseline: i16,
    pub version: Option<String>,
    pub font: Option<String>,
}

pub struct NoteShape {
    pub attr: u32,
    pub user: u16,
    pub prefix: u16,
    pub suffix: u16,
    pub start: u16,
    pub line_length: i32,
    pub above: i16,
    pub below: i16,
    pub between: i16,
    pub line_type: u8,
    pub line_width: u8,
    pub line_color: u32,
}

pub enum X {
    DocProps(DocProps),
    IdMap(Vec<i32>),
    Bin { attr: u16, bin_id: Option<u16>, ext: Option<String> },
    Face(Face),
    BorderFill(BorderFill),
    CharShape(CharShape),
    TabDef(TabDef),
    Numbering(Numbering),
    Bullet(Bullet),
    ParaShape(ParaShape),
    Style(Style),
    Data(Option<PSet>),
    Target(u32),
    Values(Vec<u32>),
    MemoShape(MemoShape),
    ParaHead(ParaHead),
    Runs(Vec<(u32, u32)>),
    Segs(Vec<[i32; 9]>),
    Tags(Vec<(u32, u32, u32)>),
    Ctrl(Ctrl),
    List(List),
    PageDef([i32; 9], u32),
    NoteShape(NoteShape),
    PageBorder { attr: u32, off: [i16; 4], border_fill_id: u16 },
    Shape(ShapeComp),
    Table(Table),
    Body(Body),
    Eq(Eq),
    Form { type_id: u32, props: String },
    MemoList(u32),
    Other,
    None,
}

#[derive(Clone, Copy)]
pub struct Ctx {
    pub parent: Option<u16>,
    pub ctrl: Option<[u8; 4]>,
    pub after_table: bool,
}

pub fn is_obj_ctrl(c: &[u8; 4]) -> bool {
    matches!(c, b"tbl " | b"gso " | b"eqed" | b"form" | b"$lin" | b"$rec" | b"$ell" | b"$arc" | b"$pol" | b"$cur" | b"$pic" | b"$ole" | b"$con")
}

fn arr<'a, const N: usize, T: Copy + Default>(r: &mut Rd<'a>, f: impl Fn(&mut Rd<'a>) -> R<T>) -> R<[T; N]> {
    let mut a = [T::default(); N];
    for x in a.iter_mut() {
        *x = f(r)?;
    }
    Ok(a)
}

fn head(r: &mut Rd) -> R<Head> {
    Ok((r.u32()?, r.i16()?, r.i16()?, r.u32()?))
}

fn margins4(r: &mut Rd) -> R<[i64; 4]> {
    let a: [i16; 4] = arr(r, Rd::i16)?;
    Ok(a.map(|v| v as i64))
}

fn list_kind(ctx: &Ctx) -> ListKind {
    if ctx.parent == Some(76) {
        return ListKind::Textbox;
    }
    if ctx.parent != Some(71) {
        return ListKind::Plain;
    }
    match ctx.ctrl {
        Some(c) if &c == b"tbl " => {
            if ctx.after_table {
                ListKind::Cell
            } else {
                ListKind::Caption
            }
        }
        Some(c) if is_obj_ctrl(&c) => ListKind::Caption,
        Some(c) if matches!(&c, b"head" | b"foot" | b"secd") => ListKind::Header,
        _ => ListKind::Plain,
    }
}

pub fn list(data: &[u8], kind: ListKind) -> R<List> {
    let mut r = Rd::new(data);
    let para_count = r.i16()?;
    r.u16()?;
    let attr = r.u32()?;
    let mut l = List { kind, para_count, attr, cell: None, caption: None, textbox: None, header: None, name_flag: None, name_set: None };
    let mut text_width = false;
    let mut unk12 = false;
    match kind {
        ListKind::Cell => {
            l.cell = Some((r.u16()?, r.u16()?, r.u16()?, r.u16()?, r.i32()?, r.i32()?, margins4(&mut r)?, r.u16()?));
            text_width = r.opt(4, |r| r.i32()).is_some();
        }
        ListKind::Caption => l.caption = Some((r.u32()?, r.i32()?, r.i16()?, r.i32()?)),
        ListKind::Textbox => {
            l.textbox = Some((arr(&mut r, Rd::i16)?, r.i32()?));
            if r.left() >= 13 {
                r.raw(12);
                unk12 = true;
            }
        }
        ListKind::Header => l.header = Some((r.i32()?, r.i32()?, r.u8()?, r.u8()?)),
        ListKind::Plain => {}
    }
    if (unk12 || text_width) && r.left() >= 1 && matches!(r.b[r.i], 0 | 0xFF) {
        let f = r.u8()?;
        l.name_flag = Some(f);
        if f == 0xFF {
            l.name_set = Some(pset(&mut r)?);
        }
    }
    Ok(l)
}

fn ctrl(data: &[u8]) -> R<Ctrl> {
    let mut r = Rd::new(data);
    let id = ctrl_name(r.u32()?);
    let body = if is_obj_ctrl(&id) {
        let mut o = ObjCommon {
            attr: r.u32()?,
            v_offset: r.i32()?,
            h_offset: r.i32()?,
            width: r.i32()?,
            height: r.i32()?,
            z_order: r.i32()?,
            margins: margins4(&mut r)?,
            instance_id: r.u32()?,
            description: None,
        };
        r.i32()?;
        o.description = r.opt_wstr()?;
        CtrlBody::Obj(o)
    } else if id[0] == b'%' {
        let attr = r.u32()?;
        let extra_attr = r.u8()?;
        let command = r.wstr()?;
        let field_id = r.u32()?;
        let memo_index = r.opt(4, |r| r.u32());
        CtrlBody::Field { attr, extra_attr, command, field_id, memo_index }
    } else {
        match &id {
            b"cold" => {
                let attr = r.u16()?;
                let gap = r.i16()?;
                let n = ((attr >> 2) & 0xFF) as usize;
                let same = attr >> 12 & 1;
                let widths = if same == 0 && n > 0 { r.n(n, |r| r.u16())? } else { vec![] };
                r.u16()?;
                CtrlBody::Cold { attr, gap, widths, line_type: r.u8()?, line_width: r.u8()?, line_color: r.u32()? }
            }
            b"tcps" => {
                let text = r.wstr()?;
                let border_type = r.u8()?;
                let inner_size = r.i8()?;
                let expand = r.u8()?;
                let n = r.u8()? as usize;
                CtrlBody::Tcps { text, border_type, inner_size, expand, ids: r.n(n, |r| r.u32())? }
            }
            b"secd" => {
                let b = CtrlBody::Secd {
                    attr: r.u32()?,
                    column_gap: r.i16()?,
                    vert_grid: r.i16()?,
                    horz_grid: r.i16()?,
                    default_tab: r.i32()?,
                    num_para_shape: r.u16()?,
                    starts: arr(&mut r, Rd::u16)?,
                };
                r.opt(2, |r| r.u16());
                b
            }
            b"head" | b"foot" | b"pghd" | b"pgct" => CtrlBody::Attr(r.u32()?),
            b"fn  " | b"en  " => {
                let (number, user, prefix, suffix) = (r.u16()?, r.u16()?, r.u16()?, r.u16()?);
                let mut instance_id = None;
                if r.opt(4, |r| r.u32()).is_some() {
                    instance_id = r.opt(4, |r| r.u32());
                }
                CtrlBody::Note { number, user, prefix, suffix, instance_id }
            }
            b"atno" => CtrlBody::Atno { attr: r.u32()?, number: r.u16()?, user: r.u16()?, prefix: r.u16()?, suffix: r.u16()? },
            b"nwno" => CtrlBody::Nwno { attr: r.u32()?, number: r.u16()? },
            b"pgnp" => {
                let attr = r.u32()?;
                r.u16()?;
                r.u16()?;
                r.u16()?;
                CtrlBody::Pgnp { attr, dash: r.u16()? }
            }
            b"idxm" => {
                let k1 = r.wstr()?;
                let k2 = r.wstr()?;
                r.u16()?;
                CtrlBody::Idxm { k1, k2 }
            }
            b"tdut" => CtrlBody::Tdut {
                main: r.wstr()?,
                sub: r.wstr()?,
                position: r.u32()?,
                size_ratio: r.u32()?,
                option: r.u32()?,
                style_id: r.u32()?,
                align: r.u32()?,
            },
            _ => CtrlBody::Empty,
        }
    };
    Ok(Ctrl { id, body, rest: r.rest() })
}

fn shape_comp(data: &[u8], top: bool) -> R<ShapeComp> {
    let mut r = Rd::new(data);
    let ctrl_id = ctrl_name(r.u32()?);
    if top {
        r.u32()?;
    }
    let x = r.i32()?;
    let y = r.i32()?;
    let group_level = r.u16()?;
    r.u16()?;
    let mut s = ShapeComp {
        ctrl_id,
        x,
        y,
        group_level,
        init_width: r.u32()?,
        init_height: r.u32()?,
        width: r.u32()?,
        height: r.u32()?,
        attr: r.u32()?,
        rotation: r.i16()?,
        rot_cx: r.i32()?,
        rot_cy: r.i32()?,
        translation: [0.0; 6],
        matrices: vec![],
        draw: None,
        con_instance: None,
    };
    let n = r.u16()? as usize;
    s.translation = arr(&mut r, Rd::f64)?;
    for _ in 0..n {
        let a = arr(&mut r, Rd::f64)?;
        let b = arr(&mut r, Rd::f64)?;
        s.matrices.push((a, b));
    }
    match &ctrl_id {
        b"$lin" | b"$rec" | b"$ell" | b"$arc" | b"$pol" | b"$cur" => {
            let mut d = Draw {
                line_color: r.u32()?,
                line_width: r.i32()?,
                line_attr: r.u32()?,
                outline_style: r.u8()?,
                fill: fill(&mut r)?,
                shadow: None,
                instance_id: None,
            };
            if (1..16).contains(&r.left()) {
                return Err("그림자 값이 일부만 있어 Python으로 넘김".into());
            }
            d.shadow = r.opt(16, |r| Ok((r.u32()?, r.u32()?, r.i32()?, r.i32()?)));
            if d.shadow.is_some() {
                d.instance_id = r.opt(4, |r| r.u32());
            }
            s.draw = Some(d);
        }
        b"$con" => {
            let n = r.u16()? as usize;
            r.n(n, |r| r.u32())?;
            if r.left() >= 4 {
                s.con_instance = Some(r.u32()?);
            }
        }
        _ => {}
    }
    Ok(s)
}

fn table(data: &[u8]) -> R<Table> {
    let mut r = Rd::new(data);
    let attr = r.u32()?;
    let rows = r.u16()? as usize;
    let cols = r.u16()?;
    let spacing = r.i16()?;
    let margins = arr(&mut r, Rd::i16)?;
    let rows = r.n(rows, |r| r.u16())?;
    let border_fill_id = r.u16()?;
    let mut zones = vec![];
    if r.left() >= 2 {
        let n = r.u16()? as usize;
        zones = r.n(n, |r| arr(r, Rd::u16))?;
    }
    Ok(Table { attr, cols, spacing, margins, rows, border_fill_id, zones })
}

fn poly(data: &[u8], curve: bool) -> R<Body> {
    let mut r = Rd::new(data);
    let n = r.i32()?;
    let points = r.n(n.max(0) as usize, |r| Ok((r.i32()?, r.i32()?)))?;
    let segments = if curve { Some(r.raw((n - 1).max(0) as usize).to_vec()) } else { None };
    Ok(Body::Poly { points, segments })
}

fn pic(data: &[u8]) -> R<Pic> {
    let mut r = Rd::new(data);
    let mut p = Pic {
        border_color: r.u32()?,
        border_width: r.i32()?,
        border_attr: r.u32()?,
        points: arr(&mut r, Rd::i32)?,
        crop: arr(&mut r, Rd::i32)?,
        margins: arr(&mut r, Rd::i16)?,
        contrast: r.i8()?,
        brightness: r.i8()?,
        effect: r.u8()?,
        bin_id: r.u16()?,
        border_alpha: r.u8()?,
        instance_id: r.u32()?,
        orig: None,
        alpha: None,
    };
    let effects = r.u32()?;
    if effects == 0 {
        if (1..8).contains(&r.left()) {
            return Err("그림 원래 크기 값이 일부만 있어 Python으로 넘김".into());
        }
        p.orig = r.opt(8, |r| Ok((r.i32()?, r.i32()?)));
        if p.orig.is_some() {
            p.alpha = r.opt(1, |r| r.u8());
        }
    }
    Ok(p)
}

fn char_shape(data: &[u8]) -> R<CharShape> {
    let mut r = Rd::new(data);
    let mut c = CharShape {
        face_ids: r.n(7, |r| r.u16())?,
        ratios: r.n(7, |r| r.u8())?,
        spacings: r.n(7, |r| r.i8())?,
        rel_sizes: r.n(7, |r| r.u8())?,
        offsets: r.n(7, |r| r.i8())?,
        base_size: r.i32()?,
        attr: r.u32()?,
        shadow_x: r.i8()?,
        shadow_y: r.i8()?,
        text_color: r.u32()?,
        underline_color: r.u32()?,
        shade_color: r.u32()?,
        shadow_color: r.u32()?,
        border_fill_id: None,
        strike_color: None,
    };
    c.border_fill_id = r.opt(2, |r| r.u16());
    if c.border_fill_id.is_some() {
        c.strike_color = r.opt(4, |r| r.u32());
    }
    Ok(c)
}

fn numbering(data: &[u8]) -> R<Numbering> {
    let mut r = Rd::new(data);
    let mut levels = Vec::new();
    for _ in 0..7 {
        let h = head(&mut r)?;
        levels.push((h, r.wstr()?));
    }
    let start = r.u16()?;
    let mut n = Numbering { levels, start, level_starts: None, ext_starts: None };
    if r.left() >= 28 {
        n.level_starts = Some(r.n(7, |r| r.u32())?);
        let mut ext = 0;
        for _ in 0..3 {
            if r.left() < 14 {
                break;
            }
            let h = head(&mut r)?;
            n.levels.push((h, r.wstr()?));
            ext += 1;
        }
        if r.left() >= 12 && ext == 3 {
            n.ext_starts = Some(r.n(3, |r| r.u32())?);
        }
    }
    Ok(n)
}

fn para_shape(data: &[u8]) -> R<ParaShape> {
    let mut r = Rd::new(data);
    let mut p = ParaShape {
        attr1: r.u32()?,
        left: r.i32()?,
        right: r.i32()?,
        indent: r.i32()?,
        prev: r.i32()?,
        next: r.i32()?,
        line_spacing_old: r.i32()?,
        tab_def_id: r.u16()?,
        numbering_id: r.u16()?,
        border_fill_id: r.u16()?,
        border: arr(&mut r, Rd::i16)?,
        attr2: None,
        attr3: None,
        line_spacing: None,
        rest: vec![],
    };
    p.attr2 = r.opt(4, |r| r.u32());
    if p.attr2.is_some() {
        p.attr3 = r.opt(4, |r| r.u32());
        if p.attr3.is_some() {
            p.line_spacing = r.opt(4, |r| r.u32());
        }
    }
    p.rest = r.rest();
    Ok(p)
}

pub fn decode(tag: u16, data: &[u8], ctx: &Ctx) -> R<X> {
    let mut r = Rd::new(data);
    Ok(match tag {
        16 => {
            let sections = r.u16()?;
            let start = arr(&mut r, Rd::u16)?;
            X::DocProps(DocProps { sections, start, caret: arr(&mut r, Rd::u32)? })
        }
        17 => X::IdMap(r.n(data.len() / 4, |r| r.i32())?),
        18 => {
            let attr = r.u16()?;
            if attr & 0xF == 0 {
                r.wstr()?;
                r.wstr()?;
                X::Bin { attr, bin_id: None, ext: None }
            } else {
                let bin_id = Some(r.u16()?);
                let ext = if attr & 0xF == 1 || r.left() >= 2 { Some(r.wstr()?) } else { None };
                X::Bin { attr, bin_id, ext }
            }
        }
        19 => {
            let attr = r.u8()?;
            let name = r.wstr()?;
            let mut f = Face { attr, name, alt_type: None, alt_name: None, type_info: None };
            if attr & 0x80 != 0 {
                f.alt_type = Some(r.u8()?);
                f.alt_name = Some(r.wstr()?);
            }
            if attr & 0x40 != 0 {
                f.type_info = Some(r.n(10, |r| r.u8())?);
            }
            if attr & 0x20 != 0 {
                r.wstr()?;
            }
            X::Face(f)
        }
        20 => {
            let attr = r.u16()?;
            let sides = r.n(4, |r| Ok((r.u8()?, r.u8()?, r.u32()?)))?;
            let diag = (r.u8()?, r.u8()?, r.u32()?);
            X::BorderFill(BorderFill { attr, sides, diag, fill: fill(&mut r)? })
        }
        21 => X::CharShape(char_shape(data)?),
        22 => {
            let attr = r.u32()?;
            let n = r.i32()?;
            X::TabDef(TabDef { attr, tabs: r.n(n.max(0) as usize, |r| { let t = (r.i32()?, r.u8()?, r.u8()?); r.u16()?; Ok(t) })? })
        }
        23 => X::Numbering(numbering(data)?),
        24 => {
            let h = head(&mut r)?;
            let ch = r.u16()?;
            let image_id = r.i32()?;
            r.n(4, |r| r.u8())?;
            X::Bullet(Bullet { head: h, ch, image_id })
        }
        25 => X::ParaShape(para_shape(data)?),
        26 => X::Style(Style {
            name: r.wstr()?,
            eng_name: r.wstr()?,
            attr: r.u8()?,
            next_id: r.u8()?,
            lang: r.i16()?,
            para_shape_id: r.u16()?,
            char_shape_id: r.u16()?,
        }),
        27 | 87 => X::Data(if r.left() >= 6 { Some(pset(&mut r)?) } else { None }),
        30 => X::Target(r.u32()?),
        31 => {
            r.n(5, |r| r.u32())?;
            X::Other
        }
        32 => X::Values(r.n(data.len() / 4, |r| r.u32())?),
        92 => {
            let m = MemoShape {
                width: r.u32()?,
                line_width: r.u8()?,
                line_type: r.u8()?,
                line_color: r.u32()?,
                fill_color: r.u32()?,
                active_color: r.u32()?,
            };
            r.u32()?;
            X::MemoShape(m)
        }
        94 => {
            r.u32()?;
            r.u32()?;
            let n1 = r.u32()? as usize;
            let n2 = r.u32()? as usize;
            bytes_utf16(r.raw(2 * n1))?;
            bytes_utf16(r.raw(2 * n2))?;
            X::Other
        }
        96 => {
            r.u32()?;
            r.n(6, |r| r.u16())?;
            X::Other
        }
        97 => {
            let n = r.u32()? as usize;
            bytes_utf16(r.raw(2 * n))?;
            X::Other
        }
        66 => {
            r.u32()?;
            r.u32()?;
            let para_shape_id = r.u16()?;
            let style_id = r.u8()?;
            let break_type = r.u8()?;
            r.u16()?;
            r.u16()?;
            r.u16()?;
            let instance_id = r.u32()?;
            X::ParaHead(ParaHead { para_shape_id, style_id, break_type, instance_id, track_merge: r.opt(2, |r| r.u16()) })
        }
        67 => X::Other,
        68 => X::Runs(r.n(data.len() / 8, |r| Ok((r.u32()?, r.u32()?)))?),
        69 => X::Segs(r.n(data.len() / 36, |r| arr(r, Rd::i32))?),
        70 => X::Tags(r.n(data.len() / 12, |r| Ok((r.u32()?, r.u32()?, r.u32()?)))?),
        71 => X::Ctrl(ctrl(data)?),
        72 => X::List(list(data, list_kind(ctx))?),
        73 => {
            let a = arr(&mut r, Rd::i32)?;
            X::PageDef(a, r.u32()?)
        }
        74 => X::NoteShape(NoteShape {
            attr: r.u32()?,
            user: r.u16()?,
            prefix: r.u16()?,
            suffix: r.u16()?,
            start: r.u16()?,
            line_length: r.i32()?,
            above: r.i16()?,
            below: r.i16()?,
            between: r.i16()?,
            line_type: r.u8()?,
            line_width: r.u8()?,
            line_color: r.u32()?,
        }),
        75 => X::PageBorder { attr: r.u32()?, off: arr(&mut r, Rd::i16)?, border_fill_id: r.u16()? },
        76 => X::Shape(shape_comp(data, ctx.parent == Some(71))?),
        77 => X::Table(table(data)?),
        78 => {
            let p = arr(&mut r, Rd::i32)?;
            X::Body(Body::Line { p, attr: r.opt(4, |r| r.u32()) })
        }
        79 => X::Body(Body::Rect { round: r.u8()?, points: arr(&mut r, Rd::i32)? }),
        80 => X::Body(Body::Ellipse { attr: r.u32()?, p: arr(&mut r, Rd::i32)? }),
        81 => X::Body(Body::Arc { arc_type: r.u8()?, p: arr(&mut r, Rd::i32)? }),
        82 => X::Body(poly(data, false)?),
        83 => X::Body(poly(data, true)?),
        84 => {
            r.u32()?;
            r.i32()?;
            r.i32()?;
            r.u16()?;
            r.u32()?;
            r.i32()?;
            r.u32()?;
            X::Other
        }
        85 => X::Body(Body::Pic(pic(data)?)),
        88 => {
            let attr = r.u32()?;
            let script = r.wstr()?;
            let size = r.u32()?;
            let color = r.u32()?;
            let baseline = r.i16()?;
            let mut e = Eq { attr, script, size, color, baseline, version: None, font: None };
            if r.opt(2, |r| r.u16()).is_some() {
                e.version = r.opt_wstr()?;
                if e.version.is_some() {
                    e.font = r.opt_wstr()?;
                }
            }
            X::Eq(e)
        }
        91 => {
            let type_id = r.u32()?;
            r.u32()?;
            r.u32()?;
            X::Form { type_id, props: r.wstr()? }
        }
        93 => X::MemoList(r.u32()?),
        _ => X::None,
    })
}

pub struct Node {
    pub tag: u16,
    pub lv: u16,
    pub x: X,
    pub raw: Vec<u8>,
    pub kids: Vec<Node>,
}

pub fn walk_decode(recs: Vec<(u16, u16, Vec<u8>)>) -> R<Vec<(u16, u16, Vec<u8>, X)>> {
    let mut stack: Vec<(u16, u16, Option<[u8; 4]>, bool)> = Vec::new();
    let mut out = Vec::with_capacity(recs.len());
    for (tag, lv, data) in recs {
        while matches!(stack.last(), Some(s) if s.0 >= lv) {
            stack.pop();
        }
        let parent = stack.last().map(|s| s.1);
        let owner = stack.iter().rposition(|s| s.1 == 71);
        let ctx = Ctx {
            parent,
            ctrl: owner.and_then(|o| stack[o].2),
            after_table: owner.map(|o| stack[o].3).unwrap_or(false),
        };
        if parent == Some(71) && tag == 77 {
            if let Some(s) = stack.last_mut() {
                s.3 = true;
            }
        }
        let name = if tag == 71 && data.len() >= 4 { Some(ctrl_name(u32::from_le_bytes([data[0], data[1], data[2], data[3]]))) } else { None };
        stack.push((lv, tag, name, false));
        let x = decode(tag, &data, &ctx)?;
        out.push((tag, lv, data, x));
    }
    Ok(out)
}

pub fn tree(recs: Vec<(u16, u16, Vec<u8>, X)>) -> Vec<Node> {
    let mut roots: Vec<Node> = Vec::new();
    let mut stack: Vec<Node> = Vec::new();
    for (tag, lv, raw, x) in recs {
        let n = Node { tag, lv, x, raw, kids: vec![] };
        while matches!(stack.last(), Some(s) if s.lv >= lv) {
            let done = stack.pop().unwrap();
            match stack.last_mut() {
                Some(p) => p.kids.push(done),
                None => roots.push(done),
            }
        }
        stack.push(n);
    }
    while let Some(done) = stack.pop() {
        match stack.last_mut() {
            Some(p) => p.kids.push(done),
            None => roots.push(done),
        }
    }
    roots
}
