import re

import hwpx_direct as X

HP = X.HP
HEAD_MARK = re.compile(r"^([■□◆◇▣▶●○▪]|\[.{1,40}\]$|\d{1,2}[.)]\s|[가-하][.)]\s)")


def _owner_top(d, el):
    p = d.owner_para(el)
    if p is None or p.getparent() is None or any(a.tag == HP + "tc" for a in p.iterancestors()):
        return None
    return p


def _heading_like(t, one_row_table):
    s = t.strip()
    if len(s) > 60:
        return False
    if one_row_table or HEAD_MARK.match(s):
        return True
    return len(s) <= 30 and not re.search(r"(다|요|음|함)[.)]?$", s)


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
