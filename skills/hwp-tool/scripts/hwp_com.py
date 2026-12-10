import ctypes
import os
import re
import subprocess
import time

HWPUNIT_PER_MM = 7200 / 25.4
PT = 100


def mm(v):
    return int(round(float(v) * HWPUNIT_PER_MM))


def color(v):
    if isinstance(v, int):
        return v
    if isinstance(v, str):
        v = v.lstrip("#")
        r, g, b = int(v[0:2], 16), int(v[2:4], 16), int(v[4:6], 16)
    else:
        r, g, b = v
    return r | (g << 8) | (b << 16)


def cell_name(c, r):
    out, c = "", c + 1
    while c:
        c, k = divmod(c - 1, 26)
        out = chr(65 + k) + out
    return f"{out}{r + 1}"


NO_WINDOW = 0x08000000

CTRL_NAMES = {"tbl": "표", "fn": "각주", "en": "미주", "gso": "그림·도형", "eqed": "수식", "head": "머리말",
              "foot": "꼬리말", "bokm": "책갈피", "%bmk": "블록 책갈피", "%clk": "누름틀", "%%me": "메모", "tdut": "덧말", "atno": "자동 번호",
              "%hlk": "하이퍼링크", "pgnp": "쪽 번호", "pghd": "감추기", "secd": "구역", "cold": "단", "nwno": "새 번호",
              "idxm": "찾아보기 표시", "tcmt": "숨은 설명", "form": "양식 개체", "pages": "쪽", "chars": "글자"}


FMT_FLAGS = {"bold": ("굵게", "<BOLD"), "italic": ("기울임", "<ITALIC"), "underline": ("밑줄", "<UNDERLINE"),
             "strike": ("취소선", "<STRIKEOUT")}
FMT_VALUES = {"size": "크기", "color": "글자색", "font": "글꼴", "align": "정렬", "line_spacing": "줄 간격",
              "indent": "들여쓰기", "left": "왼쪽 여백"}
FMT_LABELS = {**{k: v[0] for k, v in FMT_FLAGS.items()}, **FMT_VALUES}
ALIGN_KO = {"Justify": "양쪽", "Left": "왼쪽", "Right": "오른쪽", "Center": "가운데", "Distribute": "배분",
            "DistributeSpace": "나눔"}
_BODY_RX = re.compile(r'<P [^>]*?ParaShape="(\d+)"[^>]*?(/?)>|</P>|<TEXT CharShape="(\d+)"[^>]*?(/?)>|</TEXT>|<CHAR>([^<]*)</CHAR>')


def _attrs(tag):
    return dict(re.findall(r'(\w+)="([^"]*)"', tag))


def format_census(x):
    m = re.search(r'<FONTFACE [^>]*Lang="Hangul"[^>]*>(.*?)</FONTFACE>', x, re.S)
    fonts = re.findall(r'<FONT [^>]*Name="([^"]*)"', m.group(1)) if m else []
    cs, ps = {}, {}
    for m in re.finditer(r'<CHARSHAPE ([^>]*)>(.*?)</CHARSHAPE>', x, re.S):
        a, body = _attrs(m.group(1)), m.group(2)
        f = re.search(r'<FONTID Hangul="(\d+)"', body)
        c = int(a.get("TextColor", 0))
        cs[a.get("Id")] = (("size", f"{int(a.get('Height', 0)) / 100:g}pt"),
                           ("color", f"#{c & 255:02X}{c >> 8 & 255:02X}{c >> 16 & 255:02X}"),
                           ("font", fonts[int(f.group(1))] if f and int(f.group(1)) < len(fonts) else "?"),
                           *((k, tag in body) for k, (_, tag) in FMT_FLAGS.items()),
                           ("rest", re.sub(r' Id="\d+"', "", m.group(0))))
    for m in re.finditer(r'<PARASHAPE ([^>]*)>(.*?)</PARASHAPE>', x, re.S):
        a = _attrs(m.group(1))
        mg = _attrs((re.search(r"<PARAMARGIN [^>]*>", m.group(2)) or re.match("", "")).group(0))
        unit = "%" if mg.get("LineSpacingType", "Percent") == "Percent" else ""
        ps[a.get("Id")] = (("align", ALIGN_KO.get(a.get("Align"), a.get("Align"))),
                           ("line_spacing", mg.get("LineSpacing", "?") + unit),
                           ("indent", mg.get("Indent", "0")), ("left", mg.get("Left", "0")),
                           ("rest", re.sub(r' Id="\d+"', "", m.group(0))))
    out, cst, pst = {}, [], []
    for m in _BODY_RX.finditer(x, max(0, x.find("<BODY"))):
        pid, pclose, cid, cclose, txt = m.groups()
        tok = m.group(0)
        if pid is not None:
            if not pclose:
                pst.append(ps.get(pid))
                out[("p", pst[-1])] = out.get(("p", pst[-1]), 0) + 1
        elif tok == "</P>":
            pst and pst.pop()
        elif cid is not None:
            if not cclose:
                cst.append(cs.get(cid))
        elif tok == "</TEXT>":
            cst and cst.pop()
        elif txt and cst:
            n = len(re.sub(r"&#?\w+;", "_", txt))
            out[("c", cst[-1])] = out.get(("c", cst[-1]), 0) + n
            if pst:
                out[("p", pst[-1])] = out.get(("p", pst[-1]), 0) + n
    return out


def format_changes(a, b):
    facts = {}
    for kind, whole in (("c", "글자 모양 바뀜"), ("p", "문단 모양 바뀜")):
        moved = {}
        for attr in ("rest",) + tuple(FMT_LABELS):
            delta = {}
            for side, sign in ((a, -1), (b, 1)):
                for (t, key), n in side.items():
                    look = dict(key or ())
                    if t == kind and attr in look:
                        delta[look[attr]] = delta.get(look[attr], 0) + sign * n
            if min(sum(d for d in delta.values() if d > 0), -sum(d for d in delta.values() if d < 0)):
                moved[attr] = delta
        named = {k: d for k, d in moved.items() if k != "rest"}
        for attr, delta in named.items():
            if attr in FMT_FLAGS:
                facts[FMT_LABELS[attr]] = delta.get(True, 0)
            else:
                facts.update({f"{FMT_LABELS[attr]} {v}": d for v, d in delta.items() if d > 0})
        if "rest" in moved and not named:
            facts[whole] = sum(d for d in moved["rest"].values() if d > 0)
    return facts


def say_changes(ch):
    if not ch:
        return "바뀐 것 없음"
    out = [f"{CTRL_NAMES.get(k, k)} {v:+d}" for k, v in ch.items() if k != "format"]
    out += [f"{k} {v:+d}자" for k, v in ch.get("format", {}).items()]
    return ", ".join(out)


def _meets(want, got):
    if want in ("+", "-"):
        return got > 0 if want == "+" else got < 0
    return got == int(want)


def check_expect(expect, ch):
    rules = [(k, expect[k]) for k in ("pages", "chars") if k in expect]
    if "ctrl" in expect:
        rules.append((expect["ctrl"], expect.get("delta", "+")))
    for key, want in rules:
        got = ch.get(key, 0)
        if not _meets(want, got):
            raise RuntimeError(f"기대와 다름: {CTRL_NAMES.get(key, key)} {want} 기대, 실제 {got:+d} ({say_changes(ch)})")
    fmt = ch.get("format", {})
    if "format" in expect and bool(expect["format"]) != bool(fmt):
        raise RuntimeError(f"기대와 다름: 모양 {'바뀜' if expect['format'] else '그대로'} 기대 ({say_changes(ch)})")
    for key, want in expect.items():
        if key not in FMT_LABELS:
            continue
        label = FMT_LABELS[key]
        if key in FMT_FLAGS:
            got, ok = fmt.get(label, 0), None
        elif str(want) in ("+", "-"):
            got = sum(v for k, v in fmt.items() if k.startswith(label + " "))
            ok = got > 0 if want == "+" else False
        else:
            got = fmt.get(f"{label} {want}", 0)
            ok = got > 0
        if not (ok if ok is not None else _meets(want, got)):
            raise RuntimeError(f"기대와 다름: {label} {want} 기대, 실제 {got:+d}자 ({say_changes(ch)})")


_ACTIONS = None


def action_info(name):
    global _ACTIONS
    if _ACTIONS is None:
        import json
        p = os.path.join(os.path.dirname(os.path.abspath(__file__)), "data", "actions.json")
        _ACTIONS = json.load(open(p, encoding="utf-8"))["actions"]
    return _ACTIONS.get(name) or {}


class DialogWatch:

    def __init__(self, pid, timeout):
        self.pid, self.timeout = pid, float(timeout)
        self.closed, self.killed = [], False

    def _windows(self):
        import ctypes.wintypes as W
        u = ctypes.windll.user32
        out = {}

        def cb(hwnd, lp):
            pid = ctypes.c_ulong()
            u.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            if pid.value == self.pid:
                cls = ctypes.create_unicode_buffer(256)
                u.GetClassNameW(hwnd, cls, 256)
                if u.IsWindowVisible(hwnd) or cls.value == "#32770":
                    title = ctypes.create_unicode_buffer(256)
                    u.GetWindowTextW(hwnd, title, 256)
                    out[hwnd] = title.value or cls.value
            return True
        u.EnumWindows(ctypes.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)(cb), 0)
        return out

    def __enter__(self):
        import threading
        self.before = set(self._windows()) if self.pid else set()
        self.done = threading.Event()
        self.thread = threading.Thread(target=self._run, daemon=True)
        self.thread.start()
        return self

    def _run(self):
        if not self.pid or self.done.wait(self.timeout):
            return
        u = ctypes.windll.user32
        give_up = time.time() + 6
        while not self.done.is_set():
            for hwnd, title in self._windows().items():
                if hwnd not in self.before:
                    if title not in self.closed:
                        self.closed.append(title)
                    u.PostMessageW(hwnd, 0x0111, 2, 0)
                    u.PostMessageW(hwnd, 0x0010, 0, 0)
            if time.time() > give_up:
                self.killed = True
                subprocess.run(["taskkill", "/PID", str(self.pid), "/F"], capture_output=True, creationflags=NO_WINDOW)
                return
            self.done.wait(0.5)

    def __exit__(self, *exc):
        self.done.set()
        self.thread.join()
        if self.closed or self.killed:
            what = ", ".join(self.closed) or "이름 없는 창"
            tail = " (닫지 못해 한글을 끔)" if self.killed else ""
            raise RuntimeError(f"대화상자가 열려 멈춤: {what}{tail}")
        return False


def _hwp_pids():
    out = subprocess.run(["tasklist", "/FI", "IMAGENAME eq Hwp.exe", "/FO", "CSV", "/NH"], capture_output=True,
                         text=True, encoding="cp949", errors="replace", creationflags=NO_WINDOW).stdout
    return {int(m.group(1)) for m in re.finditer(r'"Hwp\.exe","(\d+)"', out)}


_SHARED = None


def _start():
    import sys
    import hwp_timing
    t = time.perf_counter()
    hwp, pid = _launch()
    if hwp_timing.on():
        print(f"[시간] 한컴 켜기 pid={pid}: {time.perf_counter() - t:.2f}초", file=sys.stderr, flush=True)
    return hwp, pid


def _launch():
    import hwp_hidden
    if not hwp_hidden.on_hidden():
        raise RuntimeError("한컴 경로는 숨긴 데스크톱에서만 엽니다: python hwp_hidden.py 스크립트.py … 로 실행하세요")
    import pythoncom
    import win32com.client.dynamic
    pythoncom.CoInitialize()
    before = _hwp_pids()
    clsid = pythoncom.MakeIID("{2291CF00-64A1-4877-A9B4-68CFE89612D6}")
    disp = pythoncom.CoCreateInstanceEx(clsid, None, pythoncom.CLSCTX_LOCAL_SERVER, None, (pythoncom.IID_IDispatch,))[0]
    hwp = win32com.client.dynamic.Dispatch(disp)
    pid = None
    try:
        win = hwp.XHwpWindows.Item(0)
        h = ctypes.c_ulong()
        ctypes.windll.user32.GetWindowThreadProcessId(ctypes.c_void_p(win.WindowHandle), ctypes.byref(h))
        pid = h.value or None
    except Exception:
        pass
    if pid is None or pid in before:
        del hwp, disp
        raise RuntimeError("새 한글을 띄우지 못하고 이미 열린 한글에 붙었습니다. 그 한글은 건드리지 않고 멈춥니다.")
    try:
        win.Visible = False
    except Exception:
        pass
    try:
        hwp.RegisterModule("FilePathCheckDLL", "FilePathCheckerModule")
    except Exception:
        pass
    hwp.SetMessageBoxMode(0x1 | 0x10 | 0x1000 | 0x10000)
    return hwp, pid


def _stop(hwp, pid):
    try:
        hwp.Clear(1)
        hwp.Quit()
    except Exception:
        pass
    if pid:
        for _ in range(20):
            if pid not in _hwp_pids():
                break
            time.sleep(0.5)
        if pid in _hwp_pids():
            subprocess.run(["taskkill", "/PID", str(pid), "/F"], capture_output=True, creationflags=NO_WINDOW)


def close_shared():
    global _SHARED
    if _SHARED is not None:
        hwp, pid = _SHARED
        _SHARED = None
        _stop(hwp, pid)


class Session:

    def __init__(self, reuse=True):
        self.reuse = reuse

    def __enter__(self):
        global _SHARED
        if self.reuse:
            if _SHARED is not None:
                try:
                    _SHARED[0].XHwpWindows.Count
                except Exception:
                    _SHARED = None
            if _SHARED is None:
                import atexit
                _SHARED = _start()
                atexit.register(close_shared)
            self.hwp, self.pid = _SHARED
        else:
            self.hwp, self.pid = _start()
        return self.hwp

    def __exit__(self, *exc):
        if self.reuse:
            try:
                self.hwp.Clear(1)
            except Exception:
                close_shared()
        else:
            _stop(self.hwp, self.pid)
        self.hwp = None
        return False


class ComDoc:

    def __init__(self, hwp):
        self.hwp = hwp
        self._cells = {}

    def run(self, *names):
        ok = True
        for n in names:
            ok = bool(self.hwp.HAction.Run(n)) and ok
        return ok

    def action(self, name, items=None):
        a = self.hwp.CreateAction(name)
        sid = a.SetID if a is not None else ""
        if not sid:
            return bool(self.hwp.HAction.Run(name))
        try:
            p = getattr(self.hwp.HParameterSet, "H" + sid)
            self.hwp.HAction.GetDefault(name, p.HSet)
            self._apply(p, items or {})
            return bool(self.hwp.HAction.Execute(name, p.HSet))
        except AttributeError:
            s = a.CreateSet()
            a.GetDefault(s)
            for k, v in (items or {}).items():
                s.SetItem(k, v)
            return bool(a.Execute(s))

    def _apply(self, p, items):
        for k, v in items.items():
            if isinstance(v, dict):
                self._apply(getattr(p, k), v)
            else:
                setattr(p, k, v)

    def text(self, s):
        for i, part in enumerate(str(s).split("\n")):
            if i:
                self.run("BreakPara")
            if part:
                self.action("InsertText", {"Text": part})

    def pos(self):
        return tuple(self.hwp.GetPos())

    def body(self):
        for _ in range(4):
            if self.hwp.GetPos()[0] == 0:
                break
            self.run("CloseEx")
        self.run("Cancel")

    def _sel(self):
        r = self.hwp.GetSelectedPos()
        return tuple(r[1:]) if r and r[0] else None

    def find(self, text, nth=1, regex=False, match_case=False, from_start=True):
        if from_start:
            self.body()
            self.run("MoveDocBegin")
        first = None
        for i in range(nth):
            ok = self.action("RepeatFind", {"FindString": text, "Direction": 0, "IgnoreMessage": 1,
                                            "FindRegExp": int(bool(regex)), "MatchCase": int(bool(match_case)),
                                            "ReplaceString": ""})
            sel = self._sel()
            if not ok or sel is None:
                return False
            if first is None:
                first = sel
            elif sel == first:
                return False
        return True

    def find_all(self, text, regex=False, match_case=False, limit=10000):
        self.body()
        self.run("MoveDocBegin")
        seen = set()
        for _ in range(limit):
            ok = self.action("RepeatFind", {"FindString": text, "Direction": 0, "IgnoreMessage": 1,
                                            "FindRegExp": int(bool(regex)), "MatchCase": int(bool(match_case))})
            sel = self._sel()
            if not ok or sel is None or sel in seen:
                return
            seen.add(sel)
            yield sel

    def select_paras(self, a, b=None):
        b = a if b is None else b
        self.body()
        if not self.hwp.SetPos(0, a, 0):
            return False
        self.run("MoveSelParaBegin")
        for _ in range(b - a):
            self.run("MoveSelNextParaBegin")
        self.run("MoveSelParaEnd")
        return True

    def tables(self):
        out, c = [], self.hwp.HeadCtrl
        while c:
            if c.CtrlID == "tbl":
                out.append(c)
            c = c.Next
        return out

    def enter_table(self, n):
        tbls = self.tables()
        if not 1 <= n <= len(tbls):
            raise ValueError(f"표 {n}번이 없습니다(표 {len(tbls)}개)")
        self.body()
        me = self._anchor(tbls[n - 1])
        L, miss = 1, 0
        while miss < 64:
            if self.hwp.SetPos(L, 0, 0) and self.hwp.GetPos()[0] == L:
                miss = 0
                pc = self.hwp.ParentCtrl
                if pc is not None and pc.CtrlID == "tbl" and self._anchor(pc) == me:
                    break
            else:
                miss += 1
            L += 1
        else:
            raise RuntimeError(f"표 {n}번의 셀을 찾지 못했습니다")
        cells, lists = {}, set()
        while self.hwp.SetPos(L, 0, 0) and self.hwp.GetPos()[0] == L:
            pc = self.hwp.ParentCtrl
            anc = self._anchor(pc) if pc is not None else None
            if anc == me:
                m = re.match(r"\(([A-Z]+\d+)\)", self.hwp.KeyIndicator()[-1] or "")
                if m:
                    cells[m.group(1)] = L
                lists.add(L)
            elif not (anc and anc[0] in lists):
                break
            L += 1
        self._cells = cells
        self.hwp.SetPos(cells.get("A1", min(cells.values())), 0, 0)
        return cells

    @staticmethod
    def _anchor(ctrl):
        s = ctrl.GetAnchorPos(0)
        return (s.Item("List"), s.Item("Para"), s.Item("Pos"))

    @staticmethod
    def addr(a):
        m = re.fullmatch(r"([A-Za-z]+)(\d+)", a.strip())
        col = 0
        for ch in m.group(1).upper():
            col = col * 26 + ord(ch) - 64
        return col, int(m.group(2))

    def goto_cell(self, a):
        a = a.upper()
        if a not in self._cells:
            raise ValueError(f"칸 {a}이 없습니다(합친 칸이면 왼쪽 위 주소를 쓰세요). 있는 칸: {', '.join(sorted(self._cells)[:30])}")
        self.hwp.SetPos(self._cells[a], 0, 0)

    def select_cells(self, rng):
        a, _, b = rng.upper().partition(":")
        b = b or a
        self.goto_cell(a)
        self.run("TableCellBlock")
        if b != a:
            (c1, r1), (c2, r2) = self.addr(a), self.addr(b)
            self.run("TableCellBlockExtend")
            for _ in range(max(0, c2 - c1)):
                self.run("TableRightCell")
            for _ in range(max(0, r2 - r1)):
                self.run("TableLowerCell")
        return True

    def goto(self, o):
        if "table" in o and "cell" in o:
            self.enter_table(int(o["table"]))
            self.goto_cell(o["cell"])
            self.run("MoveListEnd")
            return True
        if "after" in o or "before" in o:
            key = "after" if "after" in o else "before"
            if not self.find(o[key], nth=int(o.get("nth", 1))):
                raise ValueError(f"'{o[key]}'을(를) 찾지 못했습니다")
            sel = self._sel()
            self.run("Cancel")
            if key == "before":
                self.hwp.SetPos(sel[0], sel[1], sel[2])
            else:
                self.hwp.SetPos(sel[3], sel[4], sel[5])
            return True
        if "para_end" in o:
            self.body()
            if not self.hwp.SetPos(0, int(o["para_end"]), 0):
                raise ValueError(f"문단 {o['para_end']}이 없습니다")
            self.run("MoveParaEnd")
            return True
        self.body()
        self.run("MoveDocBegin" if o.get("at") == "start" else "MoveDocEnd")
        return True

    def each_target(self, o):
        if "find" in o:
            if "nth" in o:
                if not self.find(o["find"], nth=int(o["nth"]), regex=o.get("regex", False)):
                    raise ValueError(f"'{o['find']}' {o['nth']}번째를 찾지 못했습니다")
                yield "find"
            else:
                n = 0
                for _ in self.find_all(o["find"], regex=o.get("regex", False)):
                    n += 1
                    yield "find"
                if not n:
                    raise ValueError(f"'{o['find']}'을(를) 찾지 못했습니다")
        elif "para" in o:
            p = o["para"]
            a, b = (p, p) if isinstance(p, int) else (p[0], p[-1])
            if not self.select_paras(a, b):
                raise ValueError(f"문단 {p}이 없습니다")
            yield "para"
        elif "table" in o:
            self.enter_table(int(o["table"]))
            self.select_cells(o.get("cells") or o.get("cell") or "A1")
            yield "cells"
        elif o.get("all"):
            self.body()
            self.run("SelectAll")
            yield "all"
        else:
            raise ValueError("대상이 없습니다(find·para·table+cells·all 중 하나)")
        self.run("Cancel")

    def op(self, o):
        name = o["op"].replace("-", "_").replace(".", "_")
        f = getattr(self, "op_" + name, None)
        if f is None:
            raise ValueError("모르는 명령: " + o["op"])
        return f(o)

    def hwp_pid(self):
        if not getattr(self, "_pid", None):
            h = ctypes.c_ulong()
            ctypes.windll.user32.GetWindowThreadProcessId(ctypes.c_void_p(self.hwp.XHwpWindows.Item(0).WindowHandle), ctypes.byref(h))
            self._pid = h.value
        return self._pid

    def snapshot(self):
        n, c = {}, self.hwp.HeadCtrl
        c = c._oleobj_ if c else None
        if c:
            ids, nxt = c.GetIDsOfNames("CtrlID"), c.GetIDsOfNames("Next")
        while c:
            k = c.Invoke(ids, 0, 2, 1)
            if k:
                n[k] = n.get(k, 0) + 1
            c = c.Invoke(nxt, 0, 2, 1)
        return {"pages": self.hwp.PageCount, "chars": len(self.hwp.GetTextFile("UNICODE", "") or ""), "ctrl": n,
                "format": format_census(self.hwp.GetTextFile("HWPML2X", "") or "")}

    @staticmethod
    def changes(a, b):
        ch = {k: b[k] - a[k] for k in ("pages", "chars") if b[k] != a[k]}
        for k in sorted(set(a["ctrl"]) | set(b["ctrl"])):
            d = b["ctrl"].get(k, 0) - a["ctrl"].get(k, 0)
            if d:
                ch[k] = d
        fmt = format_changes(a["format"], b["format"])
        if fmt:
            ch["format"] = fmt
        return ch

    def checked(self, label, fn, expect=None):
        s0 = self.snapshot()
        fn()
        ch = self.changes(s0, self.snapshot())
        if expect:
            check_expect(expect, ch)
        return f"{label}: {say_changes(ch)}"

    def op_action(self, o):
        name = o["name"]
        info = action_info(name)
        if info.get("dialog"):
            use = f" 같은 일은 {info['use']}(으)로 하세요." if info.get("use") else ""
            raise ValueError(f"{name}은(는) 대화상자를 열어 멈추는 액션이라 쓰지 않습니다.{use}")

        def go():
            with DialogWatch(self.hwp_pid(), o.get("timeout", 8)):
                ok = self.action(name, o.get("items"))
            if not ok and not o.get("allow_false"):
                raise RuntimeError(f"액션 {name} 결과가 False")

        def all_targets():
            if any(k in o for k in ("find", "para", "cells", "all")):
                for _ in self.each_target(o):
                    go()
            elif any(k in o for k in ("at", "after", "before", "para_end", "cell")):
                self.goto(o)
                go()
            else:
                go()
        return self.checked("액션 " + name, all_targets, o.get("expect"))

    CHAR_KEYS = ("font", "size", "color", "bold", "italic", "underline", "strike", "shade", "spacing", "ratio",
                 "superscript", "subscript")
    PARA_KEYS = ("align", "left_mm", "right_mm", "indent_mm", "before_pt", "after_pt", "line_spacing",
                 "page_break_before", "keep_with_next", "keep_lines", "widow_orphan", "word_wrap")

    def op_p(self, o):
        self.body()
        self.run("MoveDocEnd")
        if getattr(self, "_used", False) or not self.hwp.IsEmpty:
            self.run("BreakPara")
        self._used = True
        if "style" in o:
            st = self.styles()
            if o["style"] not in st:
                raise ValueError(f"스타일 '{o['style']}'이 없습니다. 있는 스타일: {', '.join(st)}")
            self.action("Style", {"Apply": st[o["style"]]})
        pit = self._para_items({k: o[k] for k in self.PARA_KEYS if k in o})
        pit.setdefault("HeadingType", 0)
        self.action("ParagraphShape", pit)
        base = {k: o[k] for k in self.CHAR_KEYS if k in o}
        for r in o.get("runs") or [{"text": o.get("text", "")}]:
            look = {"bold": False, "italic": False, "underline": False, "superscript": False, "subscript": False}
            look.update(base)
            look.update({k: r[k] for k in self.CHAR_KEYS if k in r})
            self.action("CharShape", self._char_items(look))
            self.text(r.get("text", ""))
        return "문단"

    def op_text(self, o):
        self.goto(o)
        self.text(o["text"])
        return "글 넣음"

    def op_page_hide(self, o):
        if not any(k in o for k in ("after", "before", "para_end", "cell")):
            o = {**o, "at": o.get("at", "start")}
        self.goto(o)
        bits = {"header": 0x01, "footer": 0x02, "master": 0x04, "border": 0x08, "fill": 0x10, "page_number": 0x20}
        mask = sum(v for k, v in bits.items() if o.get(k))
        if not self.action("PageHiding", {"Fields": mask or (0x01 | 0x02 | 0x20)}):
            raise RuntimeError("감추기 실패")
        return "감추기"

    def op_page_break(self, o):
        self.goto(o)
        self.run("BreakSection" if o.get("section") else "BreakPage")
        return "쪽 나눔"

    def op_delete(self, o):
        n = 0
        for _ in self.each_target(o):
            self.run("Delete")
            n += 1
        return f"{n}곳 지움"

    LANGS = ("Hangul", "Latin", "Hanja", "Japanese", "Other", "Symbol", "User")

    def _char_items(self, o):
        it = {}
        if "font" in o:
            for lang in self.LANGS:
                it["FaceName" + lang] = o["font"]
                it["FontType" + lang] = 1
        if "size" in o:
            it["Height"] = int(round(float(o["size"]) * PT))
        if "color" in o:
            it["TextColor"] = color(o["color"])
        for k, item in (("bold", "Bold"), ("italic", "Italic"), ("superscript", "SuperScript"), ("subscript", "SubScript")):
            if k in o:
                it[item] = int(bool(o[k]))
        if "underline" in o:
            it["UnderlineType"] = 1 if o["underline"] else 0
        if "strike" in o:
            it["StrikeOutType"] = 1 if o["strike"] else 0
        if "shade" in o:
            it["ShadeColor"] = 0xFFFFFFFF if not o["shade"] else color(o["shade"])
        for k, item in (("spacing", "Spacing"), ("ratio", "Ratio")):
            if k in o:
                for lang in self.LANGS:
                    it[item + lang] = int(o[k])
        return it

    def op_char(self, o):
        it = self._char_items(o)
        n = 0
        for _ in self.each_target(o):
            if not self.action("CharShape", it):
                raise RuntimeError("글자 모양 적용 실패")
            n += 1
        return f"{n}곳 글자 모양"

    ALIGN = {"justify": "Justify", "left": "Left", "right": "Right", "center": "Center",
             "distribute": "Distribute", "divide": "DistributeSpace"}

    def _para_items(self, o):
        it = {}
        if "align" in o:
            it["AlignType"] = self.hwp.HAlign(self.ALIGN[o["align"]])
        for k, item in (("left_mm", "LeftMargin"), ("right_mm", "RightMargin"), ("indent_mm", "Indentation")):
            if k in o:
                it[item] = mm(o[k]) * 2
        for k, item in (("before_pt", "PrevSpacing"), ("after_pt", "NextSpacing")):
            if k in o:
                it[item] = int(round(float(o[k]) * PT * 2))
        if "line_spacing" in o:
            it["LineSpacingType"] = 0
            it["LineSpacing"] = int(o["line_spacing"])
        for k, item in (("page_break_before", "PagebreakBefore"), ("keep_with_next", "KeepWithNext"),
                        ("keep_lines", "KeepLinesTogether"), ("widow_orphan", "WidowOrphan")):
            if k in o:
                it[item] = int(bool(o[k]))
        if "word_wrap" in o:
            it["BreakNonLatinWord"] = 0 if o["word_wrap"] == "word" else 1
        return it

    def op_para(self, o):
        it = self._para_items(o)
        n = 0
        for _ in self.each_target(o):
            if not self.action("ParagraphShape", it):
                raise RuntimeError("문단 모양 적용 실패")
            n += 1
        return f"{n}곳 문단 모양"

    def styles(self):
        import json
        js = json.loads(self.hwp.GetTextFile("JSON", ""))
        return {v["na"]: v["id"] for v in js["st"].values() if isinstance(v, dict)}

    def op_style(self, o):
        st = self.styles()
        if o["name"] not in st:
            raise ValueError(f"스타일 '{o['name']}'이 없습니다. 있는 스타일: {', '.join(st)}")
        n = 0
        for _ in self.each_target(o):
            self.action("Style", {"Apply": st[o["name"]]})
            n += 1
        return f"{n}곳 스타일 '{o['name']}'"

    def op_list(self, o):
        kind = o.get("type", "bullet")
        n = 0
        for _ in self.each_target(o):
            if kind == "bullet":
                self.run("PutBullet")
            elif kind == "number":
                self.run("PutParaNumber")
            else:
                self.action("ParagraphShape", {"HeadingType": 0})
            n += 1
        return f"{n}곳 목록({kind})"

    def op_table_create(self, o):
        self.goto(o)
        if o.get("at", "end") == "end" and not any(k in o for k in ("after", "before", "para_end", "cell")):
            self.run("BreakPara")
            self.action("ParagraphShape", {"HeadingType": 0, "LeftMargin": 0, "Indentation": 0, "PrevSpacing": 0,
                                           "NextSpacing": 0, "LineSpacingType": 0, "LineSpacing": 100,
                                           "KeepWithNext": int(bool(o.get("keep_with_next"))),
                                           "AlignType": self.hwp.HAlign(self.ALIGN[o.get("table_align", "center")])})
        data = o.get("data") or []
        rows = int(o.get("rows") or len(data) or 2)
        cols = int(o.get("cols") or max((len(r) for r in data), default=2))
        before = {self._anchor(t) for t in self.tables()}
        p = self.hwp.HParameterSet.HTableCreation
        self.hwp.HAction.GetDefault("TableCreate", p.HSet)
        p.Rows, p.Cols, p.WidthType, p.HeightType = rows, cols, 0, 0
        if o.get("col_widths_mm"):
            p.WidthType = 2
            ws = [float(w) for w in o["col_widths_mm"]]
            p.CreateItemArray("ColWidth", cols)
            for i in range(cols):
                p.ColWidth.SetItem(i, mm(ws[i] if i < len(ws) else ws[-1]) - mm(3.6))
            p.TableProperties.Width = sum(mm(w) for w in ws[:cols])
        if not self.hwp.HAction.Execute("TableCreate", p.HSet):
            raise RuntimeError("표 만들기 실패")
        look = {k: o[k] for k in self.CHAR_KEYS if k in o}
        for r in range(rows):
            for c in range(cols):
                v = data[r][c] if r < len(data) and c < len(data[r]) else ""
                if v != "":
                    self.text(v)
                if not (r == rows - 1 and c == cols - 1):
                    self.run("TableRightCell")
        self.body()
        n = next((i for i, t in enumerate(self.tables(), 1) if self._anchor(t) not in before), len(self.tables()))
        last = cell_name(cols - 1, rows - 1)
        if look:
            self.op_char({"table": n, "cells": "A1:" + last, **look})
        if o.get("pad_pt"):
            self.op_para({"table": n, "cells": "A1:" + last, "before_pt": o["pad_pt"], "after_pt": o["pad_pt"],
                          "line_spacing": o.get("cell_line_spacing", 130)})
        if o.get("align"):
            self.op_table_align({"table": n, "cells": "A1:" + last, "h": o["align"], "v": "middle"})
        if o.get("word_wrap"):
            self.op_para({"table": n, "cells": "A1:" + last, "word_wrap": o["word_wrap"]})
        if o.get("header"):
            hrow = "A1:" + cell_name(cols - 1, 0)
            self.op_table_fill({"table": n, "cells": hrow, "color": o.get("header_fill", "#D9D9D9")})
            self.op_char({"table": n, "cells": hrow, "bold": True})
            self.op_table_align({"table": n, "cells": hrow, "h": "center", "v": "middle"})
        if o.get("border"):
            self.op_table_border({"table": n, "cells": "A1:" + last, **dict(o["border"])})
        self.body()
        return f"표 {n}번 {rows}×{cols}"

    def _cell_op(self, o, action, items=None):
        self.enter_table(int(o["table"]))
        self.goto_cell(o.get("cell") or o.get("cells", "A1").split(":")[0])
        if not self.action(action, items or {}):
            raise RuntimeError(action + " 실패")

    def op_table_insert_row(self, o):
        self._cell_op(o, "TableInsertUpperRow" if o.get("where") == "above" else "TableInsertLowerRow", {"Count": int(o.get("count", 1))})
        return "줄 넣음"

    def op_table_insert_col(self, o):
        self._cell_op(o, "TableInsertLeftColumn" if o.get("where") == "left" else "TableInsertRightColumn", {"Count": int(o.get("count", 1))})
        return "칸 넣음"

    def op_table_delete_row(self, o):
        self._cell_op(o, "TableDeleteRow")
        return "줄 지움"

    def op_table_delete_col(self, o):
        self._cell_op(o, "TableDeleteColumn")
        return "칸 지움"

    def op_table_split(self, o):
        self._cell_op(o, "TableSplitCell", {"Rows": int(o.get("rows", 1)), "Cols": int(o.get("cols", 2))})
        return "칸 나눔"

    def _block(self, o, fn):
        self.enter_table(int(o["table"]))
        self.select_cells(o["cells"])
        try:
            return fn()
        finally:
            self.run("Cancel")

    def op_table_merge(self, o):
        if not self._block(o, lambda: self.run("TableMergeCell")):
            raise RuntimeError("칸 합치기 실패")
        return "칸 합침 " + o["cells"]

    def op_table_fill(self, o):
        h = self.hwp
        if o.get("color"):
            fa = {"type": h.BrushType("NullBrush|WinBrush"), "WinBrushFaceColor": color(o["color"]),
                  "WinBrushHatchColor": color("#999999"), "WinBrushFaceStyle": h.HatchStyle("None"), "WindowsBrush": 1}
        else:
            fa = {"type": h.BrushType("NullBrush"), "WindowsBrush": 0}
        if not self._block(o, lambda: self.action("CellFill", {"FillAttr": fa})):
            raise RuntimeError("칸 배경 실패")
        return "칸 배경 " + o["cells"]

    LINES = {"solid": "Solid", "dash": "Dash", "dot": "Dot", "double": "DoubleSlim", "none": "None"}

    def op_table_border(self, o):
        h = self.hwp
        line = h.HwpLineType(self.LINES.get(o.get("line", "solid"), "Solid"))
        width = h.HwpLineWidth(o.get("width", "0.12mm"))
        col = color(o.get("color", "#000000"))
        sides = o.get("sides", "all")
        outer = {"left": ("BorderTypeLeft", "BorderWidthLeft", "BorderCorlorLeft"),
                 "right": ("BorderTypeRight", "BorderWidthRight", "BorderColorRight"),
                 "top": ("BorderTypeTop", "BorderWidthTop", "BorderColorTop"),
                 "bottom": ("BorderTypeBottom", "BorderWidthBottom", "BorderColorBottom")}
        inner = {"horz": ("TypeHorz", "WidthHorz", "ColorHorz"), "vert": ("TypeVert", "WidthVert", "ColorVert")}
        pick = {"all": list(outer) + list(inner), "outside": list(outer), "inside": list(inner)}.get(sides) or sides.split(",")
        it = {}
        for s in pick:
            t, w, c = {**outer, **inner}[s.strip()]
            it[t], it[w], it[c] = line, width, col
        if not self._block(o, lambda: self.action("CellBorder", it)):
            raise RuntimeError("테두리 실패")
        return "테두리 " + o["cells"]

    def op_table_cell_text(self, o):
        self.enter_table(int(o["table"]))
        self.goto_cell(o["cell"])
        self.run("MoveListBegin", "MoveSelListEnd")
        if o["text"] == "":
            self.run("Delete")
        else:
            self.text(o["text"])
        self.body()
        return "칸 글 " + o["cell"]

    def op_table_align(self, o):
        hv = {"left": "Left", "center": "Center", "right": "Right"}[o.get("h", "center")]
        vv = {"top": "Top", "middle": "Center", "bottom": "Bottom"}[o.get("v", "middle")]
        if not self._block(o, lambda: self.run(f"TableCellAlign{hv}{vv}")):
            raise RuntimeError("칸 정렬 실패")
        return "칸 정렬 " + o["cells"]

    def op_image(self, o):
        path = os.path.abspath(o["path"])
        if not os.path.exists(path):
            raise ValueError("그림 파일이 없습니다: " + path)
        w, hgt = o.get("width_mm"), o.get("height_mm")
        if w or hgt:
            from PIL import Image
            with Image.open(path) as im:
                ratio = im.height / im.width
            w = float(w) if w else float(hgt) / ratio
            hgt = float(hgt) if hgt else w * ratio
            size = (1, int(round(w)), int(round(hgt)))
        else:
            size = (0, 0, 0)
        self.goto(o)
        if self.hwp.InsertPicture(path, True, size[0], False, False, 0, size[1], size[2]) is None:
            raise RuntimeError("그림 넣기 실패")
        self.body()
        return "그림 넣음"

    def _headfoot(self, o, kind):
        self.body()
        self.run("MoveDocBegin")
        page = self.hwp.PageType({"both": "Both", "even": "Even", "odd": "Odd"}[o.get("page", "both")])
        if not self.action("HeaderFooter", {"HeaderFooterCtrlType": kind, "Type": page}):
            raise RuntimeError("머리말/꼬리말 실패")
        self.run("MoveListBegin", "MoveSelListEnd")
        self.text(o.get("text", ""))
        if "align" in o:
            self.run("MoveSelListBegin")
            self.action("ParagraphShape", {"AlignType": self.hwp.HAlign(self.ALIGN[o["align"]])})
        self.body()

    def op_header(self, o):
        self._headfoot(o, 0)
        return "머리말"

    def op_footer(self, o):
        self._headfoot(o, 1)
        return "꼬리말"

    POS = {"none": "None", "top-left": "TopLeft", "top-center": "TopCenter", "top-right": "TopRight",
           "bottom-left": "BottomLeft", "bottom-center": "BottomCenter", "bottom-right": "BottomRight",
           "outside-top": "OutsideTop", "outside-bottom": "OutsideBottom", "inside-top": "InsideTop", "inside-bottom": "InsideBottom"}
    NUMFMT = {"digit": "Digit", "circle": "CircledDigit", "roman": "RomanCapital", "roman-small": "RomanSmall",
              "latin": "LatinCapital", "latin-small": "LatinSmall", "hangul": "HangulSyllable", "hanja": "HanjaDigit"}

    def op_page_number(self, o):
        self.body()
        it = {"DrawPos": self.hwp.PageNumPosition(self.POS[o.get("pos", "bottom-center")]),
              "NumberFormat": self.hwp.NumberFormat(self.NUMFMT[o.get("format", "digit")]),
              "SideChar": ord(o["side"]) if o.get("side") else 0}
        if not self.action("PageNumPos", it):
            raise RuntimeError("쪽 번호 실패")
        return "쪽 번호 " + o.get("pos", "bottom-center")

    PAPER = {"A4": (210, 297), "A3": (297, 420), "A5": (148, 210), "B4": (257, 364), "B5": (182, 257),
             "LETTER": (215.9, 279.4), "LEGAL": (215.9, 355.6)}

    def op_page(self, o):
        pd = {}
        if "paper" in o:
            w, hh = self.PAPER[o["paper"].upper()]
            pd["PaperWidth"], pd["PaperHeight"] = mm(w), mm(hh)
        if "width_mm" in o:
            pd["PaperWidth"] = mm(o["width_mm"])
        if "height_mm" in o:
            pd["PaperHeight"] = mm(o["height_mm"])
        if "landscape" in o:
            pd["Landscape"] = int(bool(o["landscape"]))
        for k, item in (("left", "LeftMargin"), ("right", "RightMargin"), ("top", "TopMargin"), ("bottom", "BottomMargin"),
                        ("header", "HeaderLen"), ("footer", "FooterLen"), ("gutter", "GutterLen")):
            if k in o.get("margins_mm", {}):
                pd[item] = mm(o["margins_mm"][k])
        self.body()
        if not self.action("PageSetup", {"PageDef": pd}):
            raise RuntimeError("쪽 설정 실패")
        return "쪽 설정"

    def op_field(self, o):
        self.goto(o)
        if not self.hwp.CreateField(o.get("help", o["name"]), o.get("memo", ""), o["name"]):
            raise RuntimeError("누름틀 만들기 실패")
        if o.get("text"):
            self.hwp.PutFieldText(o["name"], o["text"])
        return "누름틀 " + o["name"]

    def op_fill(self, o):
        have = set(self.hwp.GetFieldList(0, 0).split("\x02")) - {""}
        miss = [k for k in o["fields"] if k not in have]
        if miss:
            raise ValueError(f"없는 누름틀: {miss}. 있는 누름틀: {sorted(have)}")
        for k, v in o["fields"].items():
            self.hwp.PutFieldText(k, str(v))
        return f"누름틀 {len(o['fields'])}개 채움"

    def _note(self, o, action):
        self.goto(o)
        if not self.run(action):
            raise RuntimeError(action + " 실패")
        self.text(o["text"])
        self.body()

    def op_footnote(self, o):
        return self.checked("각주", lambda: self._note(o, "InsertFootnote"), {"ctrl": "fn", "delta": 1})

    def op_endnote(self, o):
        return self.checked("미주", lambda: self._note(o, "InsertEndnote"), {"ctrl": "en", "delta": 1})

    def select_target(self, o):
        if "find" in o:
            if not self.find(o["find"], nth=int(o.get("nth", 1)), regex=o.get("regex", False)):
                raise ValueError(f"'{o['find']}'을(를) 찾지 못했습니다")
        elif "para" in o:
            p = o["para"]
            if not self.select_paras(*((p, p) if isinstance(p, int) else (p[0], p[-1]))):
                raise ValueError(f"문단 {p}이 없습니다")
        else:
            raise ValueError("대상이 없습니다(find 또는 para)")

    def op_memo(self, o):
        def go():
            self.select_target(o)
            if not self.run("InsertFieldMemo"):
                raise RuntimeError("메모 넣기 실패")
            self.text(o["text"])
            self.body()
        return self.checked("메모", go, {"ctrl": "%%me", "delta": 1})

    def op_bookmark(self, o):
        def go():
            if "find" in o or "para" in o:
                self.select_target(o)
            else:
                self.goto(o)
            if not self.action("Bookmark", {"name": o["name"], "Command": 0}):
                raise RuntimeError("책갈피 넣기 실패")
            self.body()
        if o["name"] in self.bookmarks():
            raise ValueError(f"책갈피 '{o['name']}'이(가) 이미 있습니다")
        s0 = self.snapshot()
        go()
        ch = self.changes(s0, self.snapshot())
        if ch.get("bokm", 0) + ch.get("%bmk", 0) < 1:
            raise RuntimeError(f"책갈피 '{o['name']}'이(가) 들어가지 않았습니다")
        return f"책갈피 {o['name']}: {say_changes(ch)}"

    def bookmarks(self):
        x = self.hwp.GetTextFile("HWPML2X", "") or ""
        names = []
        for tag in re.findall(r"<[^>]+>", x):
            if "bookmark" in tag.lower():
                m = re.search(r'(?:^|[ <])Name="([^"]*)"', tag)
                if m and m.group(1) not in names:
                    names.append(m.group(1))
        return names

    def op_bookmark_list(self, o):
        names = self.bookmarks()
        return f"책갈피 {len(names)}개: " + (", ".join(names) or "없음")

    def op_ruby(self, o):
        def go():
            self.select_target(o)
            base = (self.hwp.GetTextFile("UNICODE", "saveblock:true") or "").rstrip("\r\n")
            if not self.action("DutmalChars", {"ResultText": base, "SubText": o["text"], "PosType": 1 if o.get("below") else 0}):
                raise RuntimeError("덧말 넣기 실패")
            self.body()
        return self.checked("덧말", go, {"ctrl": "tdut", "delta": 1})

    def op_track_changes(self, o):
        do = o.get("do") or ("on" if o.get("on") is True else "off" if o.get("on") is False or o.get("off") is True else "state")
        state = lambda: "켜짐" if self.hwp.IsTrackChange else "꺼짐"
        if do in ("accept_all", "reject_all"):
            name = "TrackChangeApplyAll" if do == "accept_all" else "TrackChangeCancelAll"
            self.body()
            msg = self.checked("변경 내용 " + ("모두 받기" if do == "accept_all" else "모두 버리기"), lambda: self.run(name))
            return f"{msg} · 기록 {state()}"
        if do in ("on", "off"):
            want = do == "on"
            if want == bool(self.hwp.IsTrackChange):
                return f"변경 내용 기록 이미 {state()}"
            self.hwp.IsTrackChange = int(want)
            if want != bool(self.hwp.IsTrackChange):
                raise RuntimeError(f"변경 내용 기록을 {'켜지' if want else '끄지'} 못했습니다(한컴이 IsTrackChange 값을 받지 않음)")
            return f"변경 내용 기록 {state()}"
        return "변경 내용 기록 " + state()

    def _pictures(self):
        out, c = [], self.hwp.HeadCtrl
        while c:
            if c.CtrlID == "gso":
                out.append(c)
            c = c.Next
        return out

    def op_caption(self, o):
        def go():
            if "table" in o:
                self.enter_table(int(o["table"]))
                if not self.run("TableCaption"):
                    raise RuntimeError("표 캡션 넣기 실패")
            else:
                pics = self._pictures()
                if "after" in o:
                    self.goto({"after": o["after"], "nth": o.get("nth", 1)})
                    here = self.pos()
                    pics = [c for c in pics if self._anchor(c) >= here]
                    pic = pics[0] if pics else None
                else:
                    n = int(o.get("image", 1))
                    pic = pics[n - 1] if 1 <= n <= len(pics) else None
                if pic is None:
                    raise ValueError(f"캡션을 달 그림이 없습니다(그림 {len(self._pictures())}개)")
                self.body()
                self.hwp.SetPosBySet(pic.GetAnchorPos(0))
                self.hwp.FindCtrl()
                if not self.run("ShapeObjAttachCaption"):
                    raise RuntimeError("그림 캡션 넣기 실패")
            self.run("MoveListEnd")
            self.text(o["text"])
            self.body()
        return self.checked("캡션", go, {"ctrl": "atno", "delta": 1})

    def headings(self, levels):
        names = {v: k for k, v in self.styles().items()}
        st, ps = self.hwp.HParameterSet.HStyle, self.hwp.HParameterSet.HParaShape
        out, i = [], 0
        self.body()
        while self.hwp.SetPos(0, i, 0) and self.hwp.GetPos()[1] == i:
            self.hwp.HAction.GetDefault("Style", st.HSet)
            m = re.fullmatch(r"개요 (\d+)", names.get(st.Apply, ""))
            lvl = int(m.group(1)) if m else None
            if lvl is None:
                self.hwp.HAction.GetDefault("ParagraphShape", ps.HSet)
                if ps.HeadingType == 1:
                    lvl = ps.Level + 1
            if lvl and lvl <= levels:
                page = self.hwp.KeyIndicator()[3]
                self.select_paras(i)
                title = ((self.hwp.GetTextFile("UNICODE", "saveblock:true") or "").strip().splitlines() or [""])[0].strip()
                self.run("Cancel")
                if title:
                    out.append((i, lvl, title, page))
            i += 1
        return out

    def op_toc(self, o):
        if o.get("field"):
            raise ValueError("한컴 차례 필드는 만들 수 없습니다: 이 한컴(2024)의 MakeContents는 개요·그림 차례에서 서버 예외로 멈추고 스타일 차례는 빈 차례를 만듭니다. field 없이 쓰면 제목과 쪽 번호를 직접 넣은 차례를 만듭니다")
        levels = int(o.get("levels", 3))
        heads = self.headings(levels)
        if not heads:
            raise ValueError(f"차례에 넣을 제목이 없습니다(개요 1~{levels} 스타일이나 개요 수준 문단)")
        st = self.styles()
        title = o.get("title", "차례")

        def line_style(name):
            if name in st:
                self.action("Style", {"Apply": st[name]})

        def go():
            place = o if any(k in o for k in ("at", "after", "before", "para_end")) else {"at": "start"}
            self.goto(place)
            self.run("BreakPara", "MoveLeft")
            first = self.pos()[1]
            line_style("차례 제목")
            self.text(title)
            for _, lvl, t, page in heads:
                self.run("BreakPara")
                line_style(f"차례 {lvl}")
                self.text(f"{t}\t{page}")
            fixed = self.headings(levels)
            fixed = [h for h in fixed if not first <= h[0] <= first + len(heads)]
            for k, (h, f) in enumerate(zip(heads, fixed)):
                if f[3] != h[3]:
                    self.select_paras(first + 1 + k)
                    self.action("InsertText", {"Text": f"{h[2]}\t{f[3]}"})
            self.body()
        msg = self.checked("차례", go, {"chars": "+"})
        return f"{msg} · 제목 {len(heads)}개 · 직접 만든 차례(한컴 차례 필드 아님)"

    def op_replace(self, o):
        find, to = o["find"], o.get("to", "")
        scope, regex, mc = o.get("scope"), bool(o.get("regex")), bool(o.get("match_case"))
        total = sum(1 for _ in self.find_all(find, regex=regex, match_case=mc))
        if not scope and not regex:
            self.body()
            self.action("AllReplace", {"FindString": find, "ReplaceString": to, "IgnoreMessage": 1,
                                       "MatchCase": int(mc), "Direction": self.hwp.FindDir("AllDoc")})
            left = 0 if find in to else sum(1 for _ in self.find_all(find, match_case=mc))
            return f"{total - left}곳 바꿈(남은 {left})"
        inside = lambda sel: True
        if scope and "table" in scope:
            lists = set(self.enter_table(int(scope["table"])).values())
            inside = lambda sel: sel[0] in lists
        elif scope and "para" in scope:
            p = scope["para"]
            a, b = (p, p) if isinstance(p, int) else (p[0], p[-1])
            inside = lambda sel: sel[0] == 0 and a <= sel[1] <= b
        elif scope and ("after" in scope or "before" in scope):
            lo = hi = None
            if "after" in scope:
                if not self.find(scope["after"]):
                    raise ValueError(f"범위 시작 '{scope['after']}'을 찾지 못했습니다")
                s = self._sel(); lo = (s[4], s[5])
            if "before" in scope:
                if not self.find(scope["before"]):
                    raise ValueError(f"범위 끝 '{scope['before']}'을 찾지 못했습니다")
                s = self._sel(); hi = (s[1], s[2])
            inside = lambda sel: sel[0] == 0 and (lo is None or (sel[1], sel[2]) >= lo) and (hi is None or (sel[1], sel[2]) <= hi)
        self.body()
        self.run("MoveDocBegin")
        rx = re.compile(find) if regex else None
        n = 0
        for _ in range(total):
            if not self.action("RepeatFind", {"FindString": find, "Direction": 0, "IgnoreMessage": 1,
                                              "FindRegExp": int(regex), "MatchCase": int(mc)}):
                break
            sel = self._sel()
            if sel is None or not inside(sel):
                continue
            new = rx.sub(to, self.hwp.GetTextFile("UNICODE", "saveblock:true").rstrip("\r\n")) if rx else to
            if new:
                self.action("InsertText", {"Text": new})
            else:
                self.run("Delete")
            n += 1
        return f"{n}곳 바꿈(전체 {total}곳 중 범위 안)"

    def op_merge(self, o):
        path = os.path.abspath(o["file"])
        if not os.path.exists(path):
            raise ValueError("합칠 파일이 없습니다: " + path)
        self.body()
        self.run("MoveDocEnd")
        self.run({"section": "BreakSection"}.get(o.get("break", "page"), "BreakPara"))
        if not self.action("InsertFile", {"filename": path, "KeepSection": 1, "KeepCharshape": 1, "KeepParashape": 1, "KeepStyle": 1}):
            raise RuntimeError("문서 합치기 실패")
        return "합침 " + os.path.basename(path)
