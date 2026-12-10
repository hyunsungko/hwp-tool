pub const MAX_CELLS: usize = 100_000;

#[derive(Debug)]
pub struct Fail(pub String);

pub type Res<T> = Result<T, Fail>;

pub fn fail<T>(msg: &str) -> Res<T> {
    Err(Fail(msg.to_string()))
}

pub enum Block {
    P(String),
    Table(Table),
}

pub struct Cell {
    pub row: u32,
    pub col: u32,
    pub row_span: u32,
    pub col_span: u32,
    pub inner: Vec<Block>,
}

pub struct Table {
    pub grid: Vec<Vec<String>>,
    pub cells: Vec<Cell>,
}

impl Table {
    pub fn rich(&self) -> bool {
        self.cells.len() <= MAX_CELLS
            && self.cells.iter().any(|c| {
                c.row_span > 1 || c.col_span > 1 || c.inner.iter().any(|b| matches!(b, Block::Table(_)))
            })
    }

    pub fn spans(&self) -> Vec<[u32; 4]> {
        self.cells
            .iter()
            .filter(|c| c.row_span > 1 || c.col_span > 1)
            .map(|c| [c.row, c.col, c.row_span, c.col_span])
            .collect()
    }
}

pub enum Item {
    Header(String, String),
    Footer(String, String),
    Note(String, String),
    Body(Block),
}

pub enum Info {
    Hwp5 { version: [u8; 4], compressed: bool, sections: usize },
    Hwpx { sections: usize },
}

pub struct Rd<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Rd<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Rd { b, i: 0 }
    }

    pub fn left(&self) -> usize {
        self.b.len().saturating_sub(self.i)
    }

    pub fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        if self.i > self.b.len() || self.b.len() - self.i < n {
            return fail("레코드가 짧음");
        }
        let v = &self.b[self.i..self.i + n];
        self.i += n;
        Ok(v)
    }

    pub fn peek(&self) -> u8 {
        self.b[self.i]
    }

    pub fn u8(&mut self) -> Res<u8> {
        Ok(self.take(1)?[0])
    }

    pub fn u16(&mut self) -> Res<u16> {
        let v = self.take(2)?;
        Ok(u16::from_le_bytes([v[0], v[1]]))
    }

    pub fn u32(&mut self) -> Res<u32> {
        let v = self.take(4)?;
        Ok(u32::from_le_bytes([v[0], v[1], v[2], v[3]]))
    }

    pub fn raw(&mut self, n: usize) -> &'a [u8] {
        let start = self.i.min(self.b.len());
        let end = self.i.saturating_add(n).min(self.b.len());
        self.i = self.i.saturating_add(n);
        &self.b[start..end]
    }

    pub fn wstr(&mut self) -> Res<Vec<u16>> {
        let n = self.u16()? as usize;
        let raw = self.raw(2 * n);
        if raw.len() % 2 != 0 {
            return fail("글자열이 잘림");
        }
        Ok(raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect())
    }
}

pub fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

pub fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

pub fn is_py_space(c: char) -> bool {
    matches!(c,
        '\u{9}'..='\u{d}' | '\u{1c}'..='\u{20}' | '\u{85}' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
        | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}')
}

pub fn py_strip(s: &str) -> &str {
    s.trim_matches(is_py_space)
}

pub fn xml_bad(c: u32) -> bool {
    !(c == 9 || c == 10 || c == 13 || (0x20..=0xD7FF).contains(&c) || (0xE000..=0xFFFD).contains(&c)
        || (0x10000..=0x10FFFF).contains(&c))
}
