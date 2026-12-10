import collections
import os
import re
import tempfile

import hwpx_direct as X
import hwp_qa_layout

HP, HH, HC = X.HP, X.HH, X.HC
DEFAULT_FONTS = {"바탕", "바탕체", "함초롬바탕", "HCR Batang", "Batang", "BatangChe", "새바탕", "한컴바탕"}
CUT_AS_ERROR = False
LEFTOVER = [
    ("**", re.compile(r"\*\*")),
    ("__", re.compile(r"(^|\s)__\S|\S__(\s|$)")),
    ("# 제목 기호", re.compile(r"^\s*#{1,6}\s")),
    ("| 표 기호", re.compile(r"^\s*\|.*\|\s*$|\S\s\|\s\S.*\s\|\s\S")),
    ("` 코드 기호", re.compile(r"`[^`]+`")),
    ("[글](주소) 링크", re.compile(r"\[[^\]]+\]\((https?://|/|\.)[^)]*\)")),
    ("HTML 엔티티", re.compile(r"&(quot|amp|lt|gt|nbsp|apos|#\d+|#x[0-9a-fA-F]+);")),
    ("& 로 깨진 따옴표", re.compile(r"&[^\s&]{1,20}&")),
]


def _load(path):
    if path.lower().endswith(".hwp"):
        import hwp5_to_hwpx
        tmp = os.path.join(tempfile.mkdtemp(prefix="hwpqa_"), "doc.hwpx")
        hwp5_to_hwpx.convert(path, tmp)
        return X.Hwpx(tmp)
    return X.Hwpx(path)


def _fill(d, bf_id):
    bf = next((b for b in d.reflist("borderFills") if b.get("id") == bf_id), None)
    wb = bf.find(f"{HC}fillBrush/{HC}winBrush") if bf is not None else None
    return wb is not None and wb.get("faceColor", "none").lower() not in ("none", "#ffffff")


def xml_checks(d, strict=True):
    out = []
    lv = "오류" if strict else "경고"
    faces = {}
    for ff in d.reflist("fontfaces"):
        if ff.get("lang") == "HANGUL":
            faces = {f.get("id"): f.get("face") for f in ff.findall(HH + "font")}
    cps = {}
    for cp in d.reflist("charProperties"):
        ref = cp.find(HH + "fontRef")
        cps[cp.get("id")] = (faces.get(ref.get("hangul")) if ref is not None else None, cp.find(HH + "bold") is not None)
    seen = set()
    for p in d.all_paras():
        t = X.para_text(p).replace(X.OBJ, "")
        for name, rx in LEFTOVER:
            m = rx.search(t)
            if m and (name, t[:30]) not in seen:
                seen.add((name, t[:30]))
                a = max(0, m.start() - 12)
                out.append({"수준": "오류", "종류": "남은 기호", "내용": f"{name}: …{t[a:m.end() + 12]}…"})
    fallen = collections.Counter()
    for run in (r for sec in d.sections for r in sec.iter(HP + "run")):
        n = sum(len(tt.text or "") + sum(len(x.tail or "") for x in tt) for tt in run.findall(HP + "t"))
        face = cps.get(run.get("charPrIDRef"), (None, False))[0]
        if n and face in DEFAULT_FONTS:
            fallen[face] += n
    for face, n in fallen.items():
        out.append({"수준": lv, "종류": "기본 바탕 글꼴", "내용": f"'{face}'로 찍힌 글 {n}자 — 글꼴을 지정하지 않은 글"})
    width = d.text_width(d.secprs()[0]) if d.secprs() else None
    for n, tbl in enumerate(d.tables(), 1):
        rows = tbl.findall(HP + "tr")
        cells = [tc for tr in rows for tc in tr.findall(HP + "tc")]
        ncol = max((len(tr.findall(HP + "tc")) for tr in rows), default=0)
        if width and int(tbl.find(HP + "sz").get("width", 0)) > width + X.mm(2):
            out.append({"수준": lv, "종류": "넓은 표", "내용": f"표 {n}: 폭 {int(tbl.find(HP + 'sz').get('width')) / 283.46:.0f}mm"
                                                       f" > 본문 {width / 283.46:.0f}mm"})
        if len(rows) < 2 or ncol < 2 or not strict:
            continue

        def styled(tcs):
            return any(_fill(d, tc.get("borderFillIDRef")) or tc.get("header") == "1" or
                       any(cps.get(r.get("charPrIDRef"), (None, False))[1] for r in tc.iter(HP + "run")) for tc in tcs)
        first_row = rows[0].findall(HP + "tc")
        first_col = [tc for tc in cells if tc.find(HP + "cellAddr") is not None and tc.find(HP + "cellAddr").get("colAddr") == "0"]
        if not styled(first_row) and not styled(first_col):
            out.append({"수준": lv, "종류": "서식 없는 표", "내용": f"표 {n}({len(rows)}줄): 머리줄·첫 칸 모두 음영·굵게가 없음"})
    out += hwp_qa_layout.number_checks(d, lv)
    out += hwp_qa_layout.print_checks(d, lv)
    return out


def page_checks(path, folder, d, dpi=70, tablemap=None):
    import pdfplumber
    from PIL import Image
    from hwp_com import Session
    import hwp_check
    os.makedirs(folder, exist_ok=True)
    stem = os.path.splitext(os.path.basename(path))[0]
    imgs, out = [], []
    with tempfile.TemporaryDirectory() as td, Session() as hwp:
        hwp_check._open(hwp, path)
        n = hwp.PageCount
        pdf = os.path.join(td, "doc.pdf")
        ok = hwp.SaveAs(pdf, "PDF", "")
        npdf = 0
        if ok:
            with pdfplumber.open(pdf) as doc:
                npdf = len(doc.pages)
        if ok and npdf == n:
            import fitz
            with fitz.open(pdf) as doc:
                for i, pg in enumerate(doc):
                    p = os.path.join(folder, f"{stem}_p{i + 1:03d}.png")
                    pg.get_pixmap(dpi=int(dpi * 1.4)).save(p)
                    imgs.append(p)
        else:
            for i in range(n):
                bmp = os.path.join(td, f"{i}.bmp")
                if hwp.CreatePageImage(bmp, i, dpi, 24, "bmp"):
                    p = os.path.join(folder, f"{stem}_p{i + 1:03d}.png")
                    with Image.open(bmp) as im:
                        im.save(p)
                    imgs.append(p)
        if not ok:
            return n, imgs, [{"수준": "경고", "종류": "검수 못 함", "내용": "PDF를 만들지 못해 쪽 검사를 건너뜀"}]
        with pdfplumber.open(pdf) as doc:
            if len(doc.pages) != n:
                return n, imgs, [{"수준": "경고", "종류": "검수 못 함",
                                  "내용": f"PDF 쪽수({len(doc.pages)})가 문서 쪽수({n})와 달라 쪽 검사를 건너뜀(인쇄 모아 찍기 설정?)"}]
            m = d.secprs()[0].find(f"{HP}pagePr/{HP}margin")
            g = {k: int(m.get(k, 0)) / 100 for k in ("left", "right", "top", "bottom", "header", "footer")}
            pages = []
            sizes = collections.Counter()
            for pg in doc.pages:
                top, bot = g["top"] + g["header"] - 4, pg.height - g["bottom"] - g["footer"] + 4
                lines = collections.OrderedDict()
                for ch in pg.chars:
                    if not ch["text"].strip() or not top <= ch["top"] <= bot:
                        continue
                    key = round(ch["top"] / 3)
                    lines.setdefault(key, []).append(ch)
                    sizes[round(ch["size"])] += 1
                over = [ch for ch in pg.chars if ch["text"].strip() and top <= ch["top"] <= bot and
                        (ch["x1"] > pg.width - g["right"] + 6 or ch["x0"] < g["left"] - 6)]
                ink = [max(c["bottom"] for ln in lines.values() for c in ln)] if lines else [top]
                for im in pg.images:
                    if im["top"] >= top - 2 and im["bottom"] <= bot + 6:
                        ink.append(im["bottom"])
                for ob in pg.rects + pg.lines:
                    if ob["top"] >= top - 2 and ob["bottom"] <= bot + 6 and ob["height"] < 0.9 * (bot - top):
                        ink.append(ob["bottom"])
                pages.append((pg, [lines[k] for k in sorted(lines)], over, top, bot, max(ink)))
            relaid = os.path.join(td, "relaid.hwpx")
            relaid_ok = hwp.SaveAs(relaid, "HWPX", "")
            d2 = None
            if relaid_ok:
                try:
                    d2 = X.Hwpx(relaid)
                except Exception:
                    d2 = None
        body = sizes.most_common(1)[0][0] if sizes else 10
        heading = max(body + 1, 12)
        page_texts = [["".join(c["text"] for c in sorted(ln, key=lambda c: c["x0"])) for ln in lines] for _, lines, _, _, _, _ in pages]
        flagged_head = set()
        for i, (pg, lines, over, top, bot, ink) in enumerate(pages, 1):
            texts = page_texts[i - 1]
            is_head = [max(c["size"] for c in ln) >= heading - 0.2 for ln in lines]
            if not lines:
                out.append({"수준": "오류", "종류": "빈 쪽", "쪽": i, "내용": "본문에 글이 없는 쪽"})
            elif all(is_head):
                out.append({"수준": "오류", "종류": "제목만 있는 쪽", "쪽": i, "내용": " / ".join(texts)[:60]})
            elif i < len(pages) and is_head[-1]:
                flagged_head.add(i)
                out.append({"수준": "오류", "종류": "쪽 끝 제목", "쪽": i, "내용": f"'{texts[-1][:40]}'가 쪽 끝에 홀로 남고 내용은 다음 쪽"})
            if over:
                s = "".join(c["text"] for c in over[:20])
                out.append({"수준": "오류", "종류": "여백 밖 글", "쪽": i, "내용": f"본문 여백 밖으로 나간 글 {len(over)}자: {s}"})
        rowpages = hwp_qa_layout.locate_rows(d, page_texts)
        if tablemap is not None:
            tablemap.update(rowpages)
        geo = (pages[0][3], pages[0][4]) if pages else (0, 1)
        try:
            out += hwp_qa_layout.layout_checks(d, rowpages, page_texts, [p[5] for p in pages], geo, flagged_head)
        except Exception as e:
            out.append({"수준": "경고", "종류": "검수 못 함", "내용": f"쪽 배치 검사 중 오류로 건너뜀({type(e).__name__}: {e})"})
        if d2 is None:
            out.append({"수준": "경고", "종류": "검수 못 함", "내용": "한컴이 줄 나눔 정보를 저장하지 못해 낱말 잘림 검사를 건너뜀"})
        elif len(d2.tables()) != len(d.tables()):
            out.append({"수준": "경고", "종류": "검수 못 함", "내용": "한컴이 다시 저장한 문서의 표 수가 달라 낱말 잘림 검사를 건너뜀"})
        else:
            try:
                lv_cut = "오류" if CUT_AS_ERROR else "경고"
                out += hwp_qa_layout.word_cut_checks(d2, rowpages, lv_cut)
            except Exception as e:
                out.append({"수준": "경고", "종류": "검수 못 함", "내용": f"낱말 잘림 검사 중 오류로 건너뜀({type(e).__name__}: {e})"})
    return n, imgs, out


def inspect(path, folder=None, strict=True, pages=True):
    import hwp_tool
    d = _load(path)
    rep = {"문제": xml_checks(d, strict), "쪽수": None, "쪽 그림": []}
    if pages and hwp_tool.hancom_installed():
        folder = folder or os.path.join(tempfile.gettempdir(), "hwp-tool-검수",
                                        os.path.splitext(os.path.basename(path))[0])
        try:
            tmap = {}
            n, imgs, probs = page_checks(path, folder, d, tablemap=tmap)
        except ImportError as e:
            n, imgs, probs = None, [], [{"수준": "경고", "종류": "검수 못 함", "내용": f"쪽 검사에 필요한 모듈이 없음({e.name}) — "
                                                                             "pip install pdfplumber pymupdf"}]
        for q in rep["문제"]:
            if q.get("표") and not q.get("쪽") and q["표"] in tmap:
                rows = tmap[q["표"]]
                if rows and q.get("행", 0) < len(rows) and rows[q.get("행", 0)]:
                    q["쪽"] = rows[q.get("행", 0)]
        rep.update({"쪽수": n, "쪽 그림": imgs, "쪽 그림 폴더": folder})
        rep["문제"] += probs
    elif pages:
        rep["문제"].append({"수준": "경고", "종류": "검수 못 함", "내용": "한컴이 없어 쪽 그림 검사(빈 쪽·쪽 끝 제목·넘친 글)를 못 함"})
    return rep


def summary(rep):
    errs = [p for p in rep["문제"] if p["수준"] == "오류"]
    lines = [f"검수: 오류 {len(errs)}건 · 경고 {len(rep['문제']) - len(errs)}건" + (f" · {rep['쪽수']}쪽" if rep["쪽수"] else "")]
    for p in rep["문제"]:
        lines.append(f"  [{p['수준']}] {p['종류']}" + (f" ({p['쪽']}쪽)" if p.get("쪽") else "") + f": {p['내용']}")
    if rep.get("쪽 그림 폴더"):
        lines.append(f"  쪽 그림: {rep['쪽 그림 폴더']} — 넘기기 전에 직접 열어 본다")
    return lines
