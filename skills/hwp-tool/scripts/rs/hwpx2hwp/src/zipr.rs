use std::collections::HashMap;

pub struct Zip {
    buf: Vec<u8>,
    pub names: Vec<String>,
    ents: HashMap<String, (u16, usize, usize)>,
}

fn u16_at(b: &[u8], i: usize) -> usize {
    u16::from_le_bytes([b[i], b[i + 1]]) as usize
}

fn u32_at(b: &[u8], i: usize) -> usize {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize
}

impl Zip {
    pub fn open(buf: Vec<u8>) -> Result<Zip, String> {
        if buf.len() < 22 {
            return Err("zip이 아님".into());
        }
        let mut e = buf.len() - 22;
        loop {
            if u32_at(&buf, e) == 0x06054b50 {
                break;
            }
            if e == 0 || buf.len() - e > 22 + 65535 {
                return Err("zip 끝 표시를 찾지 못함".into());
            }
            e -= 1;
        }
        let count = u16_at(&buf, e + 10);
        let mut p = u32_at(&buf, e + 16);
        let mut names = Vec::new();
        let mut ents = HashMap::new();
        for _ in 0..count {
            if p + 46 > buf.len() || u32_at(&buf, p) != 0x02014b50 {
                return Err("zip 목록이 깨짐".into());
            }
            let method = u16_at(&buf, p + 10) as u16;
            let csize = u32_at(&buf, p + 20);
            let (nl, xl, cl) = (u16_at(&buf, p + 28), u16_at(&buf, p + 30), u16_at(&buf, p + 32));
            let off = u32_at(&buf, p + 42);
            let name = String::from_utf8_lossy(&buf[p + 46..p + 46 + nl]).into_owned();
            p += 46 + nl + xl + cl;
            if !ents.contains_key(&name) {
                names.push(name.clone());
            }
            ents.insert(name, (method, off, csize));
        }
        Ok(Zip { buf, names, ents })
    }

    pub fn has(&self, name: &str) -> bool {
        self.ents.contains_key(name)
    }

    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let &(method, off, csize) = self.ents.get(name).ok_or_else(|| format!("zip 안에 {name} 없음"))?;
        let b = &self.buf;
        let start = off + 30 + u16_at(b, off + 26) + u16_at(b, off + 28);
        let data = &b[start..start + csize];
        match method {
            0 => Ok(data.to_vec()),
            8 => miniz_oxide::inflate::decompress_to_vec(data).map_err(|_| format!("{name} 풀기 실패")),
            m => Err(format!("{name}: 압축 방식 {m}는 못 읽음")),
        }
    }
}
