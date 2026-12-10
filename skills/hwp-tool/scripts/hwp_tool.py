# -*- coding: utf-8 -*-
import argparse, html, io, json, os, re, shutil, struct, sys, time, zipfile


class Table(list):
    def __init__(self, rows, cells=()):
        super().__init__(rows)
        self.cells = list(cells)

    @property
    def rich(self):
        return len(self.cells) <= MAX_CELLS and any(
            rs > 1 or cs > 1 or any(b[0] == "table" for b in inner) for _, _, rs, cs, inner in self.cells)

    def spans(self):
        return [[r, c, rs, cs] for r, c, rs, cs, _ in self.cells if rs > 1 or cs > 1]


def table_html(t):
    def blocks_html(blocks):
        parts = []
        for k, v in blocks:
            if k == "p":
                if v.strip():
                    parts.append(html.escape(v.strip(), quote=False).replace("\n", "<br>"))
            else:
                parts.append(table_html(v))
        return "<br>".join(parts)
    if not isinstance(t, Table) or not t.cells:
        t = Table(t, [(r, c, 1, 1, [("p", v)]) for r, row in enumerate(t) for c, v in enumerate(row)])
    out = ["<table>"]
    by_row = {}
    for r, c, rs, cs, inner in sorted(t.cells, key=lambda x: (x[0], x[1])):
        by_row.setdefault(r, []).append(
            "<td" + (f' rowspan="{rs}"' if rs > 1 else "") + (f' colspan="{cs}"' if cs > 1 else "") + f">{blocks_html(inner)}</td>")
    for r in sorted(by_row):
        out.append("<tr>" + "".join(by_row[r]) + "</tr>")
    out.append("</table>")
    return "\n".join(out)


def to_markdown(blocks):
    out = []
    for kind, value in blocks:
        if kind in ("p", "md"):
            out.append(value)
        elif kind in ("header", "footer"):
            out += ["", f"> {value[0]}: {value[1]}", ""]
        elif kind == "note":
            out += ["", f"[^{value[0]}]: {value[1]}"]
        elif isinstance(value, Table) and value.rich:
            out += ["", table_html(value), ""]
        else:
            rows = [r for r in value if any(c.strip() for c in r)]
            if not rows:
                continue
            width = max(len(r) for r in rows)
            esc = lambda c: c.replace("|", "\\|").replace("\n", "<br>").strip()
            lines = ["| " + " | ".join(esc(c) for c in r + [""] * (width - len(r))) + " |" for r in rows]
            lines.insert(1, "|" + "---|" * width)
            out.append("")
            out += lines
            out.append("")
    text = "\n".join(out)
    return re.sub(r"\n{3,}", "\n\n", text).strip() + "\n"


def to_text(blocks):
    out = []
    for kind, value in blocks:
        if kind == "p":
            out.append(value)
        elif kind in ("header", "footer"):
            out.append(f"{value[0]}: {value[1]}")
        elif kind == "note":
            out.append(f"[^{value[0]}]: {value[1]}")
        elif kind == "md":
            out.append(re.sub(r"<[^>]+>", "", re.sub(r"<br\s*/?>", " ", re.sub(r"</t[dh]>", "\t", value))))
        else:
            out += ["\t".join(c.replace("\n", " ") for c in r) for r in value]
    return "\n".join(out).strip() + "\n"


MAX_CELLS = 100_000


def grid(cells, rows, cols):
    if not (rows and cols) and cells:
        rows = max([rows] + [r + 1 for r, *_ in cells])
        cols = max([cols] + [c + 1 for _, c, *_ in cells])
    if rows * cols > MAX_CELLS:
        print(f"경고: 표 크기 {rows}×{cols}가 상한 {MAX_CELLS:,}칸을 넘어 칸 배치 없이 글만 넣음", file=sys.stderr)
        return [[t] for *_, t in cells]
    g = [[""] * cols for _ in range(rows)]
    for r, c, rs, cs, t in cells:
        if r < rows and c < cols:
            g[r][c] = t
    return g


TAG = 0x10
PARA_HEADER, PARA_TEXT, CTRL_HEADER, LIST_HEADER, TABLE = TAG + 50, TAG + 51, TAG + 55, TAG + 56, TAG + 61
WIDE = {1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23}


def hwp5_records(buf):
    out, i = [], 0
    while i + 4 <= len(buf):
        h, = struct.unpack_from("<I", buf, i); i += 4
        tag, level, size = h & 0x3FF, (h >> 10) & 0x3FF, h >> 20
        if size == 0xFFF:
            if i + 4 > len(buf): break
            size, = struct.unpack_from("<I", buf, i); i += 4
        if i + size > len(buf): break
        out.append((tag, level, buf[i:i + size]))
        i += size
    return out


def hwp5_text(data):
    out, i = bytearray(), 0
    while i + 1 < len(data):
        c, = struct.unpack_from("<H", data, i)
        if c >= 32:
            out += data[i:i + 2]; i += 2
        elif c in WIDE:
            if c == 9: out += "\t".encode("utf-16le")
            i += 16
        else:
            if c == 10: out += "\n".encode("utf-16le")
            elif c in (24,): out += "-".encode("utf-16le")
            elif c in (30, 31): out += " ".encode("utf-16le")
            i += 2
    return out.decode("utf-16le", "replace").rstrip("\r\n")


def cell_text(blocks):
    parts = []
    for kind, value in blocks:
        if kind == "p":
            if value.strip(): parts.append(value)
        else:
            parts += [" / ".join(c for c in r if c.strip()) for r in value]
    return "\n".join(parts)


def read_hwp5(path):
    import olefile
    if not olefile.isOleFile(path):
        raise ValueError("HWP 5 형식이 아님")
    ole = olefile.OleFileIO(path)
    try:
        fh = ole.openstream("FileHeader").read()
        if not fh.startswith(b"HWP Document File"):
            raise ValueError("HWP 5 형식이 아님")
        flags, = struct.unpack_from("<I", fh, 36)
        info = {"형식": "HWP " + ".".join(str(b) for b in fh[32:36][::-1]), "압축": bool(flags & 1),
                "암호": bool(flags & 2), "배포용": bool(flags & 4)}
        if info["암호"]:
            raise PermissionError("암호가 걸린 문서")
        if info["배포용"]:
            raise PermissionError("배포용 문서(본문 암호화) — 한컴으로만 열 수 있음")
    finally:
        ole.close()
    import hwp5_to_hwpx
    from lxml import etree
    conv = hwp5_to_hwpx.Conv(path)
    ctx = Heads(etree.fromstring(conv.header().encode("utf-8")))
    blocks, n = [], 0
    for xml in conv.sections_xml():
        n += 1
        for p in etree.fromstring(xml.encode("utf-8")).findall(f"{HP}p"):
            blocks += hwpx_para(p, ctx)
    info.update(구역=n)
    return ctx.wrap(blocks), info


HP = "{http://www.hancom.co.kr/hwpml/2011/paragraph}"


def read_hwpx(path):
    from lxml import etree
    with zipfile.ZipFile(path) as z:
        names = sorted((n for n in z.namelist() if re.match(r"Contents/section\d+\.xml$", n)),
                       key=lambda n: int(re.search(r"(\d+)", n).group(1)))
        if not names:
            raise ValueError("HWPX 형식이 아님(Contents/section*.xml 없음)")
        ctx = Heads(etree.fromstring(z.read("Contents/header.xml")) if "Contents/header.xml" in z.namelist() else None)
        blocks = []
        for n in names:
            root = etree.fromstring(z.read(n))
            for p in root.findall(f"{HP}p"):
                blocks += hwpx_para(p, ctx)
    return ctx.wrap(blocks), {"형식": "HWPX", "구역": len(names)}


def _local(el):
    return el.tag.split("}")[-1] if isinstance(el.tag, str) else ""


def _roman(n):
    out = ""
    for v, s in ((1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"),
                 (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")):
        while n >= v:
            out, n = out + s, n - v
    return out


def _circled_digit(n):
    if 1 <= n <= 20:
        return chr(0x2460 + n - 1)
    if 21 <= n <= 35:
        return chr(0x3251 + n - 21)
    if 36 <= n <= 50:
        return chr(0x32B1 + n - 36)
    return str(n)


def _cycle(chars):
    return lambda n: chars[(n - 1) % len(chars)] if n >= 1 else str(n)


NUM_FORMATS = {
    "DIGIT": str, "CIRCLED_DIGIT": _circled_digit,
    "ROMAN_CAPITAL": _roman, "ROMAN_SMALL": lambda n: _roman(n).lower(),
    "LATIN_CAPITAL": _cycle("ABCDEFGHIJKLMNOPQRSTUVWXYZ"), "LATIN_SMALL": _cycle("abcdefghijklmnopqrstuvwxyz"),
    "CIRCLED_LATIN_CAPITAL": _cycle("".join(chr(0x24B6 + i) for i in range(26))),
    "CIRCLED_LATIN_SMALL": _cycle("".join(chr(0x24D0 + i) for i in range(26))),
    "HANGUL_SYLLABLE": _cycle("가나다라마바사아자차카타파하"),
    "CIRCLED_HANGUL_SYLLABLE": _cycle("".join(chr(0x326E + i) for i in range(14))),
    "HANGUL_JAMO": _cycle("ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ"),
    "CIRCLED_HANGUL_JAMO": _cycle("".join(chr(0x3260 + i) for i in range(14))),
    "HANGUL_PHONETIC": _cycle("일이삼사오육칠팔구십"),
    "IDEOGRAPH": _cycle("一二三四五六七八九十"),
    "CIRCLED_IDEOGRAPH": _cycle("".join(chr(0x3280 + i) for i in range(10))),
}
PAGE_TYPES = {"EVEN": "짝수 쪽", "ODD": "홀수 쪽"}
BULLET_PUA = {0xF06C: "●", 0xF06E: "■", 0xF075: "◆", 0xF0A7: "▪", 0xF0B7: "•", 0xF0D8: "➢", 0xF0FC: "✓"}


def bullet_char(c):
    return "".join(BULLET_PUA.get(ord(x), "•") if 0xE000 <= ord(x) <= 0xF8FF else x for x in c)


class Heads:
    def __init__(self, header=None):
        self.para, self.numbering, self.bullet = {}, {}, {}
        self.count = {}
        self.outline = None
        self.note_fmt = {}
        self.notes = {"footNote": 0, "endNote": 0}
        self.top, self.bottom, self.foot, self.end = [], [], [], []
        if header is None:
            return
        for el in header.iter():
            name = _local(el)
            if name == "paraPr":
                h = next((x for x in el.iter() if _local(x) == "heading"), None)
                if h is not None and h.get("type", "NONE") != "NONE":
                    self.para[el.get("id")] = (h.get("type"), h.get("idRef", "0"), int(h.get("level", 0)))
            elif name == "numbering":
                self.numbering[el.get("id")] = {
                    int(x.get("level", 1)): (int(x.get("start", 1)), x.get("numFormat", "DIGIT"), x.text or "")
                    for x in el if _local(x) == "paraHead"}
            elif name == "bullet":
                self.bullet[el.get("id")] = el.get("char", "")

    def section(self, sec):
        self.outline = sec.get("outlineShapeIDRef")
        for el in sec:
            name = _local(el)
            if name in ("footNotePr", "endNotePr"):
                f = next((x for x in el if _local(x) == "autoNumFormat"), None)
                if f is not None:
                    self.note_fmt[name[:-2]] = (f.get("type", "DIGIT"), f.get("prefixChar", ""), f.get("suffixChar", ""))

    def prefix(self, p):
        head = self.para.get(p.get("paraPrIDRef"))
        if not head:
            return ""
        kind, ref, level = head
        if kind == "BULLET":
            char = bullet_char(self.bullet.get(ref, ""))
            return char + " " if char else ""
        if kind == "OUTLINE":
            ref = self.outline
        levels = self.numbering.get(ref)
        if not levels or level + 1 not in levels:
            return ""
        count = self.count.setdefault(ref, {})
        n = level + 1
        count[n] = count[n] + 1 if n in count else levels[n][0]
        for deeper in [k for k in count if k > n]:
            del count[deeper]
        text = levels[n][2]
        for k in sorted(levels, reverse=True):
            if f"^{k}" in text:
                value = count.get(k, levels[k][0])
                text = text.replace(f"^{k}", NUM_FORMATS.get(levels[k][1], str)(value))
        return text + " " if text else ""

    def furniture(self, el, text):
        done = False
        for x in el:
            name = _local(x)
            if name not in ("header", "footer", "footNote", "endNote"):
                continue
            done = True
            saved, self.count = self.count, {}
            body = []
            for sub in (s for s in x if _local(s) == "subList"):
                for q in sub.findall(f"{HP}p"):
                    body += hwpx_para(q, self)
            self.count = saved
            words = " ".join(v.strip() if k == "p" else to_text([(k, v)]).strip() for k, v in body
                             if k != "p" or v.strip())
            if name in ("header", "footer"):
                label = ("머리말" if name == "header" else "꼬리말")
                kind = PAGE_TYPES.get(x.get("applyPageType", "BOTH"))
                item = (label + (f"({kind})" if kind else ""), words)
                place = self.top if name == "header" else self.bottom
                if words and item not in place:
                    place.append(item)
            else:
                self.notes[name] += 1
                num = x.get("number")
                n = int(num) if num and num.isdigit() else self.notes[name]
                key = str(n) if name == "footNote" else f"미주{n}"
                text.append(f"[^{key}]")
                (self.foot if name == "footNote" else self.end).append((key, words))
        return done

    def wrap(self, blocks):
        return ([("header", h) for h in self.top] + blocks + [("footer", f) for f in self.bottom]
                + [("note", n) for n in self.foot + self.end])


def hwpx_para(p, ctx=None):
    ctx = ctx if ctx is not None else Heads()
    text, extra = [ctx.prefix(p)], []
    for run in p.iter(f"{HP}run"):
        if run.getparent() is not p:
            continue
        for el in run:
            if el.tag == f"{HP}t":
                text.append(hwpx_t(el))
            elif el.tag == f"{HP}tbl":
                extra += hwpx_table(el, ctx)
            elif el.tag == f"{HP}dutmal":
                text.append(f"{el.findtext(f'{HP}mainText', '')}({el.findtext(f'{HP}subText', '')})")
            elif el.tag == f"{HP}compose":
                text.append(el.get("composeText", ""))
            elif el.tag == f"{HP}secPr":
                ctx.section(el)
            elif el.tag == f"{HP}ctrl" and ctx.furniture(el, text):
                pass
            else:
                for sub in el.iter(f"{HP}subList"):
                    for q in sub.findall(f"{HP}p"):
                        extra += [b for b in hwpx_para(q, ctx) if b[0] == "p" and b[1].strip()]
                    break
    return [("p", "".join(text))] + extra


def hwpx_t(t):
    s = t.text or ""
    for ch in t:
        name = ch.tag.split("}")[-1]
        s += {"tab": "\t", "lineBreak": "\n", "nbSpace": " ", "fwSpace": " "}.get(name, "")
        s += ch.tail or ""
    return s


def hwpx_table(tbl, ctx=None):
    rows, cols = int(tbl.get("rowCnt", 0)), int(tbl.get("colCnt", 0))
    cells = []
    for tc in tbl.iter(f"{HP}tc"):
        if tc.getparent().getparent() is not tbl:
            continue
        addr, span = tc.find(f"{HP}cellAddr"), tc.find(f"{HP}cellSpan")
        r = int(addr.get("rowAddr", 0)) if addr is not None else 0
        c = int(addr.get("colAddr", 0)) if addr is not None else 0
        rs = int(span.get("rowSpan", 1)) if span is not None else 1
        cs = int(span.get("colSpan", 1)) if span is not None else 1
        inner = []
        sub = tc.find(f"{HP}subList")
        for q in (sub.findall(f"{HP}p") if sub is not None else []):
            inner += hwpx_para(q, ctx)
        cells.append((r, c, rs, cs, inner))
    if len(cells) == 1:
        table = [b for b in cells[0][4] if b[0] != "p" or b[1].strip()]
    else:
        table = [("table", Table(grid([(r, c, rs, cs, cell_text(i)) for r, c, rs, cs, i in cells], rows, cols), cells))]
    cap = tbl.find(f"{HP}caption")
    if cap is None:
        return table
    sub = cap.find(f"{HP}subList")
    inner = [b for q in (sub.findall(f"{HP}p") if sub is not None else []) for b in hwpx_para(q, ctx)
             if b[0] != "p" or b[1].strip()]
    return table + inner if cap.get("side") == "BOTTOM" else inner + table


FORMATS = {".hwp": "HWP", ".hwpx": "HWPX", ".pdf": "PDF", ".docx": "OOXML", ".html": "HTML", ".htm": "HTML",
           ".txt": "UNICODE", ".hml": "HWPML2X", ".odt": "ODT", ".rtf": "RTF"}


def hancom_installed():
    try:
        import winreg
        winreg.OpenKey(winreg.HKEY_CLASSES_ROOT, "HWPFrame.HwpObject").Close()
        return True
    except Exception:
        return False


from hwp_com import Session as Hancom


def com_open(hwp, path):
    ok = hwp.Open(os.path.abspath(path), "", "forceopen:true;suspendpassword:true;versionwarning:false")
    if not ok:
        raise RuntimeError("한글이 파일을 열지 못함: " + path)


def com_save(hwp, out):
    fmt = FORMATS.get(os.path.splitext(out)[1].lower())
    if not fmt:
        raise ValueError("이 확장자로는 저장 못 함: " + out)
    os.makedirs(os.path.dirname(os.path.abspath(out)) or ".", exist_ok=True)
    if not hwp.SaveAs(os.path.abspath(out), fmt, ""):
        raise RuntimeError(f"저장 실패({fmt}): {out}")


def html_inline(path):
    import base64
    folder = os.path.dirname(os.path.abspath(path))
    raw = open(path, "rb").read()
    euckr = re.search(rb"charset=(euc-kr|ks_c_5601-1987)", raw[:4000], re.I)
    text = raw.decode("cp949" if euckr else "utf-8", errors="replace").lstrip("﻿")
    if euckr:
        text = re.sub(r"charset=(euc-kr|ks_c_5601-1987)", "charset=utf-8", text, flags=re.I)
    used = []

    def local(name):
        name = html.unescape(name)
        if name.lower().startswith("file:///"):
            name = name[8:]
        return name if os.path.isabs(name) else os.path.join(folder, name)

    def css(m):
        f = local(m.group(1))
        if not os.path.exists(f):
            return m.group(0)
        used.append(f)
        return "<style>" + open(f, "rb").read().decode("utf-8", errors="replace").lstrip("﻿") + "</style>"

    def img(m):
        f = local(m.group(2))
        if not os.path.exists(f):
            return m.group(0)
        used.append(f)
        mime = {".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".gif": "image/gif", ".bmp": "image/bmp"}.get(os.path.splitext(f)[1].lower(), "image/png")
        q = "'" if m.group(1).startswith("url") else '"'
        return f'{m.group(1)}{q}data:{mime};base64,{base64.b64encode(open(f, "rb").read()).decode()}{q}'

    text = re.sub(r'<link[^>]*rel="stylesheet"[^>]*href="([^"]+)"[^>]*>', css, text)
    text = re.sub(r'''((?:src=|url\())["']?([^"')]+\.(?:png|jpg|jpeg|gif|bmp))["']?''', img, text, flags=re.I)
    if "<meta charset" not in text.lower():
        text = text.replace("<head>", '<head><meta charset="utf-8">', 1)
    open(path, "w", encoding="utf-8").write(text)
    return used


def com_save_html(src, out, single_file=False, plus=False):
    import tempfile
    work = tempfile.mkdtemp(prefix="hwp_html_") if single_file else os.path.dirname(os.path.abspath(out)) or "."
    target = os.path.join(work, "page.html") if single_file else os.path.abspath(out)
    used = "HTML"
    try:
        if plus:
            raise RuntimeError("--plus")
        with Hancom() as hwp:
            com_open(hwp, src)
            if not hwp.SaveAs(target, "HTML", ""):
                raise RuntimeError("HTML 저장 실패")
            pages = hwp.PageCount
    except Exception as e:
        if not plus:
            print(f"한컴 「HTML」 저장 실패({str(e)[:80]}) → 「HTML+」로 다시 저장", file=sys.stderr)
        used = "HTML+"
        with Hancom() as hwp:
            com_open(hwp, src)
            if not hwp.SaveAs(target, "HTML+", ""):
                raise RuntimeError("한컴 HTML+ 저장도 실패: " + out)
            pages = hwp.PageCount
    if single_file:
        html_inline(target)
        os.makedirs(os.path.dirname(os.path.abspath(out)) or ".", exist_ok=True)
        shutil.copyfile(target, out)
        shutil.rmtree(work, ignore_errors=True)
    print(f"쪽수 {pages}, 형식 {used}{' · 한 파일' if single_file else ''}, 저장: {out}", file=sys.stderr)


def hml_blocks(xml):
    from lxml import etree
    root = etree.fromstring(xml.encode("utf-16") if isinstance(xml, str) else xml)
    body = root.find("BODY")

    marks = {"TAB": "\t", "LINEBREAK": "\n", "NBSPACE": " ", "FWSPACE": " ", "HYPEN": "-", "HYPHEN": "-"}

    def para(p):
        text, extra = [], []
        for t in p.findall("TEXT"):
            for node in t:
                if node.tag == "CHAR":
                    text.append(node.text or "")
                    for ch in node:
                        text.append(marks.get(ch.tag, "") + (ch.tail or ""))
                elif node.tag == "TABLE":
                    extra.append(table(node))
                elif node.tag in marks:
                    text.append(marks[node.tag])
        return [("p", "".join(text))] + extra

    def table(t):
        cells = []
        for cell in t.iter("CELL"):
            if _owner(cell, "TABLE") is not t:
                continue
            inner = []
            pl = cell.find("PARALIST")
            for q in (pl.findall("P") if pl is not None else []):
                inner += para(q)
            cells.append((int(cell.get("RowAddr", 0)), int(cell.get("ColAddr", 0)), int(cell.get("RowSpan", 1)),
                          int(cell.get("ColSpan", 1)), cell_text(inner)))
        return ("table", grid(cells, int(t.get("RowCount", 0)), int(t.get("ColCount", 0))))

    blocks = []
    for sec in (body if body is not None else []):
        for pl in sec.findall("P"):
            blocks += para(pl)
    return blocks


def _owner(node, tag):
    a = node.getparent()
    while a is not None and a.tag != tag:
        a = a.getparent()
    return a


def read_com(path):
    with Hancom() as hwp:
        com_open(hwp, path)
        info = {"형식": "한컴 COM으로 읽음", "쪽수": hwp.PageCount}
        xml = hwp.GetTextFile("HWPML2X", "")
        if not xml:
            raise RuntimeError("한글이 내용을 내주지 않음(복사 막힌 배포용 문서일 수 있음)")
        return hml_blocks(xml), info


def read_textlike(path):
    raw = open(path, "rb").read()
    text = None
    for enc in ("utf-8-sig", "utf-16", "cp949"):
        try:
            text = raw.decode(enc)
            if "\x00" not in text:
                break
            text = None
        except UnicodeDecodeError:
            continue
    if text is None:
        return None
    s = text.lstrip()
    if s.startswith("<") and "<HWPML" in s[:2000]:
        return hml_blocks(re.sub(r"^<\?xml[^>]*\?>", "", s)), {"형식": "HWPML(XML)"}
    if s.startswith("<"):
        body = re.sub(r"(?is)<(script|style|head)\b.*?</\1>", " ", s)
        body = re.sub(r"(?i)<(br|/p|/div|/tr|/h\d|/li)\b[^>]*>", "\n", body)
        body = html.unescape(re.sub(r"<[^>]+>", " ", body))
        return [("p", l.strip()) for l in body.splitlines() if l.strip()], {"형식": "HTML"}
    return [("p", l) for l in text.splitlines()], {"형식": "글자 파일(이름만 " + os.path.splitext(path)[1] + ")"}


def read_any(path, engine="auto"):
    ext = os.path.splitext(path)[1].lower()
    errors = []
    if engine in ("auto", "direct"):
        with open(path, "rb") as f:
            head = f.read(8)
        try:
            if head.startswith(b"\xd0\xcf\x11\xe0"):
                return read_hwp5(path)
            if head.startswith(b"PK\x03\x04"):
                return read_hwpx(path)
            if head.startswith(b"HWP Document File"[:8]):
                raise ValueError("HWP 3.x 옛 형식")
            got = read_textlike(path)
            if got:
                return got
            errors.append(f"직접 해석 못 하는 형식({ext}, 앞 바이트 {head[:4].hex()})")
        except Exception as e:
            errors.append(f"직접 해석: {e}")
    if engine in ("auto", "direct", "kordoc"):
        try:
            return read_kordoc(path)
        except Exception as e:
            errors.append(f"kordoc: {e}")
        if engine in ("direct", "kordoc"):
            raise RuntimeError("; ".join(errors))
    if not hancom_installed():
        raise RuntimeError("; ".join(errors + ["한컴오피스가 없어 COM으로도 못 읽음"]))
    import hwp_hidden
    hwp_hidden.reexec_hidden()
    return read_com(path)


KORDOC_VERSION = "4.24.6"


def kordoc_argv():
    cli = os.environ.get("KORDOC_CLI") or os.path.join(os.path.expanduser("~"), ".hwp-tool", f"kordoc-{KORDOC_VERSION}",
                                                        "node_modules", "kordoc", "dist", "cli.js")
    if os.path.exists(cli) and shutil.which("node"):
        import kordoc_patch
        kordoc_patch.apply(os.path.dirname(cli))
        return ["node", cli]
    npx = shutil.which("npx")
    if npx:
        return [npx, "-y", f"kordoc@{KORDOC_VERSION}"]
    raise RuntimeError("kordoc을 못 찾음: Node.js 20+를 깔고 `npm install --prefix ~/.hwp-tool/kordoc-"
                       f"{KORDOC_VERSION} kordoc@{KORDOC_VERSION} --omit=optional` (또는 KORDOC_CLI)")


def run_kordoc(args, capture=False):
    import subprocess
    return subprocess.run(kordoc_argv() + list(args), capture_output=capture,
                          creationflags=0x08000000 if os.name == "nt" and capture else 0)


def read_kordoc(path, fmt="markdown"):
    import tempfile
    with tempfile.TemporaryDirectory() as td:
        out = os.path.join(td, "out.md")
        p = run_kordoc([path, "-o", out, "--format", fmt], capture=True)
        if p.returncode or not os.path.exists(out):
            raise RuntimeError((p.stderr or b"").decode("utf-8", "replace").strip()[-300:] or f"종료 코드 {p.returncode}")
        text = open(out, encoding="utf-8", errors="replace").read()
    return [("md", text)], {"형식": f"kordoc {KORDOC_VERSION} ({os.path.splitext(path)[1].lower() or '?'})"}


def md_to_html(md):
    out, i, lines = [], 0, md.replace("\r\n", "\n").split("\n")
    inline = lambda s: re.sub(r"\*(.+?)\*", r"<i>\1</i>", re.sub(r"\*\*(.+?)\*\*", r"<b>\1</b>", html.escape(s, quote=False)))
    while i < len(lines):
        line = lines[i]
        if not line.strip():
            i += 1; continue
        m = re.match(r"^(#{1,6})\s+(.*)$", line)
        if m:
            n = len(m.group(1)); out.append(f"<h{n}>{inline(m.group(2))}</h{n}>"); i += 1; continue
        if line.lstrip().startswith("|") and i + 1 < len(lines) and re.match(r"^\s*\|?\s*:?-{2,}", lines[i + 1]):
            rows = []
            while i < len(lines) and lines[i].lstrip().startswith("|"):
                if not re.match(r"^\s*\|?\s*:?-{2,}", lines[i]):
                    rows.append([c.strip() for c in lines[i].strip().strip("|").split("|")])
                i += 1
            t = ["<table border=1 cellspacing=0 cellpadding=4 width='100%'>"]
            for r, row in enumerate(rows):
                tag = "th" if r == 0 else "td"
                t.append("<tr>" + "".join(f"<{tag}>{inline(c).replace('&lt;br&gt;', '<br>')}</{tag}>" for c in row) + "</tr>")
            out.append("\n".join(t + ["</table>"])); continue
        if re.match(r"^\s*([-*]|\d+[.)])\s+", line):
            ordered = bool(re.match(r"^\s*\d+[.)]", line))
            items = []
            while i < len(lines) and re.match(r"^\s*([-*]|\d+[.)])\s+", lines[i]):
                items.append("<li>" + inline(re.sub(r"^\s*([-*]|\d+[.)])\s+", "", lines[i])) + "</li>"); i += 1
            out.append(("<ol>" if ordered else "<ul>") + "".join(items) + ("</ol>" if ordered else "</ul>")); continue
        para = []
        while i < len(lines) and lines[i].strip() and not re.match(r"^(#{1,6}\s|\s*\||\s*([-*]|\d+[.)])\s)", lines[i]):
            para.append(inline(lines[i])); i += 1
        out.append("<p>" + "<br>".join(para) + "</p>")
    return "<html><head><meta charset='utf-8'></head><body>\n" + "\n".join(out) + "\n</body></html>"


def same_file(a, b):
    return os.path.abspath(a).lower() == os.path.abspath(b).lower()


def guard_out(src, out):
    if same_file(src, out):
        sys.exit("원본을 덮어쓰지 않습니다. -o 에 다른 파일 이름을 주세요.")


def emit(text, out):
    if out:
        os.makedirs(os.path.dirname(os.path.abspath(out)) or ".", exist_ok=True)
        open(out, "w", encoding="utf-8").write(text)
        print(f"저장: {out}", file=sys.stderr)
    else:
        sys.stdout.write(text)


RUST_READ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "bin", "hwp-read.exe" if os.name == "nt" else "hwp-read")


def read_rust(a):
    if a.format not in ("md", "text", "json") or a.engine not in ("auto", "direct") or a.file.startswith("-") \
            or not os.path.exists(RUST_READ):
        return False
    try:
        with open(a.file, "rb") as f:
            if f.read(4) != b"\xd0\xcf\x11\xe0":
                return False
    except OSError:
        return False
    import subprocess
    p = subprocess.run([RUST_READ, a.file, "--format", a.format] + (["-o", a.output] if a.output else []),
                       capture_output=True, creationflags=0x00000008 if os.name == "nt" else 0)
    if p.returncode:
        return False
    sys.stdout.buffer.write(p.stdout)
    sys.stdout.flush()
    sys.stderr.write(p.stderr.decode("utf-8", "replace"))
    return True


def cmd_read(a):
    t = time.time()
    if a.format == "chunks":
        blocks, info = read_kordoc(a.file, "chunks")
        emit(blocks[0][1], a.output)
        return
    blocks, info = read_any(a.file, a.engine)
    if a.format == "json":
        emit(json.dumps({"정보": info, "블록": [{"종류": k, "값": v, **({"병합": v.spans()} if isinstance(v, Table) and v.spans() else {})}
                                                for k, v in blocks]}, ensure_ascii=False, indent=1), a.output)
    else:
        emit(to_markdown(blocks) if a.format == "md" else to_text(blocks), a.output)
    print(f"{info.get('형식')} · 문단 {sum(1 for k, _ in blocks if k == 'p')} · 표 {sum(1 for k, _ in blocks if k == 'table')} · {time.time() - t:.2f}초",
          file=sys.stderr)


def cmd_info(a):
    with open(a.file, "rb") as f:
        head = f.read(8)
    info = {"파일": a.file, "크기": os.path.getsize(a.file)}
    try:
        blocks, more = read_any(a.file, "direct")
        info.update(more)
        info.update(문단=sum(1 for k, _ in blocks if k == "p"), 표=sum(1 for k, _ in blocks if k == "table"),
                    글자=sum(len(v) if k == "p" else sum(len(c) for r in v for c in r) for k, v in blocks))
    except Exception as e:
        info["직접 해석"] = str(e)
    if hancom_installed() and a.pages:
        with Hancom() as hwp:
            com_open(hwp, a.file)
            info["쪽수"] = hwp.PageCount
    print(json.dumps(info, ensure_ascii=False, indent=1))


def cmd_replace(a):
    guard_out(a.file, a.output)
    if len(a.find) != len(a.to):
        sys.exit("--find 와 --to 개수가 같아야 합니다.")
    with Hancom() as hwp:
        com_open(hwp, a.file)
        before = hwp.GetTextFile("UNICODE", "") or ""
        pages = hwp.PageCount
        report = []
        for f, t in zip(a.find, a.to):
            n = before.count(f)
            act, ps = hwp.HAction, hwp.HParameterSet.HFindReplace
            act.GetDefault("AllReplace", ps.HSet)
            ps.FindString, ps.ReplaceString = f, t
            ps.IgnoreMessage, ps.Direction, ps.FindType = 1, hwp.FindDir("AllDoc"), 1
            act.Execute("AllReplace", ps.HSet)
            report.append((f, t, n))
        after = hwp.GetTextFile("UNICODE", "") or ""
        com_save(hwp, a.output)
        for f, t, n in report:
            print(f"'{f}' → '{t}': 본문에 {n}곳, 바꾼 뒤 남은 '{f}' {after.count(f)}곳", file=sys.stderr)
        print(f"쪽수 {pages} → {hwp.PageCount}, 저장: {a.output}", file=sys.stderr)


def cmd_fields(a):
    with Hancom() as hwp:
        com_open(hwp, a.file)
        names = [n for n in (hwp.GetFieldList(0, 0) or "").split("\x02") if n]
        print(json.dumps({n: hwp.GetFieldText(n) for n in names}, ensure_ascii=False, indent=1))


def cmd_fill(a):
    guard_out(a.file, a.output)
    with Hancom() as hwp:
        com_open(hwp, a.file)
        names = set(n for n in (hwp.GetFieldList(0, 0) or "").split("\x02") if n)
        for kv in a.field:
            k, _, v = kv.partition("=")
            if k not in names:
                sys.exit(f"누름틀 '{k}'이(가) 없습니다. 있는 것: {sorted(names)}")
            hwp.PutFieldText(k, v)
        com_save(hwp, a.output)
        print(f"누름틀 {len(a.field)}개 채움, 저장: {a.output}", file=sys.stderr)


def cmd_export_json(a):
    with Hancom() as hwp:
        com_open(hwp, a.file)
        j = hwp.GetTextFile("JSON", "")
        if not j:
            raise RuntimeError("한글이 JSON을 내주지 않음")
        emit(j, a.output)


def cmd_import_json(a):
    with Hancom() as hwp:
        if not hwp.SetTextFile(open(a.file, encoding="utf-8").read(), "JSON", ""):
            raise RuntimeError("한글이 JSON을 받아들이지 않음")
        com_save(hwp, a.output)
        print(f"쪽수 {hwp.PageCount}, 저장: {a.output}", file=sys.stderr)


def cmd_write(a):
    src = open(a.file, encoding="utf-8").read()
    ext = os.path.splitext(a.file)[1].lower()
    t = time.time()
    if ext in (".md", ".markdown", ".txt") and getattr(a, "engine", "auto") != "com":
        import md_write
        to_hwp = a.output.lower().endswith(".hwp")
        polish = hancom_installed() and not getattr(a, "no_polish", False)
        target = a.output + ".tmp.hwpx" if (to_hwp or polish) else a.output
        report = getattr(a, "style", "report") == "report"
        a.report_cli = {"theme": getattr(a, "theme", None), "cover": getattr(a, "cover", None), "toc": getattr(a, "toc", None)}
        try:
            toc = report and md_write.settings(src, a.report_cli)[1]["toc"]
        except ValueError as e:
            sys.exit(str(e))
        a.toc_numbers = "0" if toc and polish and not to_hwp else None
        import concurrent.futures
        import hwp_timing
        pool = concurrent.futures.ThreadPoolExecutor(1)
        with hwp_timing.stage("만들기(md_write)"):
            for line in md_write.write(src, target, getattr(a, "header", None), os.path.dirname(os.path.abspath(a.file)),
                                        getattr(a, "style", "report"), cli=a.report_cli, numbers=placeholders(a, src)):
                if "실패" in line:
                    print(line, file=sys.stderr)
        tail = polish and not to_hwp and report and not getattr(a, "no_check", False)
        if tail:
            a.tight = pool.submit(build_tight, a, src)
        if polish:
            polish_layout(target, a.output, seed=not getattr(a, "no_check", False))
            os.remove(target)
            if tail:
                fix_lonely_titles(a.output)
                pull_back_tail(a, src)
            if a.toc_numbers:
                fill_toc(a, src)
        elif to_hwp:
            hwpx_to_hwp_direct(target, a.output)
            os.remove(target)
        if toc and not a.toc_numbers:
            print("차례: 한컴 줄 배치가 없어(또는 .hwp로 저장해) 쪽 번호 없이 항목만 넣음", file=sys.stderr)
        print(f"Markdown → {'HWP' if to_hwp else 'HWPX'}({getattr(a, 'style', 'report')}"
              f"{', 한컴 줄 배치' if polish else ''}) · {time.time() - t:.1f}초 · 저장: {a.output}", file=sys.stderr)
    else:
        if not hancom_installed():
            sys.exit("한컴 없이 쓰기는 Markdown(.md)·글(.txt)만 됩니다. HTML은 한컴이 있어야 합니다")
        doc = src if ext in (".html", ".htm") else md_to_html(src) if ext in (".md", ".markdown") else \
            "<html><body>" + "".join(f"<p>{html.escape(l, quote=False)}</p>" for l in src.splitlines()) + "</body></html>"
        with Hancom() as hwp:
            if not hwp.SetTextFile(doc, "HTML", ""):
                raise RuntimeError("한글이 HTML을 받아들이지 않음")
            com_save(hwp, a.output)
            print(f"한컴 HTML 가져오기(서식은 HTML 그대로 — 보고서 모양 아님) · 쪽수 {hwp.PageCount} · 저장: {a.output}", file=sys.stderr)
    run_qa(a, strict=True)


def placeholders(a, src):
    import md_write
    if not getattr(a, "toc_numbers", None):
        return None
    cli = getattr(a, "report_cli", None)
    return ["0"] * len(md_write.toc_entries(src, cli, os.path.dirname(os.path.abspath(a.file))))


def page_texts(path):
    import collections
    import tempfile
    import pdfplumber
    import hwp_check
    from hwp_com import Session
    with tempfile.TemporaryDirectory() as td:
        pdf = os.path.join(td, "doc.pdf")
        with Session() as hwp:
            hwp_check._open(hwp, path)
            if not hwp.SaveAs(pdf, "PDF", ""):
                return None
        out = []
        with pdfplumber.open(pdf) as doc:
            for pg in doc.pages:
                lines = collections.OrderedDict()
                for ch in pg.chars:
                    if ch["text"].strip():
                        lines.setdefault(round(ch["top"] / 3), []).append(ch)
                out.append(["".join(c["text"] for c in sorted(lines[k], key=lambda c: c["x0"])) for k in sorted(lines)])
        return out


def fill_toc(a, src):
    import md_write
    import hwpx_direct as X
    from hwp_com import Session
    import hwp_typeset as ts
    entries = md_write.toc_entries(src, a.report_cli, os.path.dirname(os.path.abspath(a.file)))
    import hwp_qa
    texts = hwp_qa.laid_texts(a.output) or page_texts(a.output)
    nums = md_write.toc_numbers(entries, texts) if texts else None
    ops = md_write.toc_fill_ops(X.Hwpx(a.output), entries, nums) if nums else None
    if not ops:
        print("차례: 제목이 놓인 쪽을 찾지 못해 쪽 번호를 비워 둠", file=sys.stderr)
        nums = [""] * len(entries)
        ops = md_write.toc_fill_ops(X.Hwpx(a.output), entries, nums) or []
    tmp, laid = a.output + ".toc.hwpx", a.output + ".toc_laid.hwpx"
    for _ in X.edit(a.output, tmp, ops):
        pass
    with Session() as hwp:
        ts.relayout(hwp, tmp, laid)
    os.remove(tmp)
    os.replace(laid, a.output)
    if nums and nums[0] != "":
        print(f"차례: 항목 {len(entries)}개에 쪽 번호를 넣음(본문 첫 쪽 = 1)", file=sys.stderr)


def short_tails(path, skip=0):
    import hwp_qa
    rep = hwp_qa.inspect(path, None, strict=True, images=False)
    n = 0
    for p in rep["문제"]:
        m = re.search(r"쪽 아래 (\d+)%가 빔", p.get("내용", "")) if p.get("종류") == "쪽 아래 빈 곳" else None
        if m and int(m.group(1)) >= 80 and (p.get("쪽") or 0) > skip:
            n += 1
    return n, rep.get("쪽수") or rep.get("pages") or 0


def build_tight(a, src):
    import md_write
    tmp = a.output + ".tight.tmp.hwpx"
    for _ in md_write.write(src, tmp, getattr(a, "header", None), os.path.dirname(os.path.abspath(a.file)), "report",
                            tight=True, cli=getattr(a, "report_cli", None), numbers=placeholders(a, src)):
        pass
    return tmp


def pull_back_tail(a, src):
    import md_write
    opts = md_write.settings(src, getattr(a, "report_cli", None))[1]
    skip = int(opts["cover"]) + int(bool(opts["toc"]))
    before, _ = short_tails(a.output, skip)
    if not before:
        if getattr(a, "tight", None):
            os.remove(a.tight.result())
        return
    import hwp_timing
    with hwp_timing.stage("좁힌 판 기다리기"):
        tmp = a.tight.result() if getattr(a, "tight", None) else build_tight(a, src)
    alt = a.output + ".tight.hwpx"
    polish_layout(tmp, alt, seed=True)
    os.remove(tmp)
    fix_lonely_titles(alt)
    after, _ = short_tails(alt, skip)
    if after < before:
        os.replace(alt, a.output)
        print(f"몇 줄만 넘어간 쪽 {before - after}곳: 줄 간격을 조금 줄여 앞 쪽에 넣음", file=sys.stderr)
    else:
        os.remove(alt)


def fix_lonely_titles(path, rounds=2):
    import hwp_qa
    import hwp_qa_layout
    for _ in range(rounds):
        rep = hwp_qa.inspect(path, None, strict=True, images=False)
        nums = sorted({p["표"] for p in rep["문제"] if p.get("종류") == "쪽 끝 표 제목" and p.get("표")})
        if not nums:
            return
        tmp = path + ".fix.hwpx"
        if not hwp_qa_layout.break_before_titles(path, tmp, nums):
            return
        polish_layout(tmp, path, seed=True)
        os.remove(tmp)
        print(f"쪽 끝 표 제목 {len(nums)}곳: 그 표를 통째로 옮기는 표로 바꾸고 다시 배치함", file=sys.stderr)


def run_qa(a, strict):
    if getattr(a, "no_check", False) or not a.output.lower().endswith((".hwp", ".hwpx")):
        return
    import hwp_qa
    import hwp_timing
    folder = os.path.join(a.check, "검수") if getattr(a, "check", None) else None
    with hwp_timing.stage("최종 검수"):
        rep = hwp_qa.inspect(a.output, folder, strict=strict)
    for line in hwp_qa.summary(rep):
        print(line, file=sys.stderr)
    if any(p["수준"] == "오류" for p in rep["문제"]):
        print(f"검수에 걸렸습니다 — 위 오류를 고치고 쪽 그림을 확인한 뒤 넘기세요(파일은 저장됨: {a.output}). "
              "검수를 건너뛰려면 --no-check", file=sys.stderr)
        sys.exit(3)


def loose_lines(d):
    import hwp_typeset as ts
    import hwpx_direct as X
    just = {pr.get("id") for pr in d.header.iter(X.HH + "paraPr")
            if pr.find(X.HH + "align") is not None and pr.find(X.HH + "align").get("horizontal") == "JUSTIFY"}
    out = {}
    for i, p in enumerate(d.all_paras()):
        if p.get("paraPrIDRef") not in just or not ts.word_wrapped(d, p):
            continue
        t, ls = ts.plain_text(p), ts.lines_of(p)
        if not t or len(ls) < 3:
            continue
        fills = [sum(ts._w(c) for c in t[a["textpos"]:b["textpos"]].strip()) / max(1, a["horzsize"]) for a, b in zip(ls, ls[1:])]
        n = sum(1 for f in fills if f < 0.9 * max(fills))
        if n:
            out[i] = n
    return out


def lonely_headers(d):
    import hwp_typeset as ts
    import hwpx_direct as X
    pr = d.secprs()[0].find(X.HP + "pagePr")
    m = pr.find(X.HP + "margin")
    body_h = int(pr.get("height")) - sum(int(m.get(k)) for k in ("top", "bottom", "header", "footer"))

    def cell_h(tc):
        end = 0
        for q in tc.iter(X.HP + "p"):
            for ln in ts.lines_of(q):
                end = max(end, ln["vertpos"] + ln["vertsize"])
        mg = tc.find(X.HP + "cellMargin")
        pad = int(mg.get("top", 0)) + int(mg.get("bottom", 0)) if mg is not None else 282
        return max(int(tc.find(X.HP + "cellSz").get("height")), end + pad)
    n = 0
    for p in d.body():
        tbl = p.find(f"{X.HP}run/{X.HP}tbl")
        if tbl is None or tbl.find(X.HP + "pos").get("treatAsChar") != "0" or p.get("pageBreak") == "1":
            continue
        rows = tbl.findall(X.HP + "tr")
        if len(rows) < 2 or rows[0].find(X.HP + "tc").get("header") != "1":
            continue
        ls = ts.lines_of(p)
        if not ls:
            continue
        h = [max(cell_h(tc) for tc in r.findall(X.HP + "tc")) for r in rows]
        span = int(rows[1].find(X.HP + "tc").find(X.HP + "cellSpan").get("rowSpan", "1"))
        if ls[0]["vertpos"] > 0 and ls[0]["vertpos"] + sum(h[:1 + span]) > body_h:
            p.set("pageBreak", "1")
            d.touch(p)
            n += 1
    return n


def polish_layout(src, out, seed=False):
    import tempfile
    import hwp_timing
    import hwp_typeset as ts
    import hwpx_direct as X
    from hwp_com import Session

    def relay(hwp, a, b):
        with hwp_timing.stage("한컴 줄 배치(열기·저장)"):
            return ts.relayout(hwp, a, b)
    steps = [(0, 100), (-2, 100), (-4, 100), (-5, 98), (-5, 96), (-6, 94), (-6, 92)]
    body_max = 4
    work = tempfile.mkdtemp(prefix="hwppolish_")
    base, cur = os.path.join(work, "laid.hwpx"), os.path.join(work, "cur.hwpx")
    level = {}
    with Session() as hwp:
        relay(hwp, src, base)
        cur_src = base
        for rnd in range(len(steps)):
            d = X.Hwpx(cur_src)
            paras = d.all_paras()
            _, where = ts.count_breaks(d, list(range(len(paras))))
            split = sorted({w[0] for w in where if w[1] == "split"})
            print(f"자간·장평 {rnd}바퀴: 낱말 잘림 문단 {len(split)}개", file=sys.stderr)
            bumped = False
            for i in split:
                cap = len(steps) - 1 if any(a.tag == X.HP + "tc" for a in paras[i].iterancestors()) else body_max
                if level.get(i, 0) < cap:
                    level[i] = level.get(i, 0) + 1
                    bumped = True
            if not bumped:
                break
            d = X.Hwpx(base)
            paras = d.all_paras()
            for i, lv in level.items():
                sp, ratio = steps[lv]
                for run in paras[i].findall(X.HP + "run"):
                    run.set("charPrIDRef", d.charpr(run.get("charPrIDRef", "0"), {"spacing_add": sp, "ratio": ratio}))
                d.touch(paras[i])
            tmp = os.path.join(work, f"r{rnd}.hwpx")
            d.save(tmp)
            relay(hwp, tmp, cur)
            cur_src = cur
        loose_base = os.path.join(work, "loose_base.hwpx")
        shutil.copy(cur_src, loose_base)
        d = X.Hwpx(loose_base)
        best = {i: (n, 0) for i, n in loose_lines(d).items() if i not in level}
        tried = 0
        for sp, ratio in ((-2, 100), (-4, 100), (-6, 100), (-5, 97), (-6, 95)):
            if not any(n for n, _ in best.values()):
                break
            d = X.Hwpx(loose_base)
            paras = d.all_paras()
            for i, (n, _) in best.items():
                if n:
                    for run in paras[i].findall(X.HP + "run"):
                        run.set("charPrIDRef", d.charpr(run.get("charPrIDRef", "0"), {"spacing_add": sp, "ratio": ratio}))
                    d.touch(paras[i])
            tmp, laid2 = os.path.join(work, f"l{sp}.hwpx"), os.path.join(work, f"l{sp}_laid.hwpx")
            d.save(tmp)
            relay(hwp, tmp, laid2)
            now = loose_lines(X.Hwpx(laid2))
            for i, (n, v) in list(best.items()):
                if n and now.get(i, 0) < n:
                    best[i] = (now.get(i, 0), (sp, ratio))
            tried += 1
        fixed = {i: v for i, (n, v) in best.items() if v}
        print(f"벌어진 줄: 문단 {len(best)}개 중 {len(fixed)}개 자간·장평 조정, 남은 벌어진 줄 {sum(n for n, _ in best.values())}",
              file=sys.stderr)
        if fixed:
            d = X.Hwpx(loose_base)
            paras = d.all_paras()
            for i, (sp, ratio) in fixed.items():
                for run in paras[i].findall(X.HP + "run"):
                    run.set("charPrIDRef", d.charpr(run.get("charPrIDRef", "0"), {"spacing_add": sp, "ratio": ratio}))
                d.touch(paras[i])
            tmp = os.path.join(work, "loose.hwpx")
            d.save(tmp)
            cur_src = os.path.join(work, "loose_laid.hwpx")
            relay(hwp, tmp, cur_src)
        d = X.Hwpx(cur_src)
        moved = lonely_headers(d)
        if moved:
            tmp = os.path.join(work, "head.hwpx")
            d.save(tmp)
            cur_src = os.path.join(work, "head_laid.hwpx")
            relay(hwp, tmp, cur_src)
            print(f"머리 줄만 남던 표 {moved}개를 다음 쪽으로", file=sys.stderr)
        with hwp_timing.stage("다듬은 판 열기·저장"):
            if not hwp.Open(os.path.abspath(cur_src), "", ts.OPEN_OPT):
                raise RuntimeError("한컴이 다듬은 파일을 열지 못함")
            pages = hwp.PageCount
            if not hwp.SaveAs(os.path.abspath(out), "HWP" if out.lower().endswith(".hwp") else "HWPX", ""):
                raise RuntimeError(f"저장하지 못함(다른 프로그램에서 열려 있는지 확인): {out}")
        if seed:
            import hwp_qa
            hwp_qa.export_open(hwp, out)
        hwp.Clear(1)
    print(f"다듬기: 조정한 문단 {len(level)} · 남은 잘림 문단 {len(split)} · {pages}쪽", file=sys.stderr)


def hwpx_to_hwp_direct(src, out):
    exe = os.path.join(os.path.dirname(os.path.abspath(__file__)), "bin", "hwpx2hwp.exe" if os.name == "nt" else "hwpx2hwp")
    if os.path.exists(exe):
        import subprocess
        p = subprocess.run([exe, src, out], capture_output=True, creationflags=0x00000008 if os.name == "nt" else 0)
        if not p.returncode:
            for w in p.stdout.decode("utf-8", "replace").splitlines():
                print("변환 경고:", w, file=sys.stderr)
            return
    import hwpx2hwp
    for w in hwpx2hwp.convert(src, out):
        print("변환 경고:", w, file=sys.stderr)


def cmd_convert(a):
    guard_out(a.file, a.output)
    ext = os.path.splitext(a.output)[1].lower()
    if ext == ".md":
        blocks, _ = read_any(a.file, "auto")
        return emit(to_markdown(blocks), a.output)
    direct = a.engine == "direct" or (a.engine == "auto" and not hancom_installed())
    if direct and ext == ".hwp" and not is_ole(a.file):
        hwpx_to_hwp_direct(a.file, a.output)
        print(f"직접 경로(hwpx2hwp) · 저장: {a.output}", file=sys.stderr)
        return
    if direct and ext == ".hwpx" and is_ole(a.file):
        import hwpx_direct
        _, how, warns = hwpx_direct.hwp_to_hwpx_direct(a.file, a.output)
        for w in warns:
            print("변환 경고:", w, file=sys.stderr)
        print(f"직접 경로({how}) · 저장: {a.output}", file=sys.stderr)
        return
    if ext in (".html", ".htm") and a.engine != "com":
        p = run_kordoc(["render", a.file, "--format", "html", "-o", a.output], capture=True)
        if p.returncode or not os.path.exists(a.output):
            sys.exit("kordoc render 실패: " + (p.stderr or b"").decode("utf-8", "replace").strip()[-300:])
        print(f"직접 경로(kordoc render) · 저장: {a.output}", file=sys.stderr)
        return
    if direct:
        sys.exit("한컴 없이 되는 변환은 HWPX ↔ HWP·Markdown·HTML입니다(PDF·DOCX 등은 한컴 경로)")
    if ext in (".html", ".htm"):
        return com_save_html(a.file, a.output, a.single_file, a.plus)
    with Hancom() as hwp:
        com_open(hwp, a.file)
        com_save(hwp, a.output)
        print(f"쪽수 {hwp.PageCount}, 저장: {a.output}", file=sys.stderr)


def load_ops(a):
    ops = []
    if a.ops:
        data = json.load(open(a.ops, encoding="utf-8"))
        ops += data if isinstance(data, list) else data.get("ops", [])
    for s in a.op or []:
        ops.append(json.loads(s))
    if not ops:
        sys.exit("--ops 파일이나 --op '{...}'를 주세요. 명령 목록은 OPS.md")
    return ops


def is_ole(path):
    with open(path, "rb") as f:
        return f.read(4) == bytes.fromhex("d0cf11e0")


def layout_mode(a):
    m = getattr(a, "layout", "auto")
    if m == "auto":
        return "hancom" if hancom_installed() else "none"
    return m


def relayout_in_place(path, seed=False):
    from hwp_com import Session
    fmt = "HWP" if path.lower().endswith(".hwp") else "HWPX"
    tmp = path + ".relayout" + os.path.splitext(path)[1]
    with Session() as hwp:
        if not hwp.Open(os.path.abspath(path), "", "forceopen:true;versionwarning:false"):
            raise RuntimeError("한컴이 결과 파일을 열지 못함: " + path)
        _ = hwp.PageCount
        hwp.SaveAs(os.path.abspath(tmp), fmt, "")
        if seed:
            import hwp_qa
            hwp_qa.export_open(hwp, tmp)
        hwp.Clear(1)
    os.replace(tmp, path)


COM_ONLY_OPS = {"action", "memo", "bookmark", "bookmark.list", "ruby", "toc", "caption", "track_changes"}


def edit_engine(a, ops):
    if a.engine != "auto":
        return a.engine
    if not hancom_installed():
        return "direct"
    new = a.file.lower() == "new"
    src_hwp = not new and is_ole(a.file)
    out_hwp = a.output.lower().endswith(".hwp")
    if any(o.get("op") in COM_ONLY_OPS for o in ops):
        return "com"
    if any(o.get("op") == "image" and (o.get("over") or o.get("float")) for o in ops):
        return "direct"
    if not src_hwp and not out_hwp:
        return "direct"
    if src_hwp and out_hwp and all(o.get("op") in ("replace", "fill") and not o.get("scope") for o in ops):
        return "direct"
    return "com"


def cmd_edit(a):
    new = a.file.lower() == "new"
    if not new:
        guard_out(a.file, a.output)
    ops = load_ops(a)
    engine = edit_engine(a, ops)
    t = time.time()
    if engine == "com":
        from hwp_com import ComDoc
        with Hancom() as hwp:
            if not new:
                com_open(hwp, a.file)
            d = ComDoc(hwp)
            pages = hwp.PageCount
            for i, o in enumerate(ops, 1):
                try:
                    msg = d.op(dict(o))
                    print(f"[{i}] {o['op']}: {msg}", file=sys.stderr)
                except Exception as e:
                    print(f"[{i}] {o['op']}: 실패 — {e}", file=sys.stderr)
                    if not a.keep_going:
                        sys.exit("멈춤: 저장하지 않았습니다(--keep-going이면 계속).")
            d.body()
            com_save(hwp, a.output)
            print(f"한컴 경로 · 쪽수 {pages} → {hwp.PageCount} · {time.time() - t:.1f}초 · 저장: {a.output}", file=sys.stderr)
    elif not new and a.output.lower().endswith(".hwp") and is_ole(a.file) and             all(o.get("op") in ("replace", "fill") and not o.get("scope") for o in ops):
        import hwp5_direct
        for line in hwp5_direct.edit(a.file, a.output, ops):
            print(line, file=sys.stderr)
        print(f"HWP 직접 쓰기 · {time.time() - t:.1f}초 · 저장: {a.output}", file=sys.stderr)
    else:
        import hwpx_direct
        to_hwp = a.output.lower().endswith(".hwp")
        target = a.output + ".tmp.hwpx" if to_hwp else a.output
        for line in hwpx_direct.edit(None if new else a.file, target, ops, keep_going=a.keep_going):
            print(line, file=sys.stderr)
        if to_hwp:
            hwpx_to_hwp_direct(target, a.output)
            os.remove(target)
        print(f"직접 경로 · {time.time() - t:.1f}초 · 저장: {a.output}", file=sys.stderr)
    if engine != "com" and a.output.lower().endswith((".hwp", ".hwpx")):
        if layout_mode(a) == "hancom":
            relayout_in_place(a.output, seed=not a.no_check)
            print("줄 배치: 한컴으로 다시 짜서 써 둠(--layout none이면 생략)", file=sys.stderr)
        else:
            print("줄 배치: 없음 — 한컴 데스크톱은 열 때 다시 짠다. 한컴 뷰어·웹 한글·모바일은 확인 안 됨", file=sys.stderr)
    if a.check:
        check_report(None if new else a.file, a.output, a.check)
    run_qa(a, strict=new)


def check_report(src, out, folder):
    import hwp_check
    if not hancom_installed():
        print("검증: 한컴이 없어 쪽 그림·다시 열기를 못 합니다.", file=sys.stderr)
        return
    os.makedirs(folder, exist_ok=True)
    rep = {"다시 열기": hwp_check.reopen(out)}
    if src:
        rep["쪽 비교"] = hwp_check.compare(src, out, folder)
    else:
        rep["쪽 그림"] = hwp_check.render(out, folder)
    if out.lower().endswith((".hwp", ".hwpx")):
        rep["왕복"] = hwp_check.roundtrip(out, os.path.join(folder, "왕복"))
    open(os.path.join(folder, "검증.json"), "w", encoding="utf-8").write(json.dumps(rep, ensure_ascii=False, indent=1))
    print(json.dumps(rep, ensure_ascii=False, indent=1))


def cmd_render(a):
    if a.engine == "kordoc" or (a.engine == "auto" and not hancom_installed()):
        os.makedirs(a.output, exist_ok=True)
        sys.exit(run_kordoc(["render", a.file, "--format", "png", "-d", a.output] + (["--pages", a.pages] if a.pages else [])).returncode)
    import hwp_check
    pages = None
    if a.pages:
        lo, _, hi = a.pages.partition("-")
        pages = set(range(int(lo), int(hi or lo) + 1))
    for p in hwp_check.render(a.file, a.output, a.dpi, pages):
        print(p)


def cmd_diff(a):
    import hwp_diff
    res = hwp_diff.diff(read_any(a.file)[0], read_any(a.other)[0])
    emit(json.dumps(res, ensure_ascii=False, indent=1) if a.json else hwp_diff.to_text(res) + "\n", a.output)


def cmd_kordoc_pass(a):
    args = ([] if a.cmd == "kordoc" else [a.cmd]) + a.args
    sys.exit(run_kordoc(args).returncode)


def cmd_compare(a):
    import hwp_check
    print(json.dumps(hwp_check.compare(a.file, a.other, a.output, a.dpi), ensure_ascii=False, indent=1))


def cmd_check(a):
    import hwp_check
    rep = {"다시 열기": hwp_check.reopen(a.file)}
    if a.roundtrip:
        rep["왕복"] = hwp_check.roundtrip(a.file, a.roundtrip)
    print(json.dumps(rep, ensure_ascii=False, indent=1))


def cmd_outline(a):
    import hwpx_direct
    print(json.dumps(hwpx_direct.outline(a.file), ensure_ascii=False, indent=1))


ACTION_SYN = {}
for _g in (("넣기", "입력", "삽입", "넣", "추가"), ("지우기", "삭제", "지우", "없애기"), ("고치기", "수정", "편집", "바꾸기", "변경"),
           ("만들기", "생성", "작성"), ("보이기", "보기", "표시"), ("숨기기", "감추기"), ("합치기", "병합"), ("나누기", "분할"),
           ("붙이기", "붙여넣기"), ("복사", "복사하기"), ("글자", "문자"), ("그림", "이미지"), ("셀", "칸"), ("줄", "행"),
           ("열", "칸"), ("문단", "단락"), ("쪽", "페이지"), ("찾기", "검색"), ("저장", "저장하기"), ("인쇄", "프린트"),
           ("굵게", "진하게", "볼드"), ("기울임", "이탤릭"), ("취소선", "가운데줄"), ("되돌리기", "실행취소"), ("확대축소", "확대", "줌")):
    for _w in _g:
        ACTION_SYN[_w] = tuple(dict.fromkeys(ACTION_SYN.get(_w, ()) + _g))


def cmd_actions(a):
    here = os.path.dirname(os.path.abspath(__file__))
    data = json.load(open(os.path.join(here, "data", "actions.json"), encoding="utf-8"))
    qs = (a.query or "").lower().split()
    sets = data["sets"]
    hits = []
    for name, v in sorted(data["actions"].items()):
        st = sets.get(v.get("set") or "", {})
        say = v.get("desc") or v.get("words") or ""
        hay = " ".join([name, v.get("set") or "", v.get("desc") or "", v.get("words") or "", st.get("desc", "")]).lower()
        flat = hay.replace(" ", "")
        if all(any(x in hay or x in flat for x in ACTION_SYN.get(q, (q,))) for q in qs):
            hits.append((name, v, st, say))
    for name, v, st, say in hits:
        line = name + (f" — {say}" if say else "") + (f"  [셋 {v['set']}" + (f": {st['desc']}" if st.get("desc") else "") + "]" if v.get("set") else "")
        if a.items and st.get("items"):
            for k, x in st["items"].items():
                line += chr(10) + f"    {k}:{x['type']}" + (f"={x['default']}" if "default" in x else "") + (f"  {x['desc']}" if x.get("desc") else "")
        print(line)
    if not hits:
        print("맞는 액션이 없습니다. 낱말을 줄이거나 영어 이름의 일부로 찾아보세요.", file=sys.stderr)


def may_use_hancom(a):
    if a.cmd in ("actions", "outline", "diff", "lint", "redact", "kordoc") or not hancom_installed():
        return False
    if a.cmd == "render" and a.engine == "kordoc":
        return False
    if a.cmd == "read":
        return a.engine == "com"
    if a.cmd == "write":
        return not (a.no_polish and a.no_check) or a.engine == "com" or \
            not a.file.lower().endswith((".md", ".markdown", ".txt"))
    if a.cmd == "edit":
        return bool(a.check) or not a.no_check or edit_engine(a, load_ops(a)) == "com" or layout_mode(a) == "hancom"
    if getattr(a, "engine", "auto") == "direct" and not getattr(a, "check", None):
        return False
    if a.cmd == "info":
        return a.pages
    return True


def cmd_form_map(a):
    import hwp_formmap
    spots = hwp_formmap.scan(a.file)
    text = json.dumps({"spots": spots, "skeleton": hwp_formmap.skeleton(spots)}, ensure_ascii=False, indent=1)
    if a.output:
        with open(a.output, "w", encoding="utf-8") as f:
            f.write(text)
        print(f"저장: {a.output}", file=sys.stderr)
    print(text)


def cmd_form_fill(a):
    import hwp_formmap
    guard_out(a.file, a.output)
    raw = a.data.strip()
    data = json.loads(raw) if raw.startswith("{") else json.load(open(a.data, encoding="utf-8"))
    ops, problems, report = hwp_formmap.plan(hwp_formmap.scan(a.file), data)
    for line in report:
        print(line, file=sys.stderr)
    if problems:
        for line in problems:
            print("문제: " + line, file=sys.stderr)
        sys.exit("저장하지 않았습니다. 위 문제를 고치세요(form-map으로 자리 이름을 다시 보세요).")
    if a.dry_run:
        print(json.dumps(ops, ensure_ascii=False, indent=1))
        return
    import tempfile
    fd, ops_path = tempfile.mkstemp(prefix="formfill_", suffix=".json")
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        json.dump(ops, f, ensure_ascii=False)
    cmd_edit(argparse.Namespace(file=a.file, output=a.output, ops=ops_path, op=None, engine=a.engine, keep_going=a.keep_going,
                                check=a.check, no_check=a.no_check, layout=a.layout))


def cmd_typeset(a):
    import hwp_typeset
    from hwp_com import Session
    guard_out(a.file, a.output)
    if not any(getattr(a, k[0]) not in (None, False) for k in hwp_typeset.PASSES) and not a.all:
        sys.exit("할 일을 하나 이상 고르세요: --columns --balance --fix-words --keep-headings --no-orphans --fit-pages --break-before --all")
    with Session() as hwp:
        hwp_typeset.run(hwp, a.file, a.output, a)


def main():
    sys.stdout.reconfigure(encoding="utf-8"); sys.stderr.reconfigure(encoding="utf-8")
    if len(sys.argv) > 1 and sys.argv[1] in ("lint", "redact", "kordoc"):
        cmd_kordoc_pass(argparse.Namespace(cmd=sys.argv[1], args=sys.argv[2:]))
    ap = argparse.ArgumentParser(description="HWP·HWPX 읽기·쓰기·고치기·변환")
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("read"); p.add_argument("file")
    p.add_argument("--format", choices=["md", "text", "json", "chunks"], default="md", help="chunks = RAG용 구조 청크 JSON(kordoc)")
    p.add_argument("--engine", choices=["auto", "direct", "kordoc", "com"], default="auto"); p.add_argument("-o", "--output")
    p = sub.add_parser("info"); p.add_argument("file"); p.add_argument("--pages", action="store_true", help="한컴으로 쪽수도")
    p = sub.add_parser("replace"); p.add_argument("file"); p.add_argument("--find", action="append", required=True)
    p.add_argument("--to", action="append", required=True); p.add_argument("-o", "--output", required=True)
    p = sub.add_parser("fields"); p.add_argument("file")
    p = sub.add_parser("fill"); p.add_argument("file"); p.add_argument("--field", action="append", required=True)
    p.add_argument("-o", "--output", required=True)
    p = sub.add_parser("form-map", help="받은 양식의 채울 자리(라벨 셀·반복 줄 표·합계 줄·{{자리표시}}·누름틀)를 JSON으로"); p.add_argument("file")
    p.add_argument("-o", "--output"); p.add_argument("--engine", choices=["direct", "auto"], default="direct")
    p = sub.add_parser("form-fill", help="라벨·머리 이름으로 양식 채우기(form-map의 뼈대 JSON을 채워 --data로)"); p.add_argument("file")
    p.add_argument("--data", required=True, help="JSON 파일 경로 또는 JSON 글"); p.add_argument("-o", "--output", required=True)
    p.add_argument("--engine", choices=["auto", "com", "direct"], default="direct"); p.add_argument("--dry-run", action="store_true", help="ops만 보이고 저장하지 않음")
    p.add_argument("--keep-going", action="store_true"); p.add_argument("--check", metavar="폴더"); p.add_argument("--no-check", action="store_true")
    p.add_argument("--layout", choices=["auto", "hancom", "none"], default="none")
    p = sub.add_parser("export-json"); p.add_argument("file"); p.add_argument("-o", "--output")
    p = sub.add_parser("import-json"); p.add_argument("file"); p.add_argument("-o", "--output", required=True)
    p = sub.add_parser("write"); p.add_argument("file"); p.add_argument("-o", "--output", required=True)
    p.add_argument("--engine", choices=["auto", "com", "direct"], default="auto", help="direct = 한컴 없이(Markdown만)")
    p.add_argument("--style", choices=["report", "paper"], default="report", help="report=보고서 · paper=2단 논문(요약·3선 표·각주·참고문헌)")
    p.add_argument("--header", help="머리말 글(기본: 첫 제목)")
    p.add_argument("--theme", help="보고서 색: navy(기본)·green·teal·burgundy·gray·orange 또는 #RRGGBB")
    p.add_argument("--cover", action="store_const", const="yes", help="보고서 첫 쪽에 표지를 넣는다")
    p.add_argument("--toc", nargs="?", const="1", choices=["0", "1", "2"], help="표지 다음에 차례 쪽(2면 ### 소제목까지, 0이면 끔)")
    p.add_argument("--polish", action="store_true", help="(기본으로 켜짐 — 옛 인자) 한컴이 있으면 줄 배치를 짜고 낱말 잘림을 다듬는다")
    p.add_argument("--no-polish", action="store_true", help="한컴 줄 배치·다듬기를 하지 않는다")
    p.add_argument("--no-check", action="store_true", help="저장 뒤 검수(쪽 그림·남은 기호·빈 쪽·쪽 끝 제목 등)를 건너뛴다")
    p.add_argument("--check", metavar="폴더", help="검수 쪽 그림을 이 폴더에(기본: 임시 폴더)")
    p.add_argument("--timing", action="store_true", help="단계마다 걸린 초를 찍는다")
    p = sub.add_parser("convert"); p.add_argument("file"); p.add_argument("-o", "--output", required=True)
    p.add_argument("--engine", choices=["auto", "com", "direct"], default="auto",
                   help="direct = 한컴 없이(HWPX ↔ HWP는 우리 변환기 hwpx2hwp·hwp5_to_hwpx). auto = 한컴이 있으면 한컴")
    p.add_argument("--single-file", action="store_true", help=".html --engine com: 스타일·그림을 HTML 안에 넣어 한 파일로(직접 경로는 늘 한 파일)")
    p.add_argument("--plus", action="store_true", help=".html --engine com: 처음부터 한컴 「HTML+」(쪽·단·머리말을 인쇄본 위치 그대로)")
    p = sub.add_parser("edit", help="ops(JSON) 차례로 적용: 글자·문단·스타일·표·그림·머리말·쪽·누름틀·각주·목록·바꾸기·합치기")
    p.add_argument("file", help="고칠 파일, 새 문서면 new"); p.add_argument("-o", "--output", required=True)
    p.add_argument("--ops", help="ops JSON 파일([{...}, ...])"); p.add_argument("--op", action="append", help="ops 하나(JSON 글)")
    p.add_argument("--engine", choices=["auto", "com", "direct"], default="auto")
    p.add_argument("--keep-going", action="store_true", help="실패한 명령이 있어도 계속하고 저장")
    p.add_argument("--check", metavar="폴더", help="저장 뒤 쪽 그림 비교·다시 열기·HWP↔HWPX 왕복 결과를 이 폴더에")
    p.add_argument("--no-check", action="store_true", help="저장 뒤 검수(빈 쪽·남은 기호·넘친 글 등)를 건너뛴다")
    p.add_argument("--layout", choices=["auto", "hancom", "none"], default="auto",
                   help="직접 경로 결과의 줄 배치: auto=한컴이 있으면 한컴으로 다시 짜서 써 둠, none=줄 배치 없이 둠")
    p.add_argument("--timing", action="store_true", help="단계마다 걸린 초를 찍는다")
    p = sub.add_parser("render"); p.add_argument("file"); p.add_argument("-o", "--output", required=True)
    p.add_argument("--dpi", type=int, default=80); p.add_argument("--pages", help="예: 1-3")
    p.add_argument("--engine", choices=["auto", "hancom", "kordoc"], default="auto", help="auto = 한컴이 있으면 한컴, 없으면 kordoc 조판")
    p = sub.add_parser("diff", help="두 문서 글 비교(문단·표 칸 단위, 빈칸 뺀 글자로 맞대 띄어쓰기만 다른 곳은 따로 셈, HWP↔HWPX 섞어도 됨). kordoc 것은 `kordoc compare`")
    p.add_argument("file"); p.add_argument("other"); p.add_argument("--json", action="store_true"); p.add_argument("-o", "--output")
    for name, h in (("lint", "공문서 표기법·공공언어 검수 — kordoc lint 인자 그대로"),
                    ("redact", "개인정보 서식 보존 마스킹(사람이 꼭 다시 확인) — kordoc redact 인자 그대로"),
                    ("kordoc", "그 밖의 kordoc 명령 그대로(generate·patch·seal·tables·crop·profile·levels·validate …)")):
        p = sub.add_parser(name, help=h, add_help=False); p.add_argument("args", nargs=argparse.REMAINDER)
    p = sub.add_parser("compare"); p.add_argument("file"); p.add_argument("other"); p.add_argument("-o", "--output", required=True)
    p.add_argument("--dpi", type=int, default=70)
    p = sub.add_parser("check"); p.add_argument("file"); p.add_argument("--roundtrip", metavar="폴더")
    p = sub.add_parser("outline"); p.add_argument("file")
    p = sub.add_parser("actions"); p.add_argument("query", nargs="?"); p.add_argument("--items", action="store_true")
    p = sub.add_parser("typeset", help="문서 마무리 조판(아무 문서나): 단·단 균형·낱말 끊김·제목 붙이기·외톨이 줄·쪽 맞춤·쪽 나눔")
    p.add_argument("file"); p.add_argument("-o", "--output", required=True)
    p.add_argument("--columns", type=int, help="본문을 N단으로"); p.add_argument("--gap-mm", type=float, default=8.0)
    p.add_argument("--line", action="store_true", help="단 사이에 선"); p.add_argument("--section", type=int, help="이 구역만(1부터)")
    p.add_argument("--balance", action="store_true", help="여러 단 구역의 마지막 쪽 단 높이를 고르게")
    p.add_argument("--fix-words", action="store_true", help="줄 끝에서 잘린 낱말을 자간으로 맞춤")
    p.add_argument("--max-squeeze", type=int, default=10, help="자간 줄이기 한도(%%)"); p.add_argument("--max-stretch", type=int, default=10, help="자간 늘리기 한도(%%)")
    p.add_argument("--keep-headings", action="store_true", help="제목이 쪽·단 끝에 홀로 남지 않게")
    p.add_argument("--no-orphans", action="store_true", help="문단 첫 줄·끝 줄이 홀로 쪽에 남지 않게")
    p.add_argument("--fit-pages", type=int, help="N쪽에 들어가게(문단 간격 → 줄 간격 → 자간 → 본문 글자 크기 순, 한도 안에서)")
    p.add_argument("--break-before", help="이 글(정규식)과 맞는 문단 앞에서 쪽을 나눔")
    p.add_argument("--all", action="store_true", help="--keep-headings --no-orphans --fix-words --balance")
    a = ap.parse_args()
    if getattr(a, "timing", False):
        os.environ["HWP_TIMING"] = "1"
    if os.environ.get("HWP_TIMING") == "1":
        import atexit
        import hwp_hidden
        import hwp_timing
        atexit.register(hwp_timing.total, "전체(숨긴 데스크톱 안)" if hwp_hidden.on_hidden() else "전체")
    if a.cmd == "read" and read_rust(a):
        return
    if may_use_hancom(a):
        import hwp_hidden
        hwp_hidden.reexec_hidden()
    {"read": cmd_read, "info": cmd_info, "replace": cmd_replace, "fields": cmd_fields, "fill": cmd_fill,
     "export-json": cmd_export_json, "import-json": cmd_import_json, "write": cmd_write, "convert": cmd_convert,
     "edit": cmd_edit, "render": cmd_render, "compare": cmd_compare, "check": cmd_check, "outline": cmd_outline,
     "actions": cmd_actions, "diff": cmd_diff, "lint": cmd_kordoc_pass, "redact": cmd_kordoc_pass,
     "kordoc": cmd_kordoc_pass, "form-map": cmd_form_map, "form-fill": cmd_form_fill, "typeset": cmd_typeset}[a.cmd](a)


if __name__ == "__main__":
    main()
