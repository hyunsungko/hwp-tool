import math
import os
import re
import shutil
import tempfile

from hwpx_direct import HC, HH, HP, Hwpx, explode, implode

OPEN_OPT = "forceopen:true;versionwarning:false"

NEGATIVE_RX = re.compile(
    r"((?<![가-힣])[가-힣]*지\s?(?:않은|않는)|(?<![가-힣])(?:거리가|관계가|관련이)\s?(?:먼|없는)|관계없는|관련없는|"
    r"잘못\s?연결된|잘못된|틀린|아닌|없는)(?=\s?(?:것|[가-힣]{1,4}[은는을를이가]\s?\?))")

MARKER_RX = re.compile(r"^(\s*(?:[•·▪■□○●◦ㆍ※\-–]|[ⓐ-ⓩ①-⑳㉠-㉭㉮-㉻]|[가-하]\.|[ㄱ-ㅎ]\.|\([가-하ㄱ-ㅎ]\)|"
                       r"[가-하ㄱ-ㅎ]\)|\(\d{1,2}\)|\d{1,2}\)|\d{1,2}\.)\s+)")


def lines_of(p):
    ls = p.find(HP + "linesegarray")
    if ls is None:
        return []
    out = [{k: int(l.get(k, 0)) for k in ("textpos", "vertpos", "vertsize", "spacing", "horzpos", "horzsize")}
           for l in ls.findall(HP + "lineseg")]
    return sorted(out, key=lambda x: x["textpos"])


def plain_text(p):
    items = explode(p)
    if any(i.kind not in ("ch", "empty") for i in items):
        return None
    return "".join(i.val for i in items if i.kind == "ch")


def _w(ch):
    if ch == " ":
        return 0.5
    return 0.55 if ord(ch) < 128 else 1.0


def word_breaks(text, lines):
    starts = [l["textpos"] for l in lines]
    blanks = [(m.start(), m.end()) for m in re.finditer(r"\(\s*\)", text)]
    out = []
    for i in range(1, len(starts)):
        pos = starts[i]
        if not 0 < pos < len(text):
            continue
        blank = next(((b0, b1) for b0, b1 in blanks if b0 < pos < b1), None)
        if blank:
            a, b = blank[0], blank[1]
            while a > starts[i - 1] and not text[a - 1].isspace():
                a -= 1
            while b < len(text) and not text[b].isspace():
                b += 1
            out.append({"kind": "split", "line": i, "s": starts[i - 1], "pos": pos, "a": a, "b": b})
            continue
        if not text[pos - 1].isspace() and not text[pos].isspace():
            a, b = pos, pos
            while a > starts[i - 1] and not text[a - 1].isspace():
                a -= 1
            while b < len(text) and not text[b].isspace():
                b += 1
            for b0, b1 in blanks:
                if b0 < a <= b1:
                    a = b0
                    while a > starts[i - 1] and not text[a - 1].isspace():
                        a -= 1
                if b0 <= b < b1:
                    b = b1
            out.append({"kind": "split", "line": i, "s": starts[i - 1], "pos": pos, "a": a, "b": b})
    if len(starts) >= 2 and 0 < starts[-1] < len(text):
        last = text[starts[-1]:].strip()
        if 0 < len(last) <= 2 and not any(x["line"] == len(starts) - 1 for x in out):
            out.append({"kind": "widow", "line": len(starts) - 1, "s": starts[-2], "pos": starts[-1],
                        "a": starts[-1], "b": len(text)})
    return out


def relayout(hwp, src, out):
    if not hwp.Open(os.path.abspath(src), "", OPEN_OPT):
        raise RuntimeError("한컴이 열지 못함: " + src)
    pages = hwp.PageCount
    hwp.SaveAs(os.path.abspath(out), "HWPX", "")
    hwp.Clear(1)
    return pages


def hang_markers(hwp, src, out, texts):
    from hwp_com import ComDoc
    if not hwp.Open(os.path.abspath(src), "", OPEN_OPT):
        raise RuntimeError("한컴이 열지 못함: " + src)
    d = ComDoc(hwp)
    done, seen = 0, {}
    for text, mlen in texts:
        key = text[:60]
        seen[key] = seen.get(key, 0) + 1
        if not d.find(key, nth=seen[key]):
            continue
        sel = d._sel()
        d.run("Cancel")
        if not hwp.SetPos(sel[0], sel[1], sel[2] + mlen):
            continue
        if d.run("ParagraphShapeIndentAtCaret"):
            done += 1
    d.body()
    hwp.SaveAs(os.path.abspath(out), "HWPX", "")
    hwp.Clear(1)
    return done


def marker_paras(d, paras):
    out = []
    for p in paras:
        t = plain_text(p)
        if t:
            m = MARKER_RX.match(t)
            if m and len(t) > len(m.group(1)):
                out.append((p, t, len(m.group(1))))
    return out


def emphasize(d, paras, rx=NEGATIVE_RX, look=None):
    look = look or {"bold": True, "underline": True}
    np_, nm = 0, 0
    for p in paras:
        items = explode(p)
        idx = [k for k, it in enumerate(items) if it.kind == "ch"]
        text = "".join(items[k].val for k in idx)
        ms = list(rx.finditer(text))
        if not ms:
            continue
        for m in ms:
            for pos in range(m.start(), m.end()):
                it = items[idx[pos]]
                it.run = {**it.run, "charPrIDRef": d.charpr(it.run.get("charPrIDRef", "0"), look)}
        implode(p, items)
        d.touch(p)
        np_ += 1
        nm += len(ms)
    return np_, nm


def _apply_spacing(d, p, entries):
    items = explode(p)
    idx = [k for k, it in enumerate(items) if it.kind == "ch"]
    delta = [0] * len(idx)
    for s, e, dv in entries:
        for k in range(max(0, s), min(e, len(idx))):
            delta[k] = dv
    for pos, dv in enumerate(delta):
        if dv:
            it = items[idx[pos]]
            it.run = {**it.run, "charPrIDRef": d.charpr(it.run.get("charPrIDRef", "0"), {"spacing_add": dv})}
    implode(p, items)
    d.touch(p)


def _plan(text, iss, prev, max_pull, max_push):
    s, pos, a, b = iss["s"], iss["pos"], iss["a"], iss["b"]
    W = sum(_w(c) for c in text[s:pos]) + 0.3
    pull_lo = None
    if b > s:
        cnt = b - s
        pull_lo = (sum(_w(c) for c in text[s:b]) - W) / cnt * 100
    push_lo = None
    if iss["kind"] == "split" and a - 1 > s:
        cnt = a + 1 - s
        push_lo = (W - sum(_w(c) for c in text[s:a + 1])) / cnt * 100
        push_lo = max(push_lo, 0) + 1
    if prev:
        ps, pe, dv, how = prev
        if how == "pull":
            if -dv + 2 <= max_pull:
                return (s, max(pe, b), dv - 2, "pull")
            if push_lo is not None and push_lo <= max_push:
                return (s, pos, math.ceil(push_lo + 1.5), "push")
            return None
        if dv + 2 <= max_push:
            return (s, pos, dv + 2, "push")
        return None
    pull = max(math.ceil(pull_lo + 1.5), 2) if pull_lo is not None else None
    push = max(math.ceil(push_lo + 1.5), 2) if push_lo is not None else None
    ok_pull = pull is not None and pull <= max_pull
    ok_push = push is not None and push <= max_push
    tail = text[b:].strip()
    short_tail = 0 < len(tail) <= 3 and " " not in tail
    if ok_pull and ok_push:
        if short_tail or push < pull:
            return (s, pos, push, "push")
        return (s, b, -pull, "pull")
    if ok_pull:
        return (s, b, -pull, "pull")
    if ok_push:
        return (s, pos, push, "push")
    if pull is not None:
        return (s, b, -max_pull, "pull")
    return None


def word_wrapped(d, p):
    pid = p.get("paraPrIDRef")
    for pr in d.header.iter(HH + "paraPr"):
        if pr.get("id") == pid:
            bs = pr.find(HH + "breakSetting")
            return bs is not None and bs.get("breakNonLatinWord") == "BREAK_WORD"
    return False


def issues_of(d, p):
    t = plain_text(p)
    ls = lines_of(p)
    if not t or len(ls) < 2:
        return t, []
    iss = word_breaks(t, ls)
    if word_wrapped(d, p):
        iss = [x for x in iss if x["kind"] != "widow"]
    return t, iss


def count_breaks(d, idxs):
    paras = d.all_paras()
    n = {"split": 0, "widow": 0}
    where = []
    for i in idxs:
        for x in issues_of(d, paras[i])[1]:
            n[x["kind"]] += 1
            where.append((i, x["kind"], x["line"]))
    return n, where


def fit_words(hwp, base, out, scope, max_rounds=12, max_pull=10, max_push=10, log=None):
    work = tempfile.mkdtemp(prefix="hwpfit_")
    cur = base
    adj = {}
    stuck = set()
    first = None
    for rnd in range(max_rounds + 1):
        m = Hwpx(cur)
        idxs = scope(m)
        paras = m.all_paras()
        n, where = count_breaks(m, idxs)
        if first is None:
            first = n
        if log:
            log(f"낱말 맞춤 {rnd}바퀴: 끊김 {n['split']} · 한두 글자 줄 {n['widow']}")
        if not where or rnd == max_rounds:
            break
        changed = False
        for i in sorted({w[0] for w in where}):
            t, found = issues_of(m, paras[i])
            iss = found[0]
            key = (i, iss["s"])
            if key in stuck:
                continue
            prev = next((e for e in adj.get(i, []) if e[0] == iss["s"]), None)
            new = _plan(t, iss, prev, max_pull, max_push)
            if new is None:
                stuck.add(key)
                continue
            lst = [e for e in adj.get(i, []) if e[0] != iss["s"]]
            lst.append(new)
            adj[i] = sorted(lst)
            changed = True
        if not changed:
            break
        d = Hwpx(base)
        bp = d.all_paras()
        for i, lst in adj.items():
            _apply_spacing(d, bp[i], [(s, e, dv) for s, e, dv, _ in lst])
        tmp = os.path.join(work, f"r{rnd}.hwpx")
        d.save(tmp)
        cur = os.path.join(work, f"r{rnd}_laid.hwpx")
        relayout(hwp, tmp, cur)
    shutil.copyfile(cur, out)
    shutil.rmtree(work, ignore_errors=True)
    dvs = [dv for lst in adj.values() for _, _, dv, _ in lst]
    return {"전": first, "후": n, "조정한 문단": len(adj), "조정 줄": len(dvs),
            "자간 범위": [min(dvs), max(dvs)] if dvs else [], "못 맞춘 곳": [list(w) for w in where]}


def body_height(sec):
    pp = sec.find(f".//{HP}secPr/{HP}pagePr")
    m = pp.find(HP + "margin")
    h = int(pp.get("height")) if pp.get("landscape", "WIDELY") == "WIDELY" else int(pp.get("width"))
    return h - sum(int(m.get(k, 0)) for k in ("top", "bottom", "header", "footer"))


def columns(sec, is_item=None):
    is_item = is_item or (lambda p: any(el.tag == HP + "tbl" for r in p.findall(HP + "run") for el in r))
    cols, prev = [], None
    for i, p in enumerate(sec.findall(HP + "p")):
        ls = lines_of(p)
        if not ls:
            continue
        top = min(l["vertpos"] for l in ls)
        bot = max(l["vertpos"] + l["vertsize"] for l in ls)
        brk = p.get("pageBreak") == "1"
        if prev is None or top <= prev or brk or p.get("columnBreak") == "1":
            cols.append([])
        cols[-1].append((i, top, bot, bool(is_item(p)), brk))
        prev = top
    return cols


def pages_of(cols, ncol=2):
    pages = []
    for ci, col in enumerate(cols):
        if not pages or col[0][4] or len(pages[-1]) >= ncol:
            pages.append([])
        pages[-1].append(ci)
    return pages


def _para_after(d, ppid):
    for pr in d.header.iter(HH + "paraPr"):
        if pr.get("id") == ppid:
            m = pr.find(f".//{HP}case/{HH}margin")
            if m is None:
                m = pr.find(f".//{HH}margin")
            return int(m.find(HC + "next").get("value"))
    return 0


def _partition(hs, avail, gap, margin=300):
    K, C = len(hs), min(len(avail), len(hs))
    pre = [0]
    for h in hs:
        pre.append(pre[-1] + h)

    def used(i, j):
        return pre[j] - pre[i] + gap * (j - i - 1)
    INF = (float("inf"), float("inf"))
    best = [[INF] * (K + 1) for _ in range(C + 1)]
    back = [[0] * (K + 1) for _ in range(C + 1)]
    best[0][0] = (0, 0)
    for c in range(1, C + 1):
        for j in range(c, K + 1):
            for i in range(c - 1, j):
                if best[c - 1][i] == INF:
                    continue
                u = used(i, j)
                if u > avail[c - 1] - margin:
                    continue
                free = avail[c - 1] - u
                g = free / (j - i - 1) if j - i > 1 else free
                pm, ps = best[c - 1][i]
                v = (max(pm, g), ps + g * g)
                if v < best[c][j]:
                    best[c][j], back[c][j] = v, i
    if best[C][K] == INF:
        return None
    starts, j = [], K
    for c in range(C, 0, -1):
        i = back[c][j]
        starts.append(i)
        j = i
    return sorted(starts)


def plan_columns(sec, is_item, ncol=2):
    H = body_height(sec)
    cols = columns(sec, is_item)
    segs = []
    for ci, col in enumerate(cols):
        if not segs or col[0][4]:
            segs.append([])
        segs[-1].append(ci)
    breaks, notes = set(), []
    for seg in segs:
        scols = [cols[ci] for ci in seg]
        npages = len(pages_of(scols, ncol))
        items = [c for col in scols for c in col if c[3]]
        if len(items) < 2:
            continue
        gaps = []
        for col in scols:
            its = [c for c in col if c[3]]
            gaps += [b[1] - a[2] for a, b in zip(its, its[1:])]
        gaps.sort()
        gap = gaps[len(gaps) // 2] if gaps else 2200
        avail = []
        for k in range(npages * ncol):
            if k < len(scols):
                first = next((c for c in scols[k] if c[3]), scols[k][0])
                avail.append(H - first[1])
            else:
                avail.append(H)
        starts = _partition([c[2] - c[1] for c in items], avail, gap)
        if starts is None:
            notes.append(f"문단 {items[0][0]}부터: 고르게 나눌 수 없어 그대로 둠")
            continue
        for k in starts[1:]:
            breaks.add(items[k][0])
        sizes = [b - a for a, b in zip(starts, starts[1:] + [len(items)])]
        notes.append(f"문단 {items[0][0]}부터: 문항 {len(items)}개 → 단 {len(starts)}개 {sizes}")
    return breaks, notes


def balance_columns(hwp, base, out, section=1, is_item=None, ncol=2, max_rounds=5, log=None):
    work = tempfile.mkdtemp(prefix="hwpbal_")
    sec0 = Hwpx(base).sections[section]
    H = body_height(sec0)
    breaks, notes = plan_columns(sec0, is_item, ncol)
    d = Hwpx(base)
    for i, p in enumerate(d.sections[section].findall(HP + "p")):
        if p.get("pageBreak") == "1":
            continue
        want = "1" if i in breaks else "0"
        if p.get("columnBreak", "0") != want:
            p.set("columnBreak", want)
            d.touch(p)
    tmp = os.path.join(work, "breaks.hwpx")
    d.save(tmp)
    start = os.path.join(work, "breaks_laid.hwpx")
    relayout(hwp, tmp, start)
    plan_cols = columns(Hwpx(start).sections[section], is_item)
    member = [[c[0] for c in col] for col in plan_cols]
    reserve = [0] * len(plan_cols)
    cur = start
    for rnd in range(max_rounds):
        d = Hwpx(start)
        body = d.sections[section].findall(HP + "p")
        for ci, col in enumerate(plan_cols):
            items = [c for c in col if c[3]]
            if len(items) < 2:
                continue
            free = H - max(c[2] for c in col) - reserve[ci]
            if free <= 0:
                continue
            extra = free // (len(items) - 1)
            for c in items[:-1]:
                p = body[c[0]]
                base_after = _para_after(d, p.get("paraPrIDRef"))
                p.set("paraPrIDRef", d.parapr(p.get("paraPrIDRef"), {"after_pt": (base_after + extra) / 100}))
                d.touch(p)
        tmp = os.path.join(work, f"b{rnd}.hwpx")
        d.save(tmp)
        cur = os.path.join(work, f"b{rnd}_laid.hwpx")
        relayout(hwp, tmp, cur)
        gm = [[c[0] for c in col] for col in columns(Hwpx(cur).sections[section], is_item)]
        if gm == member:
            break
        bad = [ci for ci, col in enumerate(member) if ci >= len(gm) or gm[ci] != col]
        for ci in bad:
            reserve[ci] += 300
        if log:
            log(f"단 채우기 {rnd}바퀴: 단 {len(bad)}개가 넘침 → 여유를 늘려 다시")
    final = columns(Hwpx(cur).sections[section], is_item)
    shutil.copyfile(cur, out)
    shutil.rmtree(work, ignore_errors=True)
    return {"본문 높이": H, "단 수": len(final), "단 나눔": len(breaks), "나눔 기록": notes,
            "단 아래 빈 높이(mm)": [round((H - max(c[2] for c in col)) / 283.46, 1) for col in final],
            "단 구성 같음": [[c[0] for c in col] for col in final] == member,
            "단별 문항 수": [sum(1 for c in col if c[3]) for col in final]}


def body_paras(d):
    return [p for sec in d.sections for p in sec.findall(HP + "p")]


def _has_obj(p):
    return any(el.tag in (HP + "tbl", HP + "pic", HP + "container", HP + "equation") for r in p.findall(HP + "run") for el in r)


def _text(p):
    from hwpx_direct import OBJ, para_text
    return para_text(p).replace(OBJ, "").strip()


def _pp_map(d):
    return {pr.get("id"): pr for pr in d.header.iter(HH + "paraPr")}


def _brk(pr, att):
    bs = pr.find(HH + "breakSetting") if pr is not None else None
    return bs is not None and bs.get(att) == "1"


def headings(d):
    from hwp_qa_layout import _heading_like
    styles = {s.get("id"): s for s in d.reflist("styles")}
    pps = _pp_map(d)
    out = []
    for sec in d.sections:
        ps = sec.findall(HP + "p")
        for i, p in enumerate(ps[:-1]):
            t = _text(p)
            bar = p.find(f"{HP}run/{HP}tbl")
            if bar is not None and len(bar.findall(HP + "tr")) == 1 and not t:
                t = "".join(x.text or "" for x in bar.iter(HP + "t")).strip()
                if t and _heading_like(t, True):
                    out.append(p)
                continue
            if not t or _has_obj(p):
                continue
            nxt = next((q for q in ps[i + 1:] if _text(q) or _has_obj(q)), None)
            if nxt is None:
                continue
            h = pps.get(p.get("paraPrIDRef"))
            h = h.find(HH + "heading") if h is not None else None
            st = styles.get(p.get("styleIDRef"))
            sname = (st.get("name", "") + " " + st.get("engName", "")) if st is not None else ""
            outline = (h is not None and h.get("type") == "OUTLINE") or re.search(r"개요|제목|Outline|Heading|Title", sname)
            if outline or (_heading_like(t, False) and (_has_obj(nxt) or len(_text(nxt)) > len(t))):
                out.append(p)
    return out


def col_count(sec):
    cps = [cp for p in sec.findall(HP + "p") for cp in p.findall(f"{HP}run/{HP}ctrl/{HP}colPr")]
    return max([int(cp.get("colCount", "1")) for cp in cps] + [1])


def region_start(sec):
    n = col_count(sec)
    for i, p in enumerate(sec.findall(HP + "p")):
        if any(int(cp.get("colCount", "1")) == n for cp in p.findall(f"{HP}run/{HP}ctrl/{HP}colPr")):
            return i
    return 0


def obj_width(p):
    ws = [int(sz.get("width", 0)) for r in p.findall(HP + "run") for el in r
          if el.tag in (HP + "tbl", HP + "pic", HP + "container", HP + "rect", HP + "line") for sz in el.findall(HP + "sz")]
    return max(ws, default=0)


def flow(sec, ncol, start=None):
    start = region_start(sec) if start is None else start
    segs, col, prev = [], 0, None
    for i, p in enumerate(sec.findall(HP + "p")):
        ls = lines_of(p) if i >= start else []
        if not ls:
            continue
        for k, l in enumerate(ls):
            if prev is not None:
                if k == 0 and p.get("pageBreak") == "1":
                    col = (col // ncol + 1) * ncol
                elif k == 0 and p.get("columnBreak") == "1":
                    col += 1
                elif l["vertpos"] < prev:
                    col += 1
            prev = l["vertpos"]
            if segs and segs[-1][0] == i and segs[-1][1] == col:
                segs[-1][3] = max(segs[-1][3], l["vertpos"] + l["vertsize"])
            else:
                segs.append([i, col, l["vertpos"], l["vertpos"] + l["vertsize"], k == 0])
    return segs


def _split(hs, gaps, ncol):
    n = len(hs)

    def height(a, b):
        return sum(hs[a:b]) + sum(gaps[a:b - 1])
    best = None

    def rec(start, left, cuts):
        nonlocal best
        if left == 1:
            cand = cuts + [start]
            hh = [height(a, b) for a, b in zip(cand, cand[1:] + [n])]
            key = (max(hh), [-x for x in hh])
            if best is None or key < best[0]:
                best = (key, cand)
            return
        for s in range(start + 1, n - left + 2):
            rec(s, left - 1, cuts + [start])
    if n >= ncol:
        rec(0, ncol, [])
    return best[1][1:] if best else []


def balance_last(hwp, base, out):
    d = Hwpx(base)
    pps = _pp_map(d)
    changed, notes = 0, []
    for si, sec in enumerate(d.sections):
        ncol = col_count(sec)
        if ncol < 2:
            continue
        ps = sec.findall(HP + "p")
        segs = flow(sec, ncol)
        if not segs:
            continue
        page = segs[-1][1] // ncol
        last = [s for s in segs if s[1] // ncol == page]
        units, gaps = [], []
        for a, b in zip(last, last[1:] + [None]):
            movable = a[4] and a is not last[0] and not _brk(pps.get(ps[a[0] - 1].get("paraPrIDRef")), "keepWithNext")
            if units and not movable:
                units[-1][1] += a[3] - a[2] + (gaps.pop() if gaps else 0)
            else:
                units.append([a[0] if movable else None, a[3] - a[2]])
            if b is not None:
                gaps.append(b[2] - a[3] if b[1] == a[1] else 0)
        same = [g for g in gaps if g > 0]
        gaps = [g if g > 0 else (sorted(same)[len(same) // 2] if same else 0) for g in gaps]
        cuts = _split([u[1] for u in units], gaps, ncol)
        want = {units[c][0] for c in cuts if units[c][0] is not None}
        for s in last[1:]:
            p = ps[s[0]]
            if not s[4] or p.get("pageBreak") == "1":
                continue
            w = "1" if s[0] in want else "0"
            if p.get("columnBreak", "0") != w:
                p.set("columnBreak", w)
                d.touch(p)
                changed += 1
        notes.append(f"구역 {si + 1} 마지막 쪽 문단 묶음 {len(units)}개")
    if not changed:
        return base, 0, notes
    work = tempfile.mkdtemp(prefix="hwpbal_")
    tmp = os.path.join(work, "b.hwpx")
    d.save(tmp)
    before = relayout(hwp, base, os.path.join(work, "a_laid.hwpx"))
    after = relayout(hwp, tmp, out)
    if after > before:
        shutil.copyfile(base, out)
        return base, 0, notes + [f"나눈 뒤 쪽이 {before}→{after}로 늘어 되돌림"]
    return out, changed, notes


class Job:
    def __init__(self, hwp, a, work):
        self.hwp, self.a, self.work, self.n = hwp, a, work, 0
        self.laid_paths = set()

    def tmp(self, tag):
        self.n += 1
        return os.path.join(self.work, f"{self.n:02d}_{tag}.hwpx")

    def laid(self, cur):
        if cur in self.laid_paths:
            return cur
        out = self.tmp("laid")
        self.pages = relayout(self.hwp, cur, out)
        self.laid_paths.add(out)
        return out

    def save(self, d, tag):
        out = self.tmp(tag)
        d.save(out)
        return out


def _col_ctrl(p):
    return [cp for cp in p.findall(f"{HP}run/{HP}ctrl/{HP}colPr")]


def pass_columns(job, cur):
    from lxml import etree
    a = job.a
    d = Hwpx(cur)
    secs = [a.section - 1] if a.section else list(range(len(d.sections)))
    gap = int(round(a.gap_mm * 283.465))
    n, wide_left, wide_mid = 0, 0, 0
    for si in secs:
        sec = d.sections[si]
        ps = sec.findall(HP + "p")
        sp = ps[0].find(f"{HP}run/{HP}secPr")
        colw = (d.text_width(sp) - gap * (a.columns - 1)) // a.columns if sp is not None else 10 ** 9
        k = 0
        for i, p in enumerate(ps):
            if obj_width(p) > colw:
                k = i + 1
            elif _text(p) or _has_obj(p):
                break
        if k >= len(ps):
            k = 0
        wide_left += k and sum(1 for p in ps[:k] if obj_width(p) > colw)
        wide_mid += sum(1 for p in ps[k:] if obj_width(p) > colw)
        want = {0: a.columns} if k == 0 else {0: 1, k: a.columns}
        for i, p in enumerate(ps):
            cps = _col_ctrl(p)
            if i not in want:
                for cp in cps:
                    cp.getparent().getparent().remove(cp.getparent())
                    n += 1
                if cps:
                    d.touch(p)
                continue
            for cp in cps[1:]:
                cp.getparent().getparent().remove(cp.getparent())
                n += 1
            keep = cps[0] if cps else None
            if keep is None:
                ctrl = etree.Element(HP + "ctrl")
                keep = etree.SubElement(ctrl, HP + "colPr", {"id": "", "type": "NEWSPAPER", "layout": "LEFT"})
                run = p.find(HP + "run")
                if run is None:
                    run = etree.SubElement(p, HP + "run", {"charPrIDRef": "0"})
                s0 = run.find(HP + "secPr")
                run.insert(0 if s0 is None else run.index(s0) + 1, ctrl)
                n += 1
            cnt = want[i]
            attrs = {"colCount": str(cnt), "sameSz": "1", "sameGap": str(gap if cnt > 1 else 0)}
            for kk, v in attrs.items():
                if keep.get(kk) != v:
                    keep.set(kk, v)
                    n += 1
            line = keep.find(HP + "colLine")
            if a.line and cnt > 1 and line is None:
                etree.SubElement(keep, HP + "colLine", {"type": "SOLID", "width": "0.12 mm", "color": "#000000"})
                n += 1
            if (not a.line or cnt == 1) and line is not None:
                keep.remove(line)
                n += 1
            d.touch(p)
    note = (f", 앞쪽 넓은 표·그림 {wide_left}개는 한 단으로 둠" if wide_left else "") +            (f", 단보다 넓은 표·그림 {wide_mid}개는 넘칠 수 있어 확인 필요(크기는 바꾸지 않음)" if wide_mid else "")
    if not n:
        return cur, 0, f"단: 이미 {a.columns}단{note}"
    d.relayout_all = True
    return job.save(d, "cols"), n, f"단: {len(secs)}개 구역을 {a.columns}단으로(바꾼 설정 {n}곳{note})"


def pass_break_before(job, cur):
    rx = re.compile(job.a.break_before)
    d = Hwpx(cur)
    n, hit = 0, 0
    for k, p in enumerate(body_paras(d)):
        if k == 0 or not rx.search(_text(p)):
            continue
        hit += 1
        if p.get("pageBreak") != "1":
            p.set("pageBreak", "1")
            p.set("columnBreak", "0")
            d.touch(p)
            n += 1
    msg = f"쪽 나눔: 맞는 문단 {hit}개, 새로 나눈 곳 {n}곳"
    return (job.save(d, "brk"), n, msg) if n else (cur, 0, msg)


def pass_keep_headings(job, cur):
    d = Hwpx(cur)
    pps = _pp_map(d)
    hs = headings(d)
    n = 0
    for p in hs:
        if not _brk(pps.get(p.get("paraPrIDRef")), "keepWithNext"):
            p.set("paraPrIDRef", d.parapr(p.get("paraPrIDRef"), {"keep_with_next": True}))
            pps = _pp_map(d)
            d.touch(p)
            n += 1
    msg = f"제목 붙이기: 제목 {len(hs)}개 중 {n}개에 「다음 문단과 함께」를 켬"
    return (job.save(d, "keep"), n, msg) if n else (cur, 0, msg)


def pass_no_orphans(job, cur):
    d = Hwpx(cur)
    n = 0
    for pr in d.header.iter(HH + "paraPr"):
        bs = pr.find(HH + "breakSetting")
        if bs is not None and bs.get("widowOrphan") != "1":
            bs.set("widowOrphan", "1")
            n += 1
    if not n:
        return cur, 0, "외톨이 줄: 이미 모든 문단 모양에 켜짐"
    d.relayout_all = True
    return job.save(d, "orph"), n, f"외톨이 줄 막기: 문단 모양 {n}개에 켬"


def _fit_steps(d):
    hs = set(id(p) for p in headings(d))
    body_cp = {r.get("charPrIDRef") for p in d.all_paras() if id(p) not in hs for r in p.findall(HP + "run")}
    margins = [(c, int(c.get("value"))) for pr in d.header.iter(HH + "paraPr") for m in pr.iter(HH + "margin")
               for c in (m.find(HC + "prev"), m.find(HC + "next")) if c is not None and int(c.get("value")) > 0]
    for f in (0.75, 0.5, 0.25, 0):
        for c, v in margins:
            c.set("value", str(int(v * f)))
        yield f"문단 간격 {int(f * 100)}%" if margins else None
    while True:
        hit = [ls for ls in d.header.iter(HH + "lineSpacing") if ls.get("type") == "PERCENT" and int(ls.get("value")) > 130]
        if not hit:
            break
        for ls in hit:
            ls.set("value", str(max(130, int(ls.get("value")) - 10)))
        yield f"줄 간격 -10%(가장 낮게 {min(int(x.get('value')) for x in hit)}%)"
    while True:
        hit = [c for c in d.header.iter(HH + "spacing") if c.getparent().tag == HH + "charPr"
               and any(int(c.get(k, 0)) > -8 for k in c.attrib)]
        if not hit:
            break
        for c in hit:
            for k in c.attrib:
                c.set(k, str(max(-8, int(c.get(k)) - 2)))
        yield "자간 -2%"
    while True:
        hit = [cp for cp in d.header.iter(HH + "charPr") if cp.get("id") in body_cp and int(cp.get("height")) > 900]
        if not hit:
            break
        for cp in hit:
            cp.set("height", str(max(900, int(cp.get("height")) - 50)))
        yield f"본문 글자 크기 -0.5pt(가장 작게 {min(int(c.get('height')) for c in hit) / 100:g}pt)"


def pass_fit_pages(job, cur):
    target = job.a.fit_pages
    cur = job.laid(cur)
    start = job.pages
    if start <= target:
        return cur, 0, f"쪽 맞춤: 이미 {start}쪽(목표 {target}쪽)"
    d = Hwpx(cur)
    d.relayout_all = True
    done, pages, n = [], start, 0
    for step in _fit_steps(d):
        if step is None:
            continue
        n += 1
        done.append(step)
        out = job.tmp("fit_laid")
        tmp = job.save(d, "fit")
        pages = relayout(job.hwp, tmp, out)
        job.laid_paths.add(out)
        job.pages = pages
        if pages <= target:
            return out, n, f"쪽 맞춤: {start}쪽 → {pages}쪽 ({' · '.join(_squash(done))})"
    job.pages = start
    return cur, 0, f"쪽 맞춤: 한도(줄 간격 130%, 자간 -8%, 글자 9pt)까지 줄여도 {pages}쪽이라 {target}쪽에 못 맞춤, 바꾸지 않음"


def _squash(steps):
    out = []
    for s in steps:
        k = s.split(" ")[0]
        if out and out[-1].split(" ")[0] == k:
            out[-1] = s
        else:
            out.append(s)
    return out


def pass_fix_words(job, cur):
    a = job.a
    cur = job.laid(cur)
    out = job.tmp("words")
    scope = lambda m: [i for i, p in enumerate(m.all_paras()) if plain_text(p)]
    r = fit_words(job.hwp, cur, out, scope, max_pull=a.max_squeeze, max_push=a.max_stretch)
    b, f = r["전"], r["후"]
    msg = f"낱말 끊김: {b['split']}곳 → {f['split']}곳, 한두 글자 줄 {b['widow']} → {f['widow']} (자간 조정 {r['조정 줄']}줄)"
    if not r["조정 줄"]:
        return cur, 0, msg
    job.laid_paths.add(out)
    return out, r["조정 줄"], msg


def pass_balance(job, cur):
    cur = job.laid(cur)
    out = job.tmp("bal")
    res, n, notes = balance_last(job.hwp, cur, out)
    if res == out:
        job.laid_paths.add(out)
    if not notes:
        return cur, 0, "단 균형: 여러 단인 구역이 없음"
    return res, n, f"단 균형: 단 나눔 {n}곳 바꿈 ({'; '.join(notes)})"


PASSES = (
    ("columns", pass_columns, False),
    ("break_before", pass_break_before, False),
    ("keep_headings", pass_keep_headings, False),
    ("no_orphans", pass_no_orphans, False),
    ("fit_pages", pass_fit_pages, True),
    ("fix_words", pass_fix_words, True),
    ("balance", pass_balance, True),
)


def run(hwp, src, out, a, log=print):
    if a.all:
        a.keep_headings = a.no_orphans = a.fix_words = a.balance = True
    work = tempfile.mkdtemp(prefix="hwpts_")
    job = Job(hwp, a, work)
    cur = job.laid(src)
    total = 0
    for name, fn, needs_hancom in PASSES:
        if getattr(a, name, None) in (None, False):
            continue
        if needs_hancom:
            cur = job.laid(cur)
        cur, n, msg = fn(job, cur)
        total += n
        log(msg)
    if not hwp.Open(os.path.abspath(cur), "", OPEN_OPT):
        raise RuntimeError("한컴이 열지 못함: " + cur)
    pages = hwp.PageCount
    hwp.SaveAs(os.path.abspath(out), "HWP" if out.lower().endswith(".hwp") else "HWPX", "")
    hwp.Clear(1)
    shutil.rmtree(work, ignore_errors=True)
    log(f"바뀐 곳 합계 {total} · {pages}쪽 · 저장 {out}")
    return total, pages
