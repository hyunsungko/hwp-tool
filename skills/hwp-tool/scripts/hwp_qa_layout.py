import collections
import re

import hwpx_direct as X
import hwp_typeset as ts

HP, HH, HC = X.HP, X.HH, X.HC

TOTALS_ALL = {"합계", "총계", "총합계"}
TOTALS_PART = {"소계", "계"}
TOTALS = TOTALS_ALL | TOTALS_PART
SKIP_HEAD = re.compile(r"%|률|율|비율|비중|구성비|평균|표준|편차|지수|최고|최저|변별|차이|증감|정답|난이도|해석|순위|연도|년도|번호|순번|연번|등급|단가|점수")
NUM = re.compile(r"([△▲▼\-−–+]?)\(?([\d,]*\d(?:\.\d+)?)\)?(%p|%|원|천원|백만원|억원|조원|명|건|개|점|회|시간|차시|곳|개소)?")
NOTE_MARK = re.compile(r"^(주\s*[:：]|\*|＊|※|자료\s*[:：]|출처\s*[:：]|비고\s*[:：]|\[주\]|주\d?\))")
HEAD_MARK = re.compile(r"^([■□◆◇▣▶●○▪]|\[.{1,40}\]$|\d{1,2}[.)]\s|[가-하][.)]\s)")
PCT = ("%", "%p")


class Cell:
    __slots__ = ("r", "c", "rs", "cs", "t", "tc", "header")

    def __init__(self, r, c, rs, cs, t, tc, header):
        self.r, self.c, self.rs, self.cs, self.t, self.tc, self.header = r, c, rs, cs, t, tc, header


def norm(s):
    return re.sub(r"[\s ￼]+", "", s or "")


def cell_text(tc):
    sub = tc.find(HP + "subList")
    if sub is None:
        return ""
    return "".join(X.para_text(p).replace(X.OBJ, "") for p in sub.findall(HP + "p")).strip()


def cells_of(tbl):
    out = []
    for ri, tr in enumerate(tbl.findall(HP + "tr")):
        for tc in tr.findall(HP + "tc"):
            a, s = tc.find(HP + "cellAddr"), tc.find(HP + "cellSpan")
            r = int(a.get("rowAddr", ri)) if a is not None else ri
            c = int(a.get("colAddr", 0)) if a is not None else 0
            rs = int(s.get("rowSpan", 1)) if s is not None else 1
            cs = int(s.get("colSpan", 1)) if s is not None else 1
            out.append(Cell(r, c, rs, cs, cell_text(tc), tc, tc.get("header") == "1"))
    return out


def title_of(cells):
    if not cells:
        return ""
    first = min(c.r for c in cells)
    parts = [c.t for c in sorted((c for c in cells if c.r == first), key=lambda c: c.c) if c.t]
    s = re.sub(r"\s+", " ", "·".join(parts))
    return s if len(s) <= 20 else s[:20] + "…"


def is_nested(tbl):
    return any(a.tag == HP + "tc" for a in tbl.iterancestors())


def parse_num(t):
    s = norm(t)
    if not s:
        return None
    m = NUM.fullmatch(s)
    if not m:
        return None
    v = float(m.group(2).replace(",", ""))
    if m.group(1) in ("△", "▲", "▼", "-", "−", "–"):
        v = -v
    dec = len(m.group(2).split(".")[1]) if "." in m.group(2) else 0
    return v, dec, m.group(3) or ""


def fmt(v, dec):
    return f"{v:,.{dec}f}"


def number_checks(d, lv):
    out = []
    for k, tbl in enumerate(d.tables(), 1):
        if is_nested(tbl):
            continue
        cells = cells_of(tbl)
        if len(cells) < 4:
            continue
        title = title_of(cells)
        anchor = {(c.r, c.c): c for c in cells}
        byrow = collections.defaultdict(list)
        for c in cells:
            byrow[c.r].append(c)
        header_rows = {r for r, cs_ in byrow.items() if cs_ and all(c.header for c in cs_)}
        total_rows = {}
        col_labels = []
        for c in cells:
            t = norm(c.t)
            if t not in TOTALS:
                continue
            right = [x for x in byrow[c.r] if x.c >= c.c + c.cs and parse_num(x.t)]
            if right and c.r not in total_rows:
                total_rows[c.r] = (t, c)
            elif not right:
                below = [x for x in cells if x.c == c.c and x.r > c.r and parse_num(x.t)]
                if len(below) >= 2:
                    col_labels.append(c)

        def head_of(j, row_limit):
            return " ".join(x.t for x in cells if x.c <= j < x.c + x.cs and x.r < row_limit and x.t and not parse_num(x.t))

        def col_ok(j, first_row):
            return not SKIP_HEAD.search(head_of(j, first_row))

        for r, (lab, lc) in sorted(total_rows.items()):
            right = sorted((x for x in byrow[r] if x.c >= lc.c + lc.cs), key=lambda x: x.c)
            for x in right:
                pn = parse_num(x.t)
                if not pn or pn[2] in PCT:
                    continue
                j = x.c
                prev = [i for i in total_rows if i < r]
                start = max(prev) + 1 if prev else 0
                seg, detail, prior = [], [], []
                span_bad = False
                for i in range(r):
                    y = anchor.get((i, j))
                    if y is None or i in header_rows:
                        continue
                    py = parse_num(y.t)
                    if not py or py[2] in PCT:
                        continue
                    if y.rs > 1:
                        span_bad = True
                    if i in total_rows:
                        prior.append(py)
                    else:
                        detail.append(py)
                        if i >= start:
                            seg.append(py)
                if span_bad:
                    continue
                first_row = min([i for i in range(r) if anchor.get((i, j)) and parse_num(anchor[(i, j)].t) and i not in total_rows] or [r])
                if not col_ok(j, first_row):
                    continue
                pool = [seg, prior, detail] if lab in TOTALS_ALL else [seg]
                cands = [p for p in pool if len(p) >= 2]
                if not cands:
                    continue
                shown = cands[0]
                dec = max([p[1] for p in shown] + [pn[1]])

                def near(cand):
                    dc = max([p[1] for p in cand] + [pn[1]])
                    return abs(sum(p[0] for p in cand) - pn[0]) <= (0.5 * 10 ** -dc * (len(cand) + 1) if dc else 0) + 1e-9
                if any(near(cand) for cand in cands):
                    continue
                if min(p[0] for p in shown) <= pn[0] <= max(p[0] for p in shown):
                    continue
                total = sum(p[0] for p in shown)
                what = "바로 위 묶음의 줄들" if shown is seg and prev else "위 줄들"
                out.append({"수준": lv, "종류": "표 합계", "표": k, "행": r,
                            "내용": f"표 {k}({title}) 줄 {r + 1} 열 {j + 1}: {lab} 줄에 적힌 값 {x.t.strip()} — "
                                    f"{what}({len(shown)}개)을 더하면 {fmt(total, dec)}. 머리글 「{head_of(j, first_row)[:20]}」"})
        for lc in col_labels:
            c0 = lc.c
            rows = sorted({x.r for x in cells if x.c == c0 and x.r > lc.r and parse_num(x.t)})
            first_row = min(rows) if rows else lc.r + 1
            use = [j for j in range(1, c0) if col_ok(j, first_row)]
            bad, tested = [], 0
            for i in rows:
                if i in header_rows:
                    continue
                w = parse_num(anchor[(i, c0)].t) if (i, c0) in anchor else None
                if not w or w[2] in PCT:
                    continue
                parts = []
                for j in use:
                    y = anchor.get((i, j))
                    py = parse_num(y.t) if y is not None else None
                    if py and py[2] not in PCT:
                        parts.append(py)
                if len(parts) < 2:
                    continue
                tested += 1
                dec = max([p[1] for p in parts] + [w[1]])
                tol = (0.5 * 10 ** -dec * (len(parts) + 1) if dec else 0) + 1e-9
                s = sum(p[0] for p in parts)
                if abs(s - w[0]) > tol:
                    bad.append((i, anchor[(i, c0)].t.strip(), s, dec))
            if tested >= 3 and len(bad) >= 0.8 * tested:
                continue
            for i, wt, s, dec in bad[:6]:
                out.append({"수준": lv, "종류": "표 합계", "표": k, "행": i,
                            "내용": f"표 {k}({title}) 줄 {i + 1} 열 {c0 + 1}: {norm(lc.t)} 열에 적힌 값 {wt} — "
                                    f"왼쪽 숫자 열들을 더하면 {fmt(s, dec)}"})
    return out


def _lum(c):
    r, g, b = (int(c[i:i + 2], 16) / 255 for i in (1, 3, 5))
    k = lambda v: v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4
    return 0.2126 * k(r) + 0.7152 * k(g) + 0.0722 * k(b)


def contrast(a, b):
    la, lb = sorted((_lum(a), _lum(b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)


def _hex(v):
    return v.upper() if isinstance(v, str) and re.fullmatch(r"#[0-9a-fA-F]{6}", v) else None


def _fill_of(bf):
    if bf.find(f"{HC}fillBrush/{HC}imgBrush") is not None:
        return "?"
    g = bf.find(f"{HC}fillBrush/{HC}gradation")
    if g is not None:
        cols = [_hex(c.get("value")) for c in g.findall(HC + "color")]
        cols = [c for c in cols if c]
        return cols or "?"
    wb = bf.find(f"{HC}fillBrush/{HC}winBrush")
    return _hex(wb.get("faceColor")) if wb is not None else None


def print_checks(d, lv):
    out = []
    cps = {cp.get("id"): (int(cp.get("height", 1000)), _hex(cp.get("textColor")), _hex(cp.get("shadeColor")))
           for cp in d.reflist("charProperties")}
    bfs = {bf.get("id"): _fill_of(bf) for bf in d.reflist("borderFills")}
    pps = {}
    for pp in d.reflist("paraProperties"):
        b = pp.find(HH + "border")
        pps[pp.get("id")] = bfs.get(b.get("borderFillIDRef")) if b is not None else None
    tindex = {t: i for i, t in enumerate(d.tables(), 1)}
    tinfo = {}

    def table_info(tbl):
        if tbl not in tinfo:
            tinfo[tbl] = title_of(cells_of(tbl))
        return tinfo[tbl]

    def back_of(p):
        for a in p.iterancestors():
            if a.tag == HP + "tc":
                f = bfs.get(a.get("borderFillIDRef"))
                if f:
                    return f
            elif a.tag != HP + "p":
                bf = a.find(HC + "fillBrush")
                if bf is not None:
                    wb = bf.find(HC + "winBrush")
                    f = _hex(wb.get("faceColor")) if wb is not None else None
                    if f:
                        return f
        return pps.get(p.get("paraPrIDRef"))

    groups = collections.OrderedDict()
    smalls = collections.OrderedDict()
    for sec in d.sections:
        for p in sec.iter(HP + "p"):
            back, back_done, loc = None, False, None
            for run in p.findall(HP + "run"):
                txt = "".join("".join(t.itertext()) for t in run.findall(HP + "t")).strip()
                if not txt:
                    continue
                h, col, shade = cps.get(run.get("charPrIDRef"), (1000, "#000000", None))
                if not back_done:
                    back, back_done = back_of(p), True
                    tc = next((a for a in p.iterancestors() if a.tag == HP + "tc"), None)
                    if tc is not None:
                        tbl = tc.getparent().getparent()
                        ad = tc.find(HP + "cellAddr")
                        loc = (tindex.get(tbl), int(ad.get("rowAddr", 0)) if ad is not None else 0,
                               int(ad.get("colAddr", 0)) if ad is not None else 0, tbl)
                bg = shade if shade and shade != "#FFFFFF" else back
                if bg == "?":
                    bg = None
                bgs = bg if isinstance(bg, list) else [bg or "#FFFFFF"]
                if col:
                    ratio = min(contrast(col, b) for b in bgs)
                    if ratio < 3:
                        key = (loc[0] if loc else None, col, tuple(bgs))
                        g = groups.setdefault(key, {"loc": loc, "n": 0, "ex": txt, "ratio": ratio, "cells": set(), "p": p})
                        g["n"] += len(txt)
                        if loc:
                            g["cells"].add((loc[1], loc[2]))
                if h < 800:
                    g = smalls.setdefault(loc[0] if loc else None, {"loc": loc, "n": 0, "ex": txt, "h": h, "p": p})
                    g["n"] += len(txt)
    body_no = {p: i for i, p in enumerate(d.body())}

    def top_no(p):
        top = p
        for a in p.iterancestors():
            if a.tag == HP + "p":
                top = a
        return body_no.get(top)

    def where(g):
        loc = g["loc"]
        if loc and loc[0]:
            extra = f" 외 {len(g['cells']) - 1}곳" if len(g.get("cells", ())) > 1 else ""
            return f"표 {loc[0]}({table_info(loc[3])}) 줄 {loc[1] + 1} 열 {loc[2] + 1}{extra}", loc[0], loc[1]
        n = top_no(g["p"])
        snippet = X.para_text(g["p"]).replace(X.OBJ, "").strip()[:10]
        return f"본문 문단 {n if n is not None else '?'}(0부터, 「{snippet}…」)", None, None

    for key, g in list(groups.items())[:8]:
        w, k, r = where(g)
        bgtxt = "/".join(b or "#FFFFFF" for b in key[2])
        item = {"수준": lv, "종류": "인쇄 대비",
                "내용": f"{w}: 글자색 {key[1]}이 바탕 {bgtxt}과 대비 {g['ratio']:.1f}:1로 낮아 인쇄하면 읽기 어려움(3 이상 필요) — 「{g['ex'][:12]}」 등 {g['n']}자"}
        if k:
            item.update({"표": k, "행": r})
        out.append(item)
    if len(groups) > 8:
        out.append({"수준": lv, "종류": "인쇄 대비", "내용": f"그 밖에도 대비가 낮은 곳이 {len(groups) - 8}군데 더 있음"})
    for key, g in list(smalls.items())[:6]:
        w, k, r = where(g)
        item = {"수준": "경고", "종류": "작은 글자", "내용": f"{w}: {g['h'] / 100:g}pt 글자(8pt 미만) {g['n']}자 — 「{g['ex'][:12]}」"}
        if k:
            item.update({"표": k, "행": r})
        out.append(item)
    return out


def _fill_row_pages(rows):
    known = [p for p in rows if p]
    if not known:
        return rows
    cur = known[0]
    for i, p in enumerate(rows):
        if p:
            cur = p
        else:
            rows[i] = cur
    return rows


def locate_rows(d, texts):
    streams = ["".join(norm(t) for t in pg) for pg in texts]
    out = {}
    pg, off = 0, 0
    for k, tbl in enumerate(d.tables(), 1):
        if is_nested(tbl):
            continue
        rows = []
        for ri, tr in enumerate(tbl.findall(HP + "tr")):
            key = ""
            for tc in tr.findall(HP + "tc")[:3]:
                t = norm(cell_text(tc))
                if t:
                    key = t[:3]
                    break
            found = None
            if len(key) >= 2:
                span = 4 if ri == 0 else 2
                for q in range(pg, min(len(streams), pg + span)):
                    idx = streams[q].find(key, off if q == pg else 0)
                    if idx >= 0:
                        found = (q, idx + len(key))
                        break
            if found:
                pg, off = found
                rows.append(pg + 1)
            else:
                rows.append(None)
        out[k] = _fill_row_pages(rows)
    return out


def word_cut_checks(d2, rowpages, lv):
    out = []
    tindex = {t: i for i, t in enumerate(d2.tables(), 1)}
    groups = collections.OrderedDict()
    for p in d2.all_paras():
        t, iss = ts.issues_of(d2, p)
        iss = [x for x in iss if x["kind"] == "split" and t[x["pos"] - 1] not in ",ㆍ·"]
        if not iss:
            continue
        tc = next((a for a in p.iterancestors() if a.tag == HP + "tc"), None)
        if tc is None:
            if ts.word_wrapped(d2, p):
                for x in iss:
                    w = t[x["a"]:x["pos"]] + "/" + t[x["pos"]:x["b"]]
                    groups.setdefault((None, 0, w), {"rows": [], "tbl": None, "p": t[:12]})
            continue
        tbl = tc.getparent().getparent()
        ad = tc.find(HP + "cellAddr")
        r, c = int(ad.get("rowAddr", 0)), int(ad.get("colAddr", 0))
        for x in iss:
            w = t[x["a"]:x["pos"]] + "/" + t[x["pos"]:x["b"]]
            g = groups.setdefault((tindex.get(tbl), c, w), {"rows": [], "tbl": tbl})
            if r not in g["rows"]:
                g["rows"].append(r)
    titles = {}
    for (k, c, w), g in list(groups.items())[:100]:
        if k is None:
            out.append({"수준": "경고", "종류": "낱말 잘림", "내용": f"본문 「{g['p']}…」: 낱말이 줄 끝에서 잘림 「{w}」"})
            continue
        if k not in titles:
            titles[k] = title_of(cells_of(g["tbl"]))
        rows = sorted(g["rows"])
        rp = rowpages.get(k) or []
        page = rp[rows[0]] if rows and rows[0] < len(rp) else None
        rtxt = "·".join(str(r + 1) for r in rows[:6]) + (f" 외 {len(rows) - 6}줄" if len(rows) > 6 else "")
        item = {"수준": lv, "종류": "낱말 잘림", "표": k, "행": rows[0],
                "내용": f"표 {k}({titles[k]}) 줄 {rtxt} 열 {c + 1}: 낱말이 줄 끝에서 잘림 「{w}」 — 열 너비를 넓히거나 글자 수를 줄이세요"}
        if page:
            item["쪽"] = page
        out.append(item)
    if len(groups) > 100:
        out.append({"수준": "경고", "종류": "낱말 잘림", "내용": f"잘린 낱말이 {len(groups) - 100}곳 더 있음"})
    return out


def _owner_top(d, el):
    p = d.owner_para(el)
    if p is None or p.getparent() is None or any(a.tag == HP + "tc" for a in p.iterancestors()):
        return None
    return p


def _para_info(n):
    t = X.para_text(n).replace(X.OBJ, "").strip()
    one = False
    tb = n.find(f"{HP}run/{HP}tbl")
    if tb is not None:
        one = len(tb.findall(HP + "tr")) == 1
        if not t:
            t = "".join(cell_text(tc) for tc in tb.iter(HP + "tc")).strip()
    return t, one


def _next_texts(p, limit=2):
    out = []
    n = p.getnext() if p is not None else None
    while n is not None and len(out) < limit:
        if n.tag == HP + "p":
            t, _ = _para_info(n)
            if t:
                out.append(t)
        n = n.getnext()
    return out


def _prev_texts(p, limit=3):
    out = []
    n = p.getprevious() if p is not None else None
    while n is not None and len(out) < limit:
        if n.tag == HP + "p":
            t, one = _para_info(n)
            if t:
                out.append((t, one))
        n = n.getprevious()
    return out


def _heading_like(t, one_row_table):
    s = t.strip()
    if len(s) > 60:
        return False
    if one_row_table or HEAD_MARK.match(s):
        return True
    return len(s) <= 30 and not re.search(r"(다|요|음|함)[.)]?$", s)


def layout_checks(d, rowpages, texts, ink_bottoms, geo, flagged_head):
    out = []
    npg = len(texts)
    top, bot = geo
    last_lines = [norm("".join(texts[i][-5:])) for i in range(npg)]
    first_line = [texts[i][0] if texts[i] else "" for i in range(npg)]
    for k, tbl in enumerate(d.tables(), 1):
        if is_nested(tbl):
            continue
        rows = tbl.findall(HP + "tr")
        rp = rowpages.get(k)
        if len(rows) < 2 or not rp or len(rp) != len(rows):
            continue
        cells = cells_of(tbl)
        title = title_of(cells)
        byrow = collections.defaultdict(list)
        for c in cells:
            byrow[c.r].append(c)
        hdr = {r for r, cs_ in byrow.items() if all(c.header for c in cs_)}
        body = [i for i in range(len(rows)) if i not in hdr]
        pages = [rp[i] for i in body if rp[i]]
        if not pages:
            continue
        p1, p2 = min(pages), max(pages)
        para = _owner_top(d, tbl)
        if p2 > p1:
            a = sum(1 for i in body if rp[i] == p1)
            b = sum(1 for i in body if rp[i] == p2)
            if min(a, b) <= 2:
                out.append({"수준": "경고", "종류": "표 쪽 걸침", "쪽": p1, "표": k, "행": body[0],
                            "내용": f"표 {k}({title}): {p1}쪽에 {a}줄, {p2}쪽에 {b}줄만 걸쳐 표가 쪼개짐 — "
                                    f"표 앞에 쪽 나누기를 넣거나 앞 문단을 줄여 한 쪽에 모으세요"})
        first_pg = rp[body[0]] if body and rp[body[0]] else p1
        if para is not None and first_pg > 1:
            for idx, (t, one) in enumerate(_prev_texts(para, 2)):
                if re.match(r"^\s*[<〈\[]?\s*그림", t):
                    break
                if not _heading_like(t, one):
                    continue
                key = norm(t)[:8]
                if len(key) >= 3 and key in last_lines[first_pg - 2] and (first_pg - 1) not in flagged_head:
                    out.append({"수준": "오류", "종류": "쪽 끝 표 제목", "쪽": first_pg - 1, "표": k, "행": body[0],
                                "내용": f"표 {k}({title})의 제목 「{t[:30]}」이 {first_pg - 1}쪽 끝에 홀로 남고 "
                                        f"표는 {first_pg}쪽에서 시작 — 제목과 표를 같은 쪽에 두세요(쪽 나누기를 제목 앞으로)"})
                    flagged_head.add(first_pg - 1)
                break
        last_pg = max((rp[i] for i in body if rp[i]), default=p2)
        if para is not None and last_pg < npg:
            nx = _next_texts(para, 2)
            fl = first_line[last_pg].strip()
            if nx and NOTE_MARK.match(nx[0]) and NOTE_MARK.match(fl) and norm(fl)[:10] == norm(nx[0])[:10]:
                out.append({"수준": "경고", "종류": "표 주석 분리", "쪽": last_pg + 1, "표": k, "행": len(rows) - 1,
                            "내용": f"{last_pg + 1}쪽 맨 위: 표 {k}({title})의 주석 「{nx[0][:24]}…」이 표가 있는 {last_pg}쪽에서 떨어져 나옴 — "
                                    f"표 마지막 줄과 주석을 같은 쪽에 두세요"})
    h = bot - top
    for i in range(npg - 1):
        if h <= 0 or not texts[i]:
            continue
        empty = 1 - (ink_bottoms[i] - top) / h
        if empty >= 1 / 3:
            nxt = first_line[i + 1].strip()[:20]
            out.append({"수준": "경고", "종류": "쪽 아래 빈 곳", "쪽": i + 1,
                        "내용": f"쪽 아래 {empty * 100:.0f}%가 빔 — 다음 쪽 첫 줄 「{nxt}」(표·그림·쪽 나누기가 통째로 넘어갔는지 확인)"})
    return out


def break_before_titles(path, out, table_nums):
    d = X.Hwpx(path)
    tables = d.tables()
    done = 0
    for k in table_nums:
        if not 1 <= k <= len(tables):
            continue
        tbl = tables[k - 1]
        pos = tbl.find(HP + "pos")
        if pos is None or pos.get("treatAsChar") == "1":
            continue
        pos.attrib.update({"treatAsChar": "1", "vertRelTo": "PARA", "horzRelTo": "COLUMN", "vertOffset": "0",
                           "horzOffset": "0", "horzAlign": "LEFT"})
        p = _owner_top(d, tbl)
        if p is not None:
            p.set("pageBreak", "0")
            d.touch(p)
        done += 1
    if done:
        d.save(out)
    return done
