use crate::conv::Conv;
use crate::rec::*;
use crate::xml::*;

fn group(name: &str, items: Vec<String>) -> String {
    if items.is_empty() {
        return String::new();
    }
    format!("<hh:{name} itemCnt=\"{}\">{}</hh:{name}>", items.len(), items.concat())
}

fn font(k: usize, f: &Face) -> String {
    let mut s = String::new();
    tag(&mut s, "hh:font").a("id", k).a("face", &f.name).a("type", get(FONT_TYPE, (f.attr & 3) as i64, "TTF")).a("isEmbedded", 0).gt();
    if f.attr & 0x80 != 0 {
        tag(&mut s, "hh:substFont")
            .a("face", f.alt_name.as_deref().unwrap_or(""))
            .a("type", get(FONT_TYPE, f.alt_type.unwrap_or(1) as i64, "TTF"))
            .a("isEmbedded", 0)
            .a("binaryItemIDRef", "")
            .end();
    }
    if f.attr & 0x40 != 0 {
        let ti = f.type_info.as_ref().unwrap();
        tag(&mut s, "hh:typeInfo")
            .a("familyType", get(FCAT, ti[0] as i64, "FCAT_UNKNOWN"))
            .a("weight", ti[2])
            .a("proportion", ti[3])
            .a("contrast", ti[4])
            .a("strokeVariation", ti[5])
            .a("armStyle", ti[6])
            .a("letterform", ti[7])
            .a("midline", ti[8])
            .a("xHeight", ti[9])
            .end();
    }
    s + "</hh:font>"
}

impl Conv {
    pub fn fill(&self, f: &Fill) -> R<String> {
        let t = f.typ;
        if t == 0 {
            return Ok(String::new());
        }
        let mut s = String::from("<hc:fillBrush>");
        let mut al = f.alphas.iter().copied();
        if t & 1 != 0 {
            let a = al.next().unwrap_or(0);
            let hs = f.pat_type;
            tag(&mut s, "hc:winBrush")
                .a("faceColor", color(f.bg_color, true))
                .a("hatchColor", color(f.pat_color, true))
                .o("hatchStyle", if hs >= 0 { get_opt(HATCH, hs as i64) } else { None })
                .a("alpha", a)
                .end();
        }
        if t & 4 != 0 {
            let a = al.next().unwrap_or(0);
            tag(&mut s, "hc:gradation")
                .a("type", get(GRAD, f.grad_type as i64, "LINEAR"))
                .a("angle", f.grad[0])
                .a("centerX", f.grad[1])
                .a("centerY", f.grad[2])
                .a("step", f.grad[3])
                .a("colorNum", f.grad[4])
                .a("stepCenter", f.extra.first().map(|&b| b as i64).unwrap_or(50))
                .a("alpha", a)
                .gt();
            for &c in &f.grad_colors {
                s.push_str(&format!("<hc:color value=\"{}\"/>", color(c, false)));
            }
            s.push_str("</hc:gradation>");
        }
        if t & 2 != 0 {
            let a = al.next().unwrap_or(0);
            if f.img_info.len() != 5 {
                return Err("img_info 길이가 5가 아님".into());
            }
            let ii = &f.img_info;
            let (contrast, bright, effect) = (ii[0] as i8, ii[1] as i8, ii[2]);
            let bid = u16::from_le_bytes([ii[3], ii[4]]);
            s.push_str(&format!("<hc:imgBrush mode=\"{}\">", get(IMG_MODE, f.img_type as i64, "TOTAL")));
            tag(&mut s, "hc:img")
                .a("binaryItemIDRef", format!("image{bid}"))
                .a("bright", bright)
                .a("contrast", contrast)
                .a("effect", get(IMG_EFFECT, effect as i64, "REAL_PIC"))
                .a("alpha", a)
                .end();
            s.push_str("</hc:imgBrush>");
        }
        Ok(s + "</hc:fillBrush>")
    }

    fn border_fill(&self, k: usize, b: &BorderFill) -> R<String> {
        let a = b.attr as i64;
        let mut s = String::new();
        tag(&mut s, "hh:borderFill")
            .a("id", k)
            .a("threeD", a & 1)
            .a("shadow", a >> 1 & 1)
            .a("centerLine", if a >> 13 & 1 != 0 { "VERTICAL" } else { "NONE" })
            .a("breakCellSeparateLine", 0)
            .gt();
        tag(&mut s, "hh:slash").a("type", get(SLASH, a >> 2 & 7, "NONE")).a("Crooked", a >> 8 & 3).a("isCounter", a >> 11 & 1).end();
        tag(&mut s, "hh:backSlash").a("type", get(SLASH, a >> 5 & 7, "NONE")).a("Crooked", a >> 10 & 1).a("isCounter", a >> 12 & 1).end();
        for (side, &(t, w, c)) in ["left", "right", "top", "bottom"].iter().zip(&b.sides) {
            tag(&mut s, &format!("hh:{side}Border")).a("type", get(BORDER, t as i64, "NONE")).a("width", width(w as i64)).a("color", color(c, true)).end();
        }
        if b.diag.0 != 0 {
            tag(&mut s, "hh:diagonal").a("type", get(BORDER, b.diag.0 as i64, "NONE")).a("width", width(b.diag.1 as i64)).a("color", color(b.diag.2, true)).end();
        }
        Ok(s + &self.fill(&b.fill)? + "</hh:borderFill>")
    }

    fn char_pr(k: usize, c: &CharShape) -> String {
        let a = c.attr as i64;
        let mut s = String::new();
        tag(&mut s, "hh:charPr")
            .a("id", k)
            .a("height", c.base_size)
            .a("textColor", color(c.text_color, true))
            .a("shadeColor", color(c.shade_color, true))
            .a("useFontSpace", a >> 25 & 1)
            .a("useKerning", a >> 30 & 1)
            .a("symMark", get(SYMMARK, a >> 21 & 15, "NONE"))
            .a("borderFillIDRef", c.border_fill_id.unwrap_or(0))
            .gt();
        let rows: [(&str, Vec<i64>); 5] = [
            ("fontRef", c.face_ids.iter().map(|&v| v as i64).collect()),
            ("ratio", c.ratios.iter().map(|&v| v as i64).collect()),
            ("spacing", c.spacings.iter().map(|&v| v as i64).collect()),
            ("relSz", c.rel_sizes.iter().map(|&v| v as i64).collect()),
            ("offset", c.offsets.iter().map(|&v| v as i64).collect()),
        ];
        for (name, vals) in rows.iter() {
            let mut t = tag(&mut s, &format!("hh:{name}"));
            for (la, v) in LANG_ATTR.iter().zip(vals) {
                t.a(la, v);
            }
            t.end();
        }
        if a & 1 != 0 {
            s.push_str("<hh:italic/>");
        }
        if a & 2 != 0 {
            s.push_str("<hh:bold/>");
        }
        let (mut ut, us) = (a >> 2 & 3, a >> 4 & 15);
        let strike = a >> 18 & 7;
        if strike != 0 && ut == 2 {
            ut = 0;
        }
        tag(&mut s, "hh:underline")
            .a("type", get(UNDERLINE, ut, "NONE"))
            .a("shape", if ut != 0 { get(SHAPE, us, "SOLID") } else { "SOLID" })
            .a("color", color(c.underline_color, true))
            .end();
        tag(&mut s, "hh:strikeout")
            .a("shape", if strike != 0 { get(SHAPE, a >> 26 & 15, "SOLID") } else { "NONE" })
            .a("color", color(c.strike_color.unwrap_or(0), true))
            .end();
        s.push_str(&format!("<hh:outline type=\"{}\"/>", get(OUTLINE, a >> 8 & 7, "NONE")));
        tag(&mut s, "hh:shadow")
            .a("type", get(SHADOW, a >> 11 & 3, "NONE"))
            .a("color", color(c.shadow_color, true))
            .a("offsetX", c.shadow_x)
            .a("offsetY", c.shadow_y)
            .end();
        for (bit, name) in [(13, "emboss"), (14, "engrave"), (15, "supscript"), (16, "subscript")] {
            if a >> bit & 1 != 0 {
                s.push_str(&format!("<hh:{name}/>"));
            }
        }
        s + "</hh:charPr>"
    }

    fn tab_pr(k: usize, t: &TabDef) -> String {
        let mut s = String::new();
        tag(&mut s, "hh:tabPr").a("id", k).a("autoTabLeft", t.attr & 1).a("autoTabRight", t.attr >> 1 & 1);
        if t.tabs.is_empty() {
            return s + "/>";
        }
        s.push('>');
        for &(p, ty, ld) in &t.tabs {
            let (ty, ld) = (get(TAB_TYPE, ty as i64, "LEFT"), get(BORDER, ld as i64, "NONE"));
            s.push_str(CASE_UNIT);
            tag(&mut s, "hh:tabItem").a("pos", (p as i64).div_euclid(2)).a("type", ty).a("leader", ld).a("unit", "HWPUNIT").end();
            s.push_str("</hp:case><hp:default>");
            tag(&mut s, "hh:tabItem").a("pos", p).a("type", ty).a("leader", ld).end();
            s.push_str("</hp:default></hp:switch>");
        }
        s + "</hh:tabPr>"
    }

    fn para_head(level: usize, h: &Head, fmt: &str, start: Option<i64>) -> String {
        let (a, wadj, toff, cp) = (h.0 as i64, h.1, h.2, h.3);
        let mut s = String::new();
        tag(&mut s, "hh:paraHead")
            .o("start", start)
            .a("level", level)
            .a("align", get(HEAD_ALIGN, a & 3, "LEFT"))
            .a("useInstWidth", a >> 2 & 1)
            .a("autoIndent", a >> 3 & 1)
            .a("widthAdjust", wadj)
            .a("textOffsetType", if a >> 4 & 1 != 0 { "HWPUNIT" } else { "PERCENT" })
            .a("textOffset", toff)
            .a("numFormat", get(NUMFMT, a >> 5 & 0xFF, "DIGIT"))
            .a("charPrIDRef", cp)
            .a("checkable", a >> 5 & 1)
            .gt();
        s + &text(fmt) + "</hh:paraHead>"
    }

    fn numbering(k: usize, n: &Numbering) -> String {
        let mut starts: Vec<i64> = n.level_starts.clone().map(|v| v.into_iter().map(|x| x as i64).collect()).unwrap_or(vec![1; 7]);
        starts.extend(n.ext_starts.clone().map(|v| v.into_iter().map(|x| x as i64).collect()).unwrap_or(vec![1; 3]));
        let mut s = format!("<hh:numbering id=\"{k}\" start=\"{}\">", n.start);
        for (i, (h, f)) in n.levels.iter().enumerate() {
            s += &Self::para_head(i + 1, h, f, Some(*starts.get(i).unwrap_or(&1)));
        }
        s + "</hh:numbering>"
    }

    fn bullet(k: usize, b: &Bullet) -> String {
        let mut s = String::new();
        tag(&mut s, "hh:bullet").a("id", k).a("char", ch(b.ch)).a("useImage", if b.image_id != 0 { 1 } else { 0 }).gt();
        s + &Self::para_head(0, &b.head, "", None) + "</hh:bullet>"
    }

    fn para_pr(k: usize, p: &ParaShape) -> String {
        let a1 = p.attr1 as i64;
        let a2 = p.attr2.unwrap_or(0) as i64;
        let mut lb = [0u8; 4];
        for (i, b) in p.rest.iter().take(4).enumerate() {
            lb[i] = *b;
        }
        let lv0 = u32::from_le_bytes(lb) as i64;
        let level = if lv0 != 0 { lv0 } else { a1 >> 25 & 7 };
        let mut s = String::new();
        tag(&mut s, "hh:paraPr")
            .a("id", k)
            .a("tabPrIDRef", p.tab_def_id)
            .a("condense", a1 >> 9 & 0x7F)
            .a("fontLineHeight", a1 >> 22 & 1)
            .a("snapToGrid", a1 >> 8 & 1)
            .a("suppressLineNumbers", 0)
            .a("checked", 0)
            .a("textDir", get(TEXT_DIR, a2 >> 2 & 3, "LTR"))
            .gt();
        tag(&mut s, "hh:align").a("horizontal", get(ALIGN_H, a1 >> 2 & 7, "JUSTIFY")).a("vertical", get(ALIGN_V, a1 >> 20 & 3, "BASELINE")).end();
        let mut heading = String::new();
        tag(&mut heading, "hh:heading").a("type", get(HEADING, a1 >> 23 & 3, "NONE")).a("idRef", p.numbering_id).a("level", level).end();
        if level > 6 {
            s += CASE_PARA;
            s += &heading;
            s += r#"</hp:case><hp:default><hh:heading type="NONE" idRef="0" level="0"/></hp:default></hp:switch>"#;
        } else {
            s += &heading;
        }
        tag(&mut s, "hh:breakSetting")
            .a("breakLatinWord", get(BREAK_LATIN, a1 >> 5 & 3, "KEEP_WORD"))
            .a("breakNonLatinWord", get(BREAK_NONLATIN, a1 >> 7 & 1, "KEEP_WORD"))
            .a("widowOrphan", a1 >> 16 & 1)
            .a("keepWithNext", a1 >> 17 & 1)
            .a("keepLines", a1 >> 18 & 1)
            .a("pageBreakBefore", a1 >> 19 & 1)
            .a("lineWrap", get(LINE_WRAP, a2 & 3, "BREAK"))
            .end();
        tag(&mut s, "hh:autoSpacing").a("eAsianEng", a2 >> 4 & 1).a("eAsianNum", a2 >> 5 & 1).end();
        let lst = (p.attr3.map(|v| v as i64).unwrap_or(a1 & 3)) & 0x1F;
        let ls: i64 = p.line_spacing.map(|v| v as i64).unwrap_or(p.line_spacing_old as i64);
        let vals = [("intent", p.indent), ("left", p.left), ("right", p.right), ("prev", p.prev), ("next", p.next)];
        let margin = |div: i64| -> String {
            let mut m = String::from("<hh:margin>");
            for (n, v) in vals {
                let v = v as i64;
                let mut t = tag(&mut m, &format!("hc:{n}"));
                if div == 1 {
                    t.a("value", v).a("unit", "HWPUNIT");
                } else if v & 1 != 0 {
                    t.a("value", (v - 1).div_euclid(2)).a("unit", "CHAR");
                } else {
                    t.a("value", v.div_euclid(2)).a("unit", "HWPUNIT");
                }
                t.end();
            }
            m += "</hh:margin>";
            tag(&mut m, "hh:lineSpacing")
                .a("type", get(LINE_SPACING, lst, "PERCENT"))
                .a("value", if lst == 0 { ls } else { ls.div_euclid(div) })
                .a("unit", "HWPUNIT")
                .end();
            m
        };
        s += CASE_UNIT;
        s += &margin(2);
        s += "</hp:case><hp:default>";
        s += &margin(1);
        s += "</hp:default></hp:switch>";
        tag(&mut s, "hh:border")
            .a("borderFillIDRef", p.border_fill_id)
            .a("offsetLeft", p.border[0])
            .a("offsetRight", p.border[1])
            .a("offsetTop", p.border[2])
            .a("offsetBottom", p.border[3])
            .a("connect", a1 >> 28 & 1)
            .a("ignoreMargin", a1 >> 29 & 1)
            .end();
        s + "</hh:paraPr>"
    }

    fn style(k: usize, x: &Style) -> String {
        let mut s = String::new();
        tag(&mut s, "hh:style")
            .a("id", k)
            .a("type", get(STYLE_TYPE, (x.attr & 7) as i64, "PARA"))
            .a("name", &x.name)
            .a("engName", &x.eng_name)
            .a("paraPrIDRef", x.para_shape_id)
            .a("charPrIDRef", x.char_shape_id)
            .a("nextStyleIDRef", x.next_id)
            .a("langID", x.lang)
            .a("lockForm", x.attr >> 2 & 1)
            .end();
        s
    }

    fn memo_pr(k: usize, m: &MemoShape) -> String {
        let mut s = String::new();
        tag(&mut s, "hh:memoPr")
            .a("id", k)
            .a("width", m.width)
            .a("lineWidth", m.line_width)
            .a("lineType", get(BORDER, m.line_type as i64, "SOLID"))
            .a("lineColor", color(m.line_color, true))
            .a("fillColor", color(m.fill_color, true))
            .a("activeColor", color(m.active_color, true))
            .a("memoType", "NOMAL")
            .end();
        s
    }

    pub fn header(&self) -> R<String> {
        let dp = self.doc_props()?;
        let mut o = String::from(XMLHEAD);
        o += &format!("<hh:head {NSDECL} version=\"1.5\" secCnt=\"{}\">", dp.sections);
        tag(&mut o, "hh:beginNum")
            .a("page", dp.start[0])
            .a("footnote", dp.start[1])
            .a("endnote", dp.start[2])
            .a("pic", dp.start[3])
            .a("tbl", dp.start[4])
            .a("equation", dp.start[5])
            .end();
        o += "<hh:refList>";
        let faces: Vec<&Face> = self.all(|x| if let X::Face(f) = x { Some(f) } else { None });
        let counts = self.counts()?;
        o += "<hh:fontfaces itemCnt=\"7\">";
        let mut i = 0;
        for (li, lang) in LANGS.iter().enumerate() {
            let n = *counts.get(1 + li).ok_or("IdMappings가 짧음")?;
            o += &format!("<hh:fontface lang=\"{lang}\" fontCnt=\"{n}\">");
            for k in 0..n.max(0) as usize {
                o += &font(k, faces.get(i).ok_or("글꼴 레코드가 모자람")?);
                i += 1;
            }
            o += "</hh:fontface>";
        }
        o += "</hh:fontfaces>";
        let bfs = self.all(|x| if let X::BorderFill(b) = x { Some(b) } else { None });
        let mut items = Vec::new();
        for (k, b) in bfs.iter().enumerate() {
            items.push(self.border_fill(k + 1, b)?);
        }
        o += &group("borderFills", items);
        o += &group("charProperties", self.all(|x| if let X::CharShape(c) = x { Some(c) } else { None }).iter().enumerate().map(|(k, c)| Self::char_pr(k, c)).collect());
        o += &group("tabProperties", self.all(|x| if let X::TabDef(c) = x { Some(c) } else { None }).iter().enumerate().map(|(k, c)| Self::tab_pr(k, c)).collect());
        o += &group("numberings", self.all(|x| if let X::Numbering(c) = x { Some(c) } else { None }).iter().enumerate().map(|(k, c)| Self::numbering(k + 1, c)).collect());
        o += &group("bullets", self.all(|x| if let X::Bullet(c) = x { Some(c) } else { None }).iter().enumerate().map(|(k, c)| Self::bullet(k + 1, c)).collect());
        o += &group("paraProperties", self.all(|x| if let X::ParaShape(c) = x { Some(c) } else { None }).iter().enumerate().map(|(k, c)| Self::para_pr(k, c)).collect());
        o += &group("styles", self.all(|x| if let X::Style(c) = x { Some(c) } else { None }).iter().enumerate().map(|(k, c)| Self::style(k, c)).collect());
        o += &group("memoProperties", self.all(|x| if let X::MemoShape(c) = x { Some(c) } else { None }).iter().enumerate().map(|(k, c)| Self::memo_pr(k + 1, c)).collect());
        o += "</hh:refList>";
        let target = self.di.iter().find(|r| r.0 == 30).map(|r| if let X::Target(t) = r.3 { t } else { 0 }).unwrap_or(0);
        let tgt = match target {
            1 => "HWP200X",
            2 => "MS_WORD",
            _ => "HWP201X",
        };
        o += &format!("<hh:compatibleDocument targetProgram=\"{tgt}\"><hh:layoutCompatibility/></hh:compatibleDocument>");
        o += r#"<hh:docOption><hh:linkinfo path="" pageInherit="0" footnoteInherit="0"/></hh:docOption>"#;
        let flags = match self.di.iter().find(|r| r.0 == 32) {
            Some((_, _, _, X::Values(v))) => *v.first().ok_or("TRACK_CHANGE 값이 비었음")? as i64,
            _ => 56,
        };
        o += &format!("<hh:trackchageConfig flags=\"{flags}\"/></hh:head>");
        Ok(o)
    }
}
