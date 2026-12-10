use crate::model::{py_strip, Block, Cell, Info, Item, Table};

struct Lines {
    buf: String,
    first: bool,
}

impl Lines {
    fn new(cap: usize) -> Self {
        Lines { buf: String::with_capacity(cap), first: true }
    }

    fn sep(&mut self) {
        if self.first {
            self.first = false;
        } else {
            self.buf.push('\n');
        }
    }

    fn push(&mut self, s: &str) {
        self.sep();
        self.buf.push_str(s);
    }
}

fn html_escape(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\n' => out.push_str("<br>"),
            _ => out.push(c),
        }
    }
}

fn blocks_html(blocks: &[Block], out: &mut String) {
    let mut first = true;
    for b in blocks {
        match b {
            Block::P(v) => {
                let s = py_strip(v);
                if s.is_empty() {
                    continue;
                }
                if !first {
                    out.push_str("<br>");
                }
                html_escape(s, out);
            }
            Block::Table(t) => {
                if !first {
                    out.push_str("<br>");
                }
                table_html(t, out);
            }
        }
        first = false;
    }
}

fn td(row_span: u32, col_span: u32, out: &mut String) {
    out.push_str("<td");
    if row_span > 1 {
        out.push_str(&format!(" rowspan=\"{row_span}\""));
    }
    if col_span > 1 {
        out.push_str(&format!(" colspan=\"{col_span}\""));
    }
    out.push('>');
}

fn table_html(t: &Table, out: &mut String) {
    out.push_str("<table>");
    if t.cells.is_empty() {
        for row in &t.grid {
            if row.is_empty() {
                continue;
            }
            out.push_str("\n<tr>");
            for v in row {
                td(1, 1, out);
                let s = py_strip(v);
                if !s.is_empty() {
                    html_escape(s, out);
                }
                out.push_str("</td>");
            }
            out.push_str("</tr>");
        }
    } else {
        let mut order: Vec<&Cell> = t.cells.iter().collect();
        order.sort_by_key(|c| (c.row, c.col));
        let mut current: Option<u32> = None;
        for c in order {
            if current != Some(c.row) {
                if current.is_some() {
                    out.push_str("</tr>");
                }
                out.push_str("\n<tr>");
                current = Some(c.row);
            }
            td(c.row_span, c.col_span, out);
            blocks_html(&c.inner, out);
            out.push_str("</td>");
        }
        if current.is_some() {
            out.push_str("</tr>");
        }
    }
    out.push_str("\n</table>");
}

pub fn table_rows_text(t: &Table) -> String {
    let mut out = String::new();
    for (i, r) in t.grid.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        for (j, c) in r.iter().enumerate() {
            if j > 0 {
                out.push('\t');
            }
            for ch in c.chars() {
                out.push(if ch == '\n' { ' ' } else { ch });
            }
        }
    }
    out
}

fn md_table(t: &Table, out: &mut Lines) {
    let rows: Vec<&Vec<String>> = t.grid.iter().filter(|r| r.iter().any(|c| !py_strip(c).is_empty())).collect();
    if rows.is_empty() {
        return;
    }
    let width = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    out.push("");
    for (i, r) in rows.iter().enumerate() {
        if i == 1 {
            out.push(&("|".to_string() + &"---|".repeat(width)));
        }
        out.sep();
        out.buf.push_str("| ");
        for k in 0..width {
            if k > 0 {
                out.buf.push_str(" | ");
            }
            if let Some(c) = r.get(k) {
                let esc = c.replace('|', "\\|").replace('\n', "<br>");
                out.buf.push_str(py_strip(&esc));
            }
        }
        out.buf.push_str(" |");
    }
    if rows.len() == 1 {
        out.push(&("|".to_string() + &"---|".repeat(width)));
    }
    out.push("");
}

fn collapse_and_strip(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 1);
    let mut run = 0usize;
    for c in text.chars() {
        if c == '\n' {
            run += 1;
            if run <= 2 {
                out.push('\n');
            }
        } else {
            run = 0;
            out.push(c);
        }
    }
    let mut s = py_strip(&out).to_string();
    s.push('\n');
    s
}

pub fn to_markdown(items: &[Item]) -> String {
    let cap: usize = items
        .iter()
        .map(|i| match i {
            Item::Body(Block::P(s)) => s.len() + 1,
            _ => 64,
        })
        .sum();
    let mut out = Lines::new(cap);
    for item in items {
        match item {
            Item::Body(Block::P(v)) => out.push(v),
            Item::Header(a, b) | Item::Footer(a, b) => {
                out.push("");
                out.push(&format!("> {a}: {b}"));
                out.push("");
            }
            Item::Note(a, b) => {
                out.push("");
                out.push(&format!("[^{a}]: {b}"));
            }
            Item::Body(Block::Table(t)) => {
                if t.rich() {
                    out.push("");
                    out.sep();
                    table_html(t, &mut out.buf);
                    out.push("");
                } else {
                    md_table(t, &mut out);
                }
            }
        }
    }
    collapse_and_strip(&out.buf)
}

pub fn to_text(items: &[Item]) -> String {
    let mut out = Lines::new(1024);
    for item in items {
        match item {
            Item::Body(Block::P(v)) => out.push(v),
            Item::Header(a, b) | Item::Footer(a, b) => out.push(&format!("{a}: {b}")),
            Item::Note(a, b) => out.push(&format!("[^{a}]: {b}")),
            Item::Body(Block::Table(t)) => {
                for r in &t.grid {
                    out.sep();
                    for (j, c) in r.iter().enumerate() {
                        if j > 0 {
                            out.buf.push('\t');
                        }
                        for ch in c.chars() {
                            out.buf.push(if ch == '\n' { ' ' } else { ch });
                        }
                    }
                }
            }
        }
    }
    let mut s = py_strip(&out.buf).to_string();
    s.push('\n');
    s
}

fn json_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn indent(n: usize, out: &mut String) {
    out.push('\n');
    for _ in 0..n {
        out.push(' ');
    }
}

fn json_pair(a: &str, b: &str, out: &mut String) {
    out.push('[');
    indent(4, out);
    json_str(a, out);
    out.push(',');
    indent(4, out);
    json_str(b, out);
    indent(3, out);
    out.push(']');
}

fn json_block(kind: &str, out: &mut String) {
    out.push('{');
    indent(3, out);
    out.push_str("\"종류\": \"");
    out.push_str(kind);
    out.push_str("\",");
    indent(3, out);
    out.push_str("\"값\": ");
}

pub fn to_json(items: &[Item], info: &Info) -> String {
    let mut out = String::with_capacity(4096);
    out.push_str("{\n \"정보\": {\n  \"형식\": ");
    json_str(&info.format(), &mut out);
    match info {
        Info::Hwp5 { compressed, sections, .. } => out.push_str(&format!(
            ",\n  \"압축\": {compressed},\n  \"암호\": false,\n  \"배포용\": false,\n  \"구역\": {sections}\n }},\n \"블록\": ["
        )),
        Info::Hwpx { sections } => out.push_str(&format!(",\n  \"구역\": {sections}\n }},\n \"블록\": [")),
    }
    if items.is_empty() {
        out.push_str("]\n}");
        return out;
    }
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        indent(2, &mut out);
        match item {
            Item::Body(Block::P(v)) => {
                json_block("p", &mut out);
                json_str(v, &mut out);
            }
            Item::Header(a, b) => {
                json_block("header", &mut out);
                json_pair(a, b, &mut out);
            }
            Item::Footer(a, b) => {
                json_block("footer", &mut out);
                json_pair(a, b, &mut out);
            }
            Item::Note(a, b) => {
                json_block("note", &mut out);
                json_pair(a, b, &mut out);
            }
            Item::Body(Block::Table(t)) => {
                json_block("table", &mut out);
                json_rows(&t.grid, &mut out);
                let spans = t.spans();
                if !spans.is_empty() {
                    out.push(',');
                    indent(3, &mut out);
                    out.push_str("\"병합\": [");
                    for (k, s) in spans.iter().enumerate() {
                        if k > 0 {
                            out.push(',');
                        }
                        indent(4, &mut out);
                        out.push('[');
                        for (m, v) in s.iter().enumerate() {
                            if m > 0 {
                                out.push(',');
                            }
                            indent(5, &mut out);
                            out.push_str(&v.to_string());
                        }
                        indent(4, &mut out);
                        out.push(']');
                    }
                    indent(3, &mut out);
                    out.push(']');
                }
            }
        }
        indent(2, &mut out);
        out.push('}');
    }
    out.push_str("\n ]\n}");
    out
}

fn json_rows(grid: &[Vec<String>], out: &mut String) {
    if grid.is_empty() {
        out.push_str("[]");
        return;
    }
    out.push('[');
    for (i, r) in grid.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        indent(4, out);
        if r.is_empty() {
            out.push_str("[]");
            continue;
        }
        out.push('[');
        for (j, c) in r.iter().enumerate() {
            if j > 0 {
                out.push(',');
            }
            indent(5, out);
            json_str(c, out);
        }
        indent(4, out);
        out.push(']');
    }
    indent(3, out);
    out.push(']');
}

impl Info {
    pub fn format(&self) -> String {
        match self {
            Info::Hwp5 { version: v, .. } => format!("HWP {}.{}.{}.{}", v[0], v[1], v[2], v[3]),
            Info::Hwpx { .. } => "HWPX".into(),
        }
    }
}
