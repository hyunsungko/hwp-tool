import os
import re
from dataclasses import dataclass

import hwpx_direct as X

MARGINS = {"left": 20, "right": 20, "top": 15, "bottom": 15, "header": 10, "footer": 10}
BODY_W = 170
PT = 0.3528
PAGE_BODY_MM = 297 - 15 - 15 - 10 - 10
HEAD, BODYF, TABLEF = "HY헤드라인M", "휴먼명조", "맑은 고딕"
REPORTF = "맑은 고딕"


@dataclass(frozen=True)
class Theme:
    main: str
    tint: str
    hair: str
    text_on_main: str
    font: str
    panel: str
    divider: str
    figure: str
    chart: tuple


def _rgb(c):
    return [int(c[i:i + 2], 16) for i in (1, 3, 5)]


def mix(a, b, t):
    return "#" + "".join(f"{round(x + (y - x) * t):02X}" for x, y in zip(_rgb(a), _rgb(b)))


def luminance(c):
    k = [v / 255 for v in _rgb(c)]
    k = [v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4 for v in k]
    return 0.2126 * k[0] + 0.7152 * k[1] + 0.0722 * k[2]


def contrast(a, b):
    la, lb = sorted((luminance(a), luminance(b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)


def derive_theme(main):
    main = main.upper()
    for _ in range(40):
        tint = mix(main, "#FFFFFF", 0.9)
        if contrast(main, "#FFFFFF") >= 4.5 and contrast(main, tint) >= 4.5 and contrast("#000000", tint) >= 4.5:
            break
        main = mix(main, "#000000", 0.08)
    return Theme(main, tint, mix(main, "#FFFFFF", 0.74), "#FFFFFF", REPORTF, mix(main, "#FFFFFF", 0.95),
                 mix(main, "#FFFFFF", 0.76), main,
                 (main, mix(main, "#FFFFFF", 0.5), "#8C96A8", mix(main, "#000000", 0.4), "#B8860B", "#6B6B6B"))


THEMES = {
    "navy": Theme("#1F3864", "#E8EDF5", "#C5CCD8", "#FFFFFF", REPORTF, "#F3F6FB", "#C9D3E3", "#C55A11",
                  ("#2F4C8F", "#C55A11", "#6B8E23", "#8C96A8", "#B8860B", "#4F81BD")),
    "green": derive_theme("#1E6B45"),
    "teal": derive_theme("#0F6470"),
    "burgundy": derive_theme("#7A1F3D"),
    "gray": derive_theme("#404A57"),
    "orange": derive_theme("#B4531A"),
}


def theme_of(v):
    v = (v or "navy").strip().strip("\"'")
    if v.lower() in THEMES:
        return THEMES[v.lower()]
    if re.fullmatch(r"#?[0-9A-Fa-f]{6}", v):
        return derive_theme("#" + v.lstrip("#"))
    raise ValueError(f"색 이름 '{v}'을(를) 모릅니다. 쓸 수 있는 것: {', '.join(THEMES)} 또는 #RRGGBB")


HANG_MM = 4.5
BODY = {"font": REPORTF, "size": 10.5, "align": "justify", "line_spacing": 160, "before_pt": 0, "after_pt": 4,
        "word_wrap": "word", "widow_orphan": True}
STYLE = {
    "subtitle": {"font": REPORTF, "size": 10, "align": "right", "line_spacing": 150, "before_pt": 3, "after_pt": 6,
                 "color": "#555555"},
    2: {"font": REPORTF, "size": 13, "bold": True, "align": "left", "line_spacing": 130, "before_pt": 0, "after_pt": 0,
        "keep_with_next": True, "word_wrap": "word"},
    "gap": {"font": REPORTF, "size": 6, "line_spacing": 100, "before_pt": 0, "after_pt": 0},
    "annex": {"font": REPORTF, "size": 15, "bold": True, "after_pt": 8, "keep_with_next": True, "word_wrap": "word"},
    "note": {"font": REPORTF, "size": 8.5, "align": "left", "left_mm": 0, "indent_mm": -2.6, "line_spacing": 140,
             "before_pt": 1, "after_pt": 1, "color": "#555555", "word_wrap": "word"},
    3: {"font": REPORTF, "size": 11.5, "bold": True, "color": None, "before_pt": 6, "after_pt": 3, "keep_with_next": True,
        "word_wrap": "word"},
    4: {"font": REPORTF, "size": 11, "bold": True, "before_pt": 6, "after_pt": 3, "keep_with_next": True, "word_wrap": "word"},
    "bullet": {**BODY, "align": "left", "left_mm": 0, "indent_mm": -HANG_MM, "after_pt": 3},
    "number": {**BODY, "left_mm": 6, "indent_mm": -5, "after_pt": 3},
    "caption": {"font": TABLEF, "size": 9.5, "bold": True, "align": "center", "line_spacing": 140, "before_pt": 5, "after_pt": 2,
                "color": "#333333", "word_wrap": "word"},
}
GENERIC_HEAD = {"항목", "구분", "내용", "값", "설명", "비고", ""}
TOTAL_WORDS = {"합계", "소계", "계", "총계", "총합", "합", "종합"}
NUMBER = re.compile(r"^[-+±△▲▽]?\s*[\d,]+(\.\d+)?\s*(원|천원|백만원|억원|%|명|개|건|회|시간|일|개월|년)?$")
INLINE = re.compile(r"\*\*(.+?)\*\*|__(.+?)__|`([^`]+)`|\[([^\]]+)\]\([^)]+\)|(?<![\w*])\*([^*\s][^*]*?)\*(?![\w*])")
NONE = {"line": "none", "sides": "all"}


def runs(text):
    out, pos = [], 0
    for m in INLINE.finditer(text):
        if m.start() > pos:
            out.append({"text": text[pos:m.start()]})
        if m.group(1) or m.group(2):
            out.append({"text": m.group(1) or m.group(2), "bold": True})
        elif m.group(5):
            out.append({"text": m.group(5), "italic": True})
        else:
            out.append({"text": m.group(3) or m.group(4)})
        pos = m.end()
    if pos < len(text):
        out.append({"text": text[pos:]})
    return [r for r in out if r["text"]] or [{"text": ""}]


def plain(s):
    s = re.sub(r"\*\*(.+?)\*\*|__(.+?)__|`([^`]+)`", lambda m: m.group(1) or m.group(2) or m.group(3), s)
    return re.sub(r"(?<![\w*])\*([^*\s][^*]*?)\*(?![\w*])", r"\1", s)


def blocks(md):
    lines = md.replace("\r\n", "\n").split("\n")
    out, i, para = [], 0, []

    def flush():
        if para:
            out.append(("p", " ".join(s.strip() for s in para)))
            para.clear()
    while i < len(lines):
        s = lines[i].rstrip()
        m = re.match(r"^(#{1,6})\s+(.*)$", s)
        if s.strip().startswith("```chart"):
            flush()
            spec = []
            i += 1
            while i < len(lines) and not lines[i].strip().startswith("```"):
                spec.append(lines[i])
                i += 1
            out.append(("chart", "\n".join(spec)))
        elif s.strip().startswith("```kpi"):
            flush()
            rows = []
            i += 1
            while i < len(lines) and not lines[i].strip().startswith("```"):
                if lines[i].strip():
                    rows.append([c.strip() for c in lines[i].split("|")])
                i += 1
            out.append(("kpi", rows))
        elif m:
            flush()
            out.append((f"h{min(len(m.group(1)), 3)}", m.group(2).strip().strip("#").strip()))
        elif re.match(r"^\s*!\[[^\]]*\]\([^)]+\)\s*$", s):
            flush()
            mm = re.match(r"^\s*!\[([^\]]*)\]\(([^)]+)\)", s)
            out.append(("image", (mm.group(1), mm.group(2))))
        elif re.match(r"^\s*\|.*\|\s*$", s):
            flush()
            rows = []
            while i < len(lines) and re.match(r"^\s*\|.*\|\s*$", lines[i]):
                cells = [c.strip() for c in lines[i].strip().strip("|").split("|")]
                if not all(re.match(r"^:?-{2,}:?$", c) for c in cells if c):
                    rows.append(cells)
                i += 1
            n = max(len(r) for r in rows)
            out.append(("table", [r + [""] * (n - len(r)) for r in rows]))
            continue
        elif re.match(r"^\s*[-*+]\s+", s):
            flush()
            out.append(("bullet", re.sub(r"^\s*[-*+]\s+", "", s)))
        elif re.match(r"^\s*\d+[.)]\s+", s):
            flush()
            out.append(("number", s.strip()))
        elif s.startswith(">"):
            flush()
            out.append(("quote", s.lstrip("> ").strip()))
        elif re.match(r"^\s*<!--\s*쪽\s*-->\s*$", s):
            flush()
            out.append(("pagebreak", ""))
        elif re.match(r"^\s*(-{3,}|\*{3,}|_{3,})\s*$", s) or not s.strip():
            flush()
        else:
            if para and re.match(r"^\s*(주\s*[:：)]|※|\*\s|자료\s*[:：]|출처\s*[:：])", s):
                flush()
            para.append(s)
        i += 1
    flush()
    return out


def char_em(ch):
    o = ord(ch)
    if o >= 0x2E80:
        return 0.95
    if ch.isdigit():
        return 0.56
    if ch in "%@&WM":
        return 0.86
    if ch.isupper():
        return 0.64
    if ch.isalpha():
        return 0.52
    if ch == " ":
        return 0.28
    if ch in "().,:;'`|!-~·ㆍ[]/":
        return 0.36
    return 0.6


_FONTS = {}


def _font(bold):
    if bold not in _FONTS:
        try:
            from PIL import ImageFont
            path = os.path.join(os.environ.get("WINDIR", r"C:\Windows"), "Fonts", "malgunbd.ttf" if bold else "malgun.ttf")
            _FONTS[bold] = ImageFont.truetype(path, 1000)
        except Exception:
            _FONTS[bold] = None
    return _FONTS[bold]


def text_mm(text, size_pt, ratio=100, bold=False):
    f = _font(bold)
    em = f.getlength(text) / 1000 if f is not None else sum(char_em(ch) for ch in text) * (1.06 if bold else 1.0)
    return em * size_pt * 0.3528 * ratio / 100 * 0.97


CELL_MARGIN_MM = 1.5
PAD_MM = 2 * CELL_MARGIN_MM + 0.4


def col_widths(rows, total_mm, label=False, size=10, ratio=100, head_rows=0):
    n = len(rows[0])
    low, nat = [], []
    for c in range(n):
        lo = na = 6.0
        for k, r in enumerate(rows):
            t = r[c].strip()
            if not t:
                continue
            bold = k < head_rows
            lo = max(lo, max(text_mm(w, size, ratio, bold) for w in t.split()) + PAD_MM)
            if not bold:
                na = max(na, min(text_mm(t, size, ratio, bold) + PAD_MM, 75.0))
        low.append(lo)
        nat.append(max(na, lo))
    return low, nat


def fit_widths(low, nat, total_mm):
    w = list(low)
    extra = total_mm - sum(w)
    if extra <= 0:
        k = total_mm / sum(w)
        return [round(x * k, 1) for x in w]
    want = [nat[c] - low[c] for c in range(len(w))]
    if sum(want) > 0:
        give = min(extra, sum(want))
        w = [w[c] + give * want[c] / sum(want) for c in range(len(w))]
        extra -= give
    if extra > 0:
        w = [x + extra * x / sum(w) for x in w]
    return [round(x, 1) for x in w]


def even_widths(low, nat, total_mm):
    n = len(low)
    if n == 1:
        return [round(total_mm, 1)]
    first = min(max(nat[0], low[0]), max(total_mm * 0.36, min(total_mm * 0.5, total_mm - sum(nat[1:]))))
    rest = (total_mm - first) / (n - 1)
    if all(low[c] <= rest for c in range(1, n)):
        if first < rest:
            first = rest = total_mm / n
        return [round(first, 1)] + [round(rest, 1)] * (n - 1)
    w = [first] + [low[c] for c in range(1, n)]
    spare = total_mm - sum(w)
    if spare < 0:
        return None
    return [round(w[0], 1)] + [round(w[c] + spare / (n - 1), 1) for c in range(1, n)]


def plan_table(rows, total_mm, head_rows):
    global PAD_MM
    keep = PAD_MM
    for size, margin in ((9.5, 1.5), (9, 1.0), (8, 0.71), (8, 0.5)):
        PAD_MM = 2 * margin + 0.4
        try:
            low, nat = col_widths(rows, total_mm, size=size, ratio=100, head_rows=head_rows)
        finally:
            PAD_MM = keep
        if sum(nat) > total_mm:
            continue
        rest = (total_mm - min(max(nat[0], low[0]), max(total_mm * 0.36, min(total_mm * 0.5, total_mm - sum(nat[1:]))))) / max(1, len(low) - 1)
        if all(nat[c] <= rest for c in range(1, len(low))):
            w = even_widths(low, nat, total_mm)
            if w:
                return size, margin, w, True
        return size, margin, fit_widths(nat, nat, total_mm), True
    for size, margin in ((8, 0.71), (8, 0.5)):
        PAD_MM = 2 * margin + 0.4
        try:
            low, nat = col_widths(rows, total_mm, size=size, ratio=100, head_rows=head_rows)
        finally:
            PAD_MM = keep
        if sum(low) <= total_mm:
            return size, margin, fit_widths(low, nat, total_mm), True
    low, nat = col_widths(rows, total_mm, size=8, ratio=100, head_rows=head_rows)
    return 8, 0.5, fit_widths(low, nat, total_mm), False


def table_height_mm(rows, widths, size_pt=10, pad_pt=3, ratio=100):
    line = size_pt * 0.3528 * 1.35
    pad = 2 * pad_pt * 0.3528 + 1.0
    total = 0.0
    for r in rows:
        n = 1
        for c, text in enumerate(r):
            room = max(5.0, widths[c] - PAD_MM)
            mm_ = text_mm(text, size_pt, ratio)
            n = max(n, -(-mm_ // room) if mm_ else 1)
        total += n * line + pad
    return total


def header_groups(head):
    groups = []
    c = 0
    n = len(head)
    while c < n:
        parts = head[c].split(" ", 1)
        k = c + 1
        if len(parts) == 2 and parts[0] and parts[1]:
            while k < n and head[k].startswith(parts[0] + " ") and head[k][len(parts[0]) + 1:].strip():
                k += 1
        if k - c >= 2:
            groups.append((c, k - 1, parts[0]))
        c = k
    return groups


def cell(c, r):
    return f"{chr(65 + c)}{r + 1}"


class Ops:
    def __init__(self, width_mm, base_dir, theme=None):
        self.ops, self.n, self.w, self.dir, self.fig = [], 0, width_mm, base_dir, 0
        self.t = theme or THEMES["navy"]
        self.entries = []
        self.page_break = False
        self.body_started = False
        self.numbers_right = False
        self.part = 0
        self.sect = 0

    def add(self, *o):
        self.ops.extend(o)

    def table(self, data, widths, **kw):
        self.n += 1
        kw.setdefault("inline", True)
        self.add({"op": "table.create", "at": "end", "data": data, "col_widths_mm": widths, **kw})
        return self.n

    def nested(self, outer, cell_ref, data, widths, **kw):
        self.n += 1
        kw.setdefault("inline", True)
        self.add({"op": "table.create", "table": outer, "cell": cell_ref, "data": data, "col_widths_mm": widths, **kw})
        return self.n

    def title(self, text, sub=None, page_break=False):
        th = self.t
        size = next((z for z in (20, 19, 18, 17, 16, 15) if text_mm(text, z, bold=True) <= self.w - 6), 16)
        t = self.table([[text]], [self.w], font=REPORTF, size=size, bold=True, color=th.main, align="left", pad_pt=0,
                       cell_line_spacing=130, cell_margin_mm=1.0, cell_margin_v_mm=2.5, out_margin_mm={"left": 0, "right": 0, "top": 0, "bottom": 2},
                       table_align="left", word_wrap="word", **({"page_break": True} if page_break else {}))
        self.add({"op": "table.border", "table": t, "cells": "A1", **NONE},
                 {"op": "table.border", "table": t, "cells": "A1", "line": "solid", "width": "1.0mm", "color": th.main, "sides": "top"},
                 {"op": "table.border", "table": t, "cells": "A1", "line": "solid", "width": "0.25mm", "color": th.main, "sides": "bottom"})
        if sub:
            self.add({"op": "p", "runs": runs(sub), **STYLE["subtitle"]})

    def banner(self, tag, name, page_break=False):
        th = self.t
        self.entries.append((0, tag, name))
        size = next((z for z in (15, 14, 13, 12) if text_mm(name, z, bold=True) <= self.w - 30), 12)
        tw = max(16.0, round(text_mm(tag, 14, bold=True) + 8, 1))
        tb = self.table([[tag, name]], [tw, round(self.w - tw, 1)], font=REPORTF, size=size, bold=True, align="left", pad_pt=0,
                        cell_line_spacing=130, cell_margin_mm=3.0, cell_margin_v_mm=2.4, out_margin_mm={"left": 0, "right": 0, "top": 0, "bottom": 2},
                        table_align="left", word_wrap="word", page_break=page_break, keep_with_next="chain")
        self.add({"op": "table.border", "table": tb, "cells": "A1:B1", **NONE},
                 {"op": "table.fill", "table": tb, "cells": "A1", "color": th.main},
                 {"op": "table.fill", "table": tb, "cells": "B1", "color": th.tint},
                 {"op": "char", "table": tb, "cells": "A1", "color": th.text_on_main, "size": 14},
                 {"op": "char", "table": tb, "cells": "B1", "color": th.main},
                 {"op": "table.border", "table": tb, "cells": "A1:B1", "line": "solid", "width": "0.5mm", "color": th.main, "sides": "top"},
                 {"op": "table.align", "table": tb, "cells": "A1", "h": "center", "v": "middle"},
                 {"op": "table.align", "table": tb, "cells": "B1", "h": "left", "v": "middle"})
        self.body_started = False
        self.sect = 0

    def chapter(self, text, page_break=False):
        t = plain(text).strip()
        m = re.match(r"^(\d{1,2})\s*[.)]\s*(.+)$", t)
        if m:
            self.sect, t = int(m.group(1)), m.group(2).strip()
        else:
            self.sect += 1
        self.entries.append((1, str(self.sect), t))
        if self.body_started and not page_break:
            self.add({"op": "p", "text": "", **STYLE["gap"], "keep_with_next": True})
        self.body_started = True
        tb = self.table([[str(self.sect), t]], [6.5, round(self.w - 6.5, 1)], font=REPORTF, size=12.5, bold=True, align="left", pad_pt=0,
                        cell_line_spacing=120, cell_margin_mm=1.8, cell_margin_v_mm=0.9, out_margin_mm={"left": 0, "right": 0, "top": 1.5, "bottom": 1.8},
                        table_align="left", word_wrap="word", page_break=page_break, keep_with_next="chain")
        self.add({"op": "table.border", "table": tb, "cells": "A1:B1", **NONE},
                 {"op": "table.fill", "table": tb, "cells": "A1", "color": self.t.main},
                 {"op": "char", "table": tb, "cells": "A1", "color": self.t.text_on_main, "size": 10.5},
                 {"op": "table.border", "table": tb, "cells": "B1", "line": "solid", "width": "0.25mm", "color": self.t.main, "sides": "bottom"},
                 {"op": "table.align", "table": tb, "cells": "A1", "h": "center", "v": "middle"},
                 {"op": "table.align", "table": tb, "cells": "B1", "h": "left", "v": "middle"})

    def annex(self, text):
        t = plain(text).strip()
        m = re.match(r"^((?:붙임|별첨|부록|첨부)\s*\d*)[.)]?\s*(.*)$", t)
        tag, name = (m.group(1).strip(), m.group(2).strip()) if m else (t, "")
        if not name:
            self.entries.append((0, "", t))
            self.add({"op": "p", "runs": [{"text": t, "bold": True}], **STYLE["annex"], "page_break_before": True})
            return
        self.banner(tag, name, page_break=True)

    def part_head(self, text):
        self.part += 1
        t = re.sub(r"^\d{1,2}\s*[.)]\s*", "", plain(text).strip())
        self.banner(f"{self.part:02d}", t, page_break=True)

    def data_table(self, rows, keep_next=False):
        data = [[plain(c) for c in r] for r in rows]
        head = not (len(data[0]) == 2 and len(data) >= 3 and all(c.strip() in GENERIC_HEAD for c in data[0]))
        if not head:
            data = data[1:]
        nc = len(data[0])
        hg = header_groups(data[0]) if head else []
        hr = 0
        if hg:
            top, sub = list(data[0]), list(data[0])
            grouped = set()
            for c1, c2, name in hg:
                for c in range(c1, c2 + 1):
                    top[c] = name if c == c1 else ""
                    sub[c] = data[0][c][len(name) + 1:].strip()
                    grouped.add(c)
            for c in range(nc):
                if c not in grouped:
                    sub[c] = ""
            data = [top, sub] + data[1:]
            hr = 2
        elif head:
            hr = 1
        nr = len(data)
        groups, vgroups = [], []
        for c in range(min(2, nc)):
            vals = [data[r][c].strip() for r in range(hr, nr)]
            if c == 1 and (len(set(vals)) > len(vals) / 2 or any(NUMBER.match(v) for v in vals if v)):
                continue
            r = hr
            while r < nr:
                k = r + 1
                while k < nr and (not data[k][c].strip() or data[k][c].strip() == data[r][c].strip()):
                    k += 1
                if data[r][c].strip() and k - 1 > r:
                    (groups if c == 0 else vgroups).append((r, k - 1))
                    for j in range(r + 1, k):
                        data[j][c] = ""
                r = k
        totals = [r for r in range(hr, nr) if any(c.replace(" ", "") in TOTAL_WORDS for c in data[r][:2])]
        nums = [c for c in range(1, nc) if any(data[r][c].strip() for r in range(hr, nr))
                and all(NUMBER.match(data[r][c].strip()) for r in range(hr, nr) if data[r][c].strip())]
        measure = [list(r) for r in data]
        for c1, c2, name in hg:
            measure[0][c1] = ""
        size, margin, widths, fits = plan_table(measure, self.w, hr)
        vmargin = 0.7 if size < 9 else (0.9 if nr > 12 else 1.2)
        last = cell(nc - 1, nr - 1)
        small = nr - hr <= 12 or size < 9
        kw = {"inline": True} if small else {"inline": False, "split": "CELL"}
        t = self.table(data, widths, font=TABLEF, size=size, spacing=-3, header=hr > 0, header_rows=max(hr, 1),
                       header_fill=self.t.tint, align="center", word_wrap="word", pad_pt=0, cell_line_spacing=130, cell_margin_mm=margin,
                       cell_margin_v_mm=vmargin, out_margin_mm={"left": 0, "right": 0, "top": 0.8, "bottom": 2.0},
                       table_align="left", keep_with_next="chain" if keep_next else False, **kw)
        if hg:
            done = set()
            for c1, c2, name in hg:
                self.add({"op": "table.merge", "table": t, "cells": f"{cell(c1, 0)}:{cell(c2, 0)}"})
                done.update(range(c1, c2 + 1))
            for c in range(nc):
                if c not in done:
                    self.add({"op": "table.merge", "table": t, "cells": f"{cell(c, 0)}:{cell(c, 1)}"})
        for r1, r2 in groups:
            self.add({"op": "table.merge", "table": t, "cells": f"A{r1 + 1}:A{r2 + 1}"})
        for r1, r2 in vgroups:
            self.add({"op": "table.merge", "table": t, "cells": f"B{r1 + 1}:B{r2 + 1}"})
        self.add({"op": "table.border", "table": t, "cells": f"A1:{last}", **NONE},
                 {"op": "table.border", "table": t, "cells": f"A1:{last}", "line": "solid", "width": "0.12mm", "color": self.t.hair, "sides": "horz"},
                 {"op": "table.border", "table": t, "cells": f"A1:{last}", "line": "solid", "width": "0.4mm", "color": self.t.main, "sides": "top,bottom"})
        if hr:
            self.add({"op": "table.border", "table": t, "cells": f"A{hr}:{cell(nc - 1, hr - 1)}", "line": "solid", "width": "0.25mm",
                      "color": self.t.main, "sides": "bottom"},
                     {"op": "char", "table": t, "cells": f"A1:{cell(nc - 1, hr - 1)}", "bold": True})
        if hr:
            self.add({"op": "table.align", "table": t, "cells": f"A1:{cell(nc - 1, hr - 1)}", "h": "center", "v": "middle"})
        if nr > hr:
            first = f"A{hr + 1}:{cell(0, nr - 1)}"
            self.add({"op": "table.align", "table": t, "cells": f"A{hr + 1}:{last}", "h": "center", "v": "middle"})
            if not head:
                self.add({"op": "char", "table": t, "cells": first, "bold": True})
            for c in range(0, nc):
                body = [data[r][c].strip() for r in range(hr, nr) if data[r][c].strip()]
                if body and c not in nums and (max(len(x) for x in body) >= 16 or
                                               max(text_mm(x, size) for x in body) > widths[c] - 2 * margin):
                    self.add({"op": "table.align", "table": t, "cells": f"{cell(c, hr)}:{cell(c, nr - 1)}", "h": "left", "v": "middle"})
            if self.numbers_right:
                for c in nums:
                    self.add({"op": "table.align", "table": t, "cells": f"{cell(c, hr)}:{cell(c, nr - 1)}", "h": "right", "v": "middle"})
            for r in totals:
                row = f"{cell(1 if any(g[0] < r <= g[1] for g in groups) else 0, r)}:{cell(nc - 1, r)}"
                self.add({"op": "char", "table": t, "cells": row, "bold": True},
                         {"op": "table.fill", "table": t, "cells": row, "color": self.t.tint})
        return t

    def callout(self, text):
        t = self.table([[text]], [self.w], font=REPORTF, size=10.5, pad_pt=0, word_wrap="word", table_align="left",
                       cell_margin_mm=3.0, cell_margin_v_mm=1.8, out_margin_mm={"left": 0, "right": 0, "top": 1.5, "bottom": 1.5})
        self.add({"op": "table.border", "table": t, "cells": "A1", **NONE},
                 {"op": "table.border", "table": t, "cells": "A1", "line": "solid", "width": "1.0mm", "color": self.t.main, "sides": "left"},
                 {"op": "table.fill", "table": t, "cells": "A1", "color": self.t.tint},
                 {"op": "char", "table": t, "cells": "A1", "color": "#1A1A1A"})

    def kpi(self, rows):
        n, th = len(rows), self.t
        outer = self.table([["핵심 지표"], [""]], [self.w], font=HEAD, size=13, color=th.text_on_main, pad_pt=4, table_align="center")
        self.add({"op": "table.fill", "table": outer, "cells": "A1", "color": th.main},
                 {"op": "table.border", "table": outer, "cells": "A1:A2", "line": "solid", "width": "0.5mm", "color": th.main, "sides": "outside"},
                 {"op": "table.fill", "table": outer, "cells": "A2", "color": th.panel})
        vals = [r[0] for r in rows]
        names = [r[1] if len(r) > 1 else "" for r in rows]
        notes = [r[2] if len(r) > 2 else "" for r in rows]
        w = round((self.w - 8) / n, 1)
        inner = self.nested(outer, "A2", [vals, names, notes], [w] * n, font=TABLEF, size=10, align="center", pad_pt=1.5)
        self.add({"op": "table.border", "table": inner, "cells": f"A1:{cell(n - 1, 2)}", **NONE},
                 {"op": "table.border", "table": inner, "cells": f"A1:{cell(n - 1, 2)}", "line": "solid", "width": "0.12mm", "color": th.divider, "sides": "vert"},
                 {"op": "char", "table": inner, "cells": f"A1:{cell(n - 1, 0)}", "font": HEAD, "size": 22, "color": th.figure},
                 {"op": "char", "table": inner, "cells": f"A2:{cell(n - 1, 1)}", "bold": True, "color": th.main},
                 {"op": "char", "table": inner, "cells": f"A3:{cell(n - 1, 2)}", "size": 9, "color": "#595959"})
        self.add({"op": "p", "text": "", "size": 6})

    def bar(self, widths, fills, size, top_mm=0.0):
        t = self.table([[""] * len(widths)], widths, font=REPORTF, size=size, pad_pt=0, cell_line_spacing=100,
                       cell_margin_mm=0, cell_margin_v_mm=0, out_margin_mm={"left": 0, "right": 0, "top": top_mm, "bottom": 0},
                       table_align="left")
        self.add({"op": "table.border", "table": t, "cells": f"A1:{cell(len(widths) - 1, 0)}", **NONE})
        for c, f in enumerate(fills):
            if f:
                self.add({"op": "table.fill", "table": t, "cells": cell(c, 0), "color": f})

    def spacer(self, mm_):
        self.add({"op": "p", "text": "", "size": 2, "line_spacing": 100, "before_pt": round(max(0.0, mm_) / PT, 1), "after_pt": 0})

    def cover(self, title, label, bottom):
        th, w = self.t, self.w
        room = w - 12
        size = next((z for z in (30, 28, 26, 24) if text_mm(title, z, bold=True) <= room * 2), 22)
        lines = max(1, -(-text_mm(title, size, bold=True) // room) + (1 if text_mm(title, size, bold=True) > room else 0))
        a, b, c = round(w * 0.56, 1), round(w * 0.2, 1), round(w * 0.12, 1)
        self.bar([a, b, c, round(w - a - b - c, 1)], [th.main, th.hair, th.tint, None], 14)
        self.spacer(58)
        self.add({"op": "p", "runs": [{"text": label}], "font": REPORTF, "size": 13, "bold": True, "color": th.main,
                  "align": "left", "line_spacing": 150, "before_pt": 0, "after_pt": 6, "word_wrap": "word"})
        self.add({"op": "p", "runs": [{"text": title}], "font": REPORTF, "size": size, "bold": True, "color": th.main,
                  "align": "left", "line_spacing": 130, "before_pt": 0, "after_pt": 0, "word_wrap": "word", "keep_lines": True})
        self.bar([28.0, round(w - 28, 1)], [th.main, None], 3, top_mm=6)
        used = 6 + 58 + 13 * PT * 1.5 + 6 * PT + lines * size * PT * 1.3 + 8 + len(bottom) * 8 + 4
        self.spacer(212 - used)
        for k, s in enumerate(bottom):
            self.add({"op": "p", "runs": [{"text": s}], "font": REPORTF, "size": 13 if k == 0 and len(bottom) > 1 else 11,
                      "bold": k == 0 and len(bottom) > 1, "color": "#333333" if k == 0 else "#555555",
                      "align": "left", "line_spacing": 150, "before_pt": 0, "after_pt": 2, "word_wrap": "word"})
        self.bar([round(w * 0.78, 1), round(w - round(w * 0.78, 1), 1)], [th.main, th.tint], 6, top_mm=3)

    def contents(self, entries, numbers=None, page_break=False):
        th, w = self.t, self.w
        self.title("차례", page_break=page_break)
        self.add({"op": "page_hide", "at": "end", "header": True, "page_number": True})
        if not entries:
            return
        parts = any(e[0] == 0 for e in entries)
        gap = round(1.3 / PT, 1)
        for i, (lv, tag, text) in enumerate(entries):
            ind = {0: 0.0, 1: 6.0 if parts else 0.0, 2: 12.0 if parts else 6.0}[lv]
            label = (f"{tag}  {text}" if lv == 0 else f"{tag}. {text}" if lv == 1 else text).strip()
            size, bold = (11, True) if lv == 0 else ((10.5, not parts) if lv == 1 else (10, False))
            if lv == 0 and i:
                self.bar([w], [None], 1, top_mm=1.0)
                self.add({"op": "table.border", "table": self.n, "cells": "A1", "line": "solid", "width": "0.12mm",
                          "color": th.hair, "sides": "top"})
            num = str(numbers[i]) if numbers is not None and i < len(numbers) else None
            self.add({"op": "p", "runs": [{"text": label if num is None else f"{label}\t{num}"}], "font": REPORTF,
                      "size": size, "bold": bold, **({"color": th.main} if lv == 0 else {}), "align": "left",
                      "left_mm": ind, "line_spacing": 130, "before_pt": gap + (round(4 / PT, 1) if i == 0 else 0),
                      "after_pt": gap, "word_wrap": "word", "keep_lines": True,
                      **({"tab_right": "dot"} if num is not None else {})})

    def image(self, cap, path, keep_next=False, width_mm=None):
        p = path if os.path.isabs(path) else os.path.join(self.dir, path)
        self.fig += 1
        self.add({"op": "p", "runs": [{"text": f"[그림 {self.fig}] {cap}"}], **STYLE["caption"], "keep_with_next": True},
                 {"op": "p", "text": "", "align": "center", "size": 4, "keep_lines": True, "keep_with_next": keep_next},
                 {"op": "image", "at": "end", "path": p, "width_mm": width_mm or min(self.w, 150)})

    def chart(self, spec, keep_next=False):
        import hwp_chart
        path, cap, width = hwp_chart.render_block(spec, self.dir, self.t.chart)
        self.image(cap, path, keep_next=keep_next, width_mm=min(self.w, width))


NOTE = re.compile(r"^\s*(주\s*[:：)]|\*\s|※|자료\s*[:：]|출처\s*[:：])")
CAPTION = re.compile(r"^\s*(\[[^\]]{1,60}\]|<표\s*\d+>.*|\[표\s*\d+\].*)\s*$")
LABEL_RUN = re.compile(r"^(\([^)]{1,16}\))\s*")


def note_runs(v):
    v = re.sub(r"^\s*주\s*[:：)]\s*", "", v)
    v = re.sub(r"^\s*\*\s+", "", v)
    return [{"text": "* "}] + runs(v)


def bullet_runs(v):
    m = LABEL_RUN.match(v)
    if not m:
        return runs(v)
    return [{"text": m.group(1), "bold": True}, {"text": " "}] + runs(v[m.end():])


OFF = {"0", "no", "false", "off", "아니오", "끔", "없음"}


def settings(md, cli=None):
    meta, md = front_matter(md)
    cli = {k: v for k, v in (cli or {}).items() if v is not None}

    def get(k):
        return cli[k] if k in cli else meta.get(k)
    cover, toc = get("cover"), get("toc")
    on = lambda v: v not in (None, "", False) and str(v).strip().lower() not in OFF
    return md, {"theme": theme_of(get("theme")), "cover": on(cover), "toc": (2 if str(toc).strip() == "2" else 1) if on(toc) else 0,
                "org": meta.get("org"), "date": meta.get("date"), "subtitle": meta.get("subtitle")}


def split_title(bs):
    if not bs or bs[0][0] != "h1":
        return None, None, bs
    bs = list(bs)
    title = plain(bs.pop(0)[1])
    sub = bs.pop(0)[1] if bs and bs[0][0] == "p" and len(bs[0][1]) < 80 else None
    return title, sub, bs


def heads(bs, depth, base_dir=".", width_mm=BODY_W):
    o = Ops(width_mm, base_dir)
    o.chart = lambda *a, **k: None
    body_ops(o, bs)
    return [e for e in o.entries if e[0] <= depth]


def toc_entries(md, cli=None, base_dir=".", width_mm=BODY_W):
    md, opts = settings(md, cli)
    return heads(split_title(blocks(md))[2], opts["toc"], base_dir, width_mm)


def to_ops(md, header=None, base_dir=".", width_mm=BODY_W, cli=None, numbers=None, tight=False):
    md, opts = settings(md, cli)
    title, sub, bs = split_title(blocks(md))
    o = Ops(width_mm, base_dir, opts["theme"])
    o.add({"op": "page", "paper": "A4", "margins_mm": dict(MARGINS)})
    front = opts["cover"] or opts["toc"]
    if opts["cover"]:
        o.cover(title or "", opts["subtitle"] or "보고서",
                [x for x in (opts["org"], opts["date"]) if x] or ([plain(sub)] if sub else []))
    if opts["toc"]:
        o.contents(heads(bs, opts["toc"], base_dir, width_mm), numbers, page_break=opts["cover"])
    start = len(o.ops)
    shown = bool(title) and not opts["cover"]
    if front and (shown or not (bs and bs[0][0] == "h1")):
        o.add({"op": "p", "text": "", "size": 2, "page_break_before": True})
    if shown:
        o.title(title, sub)
    body_ops(o, bs)
    if front:
        o.ops.insert(start + 1, {"op": "page_number_restart", "at": "end", "number": 1})
    if tight:
        tighten(o.ops[start:])
    if opts["cover"]:
        o.add({"op": "page_hide"})
    if header:
        o.add({"op": "header", "text": header, "align": "right"})
    o.add({"op": "page_number", "pos": "bottom-center", "format": "digit", "side": "-"})
    if opts["theme"].font != REPORTF:
        for op in o.ops:
            if op.get("font") == REPORTF:
                op["font"] = opts["theme"].font
    return o.ops


def body_ops(o, bs):
    lead = set()
    glue = set()
    for k, (kind, v) in enumerate(bs):
        if kind in ("h2", "h3"):
            j = k + 1
            while j < len(bs) and j - k <= 3 and bs[j][0] in ("p", "bullet") and len(bs[j][1]) < 160 and not NOTE.match(bs[j][1]):
                j += 1
            if j < len(bs) and j > k + 1 and (bs[j][0] in ("image", "chart") or (bs[j][0] == "table" and len(bs[j][1]) <= 7)):
                lead.update(range(k + 1, j))
    dup = set()
    for k, (kind, v) in enumerate(bs):
        if kind == "chart" and k + 1 < len(bs) and bs[k + 1][0] == "table" and isinstance(v, str):
            m = re.search(r"^값\s*[:：]\s*(.+)$", v, re.M)
            rows = bs[k + 1][1]
            if m and len(rows[0]) == 2:
                vals = [x.strip() for x in m.group(1).split(",")]
                if [plain(r[1]).strip() for r in rows[1:]] == vals:
                    dup.add(k + 1)
    for k, (kind, v) in enumerate(bs):
        if k in dup:
            continue
        nxt = bs[k + 1] if k + 1 < len(bs) else (None, "")
        if k + 1 in dup:
            nxt = bs[k + 2] if k + 2 < len(bs) else (None, "")
        before_obj = nxt[0] in ("table", "image", "chart") or k in lead
        if kind == "pagebreak":
            o.pending_break = True
            continue
        if getattr(o, "pending_break", False) and o.ops and kind in ("h1", "h2", "h3", "p", "bullet", "number"):
            o.pending_break = False
            if kind == "h2":
                o.chapter(v, page_break=True)
                continue
            if kind == "h3" or kind in ("p", "bullet", "number"):
                o.add({"op": "p", "text": "", "size": 2, "page_break_before": True})
        if kind == "h1":
            o.annex(v) if re.match(r"^\s*(붙임|별첨|부록|첨부)", plain(v)) else o.part_head(v)
        elif kind == "h2":
            o.chapter(v)
        elif kind == "h3":
            o.entries.append((2, "", plain(v)))
            o.add({"op": "p", "runs": [dict(r, bold=True) for r in runs(plain(v))], **STYLE[3], "color": o.t.main})
        elif kind == "p" and NOTE.match(v):
            more = nxt[0] == "p" and NOTE.match(nxt[1])
            o.add({"op": "p", "runs": note_runs(v), **STYLE["note"], "keep_with_next": k in glue})
        elif kind == "p" and CAPTION.match(v) and before_obj:
            o.add({"op": "p", "runs": runs(plain(v)), **STYLE["caption"], "keep_with_next": True})
        elif kind == "p":
            o.add({"op": "p", "runs": runs(v), **BODY, "keep_with_next": (before_obj and len(v) < 160) or k in glue})
        elif kind == "bullet":
            o.add({"op": "p", "runs": [{"text": "■", "color": o.t.main, "size": 8}, {"text": " "}] + bullet_runs(v), **STYLE["bullet"], **({"keep_with_next": True} if k in lead else {})})
        elif kind == "number":
            o.add({"op": "p", "runs": runs(v), **STYLE["number"]})
        elif kind == "quote":
            o.callout(plain(v))
        elif kind == "table":
            o.data_table(v, keep_next=nxt[0] == "p" and bool(NOTE.match(nxt[1])) or nxt[0] in ("image", "chart") or k in glue)
        elif kind == "image":
            o.image(*v, keep_next=nxt[0] == "table" or (nxt[0] == "p" and bool(NOTE.match(nxt[1]))))
        elif kind == "chart":
            o.chart(v, keep_next=(k - 1 not in glue) and (nxt[0] == "table" or (nxt[0] == "p" and bool(NOTE.match(nxt[1])))))
        elif kind == "kpi":
            o.kpi(v)


PAPER_BODY = {"font": BODYF, "size": 10, "align": "justify", "line_spacing": 160, "indent_mm": 3.5, "word_wrap": "word"}
PAPER_W, PAPER_GAP = 170, 8
NOTE_REF = re.compile(r"\[\^(\w+)\]")


def front_matter(md):
    md = md.replace("\r\n", "\n")
    m = re.match(r"^---\n(.*?)\n---\n", md, re.S)
    if not m:
        return {}, md
    meta = {}
    for line in m.group(1).split("\n"):
        if ":" in line:
            k, v = line.split(":", 1)
            meta[k.strip()] = v.strip()
    return meta, md[m.end():]


class PaperOps(Ops):
    col_w = (PAPER_W - PAPER_GAP) / 2

    def abstract(self, head, text, kw_label, kw):
        rows = [[head], [text]] + ([[f"{kw_label}: {kw}"]] if kw else [])
        t = self.table(rows, [PAPER_W], font=BODYF, size=9.5, pad_pt=1.5, word_wrap="word", table_align="center")
        last = f"A{len(rows)}"
        self.add({"op": "table.border", "table": t, "cells": f"A1:{last}", **NONE},
                 {"op": "table.border", "table": t, "cells": f"A1:{last}", "line": "solid", "width": "0.4mm", "color": "#000000", "sides": "top,bottom"},
                 {"op": "char", "table": t, "cells": "A1", "bold": True, "size": 10.5},
                 {"op": "table.align", "table": t, "cells": "A1", "h": "center"},
                 {"op": "para", "table": t, "cells": "A2", "align": "justify", "line_spacing": 150, "indent_mm": 3.5})
        if kw:
            self.add({"op": "char", "table": t, "cells": last, "font": TABLEF, "size": 9})
        self.add({"op": "p", "text": "", "size": 6})

    def booktabs(self, rows, caption, source):
        data = [[plain(c) for c in r] for r in rows]
        nr, nc = len(data), len(data[0])
        last = cell(nc - 1, nr - 1)
        head = f"A1:{cell(nc - 1, 0)}"
        if caption:
            self.add({"op": "p", "runs": caption, "font": TABLEF, "size": 9, "align": "center", "before_pt": 6, "after_pt": 3,
                      "keep_with_next": True, "keep_lines": True, "word_wrap": "word"})
        t = self.table(data, fit_widths(*col_widths(data, self.col_w, size=8.5), self.col_w), font=TABLEF, size=8.5, align="left", word_wrap="word", pad_pt=1.2,
                       table_align="center", inline=False)
        self.add({"op": "table.border", "table": t, "cells": f"A1:{last}", **NONE},
                 {"op": "table.border", "table": t, "cells": f"A1:{last}", "line": "solid", "width": "0.4mm", "color": "#000000", "sides": "top,bottom"},
                 {"op": "table.border", "table": t, "cells": head, "line": "solid", "width": "0.12mm", "color": "#000000", "sides": "bottom"},
                 {"op": "char", "table": t, "cells": head, "bold": True},
                 {"op": "table.align", "table": t, "cells": head, "h": "center", "v": "middle"})
        if source:
            self.add({"op": "p", "text": source, "font": TABLEF, "size": 8, "after_pt": 8, "word_wrap": "word"})
        else:
            self.add({"op": "p", "text": "", "size": 6})

    def figure(self, cap, path):
        p = path if os.path.isabs(path) else os.path.join(self.dir, path)
        self.fig += 1
        self.add({"op": "p", "text": "", "align": "center", "size": 4, "keep_with_next": True},
                 {"op": "image", "at": "end", "path": p, "width_mm": self.col_w - 1},
                 {"op": "p", "runs": [{"text": f"<그림 {self.fig}> ", "bold": True}, {"text": cap}], "font": TABLEF, "size": 9,
                  "align": "center", "after_pt": 8, "word_wrap": "word", "keep_lines": True})


def to_paper_ops(md, header=None, base_dir="."):
    meta, md = front_matter(md)
    notes = {}

    def take_note(m):
        notes[m.group(1)] = m.group(2).strip()
        return ""
    md = re.sub(r"^\[\^(\w+)\]:\s*(.+)$", take_note, md, flags=re.M)
    o = PaperOps(PAPER_W, base_dir)
    o.add({"op": "page", "paper": "A4", "margins_mm": {"left": 20, "right": 20, "top": 20, "bottom": 18, "header": 10, "footer": 8},
           "footnote_place": "merged"})

    def para(text, style, columns=None):
        parts = NOTE_REF.split(text)
        op = {"op": "p", "runs": runs("".join(parts[0::2])), **style}
        if columns:
            op["columns"] = columns
        o.add(op)
        done = ""
        for k in range(1, len(parts), 2):
            done += parts[k - 1]
            before = plain(re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", done))[-14:]
            if parts[k] in notes and before.strip():
                o.add({"op": "footnote", "after": before, "nth": -1, "text": notes[parts[k]], "font": BODYF, "size": 8.5})

    o.add({"op": "p", "runs": [{"text": meta.get("title", "")}], "font": HEAD, "size": 18, "align": "center",
           "line_spacing": 140, "after_pt": 4, "word_wrap": "word"})
    if meta.get("title_en"):
        o.add({"op": "p", "text": meta["title_en"], "font": TABLEF, "size": 10.5, "align": "center", "color": "#404040",
               "after_pt": 10, "word_wrap": "word"})
    if meta.get("author"):
        para(meta["author"], {"font": BODYF, "size": 10.5, "align": "center", "after_pt": 14})
    if meta.get("abstract"):
        o.abstract("요     약", meta["abstract"], "주제어", meta.get("keywords"))
    if meta.get("abstract_en"):
        o.abstract("Abstract", meta["abstract_en"], "Keywords", meta.get("keywords_en"))

    bs = blocks(md)
    first, refs, caption = True, False, None
    i = 0
    while i < len(bs):
        kind, v = bs[i]
        nxt = bs[i + 1] if i + 1 < len(bs) else (None, "")
        cols = {"count": 2, "gap_mm": PAPER_GAP} if first else None
        if kind in ("h1", "h2"):
            refs = plain(v).replace(" ", "") in ("참고문헌", "References")
            para(plain(v), {"font": BODYF, "size": 11.5, "bold": True, "align": "center" if refs else "left",
                            "indent_mm": 0, "before_pt": 0 if first else 10, "after_pt": 5, "keep_with_next": True,
                            "word_wrap": "word"}, cols)
            first = False
        elif kind == "h3":
            para(plain(v), {"font": BODYF, "size": 10, "bold": True, "before_pt": 6, "after_pt": 3,
                            "keep_with_next": True, "word_wrap": "word"}, cols)
            first = False
        elif kind == "p" and re.match(r"^<표\s*\d+>", v) and nxt[0] == "table":
            m = re.match(r"^(<표\s*\d+>)\s*(.*)$", v)
            caption = [{"text": m.group(1) + " ", "bold": True}, {"text": plain(m.group(2))}]
        elif kind == "table":
            src = None
            if nxt[0] == "p" and nxt[1].startswith("자료"):
                src = plain(nxt[1])
                i += 1
            o.booktabs(v, caption, src)
            caption = None
        elif kind == "image":
            o.figure(*v)
        elif kind in ("bullet", "number") and refs:
            para(v if kind == "bullet" else re.sub(r"^\d+[.)]\s*", "", v),
                 {"font": BODYF, "size": 9, "align": "left", "line_spacing": 140, "left_mm": 6, "indent_mm": -6,
                  "after_pt": 3, "word_wrap": "word"}, cols)
            first = False
        elif kind == "bullet":
            para("· " + v, {**PAPER_BODY, "left_mm": 4, "indent_mm": -3}, cols)
            first = False
        elif kind == "number":
            para(v, {**PAPER_BODY, "left_mm": 5, "indent_mm": -4}, cols)
            first = False
        elif kind == "quote":
            para(v, {**PAPER_BODY, "size": 9.5, "left_mm": 5, "right_mm": 5, "indent_mm": 0}, cols)
            first = False
        else:
            para(v, PAPER_BODY, cols)
            first = False
        i += 1
    o.add({"op": "p", "text": "", "size": 2, "columns": {"count": 1, "gap_mm": 0}})
    o.add({"op": "header", "text": header or meta.get("running") or meta.get("title", ""), "align": "right"})
    o.add({"op": "page_number", "pos": "bottom-center", "format": "digit"})
    return o.ops


def tighten(ops):
    for o in ops:
        if o.get("op") == "p":
            if o.get("line_spacing", 0) >= 150:
                o["line_spacing"] = o["line_spacing"] - 10
            for k in ("before_pt", "after_pt"):
                if o.get(k):
                    o[k] = round(o[k] * 0.5, 1)
    return ops


def write(md, out_hwpx, header=None, base_dir=".", style="report", tight=False, cli=None, numbers=None):
    if style == "paper":
        yield from X.edit(None, out_hwpx, to_paper_ops(md, header, base_dir))
        return
    yield from X.edit(None, out_hwpx, to_ops(md, header, base_dir, cli=cli, numbers=numbers, tight=tight))


def squash(s):
    return re.sub(r"\s+", "", s or "")


def toc_numbers(entries, page_texts):
    lines = [(pg, squash(t)) for pg, texts in enumerate(page_texts) for t in texts]
    pos = next((k for k, (_, t) in enumerate(lines) if t == "차례"), None)
    if pos is None:
        return None
    keys = [(squash(text)[:10], squash(tag)) for _, tag, text in entries]
    found = []
    for key, tag in keys + keys:
        while pos < len(lines) and not lines[pos][1].startswith((key, tag + key, tag + "." + key)):
            pos += 1
        if pos >= len(lines):
            return None
        found.append(lines[pos][0])
        pos += 1
    toc_last = found[len(keys) - 1]
    return [pg - toc_last for pg in found[len(keys):]]


def toc_paras(d, entries):
    body = d.body()
    at, out = 0, []
    for _, tag, text in entries:
        key = squash(text)[:10]
        while at < len(body) and not ("\t" in X.para_text(body[at]) and key in squash(X.para_text(body[at]).split("\t")[0])):
            at += 1
        if at >= len(body):
            return None
        out.append(at)
        at += 1
    return out


def toc_fill_ops(d, entries, nums):
    ks = toc_paras(d, entries) if entries else None
    if not ks:
        return None
    return [{"op": "replace", "find": r"\t[^\t]*$", "regex": True, "to": "\t" + str(n), "scope": {"para": k}}
            for k, n in zip(ks, nums)]
