use crate::heads::Heads;
use crate::model::{fail, le16, le32, py_strip, xml_bad, Block, Cell, Rd, Res, Table, MAX_CELLS};
use crate::records::*;
use crate::render::table_rows_text;
use std::collections::HashMap;

pub struct Builder<'t, 'a> {
    tree: &'t Tree<'a>,
    heads: &'t mut Heads,
    memo: HashMap<u32, Vec<usize>>,
}

struct ShapeOut {
    emitted: bool,
    paras: Option<Vec<usize>>,
}

fn keep(b: &Block) -> bool {
    match b {
        Block::P(s) => !py_strip(s).is_empty(),
        Block::Table(_) => true,
    }
}

fn push_unit(text: &mut String, c: u16) {
    match char::from_u32(c as u32) {
        Some(ch) if !xml_bad(c as u32) => text.push(ch),
        _ => text.push('\u{FFFD}'),
    }
}

fn push_pair(text: &mut String, hi: u16, lo: u16) {
    if (0xDC00..0xE000).contains(&lo) {
        let v = 0x10000 + (((hi as u32) - 0xD800) << 10) + ((lo as u32) - 0xDC00);
        text.push(char::from_u32(v).unwrap_or('\u{FFFD}'));
        return;
    }
    text.push('\u{FFFD}');
    match lo {
        13 | 10 => text.push('\n'),
        9 => text.push('\t'),
        _ => push_unit(text, lo),
    }
}

fn attr_text(units: &[u16]) -> String {
    let mut out = String::with_capacity(units.len());
    let mut it = char::decode_utf16(units.iter().copied()).peekable();
    while let Some(c) = it.next() {
        let c = c.unwrap_or('\u{FFFD}');
        if c == '\r' {
            if let Some(Ok('\n')) = it.peek() {
                it.next();
            }
            out.push(' ');
        } else if c == '\n' || c == '\t' {
            out.push(' ');
        } else if xml_bad(c as u32) {
            out.push('\u{FFFD}');
        } else {
            out.push(c);
        }
    }
    out
}

pub(crate) fn cell_text(blocks: &[Block]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for b in blocks {
        match b {
            Block::P(v) => {
                if !py_strip(v).is_empty() {
                    parts.push(v.clone());
                }
            }
            Block::Table(t) => {
                for r in &t.grid {
                    let cells: Vec<&str> = r.iter().filter(|c| !py_strip(c).is_empty()).map(|c| c.as_str()).collect();
                    parts.push(cells.join(" / "));
                }
            }
        }
    }
    parts.join("\n")
}

pub(crate) fn make_grid(cells: &[Cell], rows: usize, cols: usize) -> Vec<Vec<String>> {
    let (mut rows, mut cols) = (rows as u64, cols as u64);
    if !(rows != 0 && cols != 0) && !cells.is_empty() {
        rows = rows.max(cells.iter().map(|c| c.row as u64 + 1).max().unwrap_or(0));
        cols = cols.max(cells.iter().map(|c| c.col as u64 + 1).max().unwrap_or(0));
    }
    if rows * cols > MAX_CELLS as u64 {
        eprintln!("경고: 표 크기 {rows}×{cols}가 상한 100,000\u{CE78}을 넘어 \u{CE78} 배치 없이 글만 넣음");
        return cells.iter().map(|c| vec![cell_text(&c.inner)]).collect();
    }
    let mut g = vec![vec![String::new(); cols as usize]; rows as usize];
    for c in cells {
        if (c.row as u64) < rows && (c.col as u64) < cols {
            g[c.row as usize][c.col as usize] = cell_text(&c.inner);
        }
    }
    g
}

pub(crate) fn words(body: &[Block]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for b in body {
        match b {
            Block::P(v) => {
                let s = py_strip(v);
                if !s.is_empty() {
                    parts.push(s.to_string());
                }
            }
            Block::Table(t) => parts.push(py_strip(&table_rows_text(t)).to_string()),
        }
    }
    parts.join(" ")
}

impl<'t, 'a> Builder<'t, 'a> {
    pub fn section(tree: &'t Tree<'a>, heads: &'t mut Heads) -> Res<Vec<Block>> {
        tree.validate()?;
        let roots = tree.roots();
        let mut b = Builder { tree, heads, memo: HashMap::new() };
        if let Some(&last) = roots.last() {
            let kids = tree.kids(last);
            for (i, &k) in kids.iter().enumerate() {
                if tree.tag(k) == MEMO_LIST && i + 1 < kids.len() && tree.tag(kids[i + 1]) == LIST_HEADER {
                    let paras = b.list_paras(&kids, i + 1);
                    b.memo.insert(le32(tree.data(k), 0), paras);
                }
            }
        }
        let mut blocks = Vec::with_capacity(roots.len());
        for &p in &roots {
            if tree.tag(p) == PARA_HEADER {
                blocks.extend(b.para(p)?);
            }
        }
        Ok(blocks)
    }

    fn list_paras(&self, kids: &[usize], start: usize) -> Vec<usize> {
        let n = le16(self.tree.data(kids[start]), 0) as i16 as isize;
        let lo = start + 1;
        let len = kids.len() as isize;
        let mut hi = lo as isize + n;
        if hi < 0 {
            hi = (hi + len).max(0);
        }
        let hi = hi.min(len) as usize;
        if hi <= lo {
            return Vec::new();
        }
        kids[lo..hi].iter().copied().filter(|&k| self.tree.tag(k) == PARA_HEADER).collect()
    }

    fn first_list(&self, kids: &[usize]) -> Res<Vec<usize>> {
        match kids.iter().position(|&k| self.tree.tag(k) == LIST_HEADER) {
            Some(i) => Ok(self.list_paras(kids, i)),
            None => fail("목록 머리 레코드 없음"),
        }
    }

    fn blocks_of(&mut self, paras: &[usize]) -> Res<Vec<Block>> {
        let mut out = Vec::new();
        for &q in paras {
            out.extend(self.para(q)?);
        }
        Ok(out)
    }

    fn extra_from(&mut self, paras: &[usize], extra: &mut Vec<Block>) -> Res<()> {
        for &q in paras {
            for b in self.para(q)? {
                if matches!(&b, Block::P(s) if !py_strip(s).is_empty()) {
                    extra.push(b);
                }
            }
        }
        Ok(())
    }

    fn caption(&self, kids: &[usize]) -> Option<Vec<usize>> {
        kids.iter()
            .position(|&k| self.tree.tag(k) == LIST_HEADER && self.tree.list_kind(k) == ListKind::Caption)
            .map(|i| self.list_paras(kids, i))
    }

    fn para(&mut self, p: usize) -> Res<Vec<Block>> {
        let t = self.tree;
        let shape = le16(t.data(p), 8);
        let kids = t.kids(p);
        let raw: &[u8] = kids.iter().find(|&&k| t.tag(k) == PARA_TEXT).map(|&k| t.data(k)).unwrap_or(&[13, 0]);
        if raw.len() % 2 != 0 {
            return fail("문단 글 레코드 길이가 홀수");
        }
        if let Some(&k) = kids.iter().find(|&&k| t.tag(k) == PARA_CHAR_SHAPE) {
            if t.data(k).len() < 8 {
                return fail("글자 모양 레코드가 빔");
            }
        }
        let ctrls: Vec<usize> = kids.iter().copied().filter(|&k| t.tag(k) == CTRL_HEADER).collect();
        let n = raw.len() / 2;
        let w = |i: usize| u16::from_le_bytes([raw[2 * i], raw[2 * i + 1]]);
        let mut text = self.heads.prefix(shape);
        text.reserve(n);
        let mut extra: Vec<Block> = Vec::new();
        let (mut i, mut ci) = (0usize, 0usize);
        while i < n {
            let c = w(i);
            if c >= 32 {
                if (0xD800..0xDC00).contains(&c) && i + 1 < n {
                    push_pair(&mut text, c, w(i + 1));
                    i += 2;
                } else {
                    push_unit(&mut text, c);
                    i += 1;
                }
                continue;
            }
            match c {
                13 | 0 | 24..=29 => {
                    i += 1;
                }
                10 => {
                    text.push('\n');
                    i += 1;
                }
                30 | 31 => {
                    text.push(' ');
                    i += 1;
                }
                9 => {
                    if n - i < 4 {
                        return fail("탭 글자가 잘림");
                    }
                    text.push('\t');
                    i += 8;
                }
                4..=8 | 19 | 20 => {
                    i += 8;
                }
                _ => {
                    i += 8;
                    if ci < ctrls.len() {
                        let node = ctrls[ci];
                        ci += 1;
                        self.control(node, &mut text, &mut extra)?;
                    }
                }
            }
        }
        let mut out = Vec::with_capacity(1 + extra.len());
        out.push(Block::P(text));
        out.append(&mut extra);
        Ok(out)
    }

    fn control(&mut self, node: usize, text: &mut String, extra: &mut Vec<Block>) -> Res<()> {
        let t = self.tree;
        let d = t.data(node);
        let c = le32(d, 0);
        match c {
            SECD => {
                self.heads.outline = Some(le16(d, 18) as u32);
            }
            HEAD | FOOT => {
                let paras = self.first_list(&t.kids(node))?;
                let saved = std::mem::take(&mut self.heads.count);
                let body = self.blocks_of(&paras)?;
                self.heads.count = saved;
                let w = words(&body);
                let kind = match le32(d, 4) & 3 {
                    1 => "(짝수 쪽)",
                    2 => "(홀수 쪽)",
                    _ => "",
                };
                let label = format!("{}{}", if c == HEAD { "머리말" } else { "꼬리말" }, kind);
                let place = if c == HEAD { &mut self.heads.top } else { &mut self.heads.bottom };
                let item = (label, w);
                if !item.1.is_empty() && !place.contains(&item) {
                    place.push(item);
                }
            }
            FN | EN => {
                let paras = self.first_list(&t.kids(node))?;
                let saved = std::mem::take(&mut self.heads.count);
                let body = self.blocks_of(&paras)?;
                self.heads.count = saved;
                let w = words(&body);
                let number = le16(d, 4);
                let key = if c == FN { number.to_string() } else { format!("미주{number}") };
                text.push_str("[^");
                text.push_str(&key);
                text.push(']');
                if c == FN {
                    self.heads.foot.push((key, w));
                } else {
                    self.heads.end.push((key, w));
                }
            }
            TCMT => {
                let paras = self.first_list(&t.kids(node))?;
                self.extra_from(&paras, extra)?;
            }
            TBL => {
                let blocks = self.table(&t.kids(node))?;
                extra.extend(blocks);
            }
            GSO => {
                let kids = t.kids(node);
                if let Some(&sc) = kids.iter().find(|&&k| t.tag(k) == SHAPE_COMPONENT) {
                    let got = self.shape(sc)?;
                    if got.emitted {
                        if let Some(paras) = got.paras.or_else(|| self.caption(&kids)) {
                            self.extra_from(&paras, extra)?;
                        }
                    }
                }
            }
            EQED => {
                let kids = t.kids(node);
                if !kids.iter().any(|&k| t.tag(k) == EQEDIT) {
                    return fail("수식 레코드 없음");
                }
                if let Some(paras) = self.caption(&kids) {
                    self.extra_from(&paras, extra)?;
                }
            }
            FORM => {
                let kids = t.kids(node);
                if let Some(&fo) = kids.iter().find(|&&k| t.tag(k) == FORM_OBJECT) {
                    let fd = t.data(fo);
                    if fd.len() < 4 {
                        return fail("양식 개체 레코드가 짧음");
                    }
                    let known = [b"+cbt", b"+edt", b"+rbt", b"+pbt", b"+cmb", b"+lbx", b"+sbr"];
                    if known.iter().any(|k| id(k) == le32(fd, 0)) {
                        if let Some(paras) = self.caption(&kids) {
                            self.extra_from(&paras, extra)?;
                        }
                    }
                }
            }
            TCPS => {
                let mut r = Rd::new(&d[4..]);
                text.push_str(&attr_text(&r.wstr()?));
            }
            TDUT => {
                let mut r = Rd::new(&d[4..]);
                let main = attr_text(&r.wstr()?);
                let sub = attr_text(&r.wstr()?);
                text.push_str(&main);
                text.push('(');
                text.push_str(&sub);
                text.push(')');
            }
            _ if c >> 24 == b'%' as u32 => {
                if c == UNK_FIELD {
                    let mut r = Rd::new(&d[4..]);
                    r.take(5)?;
                    let command = r.wstr()?;
                    r.take(4)?;
                    let memo = if r.left() >= 4 { r.u32()? } else { 0 };
                    let is_memo = command.len() >= 4 && command[..4] == [b'M' as u16, b'E' as u16, b'M' as u16, b'O' as u16];
                    if is_memo && memo != 0 {
                        if let Some(paras) = self.memo.get(&memo).cloned() {
                            self.extra_from(&paras, extra)?;
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn shape(&self, sc: usize) -> Res<ShapeOut> {
        let t = self.tree;
        let d = t.data(sc);
        if d.len() < 4 {
            return fail("개체 요소 레코드가 짧음");
        }
        let kids = t.kids(sc);
        match le32(d, 0) {
            S_REC | S_LIN | S_ELL | S_ARC | S_POL | S_CUR => {
                let paras = kids.iter().position(|&k| t.tag(k) == LIST_HEADER).map(|i| self.list_paras(&kids, i));
                Ok(ShapeOut { emitted: true, paras })
            }
            S_CON => {
                for &k in &kids {
                    if t.tag(k) == SHAPE_COMPONENT {
                        let got = self.shape(k)?;
                        if got.paras.is_some() {
                            return Ok(ShapeOut { emitted: true, paras: got.paras });
                        }
                    }
                }
                Ok(ShapeOut { emitted: true, paras: None })
            }
            S_PIC => Ok(ShapeOut { emitted: true, paras: None }),
            _ => Ok(ShapeOut { emitted: false, paras: None }),
        }
    }

    fn table(&mut self, kids: &[usize]) -> Res<Vec<Block>> {
        let t = self.tree;
        let ti = match kids.iter().position(|&k| t.tag(k) == TABLE) {
            Some(i) => i,
            None => return fail("표 레코드 없음"),
        };
        let tb = t.data(kids[ti]);
        let rows = le16(tb, 4) as usize;
        let cols = le16(tb, 6) as usize;
        let mut lists: Vec<(usize, Vec<usize>)> = Vec::new();
        let mut j = ti + 1;
        while j < kids.len() {
            if t.tag(kids[j]) == LIST_HEADER {
                let paras = self.list_paras(kids, j);
                let step = 1 + paras.len();
                lists.push((kids[j], paras));
                j += step;
            } else {
                j += 1;
            }
        }
        let mut cells: Vec<Cell> = Vec::new();
        let mut k = 0usize;
        for i in 0..rows {
            let n = le16(tb, 18 + 2 * i) as usize;
            let lo = k.min(lists.len());
            let hi = (k + n).min(lists.len());
            for (lh, paras) in &lists[lo..hi] {
                let d = t.data(*lh);
                let inner = self.blocks_of(paras)?;
                cells.push(Cell {
                    col: le16(d, 8) as u32,
                    row: le16(d, 10) as u32,
                    col_span: le16(d, 12) as u32,
                    row_span: le16(d, 14) as u32,
                    inner,
                });
            }
            k += n;
        }
        let mut table: Vec<Block> = if cells.len() == 1 {
            cells.pop().unwrap().inner.into_iter().filter(keep).collect()
        } else {
            let grid = make_grid(&cells, rows, cols);
            vec![Block::Table(Table { grid, cells })]
        };
        let ci = match kids.iter().position(|&k| t.tag(k) == LIST_HEADER && t.list_kind(k) == ListKind::Caption) {
            Some(i) => i,
            None => return Ok(table),
        };
        let paras = self.list_paras(kids, ci);
        let mut inner: Vec<Block> = self.blocks_of(&paras)?.into_iter().filter(keep).collect();
        if le32(t.data(kids[ci]), 8) & 3 == 3 {
            table.append(&mut inner);
            Ok(table)
        } else {
            inner.append(&mut table);
            Ok(inner)
        }
    }
}
