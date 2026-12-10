import re
import struct


class Rd:
    def __init__(self, b):
        self.b, self.i = bytes(b), 0

    def left(self):
        return len(self.b) - self.i

    def take(self, fmt):
        v = struct.unpack_from("<" + fmt, self.b, self.i)
        self.i += struct.calcsize("<" + fmt)
        return v if len(v) > 1 else v[0]

    def raw(self, n):
        v = self.b[self.i:self.i + n]
        self.i += n
        return v

    def wstr(self):
        n = self.take("H")
        return self.raw(2 * n).decode("utf-16-le", errors="surrogatepass")

    def rest(self):
        return self.raw(self.left())


def _fit(fmt, vals):
    codes = []
    for n, c in re.findall(r"(\d*)([a-zA-Z?])", fmt):
        codes += [c] * int(n or 1)
    out = []
    for c, v in zip(codes, vals):
        if c in "bBhHiIlLqQ" and isinstance(v, int):
            bits = struct.calcsize(c) * 8
            v &= (1 << bits) - 1
            if c.islower() and v >= 1 << (bits - 1):
                v -= 1 << bits
        out.append(v)
    return out


class Wr:
    def __init__(self):
        self.b = bytearray()

    def put(self, fmt, *v):
        try:
            self.b += struct.pack("<" + fmt, *v)
        except struct.error:
            self.b += struct.pack("<" + fmt, *_fit(fmt, v))

    def raw(self, v):
        self.b += v

    def wstr(self, s):
        e = s.encode("utf-16-le", errors="surrogatepass")
        self.put("H", len(e) // 2)
        self.b += e


def _dec_fields(r, fields, out, optional=False):
    for name, fmt in fields:
        if fmt == "wstr":
            if optional and r.left() < 2:
                return False
            out[name] = r.wstr()
        else:
            size = struct.calcsize("<" + fmt)
            if optional and r.left() < size:
                return False
            v = r.take(fmt)
            out[name] = list(v) if isinstance(v, tuple) else v
    return True


def _enc_fields(w, fields, d):
    for name, fmt in fields:
        if name not in d:
            return
        if fmt == "wstr":
            w.wstr(d[name])
        else:
            v = d[name]
            w.put(fmt, *(v if isinstance(v, list) else [v]))


def simple(fields, *optional_groups):
    def dec(data):
        r, out = Rd(data), {}
        _dec_fields(r, fields, out)
        for g in optional_groups:
            if not _dec_fields(r, g, out, optional=True):
                break
        out["_rest"] = r.rest()
        return out

    def enc(d):
        w = Wr()
        _enc_fields(w, fields, d)
        for g in optional_groups:
            _enc_fields(w, g, d)
        w.raw(d.get("_rest", b""))
        return bytes(w.b)
    return dec, enc


CODECS = {}

CODECS[16] = simple([("sections", "H"), ("start_page", "H"), ("start_footnote", "H"), ("start_endnote", "H"),
                     ("start_picture", "H"), ("start_table", "H"), ("start_equation", "H"),
                     ("caret_list", "I"), ("caret_para", "I"), ("caret_pos", "I")])
def _idmap_dec(data):
    n = len(data) // 4
    r = Rd(data)
    return {"counts": list(r.take(f"{n}i")) if n > 1 else [r.take("i")] if n else [], "_rest": r.rest()}


def _idmap_enc(d):
    w = Wr()
    w.put(f"{len(d['counts'])}i", *d["counts"])
    w.raw(d.get("_rest", b""))
    return bytes(w.b)


CODECS[17] = (_idmap_dec, _idmap_enc)


def _bin_dec(data):
    r, d = Rd(data), {}
    d["attr"] = r.take("H")
    typ = d["attr"] & 0xF
    if typ == 0:
        d["abs_path"], d["rel_path"] = r.wstr(), r.wstr()
    else:
        d["bin_id"] = r.take("H")
        if typ == 1 or r.left() >= 2:
            d["ext"] = r.wstr()
    d["_rest"] = r.rest()
    return d


def _bin_enc(d):
    w = Wr()
    w.put("H", d["attr"])
    typ = d["attr"] & 0xF
    if typ == 0:
        w.wstr(d["abs_path"])
        w.wstr(d["rel_path"])
    else:
        w.put("H", d["bin_id"])
        if "ext" in d:
            w.wstr(d["ext"])
    w.raw(d.get("_rest", b""))
    return bytes(w.b)


CODECS[18] = (_bin_dec, _bin_enc)


def _face_dec(data):
    r, d = Rd(data), {}
    d["attr"] = r.take("B")
    d["name"] = r.wstr()
    if d["attr"] & 0x80:
        d["alt_type"] = r.take("B")
        d["alt_name"] = r.wstr()
    if d["attr"] & 0x40:
        d["type_info"] = list(r.take("10B"))
    if d["attr"] & 0x20:
        d["base_name"] = r.wstr()
    d["_rest"] = r.rest()
    return d


def _face_enc(d):
    w = Wr()
    w.put("B", d["attr"])
    w.wstr(d["name"])
    if d["attr"] & 0x80:
        w.put("B", d["alt_type"])
        w.wstr(d["alt_name"])
    if d["attr"] & 0x40:
        w.put("10B", *d["type_info"])
    if d["attr"] & 0x20:
        w.wstr(d["base_name"])
    w.raw(d.get("_rest", b""))
    return bytes(w.b)


CODECS[19] = (_face_dec, _face_enc)


def _fill_dec(r):
    f = {"type": r.take("I")}
    t = f["type"]
    if t & 1:
        f["bg_color"], f["pat_color"], f["pat_type"] = r.take("I"), r.take("I"), r.take("i")
    if t & 4:
        f["grad_type"] = r.take("B")
        f["grad_angle"], f["grad_cx"], f["grad_cy"], f["grad_step"], n = r.take("5i")
        f["grad_n"] = n
        f["grad_pos"] = list(r.take(f"{n}i")) if n > 2 else []
        f["grad_colors"] = [r.take("I") for _ in range(n)]
    if t & 2:
        f["img_type"] = r.take("B")
        f["img_info"] = r.raw(5)
    f["extra_size"] = r.take("I")
    f["extra"] = r.raw(f["extra_size"])
    f["alphas"] = []
    for bit in (1, 4, 2):
        if t & bit and r.left() >= 1:
            f["alphas"].append(r.take("B"))
    return f


def _fill_enc(w, f):
    t = f["type"]
    w.put("I", t)
    if t & 1:
        w.put("IIi", f["bg_color"], f["pat_color"], f["pat_type"])
    if t & 4:
        w.put("B", f["grad_type"])
        w.put("5i", f["grad_angle"], f["grad_cx"], f["grad_cy"], f["grad_step"], f["grad_n"])
        if f["grad_n"] > 2:
            w.put(f"{f['grad_n']}i", *f["grad_pos"])
        for c in f["grad_colors"]:
            w.put("I", c)
    if t & 2:
        w.put("B", f["img_type"])
        w.raw(f["img_info"])
    w.put("I", f["extra_size"])
    w.raw(f["extra"])
    for a in f.get("alphas", []):
        w.put("B", a)


def _bf_dec(data):
    r, d = Rd(data), {}
    d["attr"] = r.take("H")
    sides = [r.take("BBI") for _ in range(4)]
    d["line_types"], d["line_widths"], d["line_colors"] = [list(x) for x in zip(*sides)]
    d["diag_type"], d["diag_width"], d["diag_color"] = r.take("B"), r.take("B"), r.take("I")
    d["fill"] = _fill_dec(r)
    d["_rest"] = r.rest()
    return d


def _bf_enc(d):
    w = Wr()
    w.put("H", d["attr"])
    for t, wd, c in zip(d["line_types"], d["line_widths"], d["line_colors"]):
        w.put("BBI", t, wd, c)
    w.put("BBI", d["diag_type"], d["diag_width"], d["diag_color"])
    _fill_enc(w, d["fill"])
    w.raw(d.get("_rest", b""))
    return bytes(w.b)


CODECS[20] = (_bf_dec, _bf_enc)

CODECS[21] = simple([("face_ids", "7H"), ("ratios", "7B"), ("spacings", "7b"), ("rel_sizes", "7B"), ("offsets", "7b"),
                     ("base_size", "i"), ("attr", "I"), ("shadow_x", "b"), ("shadow_y", "b"), ("text_color", "I"),
                     ("underline_color", "I"), ("shade_color", "I"), ("shadow_color", "I")],
                    [("border_fill_id", "H")], [("strike_color", "I")])


def _tab_dec(data):
    r, d = Rd(data), {}
    d["attr"], n = r.take("I"), r.take("i")
    d["tabs"] = [list(r.take("iBBH")) for _ in range(n)]
    d["_rest"] = r.rest()
    return d


def _tab_enc(d):
    w = Wr()
    w.put("Ii", d["attr"], len(d["tabs"]))
    for t in d["tabs"]:
        w.put("iBBH", *t)
    w.raw(d.get("_rest", b""))
    return bytes(w.b)


CODECS[22] = (_tab_dec, _tab_enc)


def _head(r):
    return list(r.take("IhhI"))


def _num_dec(data):
    r, d = Rd(data), {"levels": []}
    for _ in range(7):
        d["levels"].append({"head": _head(r), "format": r.wstr()})
    d["start"] = r.take("H")
    if r.left() >= 28:
        d["level_starts"] = list(r.take("7I"))
        ext = []
        for _ in range(3):
            if r.left() < 14:
                break
            ext.append({"head": _head(r), "format": r.wstr()})
        if ext:
            d["ext_levels"] = ext
        if r.left() >= 12 and len(ext) == 3:
            d["ext_starts"] = list(r.take("3I"))
    d["_rest"] = r.rest()
    return d


def _num_enc(d):
    w = Wr()
    for lv in d["levels"]:
        w.put("IhhI", *lv["head"])
        w.wstr(lv["format"])
    w.put("H", d["start"])
    if "level_starts" in d:
        w.put("7I", *d["level_starts"])
    for lv in d.get("ext_levels", []):
        w.put("IhhI", *lv["head"])
        w.wstr(lv["format"])
    if "ext_starts" in d:
        w.put("3I", *d["ext_starts"])
    w.raw(d.get("_rest", b""))
    return bytes(w.b)


CODECS[23] = (_num_dec, _num_enc)

CODECS[24] = simple([("head", "IhhI"), ("char", "H"), ("image_id", "i"), ("image_info", "4B")], [("check_char", "H")])

CODECS[25] = simple([("attr1", "I"), ("left", "i"), ("right", "i"), ("indent", "i"), ("prev", "i"), ("next", "i"),
                     ("line_spacing_old", "i"), ("tab_def_id", "H"), ("numbering_id", "H"), ("border_fill_id", "H"),
                     ("border_left", "h"), ("border_right", "h"), ("border_top", "h"), ("border_bottom", "h")],
                    [("attr2", "I")], [("attr3", "I"), ("line_spacing", "I")])

CODECS[26] = simple([("name", "wstr"), ("eng_name", "wstr"), ("attr", "B"), ("next_id", "B"), ("lang", "h"),
                     ("para_shape_id", "H"), ("char_shape_id", "H")])
CODECS[30] = simple([("target", "I")])
CODECS[31] = simple([("char", "I"), ("para", "I"), ("section", "I"), ("object", "I"), ("field", "I")])


CODECS[66] = simple([("nchars", "I"), ("ctrl_mask", "I"), ("para_shape_id", "H"), ("style_id", "B"), ("break_type", "B"),
                     ("char_shape_count", "H"), ("range_tag_count", "H"), ("line_seg_count", "H"), ("instance_id", "I")],
                    [("track_merge", "H")])


def _text_dec(data):
    return {"wchars": bytes(data), "_rest": b""}


CODECS[67] = (_text_dec, lambda d: d["wchars"] + d.get("_rest", b""))


def _array(fmt, key):
    size = struct.calcsize("<" + fmt)

    def dec(data):
        n = len(data) // size
        r = Rd(data)
        return {key: [list(r.take(fmt)) if len(fmt) > 1 else [r.take(fmt)] for _ in range(n)], "_rest": r.rest()}

    def enc(d):
        w = Wr()
        for x in d[key]:
            w.put(fmt, *x)
        w.raw(d.get("_rest", b""))
        return bytes(w.b)
    return dec, enc


CODECS[68] = _array("II", "runs")
CODECS[69] = _array("Iiiiiiiii", "segs")
CODECS[70] = _array("III", "tags")


def ctrl_name(v):
    return struct.pack("<I", v)[::-1].decode("latin-1")


def ctrl_value(name):
    return int.from_bytes(name.encode("latin-1"), "big")


def walk(recs):
    stack = []
    for tag, lv, data in recs:
        while stack and stack[-1][0] >= lv:
            stack.pop()
        parent = stack[-1] if stack else None
        owner = next((s for s in reversed(stack) if s[1] == 71), None)
        yield tag, lv, data, {"parent": parent[1] if parent else None, "ctrl": owner[2] if owner else None,
                              "after_table": bool(owner and owner[3].get("table"))}
        if parent is not None and parent[1] == 71 and tag == 77:
            parent[3]["table"] = True
        name = ctrl_name(struct.unpack_from("<I", data, 0)[0]) if tag == 71 and len(data) >= 4 else None
        stack.append([lv, tag, name, {}])


def _fields(*groups):
    def dec(r, out):
        _dec_fields(r, groups[0], out)
        for g in groups[1:]:
            if not _dec_fields(r, g, out, optional=True):
                break

    def enc(w, d):
        for g in groups:
            _enc_fields(w, g, d)
    return dec, enc


OBJ_COMMON = _fields([("attr", "I"), ("v_offset", "i"), ("h_offset", "i"), ("width", "i"), ("height", "i"),
                      ("z_order", "i"), ("margins", "4h"), ("instance_id", "I"), ("prevent_page_break", "i")],
                     [("description", "wstr")])
OBJ_CTRLS = {"tbl ", "gso ", "eqed", "form", "$lin", "$rec", "$ell", "$arc", "$pol", "$cur", "$pic", "$ole", "$con"}
FIELD = _fields([("attr", "I"), ("extra_attr", "B"), ("command", "wstr"), ("field_id", "I")], [("memo_index", "I")])
CTRL_BODY = {
    "secd": _fields([("attr", "I"), ("column_gap", "h"), ("vert_grid", "h"), ("horz_grid", "h"), ("default_tab", "i"),
                     ("numbering_para_shape_id", "H"), ("start_page", "H"), ("start_picture", "H"), ("start_table", "H"),
                     ("start_equation", "H")], [("lang", "H")]),
    "head": _fields([("attr", "I")]),
    "foot": _fields([("attr", "I")]),
    "fn  ": _fields([("number", "H"), ("user_char", "H"), ("prefix_char", "H"), ("suffix_char", "H")],
                    [("unk_8", "I"), ("instance_id", "I")]),
    "en  ": _fields([("number", "H"), ("user_char", "H"), ("prefix_char", "H"), ("suffix_char", "H")],
                    [("unk_8", "I"), ("instance_id", "I")]),
    "atno": _fields([("attr", "I"), ("number", "H"), ("user_char", "H"), ("prefix_char", "H"), ("suffix_char", "H")]),
    "nwno": _fields([("attr", "I"), ("number", "H")]),
    "pghd": _fields([("attr", "I")]),
    "pgct": _fields([("attr", "I")]),
    "pgnp": _fields([("attr", "I"), ("user_char", "H"), ("prefix_char", "H"), ("suffix_char", "H"), ("dash_char", "H")]),
    "idxm": _fields([("keyword1", "wstr"), ("keyword2", "wstr"), ("dummy", "H")]),
    "bokm": _fields([]),
    "tcmt": _fields([]),
    "tdut": _fields([("main_text", "wstr"), ("sub_text", "wstr"), ("position", "I"), ("size_ratio", "I"),
                     ("option", "I"), ("style_id", "I"), ("align", "I")]),
}


def _ctrl_dec(data, ctx=None):
    r = Rd(data)
    d = {"ctrl_id": ctrl_name(r.take("I"))}
    c = d["ctrl_id"]
    if c in OBJ_CTRLS:
        OBJ_COMMON[0](r, d)
    elif c.startswith("%"):
        FIELD[0](r, d)
    elif c == "cold":
        d["attr"], d["gap"] = r.take("H"), r.take("h")
        n, same = (d["attr"] >> 2) & 0xFF, d["attr"] >> 12 & 1
        if not same and n:
            d["widths"] = list(r.take(f"{n}H")) if n > 1 else [r.take("H")]
        d["attr2"], d["line_type"], d["line_width"], d["line_color"] = r.take("H"), r.take("B"), r.take("B"), r.take("I")
    elif c == "tcps":
        d["text"] = r.wstr()
        d["border_type"], d["inner_size"], d["expand"], n = r.take("B"), r.take("b"), r.take("B"), r.take("B")
        d["char_shape_ids"] = [r.take("I") for _ in range(n)]
    elif c in CTRL_BODY:
        CTRL_BODY[c][0](r, d)
    d["_rest"] = r.rest()
    return d


def _ctrl_enc(d):
    w, c = Wr(), d["ctrl_id"]
    w.put("I", ctrl_value(c))
    if c in OBJ_CTRLS:
        OBJ_COMMON[1](w, d)
    elif c.startswith("%"):
        FIELD[1](w, d)
    elif c == "cold":
        w.put("Hh", d["attr"], d["gap"])
        for x in d.get("widths", []):
            w.put("H", x)
        w.put("HBBI", d["attr2"], d["line_type"], d["line_width"], d["line_color"])
    elif c == "tcps":
        w.wstr(d["text"])
        w.put("BbBB", d["border_type"], d["inner_size"], d["expand"], len(d["char_shape_ids"]))
        for x in d["char_shape_ids"]:
            w.put("I", x)
    elif c in CTRL_BODY:
        CTRL_BODY[c][1](w, d)
    w.raw(d.get("_rest", b""))
    return bytes(w.b)


CODECS[71] = (_ctrl_dec, _ctrl_enc)

LIST_BASE = _fields([("para_count", "h"), ("unk_2", "H"), ("attr", "I")])
LIST_KIND = {
    "cell": _fields([("col", "H"), ("row", "H"), ("col_span", "H"), ("row_span", "H"), ("width", "i"), ("height", "i"),
                     ("margins", "4h"), ("border_fill_id", "H")], [("text_width", "i")]),
    "caption": _fields([("caption_attr", "I"), ("caption_width", "i"), ("caption_gap", "h"), ("caption_max_width", "i")]),
    "textbox": _fields([("margins", "4h"), ("max_width", "i")]),
    "header": _fields([("text_width", "i"), ("text_height", "i"), ("text_ref", "B"), ("num_ref", "B")]),
}


def _list_kind(ctx):
    ctx = ctx or {}
    c, p = ctx.get("ctrl"), ctx.get("parent")
    if p == 76:
        return "textbox"
    if p != 71:
        return "plain"
    if c == "tbl ":
        return "cell" if ctx.get("after_table") else "caption"
    if c in OBJ_CTRLS:
        return "caption"
    if c in ("head", "foot", "secd"):
        return "header"
    return "plain"


def _list_dec(data, ctx=None):
    r, d = Rd(data), {"kind": _list_kind(ctx)}
    LIST_BASE[0](r, d)
    k = d["kind"]
    if k in LIST_KIND:
        LIST_KIND[k][0](r, d)
    if k == "textbox" and r.left() >= 13:
        d["unk_12"] = list(r.take("3I"))
    if (k == "textbox" and "unk_12" in d or k == "cell" and "text_width" in d) and r.left() >= 1 and r.b[r.i] in (0, 0xFF):
        d["name_flag"] = r.take("B")
        if d["name_flag"] == 0xFF:
            d["name_set"] = _pset_dec(r)
    d["_rest"] = r.rest()
    return d


def _list_enc(d):
    w = Wr()
    LIST_BASE[1](w, d)
    if d["kind"] in LIST_KIND:
        LIST_KIND[d["kind"]][1](w, d)
    if "unk_12" in d:
        w.put("3I", *d["unk_12"])
    if "name_flag" in d:
        w.put("B", d["name_flag"])
        if d["name_flag"] == 0xFF:
            _pset_enc(w, d["name_set"])
    w.raw(d.get("_rest", b""))
    return bytes(w.b)


CODECS[72] = (_list_dec, _list_enc)

CODECS[73] = simple([("width", "i"), ("height", "i"), ("left", "i"), ("right", "i"), ("top", "i"), ("bottom", "i"),
                     ("header", "i"), ("footer", "i"), ("gutter", "i"), ("attr", "I")])
CODECS[74] = simple([("attr", "I"), ("user_char", "H"), ("prefix_char", "H"), ("suffix_char", "H"), ("start", "H"),
                     ("line_length", "i"), ("above", "h"), ("below", "h"), ("between", "h"), ("line_type", "B"),
                     ("line_width", "B"), ("line_color", "I")])
CODECS[75] = simple([("attr", "I"), ("left", "h"), ("right", "h"), ("top", "h"), ("bottom", "h"), ("border_fill_id", "H")])


def _table_dec(data, ctx=None):
    r, d = Rd(data), {}
    d["attr"], rows, d["cols"], d["spacing"] = r.take("I"), r.take("H"), r.take("H"), r.take("h")
    d["margins"] = list(r.take("4h"))
    d["row_sizes"] = [r.take("H") for _ in range(rows)]
    d["border_fill_id"] = r.take("H")
    if r.left() >= 2:
        n = r.take("H")
        d["zones"] = [list(r.take("5H")) for _ in range(n)]
    d["_rest"] = r.rest()
    return d


def _table_enc(d):
    w = Wr()
    w.put("IHHh", d["attr"], len(d["row_sizes"]), d["cols"], d["spacing"])
    w.put("4h", *d["margins"])
    for x in d["row_sizes"]:
        w.put("H", x)
    w.put("H", d["border_fill_id"])
    if "zones" in d:
        w.put("H", len(d["zones"]))
        for z in d["zones"]:
            w.put("5H", *z)
    w.raw(d.get("_rest", b""))
    return bytes(w.b)


CODECS[77] = (_table_dec, _table_enc)

SC_HEAD = _fields([("x", "i"), ("y", "i"), ("group_level", "H"), ("local_version", "H"), ("init_width", "I"),
                   ("init_height", "I"), ("width", "I"), ("height", "I"), ("attr", "I"), ("rotation", "h"),
                   ("rot_cx", "i"), ("rot_cy", "i")])
DRAW_KINDS = {"$lin", "$rec", "$ell", "$arc", "$pol", "$cur"}
DRAW_LINE = _fields([("line_color", "I"), ("line_width", "i"), ("line_attr", "I"), ("outline_style", "B")])
DRAW_AFTER = _fields([], [("shadow_type", "I"), ("shadow_color", "I"), ("shadow_x", "i"), ("shadow_y", "i")],
                     [("instance_id", "I")])


def _sc_dec(data, ctx=None):
    r, d = Rd(data), {}
    d["top"] = (ctx or {}).get("parent") == 71
    d["ctrl_id"] = ctrl_name(r.take("I"))
    if d["top"]:
        d["ctrl_id2"] = ctrl_name(r.take("I"))
    SC_HEAD[0](r, d)
    n = r.take("H")
    d["translation"] = list(r.take("6d"))
    d["matrices"] = [[list(r.take("6d")), list(r.take("6d"))] for _ in range(n)]
    k = d["ctrl_id"]
    if k in DRAW_KINDS:
        DRAW_LINE[0](r, d)
        d["fill"] = _fill_dec(r)
        DRAW_AFTER[0](r, d)
    elif k == "$con":
        n = r.take("H")
        d["children"] = [ctrl_name(r.take("I")) for _ in range(n)]
        if r.left() >= 4:
            d["instance_id"] = r.take("I")
    d["_rest"] = r.rest()
    return d


def _sc_enc(d):
    w = Wr()
    w.put("I", ctrl_value(d["ctrl_id"]))
    if d["top"]:
        w.put("I", ctrl_value(d["ctrl_id2"]))
    SC_HEAD[1](w, d)
    w.put("H", len(d["matrices"]))
    w.put("6d", *d["translation"])
    for a, b in d["matrices"]:
        w.put("6d", *a)
        w.put("6d", *b)
    k = d["ctrl_id"]
    if k in DRAW_KINDS:
        DRAW_LINE[1](w, d)
        _fill_enc(w, d["fill"])
        DRAW_AFTER[1](w, d)
    elif k == "$con":
        w.put("H", len(d["children"]))
        for c in d["children"]:
            w.put("I", ctrl_value(c))
        if "instance_id" in d:
            w.put("I", d["instance_id"])
    w.raw(d.get("_rest", b""))
    return bytes(w.b)


CODECS[76] = (_sc_dec, _sc_enc)

CODECS[78] = simple([("x1", "i"), ("y1", "i"), ("x2", "i"), ("y2", "i")], [("attr", "I")])
CODECS[79] = simple([("round", "B"), ("points", "8i")])
CODECS[80] = simple([("attr", "I"), ("cx", "i"), ("cy", "i"), ("ax1", "i"), ("ay1", "i"), ("ax2", "i"), ("ay2", "i"),
                     ("sx", "i"), ("sy", "i"), ("ex", "i"), ("ey", "i"), ("sx2", "i"), ("sy2", "i"), ("ex2", "i"),
                     ("ey2", "i")])
CODECS[81] = simple([("arc_type", "B"), ("cx", "i"), ("cy", "i"), ("ax1", "i"), ("ay1", "i"), ("ax2", "i"), ("ay2", "i")])


def _poly(curve):
    def dec(data, ctx=None):
        r, d = Rd(data), {}
        n = r.take("i")
        d["points"] = [list(r.take("2i")) for _ in range(n)]
        if curve:
            d["segments"] = list(r.raw(max(n - 1, 0)))
        d["_rest"] = r.rest()
        return d

    def enc(d):
        w = Wr()
        w.put("i", len(d["points"]))
        for p in d["points"]:
            w.put("2i", *p)
        if curve:
            w.raw(bytes(d["segments"]))
        w.raw(d.get("_rest", b""))
        return bytes(w.b)
    return dec, enc


CODECS[82] = _poly(False)
CODECS[83] = _poly(True)
CODECS[84] = simple([("attr", "I"), ("extent_x", "i"), ("extent_y", "i"), ("bin_id", "H"), ("border_color", "I"),
                     ("border_width", "i"), ("border_attr", "I")])


PIC_HEAD = _fields([("border_color", "I"), ("border_width", "i"), ("border_attr", "I"), ("points", "8i"),
                    ("crop", "4i"), ("margins", "4h"), ("contrast", "b"), ("brightness", "b"), ("effect", "B"),
                    ("bin_id", "H"), ("border_alpha", "B"), ("instance_id", "I"), ("effects", "I")])
PIC_TAIL = _fields([], [("orig_width", "i"), ("orig_height", "i")], [("alpha", "B")])


def _pic_dec(data, ctx=None):
    r, d = Rd(data), {}
    PIC_HEAD[0](r, d)
    if d["effects"] == 0:
        PIC_TAIL[0](r, d)
    d["_rest"] = r.rest()
    return d


def _pic_enc(d):
    w = Wr()
    PIC_HEAD[1](w, d)
    if d["effects"] == 0:
        PIC_TAIL[1](w, d)
    w.raw(d.get("_rest", b""))
    return bytes(w.b)


CODECS[85] = (_pic_dec, _pic_enc)


def _pval_dec(r, t):
    if t == 1:
        return r.wstr()
    if t == 0x8000:
        return _pset_dec(r)
    if t == 0x8001:
        n, pad = r.take("h"), r.take("H")
        out = {"unk_2": pad, "items": []}
        for _ in range(n):
            et = r.take("H")
            out["items"].append({"type": et, "value": _pval_dec(r, et)})
        return out
    if t == 0x8002:
        return r.take("H")
    return r.take("I")


def _pval_enc(w, t, v):
    if t == 1:
        w.wstr(v)
    elif t == 0x8000:
        _pset_enc(w, v)
    elif t == 0x8001:
        w.put("hH", len(v["items"]), v["unk_2"])
        for e in v["items"]:
            w.put("H", e["type"])
            _pval_enc(w, e["type"], e["value"])
    elif t == 0x8002:
        w.put("H", v)
    else:
        w.put("I", v)


def _pset_dec(r):
    s = {"id": r.take("H")}
    n = r.take("h")
    s["unk_2"], s["items"] = r.take("H"), []
    for _ in range(n):
        it = {"id": r.take("H"), "type": r.take("H")}
        it["value"] = _pval_dec(r, it["type"])
        s["items"].append(it)
    return s


def _pset_enc(w, s):
    w.put("HhH", s["id"], len(s["items"]), s["unk_2"])
    for it in s["items"]:
        w.put("HH", it["id"], it["type"])
        _pval_enc(w, it["type"], it["value"])


def _pset_record():
    def dec(data, ctx=None):
        r = Rd(data)
        d = {"set": _pset_dec(r)} if r.left() >= 6 else {}
        d["_rest"] = r.rest()
        return d

    def enc(d):
        w = Wr()
        if "set" in d:
            _pset_enc(w, d["set"])
        w.raw(d.get("_rest", b""))
        return bytes(w.b)
    return dec, enc


CODECS[27] = _pset_record()
CODECS[87] = _pset_record()
CODECS[88] = simple([("attr", "I"), ("script", "wstr"), ("size", "I"), ("color", "I"), ("baseline", "h")],
                    [("unk_2", "H")], [("version", "wstr")], [("font", "wstr")])
CODECS[91] = simple([("type_id", "I"), ("type_id2", "I"), ("text_len", "I"), ("props", "wstr")])
def form_props_parse(s):
    out, i = [], 0
    while i < len(s):
        m = re.match(r"(\w+):set:(\d+):", s[i:])
        if not m:
            break
        n = int(m.group(2))
        body = s[i + m.end():i + m.end() + n]
        i += m.end() + n + 1
        items, j = [], 0
        while j < len(body):
            m2 = re.match(r"(\w+):(\w+):", body[j:])
            if not m2:
                break
            name, typ = m2.group(1), m2.group(2)
            j += m2.end()
            if typ == "wstring":
                k = body.index(":", j)
                ln = int(body[j:k])
                val = body[k + 1:k + 1 + ln]
                j = k + 1 + ln + 1
            else:
                k = body.find(" ", j)
                k = len(body) if k < 0 else k
                val = body[j:k]
                j = k + 1
            items.append((name, typ, val))
        out.append((m.group(1), items))
    return out


def form_props_build(sets):
    out = ""
    for name, items in sets:
        body = "".join((f"{n}:wstring:{len(v)}:{v}" if t == "wstring" else f"{n}:{t}:{v}") + " " for n, t, v in items)
        out += f"{name}:set:{len(body)}:{body} "
    return out


CODECS[93] = simple([("memo_id", "I")])
CODECS[92] = simple([("width", "I"), ("line_width", "B"), ("line_type", "B"), ("line_color", "I"), ("fill_color", "I"),
                     ("active_color", "I"), ("memo_type", "I")])


def _forbid_dec(data):
    r, d = Rd(data), {}
    d["unk_0"], d["unk_4"], n1, n2 = r.take("4I")
    d["not_start"] = r.raw(2 * n1).decode("utf-16-le", errors="surrogatepass")
    d["not_end"] = r.raw(2 * n2).decode("utf-16-le", errors="surrogatepass")
    d["_rest"] = r.rest()
    return d


def _forbid_enc(d):
    w = Wr()
    a, b = (x.encode("utf-16-le", errors="surrogatepass") for x in (d["not_start"], d["not_end"]))
    w.put("4I", d["unk_0"], d["unk_4"], len(a) // 2, len(b) // 2)
    w.raw(a + b)
    w.raw(d.get("_rest", b""))
    return bytes(w.b)


CODECS[94] = (_forbid_dec, _forbid_enc)
CODECS[96] = simple([("type", "I"), ("time", "6H")])


def _author_dec(data):
    r, d = Rd(data), {}
    n = r.take("I")
    d["name"] = r.raw(2 * n).decode("utf-16-le", errors="surrogatepass")
    d["_rest"] = r.rest()
    return d


def _author_enc(d):
    w = Wr()
    e = d["name"].encode("utf-16-le", errors="surrogatepass")
    w.put("I", len(e) // 2)
    w.raw(e + d.get("_rest", b""))
    return bytes(w.b)


CODECS[97] = (_author_dec, _author_enc)
CODECS[32] = _array("I", "values")
CTX_TAGS = {72, 76}


def decode(tag, data, ctx=None):
    c = CODECS.get(tag)
    if not c:
        return None
    return c[0](data, ctx) if tag in CTX_TAGS else c[0](data)


def encode(tag, d):
    return CODECS[tag][1](d)


def roundtrip_corpus(paths, limit=None):
    import collections
    import zlib
    import olefile
    from hwp5_direct import read_records
    stat = collections.defaultdict(lambda: collections.Counter())
    rest_sizes = collections.defaultdict(collections.Counter)
    for path in paths[:limit]:
        try:
            ole = olefile.OleFileIO(path)
        except Exception:
            continue
        try:
            fh = ole.openstream("FileHeader").read()
            flags = struct.unpack_from("<I", fh, 36)[0]
            if flags & 6:
                continue
            for st in ["DocInfo"] + ["/".join(e) for e in ole.listdir() if e[0] == "BodyText"]:
                raw = ole.openstream(st).read()
                for tag, lv, data, ctx in walk(read_records(zlib.decompress(raw, -15) if flags & 1 else raw)):
                    if tag not in CODECS:
                        continue
                    s = stat[tag]
                    s["레코드"] += 1
                    try:
                        d = decode(tag, data, ctx)
                        if encode(tag, d) == bytes(data):
                            s["같음"] += 1
                        if d.get("_rest"):
                            s["_rest 있음"] += 1
                            rest_sizes[tag][len(d["_rest"])] += 1
                    except Exception:
                        s["실패"] += 1
        finally:
            ole.close()
    return {t: dict(v) for t, v in stat.items()}, {t: dict(v) for t, v in rest_sizes.items()}
