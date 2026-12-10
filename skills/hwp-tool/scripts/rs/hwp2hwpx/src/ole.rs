use crate::rec::R;
use std::collections::BTreeMap;
use std::io::{Cursor, Read};

pub struct Hwp5 {
    pub streams: BTreeMap<String, Vec<u8>>,
    pub compressed: bool,
}

pub fn inflate(input: &[u8]) -> Option<Vec<u8>> {
    miniz_oxide::inflate::decompress_to_vec(input).ok()
}

pub fn open(path: &str) -> R<Hwp5> {
    let bytes = std::fs::read(path).map_err(|e| format!("파일 읽기 실패: {e}"))?;
    if !bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return Err(format!("HWP 5 형식이 아닙니다: {path}"));
    }
    let mut comp = cfb::CompoundFile::open(Cursor::new(bytes)).map_err(|e| format!("CFB 열기 실패: {e}"))?;
    let paths: Vec<std::path::PathBuf> = comp.walk().filter(|e| e.is_stream()).map(|e| e.path().to_path_buf()).collect();
    let mut streams = BTreeMap::new();
    for p in paths {
        let mut s = comp.open_stream(&p).map_err(|e| format!("스트림 열기 실패: {e}"))?;
        let mut v = Vec::new();
        s.read_to_end(&mut v).map_err(|e| format!("스트림 읽기 실패: {e}"))?;
        let name = p.to_string_lossy().trim_start_matches(['/', '\\']).replace('\\', "/");
        streams.insert(name, v);
    }
    let fh = streams.get("FileHeader").ok_or("FileHeader 없음")?;
    if !fh.starts_with(b"HWP Document File") {
        return Err("HWP 5 형식이 아닙니다".into());
    }
    if fh.len() < 40 {
        return Err("FileHeader가 짧음".into());
    }
    let flags = u32::from_le_bytes([fh[36], fh[37], fh[38], fh[39]]);
    if flags & 2 != 0 {
        return Err("암호가 걸린 문서는 열지 않습니다".into());
    }
    if flags & 4 != 0 {
        return Err("배포용 문서(본문 암호화)는 한컴으로만 고칠 수 있습니다".into());
    }
    if streams.keys().any(|k| k.starts_with("ViewText/")) {
        return Err("ViewText 스트림이 있는 문서는 Python 변환기로 넘김".into());
    }
    Ok(Hwp5 { streams, compressed: flags & 1 != 0 })
}

impl Hwp5 {
    pub fn unpack(&self, raw: &[u8]) -> R<Vec<u8>> {
        if self.compressed {
            inflate(raw).ok_or_else(|| "압축 풀기 실패".to_string())
        } else {
            Ok(raw.to_vec())
        }
    }

    pub fn section_names(&self) -> R<Vec<String>> {
        let mut v = Vec::new();
        for n in self.streams.keys() {
            if let Some(rest) = n.strip_prefix("BodyText/Section") {
                let k: u64 = if rest.is_empty() {
                    0
                } else if rest.bytes().all(|b| b.is_ascii_digit()) {
                    rest.parse().map_err(|_| format!("구역 이름이 이상함: {n}"))?
                } else {
                    return Err(format!("구역 이름이 숫자가 아님: {n}"));
                };
                v.push((k, n.clone()));
            }
        }
        v.sort();
        Ok(v.into_iter().map(|x| x.1).collect())
    }
}
