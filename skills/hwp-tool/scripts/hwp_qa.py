import json
import os
import subprocess
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
EXE = os.path.join(HERE, "bin", "hwp-check.exe" if os.name == "nt" else "hwp-check")
CUT_AS_ERROR = False
LAYOUT_FROM = os.environ.get("HWP_QA_LAYOUT", "hwpx")
XML_CHECKS = ["leftover", "default_font", "wide", "unstyled", "totals", "contrast"]
PAGE_CHECKS = ["pages", "table_pages", "word_cut"]


def _hwpx(path):
    if path.lower().endswith(".hwp"):
        import hwp5_to_hwpx
        tmp = os.path.join(tempfile.mkdtemp(prefix="hwpqa_"), "doc.hwpx")
        hwp5_to_hwpx.convert(path, tmp)
        return tmp
    return path


def run_exe(hwpx, strict=True, layout=None, relaid=None, only=None, skip=None, pages=None):
    if not os.path.exists(EXE):
        return [{"수준": "경고", "종류": "검수 못 함", "내용": f"검사 프로그램이 없음({EXE}) — rs/hwp-check를 빌드해 bin에 두세요"}]
    args = [EXE, hwpx]
    tmp = None
    if layout is not None:
        fd, tmp = tempfile.mkstemp(suffix=".json")
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            json.dump(layout, f, ensure_ascii=False)
        args += ["--layout", tmp]
    if relaid:
        args += ["--relaid", relaid]
    if pages and layout is None and relaid:
        args += ["--layout-from", "hwpx", "--pages", str(pages)]
    if not strict:
        args.append("--lenient")
    if CUT_AS_ERROR:
        args.append("--cut-error")
    if only:
        args += ["--only", ",".join(only)]
    if skip:
        args += ["--skip", ",".join(skip)]
    try:
        r = subprocess.run(args, capture_output=True, timeout=120)
    finally:
        if tmp:
            os.remove(tmp)
    if r.returncode != 0:
        return [{"수준": "경고", "종류": "검수 못 함", "내용": "검사 실패: " + r.stderr.decode("utf-8", "replace").strip()[:200]}]
    return json.loads(r.stdout.decode("utf-8"))


def xml_checks(d, strict=True):
    if isinstance(d, str):
        return run_exe(_hwpx(d), strict, only=XML_CHECKS)
    with tempfile.TemporaryDirectory() as td:
        p = os.path.join(td, "d.hwpx")
        d.save(p)
        return run_exe(p, strict, only=XML_CHECKS)


_LAID = {}
_DONE = {}
_FOUND = {}
_WORK = None


def _key(path):
    import hashlib
    with open(path, "rb") as f:
        return hashlib.sha1(f.read()).hexdigest()


def _workdir():
    global _WORK
    if _WORK is None:
        import atexit
        import shutil
        _WORK = tempfile.mkdtemp(prefix="hwpqa_laid_")
        atexit.register(shutil.rmtree, _WORK, True)
    return _WORK


def export_open(hwp, path):
    import hwp_timing
    k = _key(path)
    if k in _LAID:
        return
    base = os.path.join(_workdir(), k)
    n = hwp.PageCount
    relaid = base + ".hwpx"
    if not hwp.SaveAs(relaid, "HWPX", ""):
        relaid = None
    ok = False
    if LAYOUT_FROM != "hwpx" or not relaid or _multicol(relaid):
        with hwp_timing.stage("PDF 내보내기"):
            ok = hwp.SaveAs(base + ".pdf", "PDF", "")
    _LAID[k] = (n, base + ".pdf" if ok else None, relaid)


def map_lines(hwpx, n):
    fd, out = tempfile.mkstemp(suffix=".json")
    os.close(fd)
    try:
        r = subprocess.run([EXE, hwpx, "--relaid", hwpx, "--layout-from", "hwpx", "--pages", str(n), "--only", "pages"],
                           capture_output=True, timeout=120, env=dict(os.environ, HWP_CHECK_MAP_OUT=out))
        if r.returncode or not os.path.getsize(out):
            return None
        with open(out, encoding="utf-8") as f:
            pages = json.load(f)["pages"]
    finally:
        os.remove(out)
    texts = []
    for pg in pages:
        lines = {}
        for c in pg["chars"]:
            lines.setdefault(round(c[3] / 3), []).append(c)
        texts.append(["".join(c[0] for c in sorted(lines[k], key=lambda c: c[1])) for k in sorted(lines)])
    return texts


def laid_texts(path):
    if LAYOUT_FROM != "hwpx":
        return None
    from hwp_com import Session
    import hwp_check
    with tempfile.TemporaryDirectory() as td:
        laid = os.path.join(td, "doc.hwpx")
        with Session() as hwp:
            hwp_check._open(hwp, path)
            n = hwp.PageCount
            if not hwp.SaveAs(laid, "HWPX", ""):
                return None
        if _multicol(laid):
            return None
        return map_lines(laid, n)


def _multicol(hwpx):
    import re
    import zipfile
    with zipfile.ZipFile(hwpx) as z:
        for f in z.namelist():
            if not f.startswith("Contents/section"):
                continue
            s = z.read(f).decode("utf-8", "replace")
            if not re.search(r'colCount="([2-9]|\d\d)"', s):
                continue
            a = lambda t, k: int((re.search(k + r'="(\d+)"', t) or re.search("(0)", "0")).group(1))
            pp = re.search(r"<hp:pagePr [^>]*>", s).group(0)
            mg = re.search(r"<hp:margin [^>]*>", s).group(0)
            w = a(pp, "height") if 'landscape="NARROWLY"' in pp else a(pp, "width")
            text_w = w - a(mg, "left") - a(mg, "right") - a(mg, "gutter")
            parts = re.split(r"(<hp:colPr [^>]*>)", s)
            col_w = text_w
            for part in parts:
                if part.startswith("<hp:colPr "):
                    n, g = max(a(part, "colCount"), 1), a(part, "sameGap")
                    col_w = (text_w - g * (n - 1)) / n
                    continue
                for tag, w in re.findall(r'(<hp:(?:tbl|pic|rect|container|ole|equation)\b[^>]*>)\s*<hp:sz width="(\d+)"', part):
                    if col_w < text_w and int(w) > col_w + 100 and not re.search(r'rowCnt="1"', tag):
                        return True
    return False


def _laid(path):
    import hwp_timing
    from hwp_com import Session
    import hwp_check
    k = _key(path)
    if k not in _LAID:
        with Session() as hwp:
            with hwp_timing.stage("검수용 한컴 열기"):
                hwp_check._open(hwp, path)
            export_open(hwp, path)
    return k, _LAID[k]


def _images(path, folder, pdf, n, dpi):
    import hwp_timing
    os.makedirs(folder, exist_ok=True)
    stem = os.path.splitext(os.path.basename(path))[0]
    imgs = []
    with hwp_timing.stage("쪽 그림 내보내기"):
        if pdf:
            import fitz
            with fitz.open(pdf) as doc:
                if len(doc) == n:
                    for i, pg in enumerate(doc):
                        p = os.path.join(folder, f"{stem}_p{i + 1:03d}.png")
                        pg.get_pixmap(dpi=int(dpi * 1.4)).save(p)
                        imgs.append(p)
                    return imgs
        from PIL import Image
        from hwp_com import Session
        import hwp_check
        with tempfile.TemporaryDirectory() as td, Session() as hwp:
            hwp_check._open(hwp, path)
            for i in range(n):
                bmp = os.path.join(td, f"{i}.bmp")
                if hwp.CreatePageImage(bmp, i, int(dpi * 1.4), 24, "bmp"):
                    p = os.path.join(folder, f"{stem}_p{i + 1:03d}.png")
                    with Image.open(bmp) as im:
                        im.save(p)
                    imgs.append(p)
    return imgs


def layout_of(pdf, n):
    import pdfplumber
    if not pdf:
        return None, [{"수준": "경고", "종류": "검수 못 함", "내용": "PDF를 만들지 못해 쪽 검사를 건너뜀"}]
    with pdfplumber.open(pdf) as doc:
        if len(doc.pages) != n:
            return None, [{"수준": "경고", "종류": "검수 못 함",
                           "내용": f"PDF 쪽수({len(doc.pages)})가 문서 쪽수({n})와 달라 쪽 검사를 건너뜀(인쇄 모아 찍기 설정?)"}]
        pages = []
        for pg in doc.pages:
            pages.append({
                "w": pg.width, "h": pg.height,
                "chars": [[c["text"], c["x0"], c["x1"], c["top"], c["bottom"], c["size"]] for c in pg.chars if c["text"].strip()],
                "imgs": [[im["top"], im["bottom"]] for im in pg.images],
                "rects": [[ob["top"], ob["bottom"], ob["height"]] for ob in pg.rects + pg.lines],
            })
    return {"단위": "pt", "pages": pages}, []


def page_checks(path, folder, dpi=70):
    import hwp_timing
    k, (n, pdf, relaid) = _laid(path)
    imgs = _images(path, folder, pdf, n, dpi) if folder else []
    if LAYOUT_FROM == "hwpx" and relaid and not pdf:
        return n, imgs, None, relaid, []
    if k not in _DONE:
        with hwp_timing.stage("PDF 읽기"):
            _DONE[k] = layout_of(pdf, n)
    layout, warn = _DONE[k]
    return n, imgs, layout, relaid, [dict(w) for w in warn]


def inspect(path, folder=None, strict=True, pages=True, images=True):
    import hwp_tool
    import hwp_timing
    hwpx = _hwpx(path)
    rep = {"문제": [], "쪽수": None, "쪽 그림": []}
    layout = relaid = n = None
    if pages and hwp_tool.hancom_installed():
        folder = (folder or os.path.join(tempfile.gettempdir(), "hwp-tool-검수",
                                         os.path.splitext(os.path.basename(path))[0])) if images else None
        try:
            n, imgs, layout, relaid, warn = page_checks(path, folder)
        except ImportError as e:
            n, imgs, warn = None, [], [{"수준": "경고", "종류": "검수 못 함", "내용": f"쪽 검사에 필요한 모듈이 없음({e.name}) — "
                                                                       "pip install pdfplumber pymupdf"}]
        rep.update({"쪽수": n, "쪽 그림": imgs, "쪽 그림 폴더": folder})
        rep["문제"] += warn
    elif pages:
        rep["문제"].append({"수준": "경고", "종류": "검수 못 함", "내용": "한컴이 없어 쪽 그림 검사(빈 쪽·쪽 끝 제목·넘친 글)를 못 함"})
    ck = (_key(hwpx), strict, layout is not None, relaid is not None)
    if ck not in _FOUND:
        with hwp_timing.stage("검사"):
            _FOUND[ck] = run_exe(hwpx, strict, layout, relaid, pages=n if LAYOUT_FROM == "hwpx" else None)
    found = [dict(q) for q in _FOUND[ck]]
    for q in found:
        q.pop("검사", None)
    rep["문제"] = found + rep["문제"]
    return rep


def summary(rep):
    errs = [p for p in rep["문제"] if p["수준"] == "오류"]
    lines = [f"검수: 오류 {len(errs)}건 · 경고 {len(rep['문제']) - len(errs)}건" + (f" · {rep['쪽수']}쪽" if rep["쪽수"] else "")]
    for p in rep["문제"]:
        lines.append(f"  [{p['수준']}] {p['종류']}" + (f" ({p['쪽']}쪽)" if p.get("쪽") else "") + f": {p['내용']}")
    if rep.get("쪽 그림 폴더"):
        lines.append(f"  쪽 그림: {rep['쪽 그림 폴더']} — 넘기기 전에 직접 열어 본다")
    return lines
