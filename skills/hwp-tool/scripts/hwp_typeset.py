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
