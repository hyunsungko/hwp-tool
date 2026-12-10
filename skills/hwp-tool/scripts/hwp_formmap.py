import os
import re
import tempfile

import hwpx_direct as X

HP = X.HP
TOTAL = {"계", "합계", "총계", "소계", "합"}
UNITS = {"명", "원", "개", "%", "회", "건", "시간", "천원", "만원", "권"}
SUM_HINT = re.compile(r"수량|금액|합계|인원|건수|개수|점수|비용|단가|횟수|액$|수$|량$|원$|명$")
PH = re.compile(r"\{\{\s*([^{}]+?)\s*\}\}")
SECTIONS = ("cells", "rows", "totals", "fields", "placeholders")


def norm(s):
    return re.sub(r"\s+", "", str(s)).rstrip(":：")


def collapse(s):
    return re.sub(r"\s+", " ", s).strip()


def load(path):
    with open(path, "rb") as f:
        ole = f.read(4) == b"\xd0\xcf\x11\xe0"
    if ole:
        dst = os.path.join(tempfile.mkdtemp(prefix="formmap_"), "doc.hwpx")
        X.hwp_to_hwpx_direct(path, dst)
        return X.Hwpx(dst)
    return X.Hwpx(path)


def cell_text(tc):
    sub = tc.find(HP + "subList")
    raw = " ".join(X.para_text(p) for p in sub.findall(HP + "p")) if sub is not None else ""
    return collapse(raw.replace(X.OBJ, "")), X.OBJ in raw


def table_info(T):
    info = {}
    for x in T.cells:
        text, obj = cell_text(x["tc"])
        info[(x["r"], x["c"])] = {"x": x, "text": text, "empty": not text and not obj}
    return info


def addr_of(v):
    return X.cell_name(v["x"]["c"], v["x"]["r"])


def unique(d, key):
    if key not in d:
        return key
    n = 2
    while f"{key}#{n}" in d:
        n += 1
    return f"{key}#{n}"


def rows_spot(n, T, info):
    head = sorted((v for (r, c), v in info.items() if r == 0), key=lambda v: v["x"]["c"])
    if len(head) < 2 or len(head) != T.cols or any(not h["text"] for h in head):
        return None
    if any(h["x"]["cs"] > 1 or h["x"]["rs"] > 1 or h["x"]["c"] != i for i, h in enumerate(head)):
        return None
    empties, total = [], None
    for r in range(1, T.rows):
        row = sorted((v for (rr, c), v in info.items() if rr == r), key=lambda v: v["x"]["c"])
        if not row:
            continue
        if norm(row[0]["text"]) in TOTAL:
            total = (r, row)
            continue
        regular = len(row) == len(head) and all(v["x"]["cs"] == 1 and v["x"]["rs"] == 1 for v in row)
        if regular and all(v["empty"] for v in row):
            empties.append(r)
    if not empties or (len(empties) == 1 and total is None):
        return None
    grow = not any(v["x"]["rs"] > 1 for (r, c), v in info.items() if r >= 1)
    spot = {
        "table": n,
        "header": [{"name": h["text"], "col": h["x"]["c"], "cell": addr_of(h)} for h in head],
        "empty_rows": [r + 1 for r in empties],
        "can_grow": grow,
        "total": None,
    }
    if total:
        r, row = total
        cells = {}
        for h in head:
            c = h["x"]["c"]
            cov = next((v for v in row if v["x"]["c"] <= c < v["x"]["c"] + v["x"]["cs"]), None)
            if cov and cov["empty"] and cov["x"]["cs"] == 1:
                cells[h["text"]] = addr_of(cov)
        spot["total"] = {
            "row": r + 1,
            "label": row[0]["text"],
            "cells": cells,
            "sum_columns": [k for k in cells if SUM_HINT.search(k)],
        }
    return spot


def label_spots(n, info, out):
    for (r, c), v in sorted(info.items()):
        text = v["text"]
        nt = norm(text)
        if not nt or len(nt) > 14 or nt in UNITS or PH.search(text) or re.fullmatch(r"[\d.,\-]+", nt):
            continue
        x = v["x"]
        right = info.get((r, c + x["cs"]))
        below = info.get((r + x["rs"], c))
        if right and right["empty"]:
            target, where = right, "right"
        elif below and below["empty"] and (right is None or not right["empty"]):
            target, where = below, "below"
        else:
            continue
        key = unique(out, text)
        out[key] = {"table": n, "label_cell": addr_of(v), "target": addr_of(target), "where": where}


def locate(p, tbl_no):
    for anc in p.iterancestors():
        if anc.tag == HP + "tc":
            tbl = next(a for a in anc.iterancestors() if a.tag == HP + "tbl")
            ad = anc.find(HP + "cellAddr")
            return f"표 {tbl_no[tbl]} {X.cell_name(int(ad.get('colAddr')), int(ad.get('rowAddr')))}"
    return "본문"


def scan(path):
    doc = load(path)
    spots = {"file": os.path.basename(path), "cells": {}, "rows": {}, "placeholders": {}, "fields": {}, "notes": []}
    tables = doc.tables()
    tbl_no = {t: i for i, t in enumerate(tables, 1)}
    for n in range(1, len(tables) + 1):
        T = doc.table(n)
        info = table_info(T)
        rs = rows_spot(n, T, info)
        if rs:
            key = unique(spots["rows"], collapse("|".join(h["name"] for h in rs["header"])))
            spots["rows"][key] = rs
            if rs["total"] and not rs["total"]["cells"]:
                spots["notes"].append(f"표 {n} 합계 줄에 채울 빈 셀이 없습니다")
        else:
            label_spots(n, info, spots["cells"])
    for p in doc.all_paras():
        text = X.para_text(p).replace(X.OBJ, "")
        for m in PH.finditer(text):
            name = m.group(1)
            sp = spots["placeholders"].setdefault(name, {"raw": [], "count": 0, "where": locate(p, tbl_no) + ": " + collapse(text)[:24]})
            sp["count"] += 1
            if m.group(0) not in sp["raw"]:
                sp["raw"].append(m.group(0))
    for name, occ in X.Editor(doc).fields().items():
        if not name:
            spots["notes"].append("이름 없는 누름틀은 건너뜁니다")
            continue
        p, b, k = occ[0]
        cur = "".join(i.text for i in X.explode(p)[b + 1:k] if i.kind == "ch")
        spots["fields"][name] = {"count": len(occ), "current": cur, "where": locate(p, tbl_no)}
    return spots


def skeleton(spots):
    sk = {"cells": {k: "" for k in spots["cells"]}, "rows": {}, "totals": {}, "fields": {k: "" for k in spots["fields"]},
          "placeholders": {k: "" for k in spots["placeholders"]}}
    for key, rs in spots["rows"].items():
        sk["rows"][key] = [{h["name"]: "" for h in rs["header"]}]
        if rs["total"] and rs["total"]["cells"]:
            heads = rs["total"]["sum_columns"] or list(rs["total"]["cells"])
            sk["totals"][key] = {h: "" for h in heads}
    return {k: v for k, v in sk.items() if v}


def resolver(spots, section):
    names = {norm(k): k for k in spots[section]}

    def find(key):
        k = str(key)
        if section == "placeholders":
            m = PH.fullmatch(k.strip())
            k = m.group(1) if m else k
        return names.get(norm(k))
    return find


def blank(v):
    return v is None or (isinstance(v, str) and v.strip() == "")


def plan(spots, data):
    problems, report = [], []
    for k in data:
        if k not in SECTIONS:
            problems.append(f"알 수 없는 묶음 '{k}'. 쓸 수 있는 것: {list(SECTIONS)}")
    ops_ph, ops_fields, ops_rows, ops_cells = [], {}, [], []

    def need(section, key):
        got = resolver(spots, section)(key)
        if got is None:
            problems.append(f"{section}에 '{key}'이(가) 없습니다. 있는 것: {list(spots[section])}")
        return got

    for key, val in (data.get("placeholders") or {}).items():
        if blank(val):
            continue
        got = need("placeholders", key)
        if got:
            for raw in spots["placeholders"][got]["raw"]:
                ops_ph.append({"op": "replace", "find": raw, "to": str(val)})
            report.append(f"자리표시 {got} → {val}")

    for key, val in (data.get("fields") or {}).items():
        if blank(val):
            continue
        got = need("fields", key)
        if got:
            ops_fields[got] = str(val)
            report.append(f"누름틀 {got} → {val}")

    extras = {}
    for key, val in (data.get("rows") or {}).items():
        got = need("rows", key)
        if not got:
            continue
        rs = spots["rows"][got]
        names = {norm(h["name"]): h for h in rs["header"]}
        if not isinstance(val, list):
            problems.append(f"rows '{key}'는 줄 목록이어야 합니다")
            continue
        lines = []
        for i, row in enumerate(val, 1):
            cols = {}
            if isinstance(row, dict):
                for hk, hv in row.items():
                    h = names.get(norm(hk))
                    if h is None:
                        problems.append(f"rows '{got}' {i}번째 줄: 머리 '{hk}'이(가) 없습니다. 있는 것: {[x['name'] for x in rs['header']]}")
                    else:
                        cols[h["col"]] = hv
            elif isinstance(row, list):
                if len(row) > len(rs["header"]):
                    problems.append(f"rows '{got}' {i}번째 줄: 값 {len(row)}개인데 열은 {len(rs['header'])}개입니다")
                for h, hv in zip(rs["header"], row):
                    cols[h["col"]] = hv
            else:
                problems.append(f"rows '{got}' {i}번째 줄은 목록이나 {{머리: 값}}이어야 합니다")
            lines.append({c: v for c, v in cols.items() if not blank(v)})
        while lines and not lines[-1]:
            lines.pop()
        if not lines:
            continue
        empties = rs["empty_rows"]
        extra = max(0, len(lines) - len(empties))
        if extra and not rs["can_grow"]:
            problems.append(f"rows '{got}': 빈 줄 {len(empties)}개뿐인데 {len(lines)}줄을 주셨고, 이 표는 줄을 늘릴 수 없습니다")
            continue
        last = empties[-1]
        if extra:
            ops_rows.append({"op": "table.insert_row", "table": rs["table"], "cell": X.cell_name(0, last - 1), "where": "below", "count": extra})
        extras[got] = extra
        slots = empties + [last + 1 + i for i in range(extra)]
        for row_no, cols in zip(slots, lines):
            for c, v in cols.items():
                ops_rows.append({"op": "table.cell_text", "table": rs["table"], "cell": X.cell_name(c, row_no - 1), "text": str(v)})
        report.append(f"줄 목록 '{got}': 표 {rs['table']}에 {len(lines)}줄" + (f" (줄 {extra}개 늘림)" if extra else ""))

    for key, val in (data.get("totals") or {}).items():
        got = need("rows", key)
        if not got:
            continue
        rs = spots["rows"][got]
        tot = rs["total"]
        if not isinstance(val, dict):
            problems.append(f"totals '{key}'는 {{머리: 값}}이어야 합니다")
            continue
        if not tot:
            if any(not blank(v) for v in val.values()):
                problems.append(f"totals '{got}': 합계 줄이 없는 표입니다")
            continue
        names = {norm(h): h for h in tot["cells"]}
        last = rs["empty_rows"][-1]
        shift = extras.get(got, 0) if tot["row"] > last else 0
        for hk, hv in val.items():
            if blank(hv):
                continue
            h = names.get(norm(hk))
            if h is None:
                problems.append(f"totals '{got}': 합계 줄에 '{hk}' 열의 빈 셀이 없습니다. 있는 것: {list(tot['cells'])}")
                continue
            col = next(x["col"] for x in rs["header"] if x["name"] == h)
            ops_rows.append({"op": "table.cell_text", "table": rs["table"], "cell": X.cell_name(col, tot["row"] - 1 + shift), "text": str(hv)})
            report.append(f"합계 '{got}' {h} → {hv}")

    for key, val in (data.get("cells") or {}).items():
        if blank(val):
            continue
        got = need("cells", key)
        if got:
            sp = spots["cells"][got]
            ops_cells.append({"op": "table.cell_text", "table": sp["table"], "cell": sp["target"], "text": str(val)})
            report.append(f"라벨 {got} → 표 {sp['table']} {sp['target']}: {val}")

    if problems:
        return None, problems, report
    ops = ops_ph + ([{"op": "fill", "fields": ops_fields}] if ops_fields else []) + ops_rows + ops_cells
    if not ops:
        problems.append("채울 값이 없습니다(빈 값은 건너뜁니다)")
        return None, problems, report
    return ops, [], report
