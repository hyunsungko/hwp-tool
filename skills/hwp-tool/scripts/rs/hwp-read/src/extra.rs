use crate::{fields, outline, text_mode, Outcome};
use std::path::Path;

pub fn dispatch(argv: &[String]) -> Option<Outcome> {
    let (flag, rest) = match argv.first().map(String::as_str) {
        Some(f @ ("--outline" | "--fields")) => (f, &argv[1..]),
        _ => return None,
    };
    if rest.len() != 1 {
        return Some(Outcome::fail(64, format!("쓰는 법: hwp-read {flag} 파일")));
    }
    let path = Path::new(&rest[0]);
    let r = if flag == "--outline" { outline::outline(path, &outline::OutlineOpts::default()) } else { fields::fields(path) };
    Some(match r {
        Ok(text) => Outcome { out: text_mode(&text), err: String::new(), code: 0 },
        Err(m) => Outcome::fail(2, format!("읽기 실패: {m}")),
    })
}
