use crate::model::{fail, le32, Res};

pub const PARA_HEADER: u16 = 66;
pub const PARA_TEXT: u16 = 67;
pub const PARA_CHAR_SHAPE: u16 = 68;
pub const CTRL_HEADER: u16 = 71;
pub const LIST_HEADER: u16 = 72;
pub const SHAPE_COMPONENT: u16 = 76;
pub const TABLE: u16 = 77;
pub const EQEDIT: u16 = 88;
pub const FORM_OBJECT: u16 = 91;
pub const MEMO_LIST: u16 = 93;

pub const fn id(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

pub const SECD: u32 = id(b"secd");
pub const COLD: u32 = id(b"cold");
pub const HEAD: u32 = id(b"head");
pub const FOOT: u32 = id(b"foot");
pub const FN: u32 = id(b"fn  ");
pub const EN: u32 = id(b"en  ");
pub const ATNO: u32 = id(b"atno");
pub const NWNO: u32 = id(b"nwno");
pub const PGHD: u32 = id(b"pghd");
pub const PGCT: u32 = id(b"pgct");
pub const PGNP: u32 = id(b"pgnp");
pub const IDXM: u32 = id(b"idxm");
pub const TCMT: u32 = id(b"tcmt");
pub const TDUT: u32 = id(b"tdut");
pub const TCPS: u32 = id(b"tcps");
pub const TBL: u32 = id(b"tbl ");
pub const GSO: u32 = id(b"gso ");
pub const EQED: u32 = id(b"eqed");
pub const FORM: u32 = id(b"form");
pub const UNK_FIELD: u32 = id(b"%unk");
pub const S_LIN: u32 = id(b"$lin");
pub const S_REC: u32 = id(b"$rec");
pub const S_ELL: u32 = id(b"$ell");
pub const S_ARC: u32 = id(b"$arc");
pub const S_POL: u32 = id(b"$pol");
pub const S_CUR: u32 = id(b"$cur");
pub const S_PIC: u32 = id(b"$pic");
pub const S_OLE: u32 = id(b"$ole");
pub const S_CON: u32 = id(b"$con");

pub fn is_object_ctrl(c: u32) -> bool {
    matches!(c, TBL | GSO | EQED | FORM | S_LIN | S_REC | S_ELL | S_ARC | S_POL | S_CUR | S_PIC | S_OLE | S_CON)
}

pub struct Rec<'a> {
    pub tag: u16,
    pub level: u16,
    pub data: &'a [u8],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    Plain,
    Cell,
    Caption,
    Textbox,
    Header,
}

pub struct Tree<'a> {
    pub recs: Vec<Rec<'a>>,
    end: Vec<u32>,
    parent: Vec<u32>,
    after_table: Vec<bool>,
}

const NONE: u32 = u32::MAX;

pub fn read_records(buf: &[u8]) -> Res<Vec<Rec<'_>>> {
    let mut out = Vec::with_capacity(buf.len() / 24);
    let n = buf.len();
    let mut i = 0usize;
    while i + 4 <= n {
        let h = le32(buf, i);
        i += 4;
        let tag = (h & 0x3FF) as u16;
        let level = ((h >> 10) & 0x3FF) as u16;
        let mut size = (h >> 20) as usize;
        if size == 0xFFF {
            if i + 4 > n {
                return fail("레코드 머리가 잘림");
            }
            size = le32(buf, i) as usize;
            i += 4;
        }
        let start = i.min(n);
        let stop = i.saturating_add(size).min(n);
        out.push(Rec { tag, level, data: &buf[start..stop] });
        i = i.saturating_add(size);
    }
    Ok(out)
}

impl<'a> Tree<'a> {
    pub fn build(recs: Vec<Rec<'a>>) -> Tree<'a> {
        let n = recs.len();
        let mut end = vec![n as u32; n];
        let mut parent = vec![NONE; n];
        let mut after_table = vec![false; n];
        let mut table_seen = vec![false; n];
        let mut stack: Vec<u32> = Vec::with_capacity(32);
        for (j, r) in recs.iter().enumerate() {
            while let Some(&top) = stack.last() {
                if recs[top as usize].level >= r.level {
                    end[top as usize] = j as u32;
                    stack.pop();
                } else {
                    break;
                }
            }
            if let Some(&p) = stack.last() {
                parent[j] = p;
                if recs[p as usize].tag == CTRL_HEADER {
                    after_table[j] = table_seen[p as usize];
                    if r.tag == TABLE {
                        table_seen[p as usize] = true;
                    }
                }
            }
            stack.push(j as u32);
        }
        Tree { recs, end, parent, after_table }
    }

    pub fn kids(&self, i: usize) -> Vec<usize> {
        let stop = self.end[i] as usize;
        let mut out = Vec::new();
        let mut j = i + 1;
        while j < stop {
            out.push(j);
            j = self.end[j] as usize;
        }
        out
    }

    pub fn roots(&self) -> Vec<usize> {
        let mut out = Vec::new();
        let mut j = 0;
        while j < self.recs.len() {
            out.push(j);
            j = self.end[j] as usize;
        }
        out
    }

    pub fn tag(&self, i: usize) -> u16 {
        self.recs[i].tag
    }

    pub fn data(&self, i: usize) -> &'a [u8] {
        self.recs[i].data
    }

    pub fn ctrl_id(&self, i: usize) -> Option<u32> {
        let d = self.recs[i].data;
        if self.recs[i].tag == CTRL_HEADER && d.len() >= 4 {
            Some(le32(d, 0))
        } else {
            None
        }
    }

    pub fn list_kind(&self, i: usize) -> ListKind {
        let p = self.parent[i];
        if p == NONE {
            return ListKind::Plain;
        }
        let p = p as usize;
        match self.recs[p].tag {
            SHAPE_COMPONENT => ListKind::Textbox,
            CTRL_HEADER => match self.ctrl_id(p) {
                Some(TBL) => {
                    if self.after_table[i] {
                        ListKind::Cell
                    } else {
                        ListKind::Caption
                    }
                }
                Some(c) if is_object_ctrl(c) => ListKind::Caption,
                Some(HEAD) | Some(FOOT) | Some(SECD) => ListKind::Header,
                _ => ListKind::Plain,
            },
            _ => ListKind::Plain,
        }
    }

    pub fn validate(&self) -> Res<()> {
        for (i, r) in self.recs.iter().enumerate() {
            let p = self.parent[i];
            let top = p != NONE && self.recs[p as usize].tag == CTRL_HEADER;
            crate::check::record(r.tag, r.data, self.list_kind(i), top)?;
        }
        Ok(())
    }
}