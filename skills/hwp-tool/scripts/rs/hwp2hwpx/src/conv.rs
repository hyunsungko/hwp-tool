use crate::body::Sec;
use crate::ole::{self, Hwp5};
use crate::rec::*;
use crate::xml::*;

pub struct Conv {
    pub d: Hwp5,
    pub di: Vec<(u16, u16, Vec<u8>, X)>,
    pub warnings: Vec<String>,
    pub masters: Vec<(String, String)>,
    pub open_fields: Vec<(u32, u32)>,
    sections: Vec<Vec<(u16, u16, Vec<u8>)>>,
}

impl Conv {
    pub fn new(path: &str) -> R<Conv> {
        let d = ole::open(path)?;
        let mut sections = Vec::new();
        for n in d.section_names()? {
            sections.push(records(&d.unpack(&d.streams[&n])?));
        }
        let raw = d.streams.get("DocInfo").ok_or("DocInfo 없음")?;
        let di = walk_decode(records(&d.unpack(raw)?))?;
        if di.iter().any(|r| r.0 == 96 || r.0 == 97) {
            return Err("변경 추적 기록은 Python 변환기로 넘김(날짜를 이 PC 시간대로 바꾸는 부분)".into());
        }
        let c = Conv { d, di, warnings: vec![], masters: vec![], open_fields: vec![], sections };
        c.counts()?;
        Ok(c)
    }

    pub fn warn(&mut self, m: &str) {
        if !self.warnings.iter().any(|w| w == m) {
            self.warnings.push(m.to_string());
        }
    }

    pub fn all<'a, T>(&'a self, f: impl Fn(&'a X) -> Option<&'a T>) -> Vec<&'a T> {
        self.di.iter().filter_map(|r| f(&r.3)).collect()
    }

    pub fn doc_props(&self) -> R<&DocProps> {
        self.di.iter().find_map(|r| if let X::DocProps(p) = &r.3 { Some(p) } else { None }).ok_or_else(|| "DOCUMENT_PROPERTIES 없음".into())
    }

    pub fn counts(&self) -> R<&Vec<i32>> {
        self.di.iter().find_map(|r| if let X::IdMap(p) = &r.3 { Some(p) } else { None }).ok_or_else(|| "ID_MAPPINGS 없음".into())
    }

    fn print_info(&self) -> R<String> {
        for r in self.di.iter().filter(|r| r.0 == 27) {
            let X::Data(Some(st)) = &r.3 else { continue };
            if st.id != 540 || st.items.is_empty() || st.items[0].1 != 0x8000 {
                continue;
            }
            let PVal::Set(inner) = &st.items[0].2 else { continue };
            let mut out = String::from("<config:config-item-set name=\"PrintInfo\">");
            for iid in [0x400E, 0x400A, 0x4006, 0x4010, 0x401D, 0x401A, 0x401F, 0x4020u16] {
                let Some(v) = inner.items.iter().rev().find(|it| it.0 == iid).map(|it| &it.2) else { continue };
                let (name, typ) = match iid {
                    0x4006 => ("PrintMethod", "short"),
                    0x400E => ("PrintAutoFootNote", "boolean"),
                    0x400A => ("PrintAutoHeadNote", "boolean"),
                    0x401F => ("ZoomX", "short"),
                    0x401D => ("PrintCropMark", "short"),
                    0x401A => ("BinderHoleType", "short"),
                    0x4010 => ("OverlapSize", "short"),
                    _ => ("ZoomY", "short"),
                };
                let (truthy, sv) = match v {
                    PVal::U16(x) => (*x != 0, x.to_string()),
                    PVal::U32(x) => (*x != 0, x.to_string()),
                    PVal::Str(x) => (!x.is_empty(), x.clone()),
                    _ => return Err("인쇄 정보 값이 묶음이라 Python으로 넘김".into()),
                };
                let val = if typ == "boolean" { if truthy { "true".to_string() } else { "false".to_string() } } else { sv };
                out += &format!("<config:config-item name=\"{name}\" type=\"{typ}\">{val}</config:config-item>");
            }
            return Ok(out + "</config:config-item-set>");
        }
        Ok(String::new())
    }

    pub fn build(mut self, out: &str) -> R<Vec<String>> {
        let secs = std::mem::take(&mut self.sections);
        let mut sections = Vec::new();
        for recs in secs {
            let nodes = tree(walk_decode(recs)?);
            sections.push(fix(Sec::section(&mut self, &nodes)?));
        }
        let header = fix(self.header()?);
        let mut z = Zip::default();
        z.add("mimetype", b"application/hwp+zip", false);
        z.add(
            "version.xml",
            format!("{XMLHEAD}<hv:HCFVersion xmlns:hv=\"http://www.hancom.co.kr/hwpml/2011/version\" tagetApplication=\"WORDPROCESSOR\" major=\"5\" minor=\"1\" micro=\"1\" buildNumber=\"0\" os=\"1\" xmlVersion=\"1.5\" application=\"Hancom Office Hangul\" appVersion=\"hwp2hwpx\"/>").as_bytes(),
            true,
        );
        z.add("Contents/header.xml", header.as_bytes(), true);
        let mut items = vec![r#"<opf:item id="header" href="Contents/header.xml" media-type="application/xml"/>"#.to_string()];
        let mut spine = vec![r#"<opf:itemref idref="header" linear="yes"/>"#.to_string()];
        for (i, s) in sections.iter().enumerate() {
            z.add(&format!("Contents/section{i}.xml"), s.as_bytes(), true);
            items.push(format!("<opf:item id=\"section{i}\" href=\"Contents/section{i}.xml\" media-type=\"application/xml\"/>"));
            spine.push(format!("<opf:itemref idref=\"section{i}\" linear=\"yes\"/>"));
        }
        let mut lower = std::collections::BTreeMap::new();
        for k in self.d.streams.keys() {
            if let Some(n) = k.strip_prefix("BinData/") {
                lower.insert(n.split('/').next().unwrap_or("").to_lowercase(), k.clone());
            }
        }
        let bins: Vec<(u16, Option<u16>, Option<String>)> = self.di.iter().filter_map(|r| if let X::Bin { attr, bin_id, ext } = &r.3 { Some((*attr, *bin_id, ext.clone())) } else { None }).collect();
        for (i, (attr, bin_id, ext)) in bins.iter().enumerate() {
            let i = i + 1;
            if attr & 0xF == 0 {
                self.warn("바깥 파일에 연결된 그림은 아직 옮기지 않음");
                continue;
            }
            let ext = ext.clone().unwrap_or_default().to_lowercase();
            let key = lower.get(&format!("bin{:04x}.{}", bin_id.map(|b| b as usize).unwrap_or(i), ext)).cloned();
            if ext == "ole" || key.is_none() {
                if ext == "ole" {
                    self.warn("OLE 바이너리는 아직 옮기지 않음");
                } else {
                    self.warn(&format!("BIN_DATA {i}의 스트림이 없음"));
                }
                continue;
            }
            let raw = &self.d.streams[&key.unwrap()];
            let data = ole::inflate(raw).unwrap_or_else(|| raw.clone());
            let href = format!("BinData/image{i}.{ext}");
            z.add(&href, &data, true);
            let mt = match ext.as_str() {
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpg",
                "bmp" => "image/bmp",
                "gif" => "image/gif",
                "wmf" => "image/x-wmf",
                "emf" => "image/x-emf",
                "tif" | "tiff" => "image/tif",
                _ => "application/octet-stream",
            };
            items.push(format!("<opf:item id=\"image{i}\" href=\"{href}\" media-type=\"{mt}\" isEmbeded=\"1\"/>"));
        }
        for (name, xml) in &self.masters {
            z.add(&format!("Contents/{name}.xml"), xml.as_bytes(), true);
            items.push(format!("<opf:item id=\"{name}\" href=\"Contents/{name}.xml\" media-type=\"application/xml\"/>"));
        }
        items.push(r#"<opf:item id="settings" href="settings.xml" media-type="application/xml"/>"#.into());
        z.add(
            "Contents/content.hpf",
            format!(
                "{XMLHEAD}<opf:package {NSDECL} version=\"\" unique-identifier=\"\" id=\"\"><opf:metadata><opf:title/><opf:language>ko</opf:language></opf:metadata><opf:manifest>{}</opf:manifest><opf:spine>{}</opf:spine></opf:package>",
                items.concat(),
                spine.concat()
            )
            .as_bytes(),
            true,
        );
        let dp = self.doc_props()?;
        let caret_list = if dp.caret[0] != 0 { dp.caret[0] as u64 + 1 } else { 0 };
        let settings = format!(
            "{XMLHEAD}<ha:HWPApplicationSetting xmlns:ha=\"http://www.hancom.co.kr/hwpml/2011/app\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\"><ha:CaretPosition listIDRef=\"{caret_list}\" paraIDRef=\"{}\" pos=\"{}\"/>{}</ha:HWPApplicationSetting>",
            dp.caret[1],
            dp.caret[2],
            self.print_info()?
        );
        z.add("settings.xml", settings.as_bytes(), true);
        z.add("META-INF/container.xml", format!("{XMLHEAD}<ocf:container xmlns:ocf=\"urn:oasis:names:tc:opendocument:xmlns:container\" xmlns:hpf=\"http://www.hancom.co.kr/schema/2011/hpf\"><ocf:rootfiles><ocf:rootfile full-path=\"Contents/content.hpf\" media-type=\"application/hwpml-package+xml\"/><ocf:rootfile full-path=\"Preview/PrvText.txt\" media-type=\"text/plain\"/></ocf:rootfiles></ocf:container>").as_bytes(), true);
        z.add("META-INF/manifest.xml", format!("{XMLHEAD}<odf:manifest xmlns:odf=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"/>").as_bytes(), true);
        if let Some(p) = self.d.streams.get("PrvText") {
            let mut w: Vec<u16> = p.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            let mut s = u16s_to_string(&w);
            if p.len() % 2 == 1 {
                s.push('\u{FFFD}');
            }
            w.clear();
            z.add("Preview/PrvText.txt", s.as_bytes(), true);
        }
        if let Some(p) = self.d.streams.get("PrvImage") {
            if p.starts_with(b"\x89PNG") {
                z.add("Preview/PrvImage.png", p, true);
            }
        }
        std::fs::write(out, z.finish()).map_err(|e| format!("저장 실패: {e}"))?;
        Ok(self.warnings)
    }
}

#[derive(Default)]
struct Zip {
    buf: Vec<u8>,
    central: Vec<u8>,
    count: u16,
}

impl Zip {
    fn add(&mut self, name: &str, data: &[u8], deflate: bool) {
        let crc = crc32fast::hash(data);
        let comp = if deflate { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.to_vec() };
        let method: u16 = if deflate { 8 } else { 0 };
        let off = self.buf.len() as u32;
        let nb = name.as_bytes();
        let flag: u16 = if name.is_ascii() { 0 } else { 0x800 };
        let mut h = Vec::new();
        h.extend_from_slice(&0x04034b50u32.to_le_bytes());
        h.extend_from_slice(&20u16.to_le_bytes());
        h.extend_from_slice(&flag.to_le_bytes());
        h.extend_from_slice(&method.to_le_bytes());
        h.extend_from_slice(&0u16.to_le_bytes());
        h.extend_from_slice(&0x21u16.to_le_bytes());
        h.extend_from_slice(&crc.to_le_bytes());
        h.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        h.extend_from_slice(&(data.len() as u32).to_le_bytes());
        h.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        h.extend_from_slice(&0u16.to_le_bytes());
        self.buf.extend_from_slice(&h);
        self.buf.extend_from_slice(nb);
        self.buf.extend_from_slice(&comp);
        let c = &mut self.central;
        c.extend_from_slice(&0x02014b50u32.to_le_bytes());
        c.extend_from_slice(&20u16.to_le_bytes());
        c.extend_from_slice(&20u16.to_le_bytes());
        c.extend_from_slice(&flag.to_le_bytes());
        c.extend_from_slice(&method.to_le_bytes());
        c.extend_from_slice(&0u16.to_le_bytes());
        c.extend_from_slice(&0x21u16.to_le_bytes());
        c.extend_from_slice(&crc.to_le_bytes());
        c.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        c.extend_from_slice(&(data.len() as u32).to_le_bytes());
        c.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        c.extend_from_slice(&[0u8; 8]);
        c.extend_from_slice(&0u32.to_le_bytes());
        c.extend_from_slice(&off.to_le_bytes());
        c.extend_from_slice(nb);
        self.count += 1;
    }

    fn finish(mut self) -> Vec<u8> {
        let cd_off = self.buf.len() as u32;
        let cd_len = self.central.len() as u32;
        self.buf.extend_from_slice(&self.central);
        self.buf.extend_from_slice(&0x06054b50u32.to_le_bytes());
        self.buf.extend_from_slice(&[0u8; 4]);
        self.buf.extend_from_slice(&self.count.to_le_bytes());
        self.buf.extend_from_slice(&self.count.to_le_bytes());
        self.buf.extend_from_slice(&cd_len.to_le_bytes());
        self.buf.extend_from_slice(&cd_off.to_le_bytes());
        self.buf.extend_from_slice(&0u16.to_le_bytes());
        self.buf
    }
}
