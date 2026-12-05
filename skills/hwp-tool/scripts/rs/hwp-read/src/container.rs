use crate::model::{fail, Fail, Res};
use std::collections::HashMap;
use std::io::{Cursor, Read};

pub struct Doc {
    pub version: [u8; 4],
    pub compressed: bool,
    pub docinfo: Vec<u8>,
    pub sections: Vec<Vec<u8>>,
}

type Comp = cfb::CompoundFile<Cursor<Vec<u8>>>;

pub fn inflate_raw(input: &[u8]) -> Res<Vec<u8>> {
    miniz_oxide::inflate::decompress_to_vec(input).map_err(|e| Fail(format!("압축 풀기 실패: {:?}", e.status)))
}

fn wanted(name: &str) -> bool {
    name == "FileHeader" || name == "DocInfo" || name.starts_with("BodyText/") || name.starts_with("ViewText/")
}

fn read_streams(comp: &mut Comp) -> Res<HashMap<String, Vec<u8>>> {
    let paths: Vec<std::path::PathBuf> = comp.walk().filter(|e| e.is_stream()).map(|e| e.path().to_path_buf()).collect();
    let mut out = HashMap::new();
    for p in paths {
        let mut s = comp.open_stream(&p).map_err(|e| Fail(format!("스트림 열기 실패: {e}")))?;
        let mut v = Vec::new();
        s.read_to_end(&mut v).map_err(|e| Fail(format!("스트림 읽기 실패: {e}")))?;
        let name = p.to_string_lossy().trim_start_matches(['/', '\\']).replace('\\', "/");
        if wanted(&name) {
            out.insert(name, v);
        }
    }
    Ok(out)
}

pub fn open(path: &str) -> Res<Doc> {
    let bytes = std::fs::read(path).map_err(|e| Fail(format!("파일 읽기 실패: {e}")))?;
    if !bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return fail("HWP 5 형식이 아님(이 실행 파일은 HWP 5 바이너리만 읽음)");
    }
    let mut comp = cfb::CompoundFile::open(Cursor::new(bytes)).map_err(|e| Fail(format!("CFB 열기 실패: {e}")))?;
    let mut streams = read_streams(&mut comp)?;
    let fh = streams.remove("FileHeader").ok_or(Fail("FileHeader 없음".into()))?;
    if !fh.starts_with(b"HWP Document File") {
        return fail("HWP 5 형식이 아님");
    }
    if fh.len() < 40 {
        return fail("FileHeader가 짧음");
    }
    let flags = u32::from_le_bytes([fh[36], fh[37], fh[38], fh[39]]);
    if flags & 2 != 0 {
        return fail("암호가 걸린 문서");
    }
    if flags & 4 != 0 {
        return fail("배포용 문서(본문 암호화)");
    }
    let compressed = flags & 1 != 0;
    let unpack = |raw: &[u8]| -> Res<Vec<u8>> { if compressed { inflate_raw(raw) } else { Ok(raw.to_vec()) } };
    let mut names: Vec<(u64, String)> = Vec::new();
    for name in streams.keys() {
        if let Some(rest) = name.strip_prefix("BodyText/Section") {
            let n = if rest.is_empty() {
                0
            } else if rest.bytes().all(|b| b.is_ascii_digit()) {
                rest.parse::<u64>().map_err(|_| Fail(format!("구역 이름이 이상함: {name}")))?
            } else {
                return fail("구역 이름이 숫자가 아님");
            };
            names.push((n, name.clone()));
        }
    }
    names.sort();
    if names.windows(2).any(|w| w[0].0 == w[1].0) {
        return fail("구역 번호가 겹침");
    }
    let mut bodies = Vec::with_capacity(names.len());
    for (_, name) in &names {
        bodies.push(unpack(&streams[name])?);
    }
    let docinfo = unpack(streams.get("DocInfo").ok_or(Fail("DocInfo 없음".into()))?)?;
    let mut sections = Vec::with_capacity(names.len());
    for ((_, name), body) in names.iter().zip(bodies) {
        match streams.get(&format!("ViewText/{}", &name["BodyText/".len()..])) {
            Some(raw) => sections.push(unpack(raw).unwrap_or(body)),
            None => sections.push(body),
        }
    }
    Ok(Doc { version: [fh[35], fh[34], fh[33], fh[32]], compressed, docinfo, sections })
}