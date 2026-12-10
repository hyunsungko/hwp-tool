use crate::dom::{Dom, Id};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const HP: &str = "{http://www.hancom.co.kr/hwpml/2011/paragraph}";
pub const OBJ: char = '\u{fffc}';

pub fn hp(local: &str) -> String {
    format!("{HP}{local}")
}

pub struct Doc {
    pub dom: Dom,
    pub header: Option<Id>,
    pub sections: Vec<Id>,
}

fn sec_no(name: &str) -> Option<u64> {
    let rest = name.strip_prefix("Contents/section")?.strip_suffix(".xml")?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse().ok()
}

pub fn is_ole(path: &Path) -> Result<bool, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("열기: {e}"))?;
    let mut head = [0u8; 4];
    let n = f.read(&mut head).map_err(|e| format!("읽기: {e}"))?;
    Ok(n == 4 && head == [0xd0, 0xcf, 0x11, 0xe0])
}

pub struct Tmp(pub PathBuf);

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_default()
}

pub fn hwp_to_hwpx(src: &Path) -> Result<(PathBuf, Tmp), String> {
    let dir = std::env::temp_dir().join(format!("hwp-kit-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
    std::fs::create_dir_all(&dir).map_err(|e| format!("임시 폴더: {e}"))?;
    let tmp = Tmp(dir.clone());
    let dst = dir.join("doc.hwpx");
    let exe = exe_dir().join(if cfg!(windows) { "hwp2hwpx.exe" } else { "hwp2hwpx" });
    let mut cmd = std::process::Command::new(exe);
    cmd.arg(src).arg(&dst).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let ok = cmd.status().map(|s| s.success()).unwrap_or(false);
    if !ok || !dst.exists() {
        return Err("미지원: hwp 변환".into());
    }
    Ok((dst, tmp))
}

impl Doc {
    pub fn open(path: &Path, need_header: bool) -> Result<Doc, String> {
        let f = std::fs::File::open(path).map_err(|e| format!("열기: {e}"))?;
        let mut z = zip::ZipArchive::new(f).map_err(|e| format!("zip: {e}"))?;
        let names: Vec<String> = z.file_names().map(|s| s.to_string()).collect();
        let mut secs: Vec<(u64, String)> = names.iter().filter_map(|n| sec_no(n).map(|k| (k, n.clone()))).collect();
        secs.sort_by_key(|x| x.0);
        let has_header = names.iter().any(|n| n == "Contents/header.xml");
        if need_header && !has_header {
            return Err("HWPX가 아닙니다(Contents/header.xml 없음)".into());
        }
        if secs.is_empty() && !need_header {
            return Err("HWPX 형식이 아님(Contents/section*.xml 없음)".into());
        }
        let mut read = |name: &str| -> Result<Vec<u8>, String> {
            let mut e = z.by_name(name).map_err(|e| format!("zip: {e}"))?;
            let mut v = Vec::new();
            e.read_to_end(&mut v).map_err(|e| format!("zip: {e}"))?;
            Ok(v)
        };
        let mut dom = Dom::default();
        let header = if has_header { Some(dom.parse(&read("Contents/header.xml")?)?) } else { None };
        let mut sections = vec![];
        for (_, n) in &secs {
            sections.push(dom.parse(&read(n)?)?);
        }
        Ok(Doc { dom, header, sections })
    }

    pub fn all(&self, local: &str) -> Vec<Id> {
        let t = hp(local);
        self.sections.iter().flat_map(|&s| self.dom.iter_tag(s, &t)).collect()
    }
}

pub fn cell_name(c: i64, r: i64) -> String {
    let mut s = Vec::new();
    let mut c = c + 1;
    while c > 0 {
        let k = (c - 1) % 26;
        c = (c - 1) / 26;
        s.push((b'A' + k as u8) as char);
    }
    s.reverse();
    format!("{}{}", s.into_iter().collect::<String>(), r + 1)
}

pub enum Item {
    Ch(char),
    Mark(Id),
    Obj(Id),
    Empty,
}

pub fn explode(d: &Dom, p: Id) -> Vec<Item> {
    let mut items = vec![];
    let run_t = hp("run");
    let t_t = hp("t");
    for &run in d.kids(p) {
        if d.tag(run) != run_t {
            continue;
        }
        for &ch in d.kids(run) {
            if d.tag(ch) == t_t {
                let text = d.text(ch);
                if text.is_empty() && d.kids(ch).is_empty() {
                    items.push(Item::Empty);
                }
                items.extend(text.chars().map(Item::Ch));
                for &sub in d.kids(ch) {
                    items.push(Item::Mark(sub));
                    items.extend(d.tail(sub).chars().map(Item::Ch));
                }
            } else {
                items.push(Item::Obj(ch));
            }
        }
    }
    items
}

pub fn item_text(d: &Dom, it: &Item, out: &mut String) {
    match it {
        Item::Ch(c) => out.push(*c),
        Item::Mark(m) => out.push_str(match d.local(*m) {
            "tab" => "\t",
            "lineBreak" => "\n",
            "nbSpace" => "\u{a0}",
            "fwSpace" => "\u{3000}",
            "hyphen" => "-",
            _ => "",
        }),
        Item::Obj(_) => out.push(OBJ),
        Item::Empty => {}
    }
}

pub fn para_text(d: &Dom, p: Id) -> String {
    let mut s = String::new();
    for it in explode(d, p) {
        item_text(d, &it, &mut s);
    }
    s
}

pub fn int_attr(d: &Dom, id: Option<Id>, k: &str, default: Option<i64>) -> Result<i64, String> {
    match id.and_then(|i| d.get(i, k)) {
        Some(v) => py_int(v),
        None => default.ok_or_else(|| format!("속성 {k} 없음")),
    }
}

pub fn py_int(v: &str) -> Result<i64, String> {
    let t = crate::py::strip(v).replace('_', "");
    t.parse::<i64>().map_err(|_| format!("정수 아님: {v}"))
}
