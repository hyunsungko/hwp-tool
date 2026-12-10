import argparse
import contextlib
import ctypes
import io
import json
import os
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
VERSION = "hwpa-bridge 1"
ERROR_PIPE_CONNECTED = 535
ERROR_BROKEN_PIPE = 109
ERROR_NO_DATA = 232
START_TRIES = 4
START_WAIT = 20


def user_sid():
    import win32api
    import win32con
    import win32security
    tok = win32security.OpenProcessToken(win32api.GetCurrentProcess(), win32con.TOKEN_QUERY)
    return win32security.GetTokenInformation(tok, win32security.TokenUser)[0]


def fnv64(s):
    h = 0xcbf29ce484222325
    for b in s.encode("utf-8"):
        h = ((h ^ b) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


def pipe_name():
    import win32security
    return r"\\.\pipe\hwpa-" + fnv64(win32security.ConvertSidToStringSid(user_sid()))


def state_dir():
    d = os.path.join(os.environ.get("LOCALAPPDATA") or HERE, "hwpa")
    os.makedirs(d, exist_ok=True)
    return d


def spawn(idle):
    import win32file
    import win32pipe
    import hwp_hidden as H
    name = pipe_name()
    try:
        win32pipe.WaitNamedPipe(name, 1)
        print(json.dumps({"ok": True, "already": True}))
        return 0
    except Exception:
        pass
    hdesk = H.user32.CreateDesktopW(H.DESK, None, None, 0, 0x10000000, None)
    if not hdesk:
        print(json.dumps({"ok": False, "error": "숨긴 데스크톱을 만들지 못함"}))
        return 1
    si = H.STARTUPINFO()
    si.cb = ctypes.sizeof(si)
    si.lpDesktop = H.DESK
    si.dwFlags = 0x1
    si.wShowWindow = 0
    pi = H.PROCESS_INFORMATION()
    argv = [sys.executable, os.path.abspath(__file__), "--serve", "--idle", str(idle)]
    ok = False
    for flags in (0x08000000 | 0x00000200 | 0x01000000, 0x08000000 | 0x00000200):
        cmd = ctypes.create_unicode_buffer(subprocess.list2cmdline(argv))
        ok = H.kernel32.CreateProcessW(None, cmd, None, None, False, flags, None, HERE, ctypes.byref(si), ctypes.byref(pi))
        if ok:
            break
    if not ok:
        H.user32.CloseDesktop(hdesk)
        print(json.dumps({"ok": False, "error": f"서버를 띄우지 못함({ctypes.get_last_error()})"}))
        return 1
    up = False
    t = time.time()
    while time.time() - t < 30:
        if H.kernel32.WaitForSingleObject(pi.hProcess, 0) == 0:
            break
        try:
            win32pipe.WaitNamedPipe(name, 200)
            up = True
            break
        except Exception:
            time.sleep(0.05)
    H.kernel32.CloseHandle(pi.hThread)
    H.kernel32.CloseHandle(pi.hProcess)
    H.user32.CloseDesktop(hdesk)
    print(json.dumps({"ok": up, "pid": pi.dwProcessId, "pipe": name}))
    return 0 if up else 1


def absolute(p, what):
    if not isinstance(p, str) or not p or not os.path.isabs(p) or not os.path.splitdrive(p)[0]:
        raise ValueError(f"{what}는 절대 경로여야 합니다: {p!r}")
    return os.path.normpath(p)


def different(src, dst):
    import hwp_tool
    if hwp_tool.same_file(src, dst):
        raise ValueError("결과 파일이 원본과 같습니다. 다른 이름으로 저장하세요")


class Bridge:

    def __init__(self):
        import hwp_com
        self.com = hwp_com
        self.started = []
        self.last_error = None
        original = hwp_com._start

        def start():
            for i in range(START_TRIES):
                try:
                    hwp, pid = original()
                    self.started.append(pid)
                    return hwp, pid
                except Exception as e:
                    self.last_error = str(e)
                    if i == START_TRIES - 1:
                        raise
                    time.sleep(START_WAIT)
        hwp_com._start = start

    def hancom_pid(self):
        s = self.com._SHARED
        return s[1] if s else None

    def alive(self):
        s = self.com._SHARED
        if s is None:
            return True
        try:
            s[0].XHwpWindows.Count
            return True
        except Exception:
            return False

    def drop(self):
        s = self.com._SHARED
        self.com._SHARED = None
        if s and s[1] in self.com._hwp_pids():
            subprocess.run(["taskkill", "/PID", str(s[1]), "/F"], capture_output=True, creationflags=0x08000000)

    def quit(self):
        self.com.close_shared()

    def op_ping(self, r):
        import hwp_hidden
        return {"version": VERSION, "pid": os.getpid(), "hidden": hwp_hidden.on_hidden(), "started": list(self.started)}

    op_version = op_ping

    def op_layout(self, r):
        import hwp_tool
        src, dst = absolute(r.get("src"), "src"), absolute(r.get("dst"), "dst")
        different(src, dst)
        hwp_tool.polish_layout(src, dst, seed=False)
        return {"dst": dst}

    def op_relayout(self, r):
        import hwp_typeset as ts
        src, dst = absolute(r.get("src"), "src"), absolute(r.get("dst"), "dst")
        different(src, dst)
        with self.com.Session() as hwp:
            pages = ts.relayout(hwp, src, dst)
        return {"dst": dst, "pages": pages}

    def op_relayout_in_place(self, r):
        import hwp_tool
        src = absolute(r.get("src"), "src")
        hwp_tool.relayout_in_place(src, seed=bool(r.get("seed")))
        return {"dst": src}

    def op_check_report(self, r):
        import hwp_tool
        out = absolute(r.get("dst"), "dst")
        src = absolute(r.get("src"), "src") if r.get("src") else None
        folder = absolute(r.get("folder"), "folder")
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            hwp_tool.check_report(src, out, folder)
        return {"out": buf.getvalue()}

    def op_qa_images(self, r):
        import hwp_qa
        src, folder = absolute(r.get("src"), "src"), absolute(r.get("dst"), "dst")
        files = hwp_qa._images(src, folder, None, int(r["pages"]), int(r.get("dpi", 70)))
        return {"files": files, "pages": len(files)}

    def op_inspect(self, r):
        import hwp_qa
        src = absolute(r.get("src"), "src")
        folder = r.get("folder")
        rep = hwp_qa.inspect(src, absolute(folder, "folder") if folder else None, strict=bool(r.get("strict", True)),
                             images=bool(r.get("images", True)))
        return {"rep": rep}

    def op_page_images(self, r):
        import hwp_check
        src, folder = absolute(r.get("src"), "src"), absolute(r.get("dst"), "dst")
        pages = set(r["pages"]) if r.get("pages") else None
        files = hwp_check.render(src, folder, int(r.get("dpi", 80)), pages, r.get("prefix"))
        return {"files": files, "pages": len(files)}

    def op_page_count(self, r):
        import hwp_check
        src = absolute(r.get("src"), "src")
        with self.com.Session() as hwp:
            hwp_check._open(hwp, src)
            return {"pages": hwp.PageCount}

    def op_pdf(self, r):
        import hwp_check
        src, dst = absolute(r.get("src"), "src"), absolute(r.get("dst"), "dst")
        different(src, dst)
        return {"pages": hwp_check.to_pdf(src, dst), "dst": dst}

    def op_ops(self, r):
        import hwp_tool
        src = r.get("src")
        src = "new" if src == "new" else absolute(src, "src")
        dst = absolute(r.get("dst"), "dst")
        if src != "new":
            different(src, dst)
        ops = r.get("ops")
        if not isinstance(ops, list) or not ops:
            raise ValueError("ops는 비어 있지 않은 목록이어야 합니다")
        a = argparse.Namespace(file=src, output=dst, ops=None, op=[json.dumps(o, ensure_ascii=False) for o in ops],
                               engine="com", keep_going=bool(r.get("keep_going")), check=None, no_check=True, layout="auto")
        hwp_tool.cmd_edit(a)
        return {"dst": dst}

    def op_page_text(self, r):
        import hwp_tool
        src = absolute(r.get("src"), "src")
        pages = hwp_tool.page_texts(src)
        if pages is None:
            raise RuntimeError("PDF로 내보내지 못해 쪽 글을 얻지 못함")
        n = r.get("page")
        if n is None:
            return {"pages": len(pages), "text": ["\n".join(p) for p in pages]}
        if not 1 <= int(n) <= len(pages):
            raise ValueError(f"쪽 번호 {n}가 범위 밖(1~{len(pages)})")
        return {"pages": len(pages), "text": "\n".join(pages[int(n) - 1])}

    def op_convert(self, r):
        import hwp_tool
        src, dst = absolute(r.get("src"), "src"), absolute(r.get("dst"), "dst")
        a = argparse.Namespace(file=src, output=dst, engine="com", single_file=bool(r.get("single_file")), plus=bool(r.get("plus")))
        hwp_tool.cmd_convert(a)
        return {"dst": dst}

    def op_cli(self, r):
        import hwp_tool
        argv = r.get("argv")
        if not isinstance(argv, list) or not all(isinstance(x, str) for x in argv):
            raise ValueError("argv는 글 목록이어야 합니다")
        cwd = absolute(r.get("cwd"), "cwd")
        out = io.TextIOWrapper(io.BytesIO(), encoding="utf-8", errors="backslashreplace", write_through=True)
        err = io.TextIOWrapper(io.BytesIO(), encoding="utf-8", errors="backslashreplace", write_through=True)
        saved = (sys.argv, sys.stdout, sys.stderr, os.getcwd(), os.environ.get("HWP_TIMING"))
        code = 0
        try:
            os.chdir(cwd)
            sys.argv = [os.path.join(HERE, "hwp_tool.py")] + argv
            sys.stdout, sys.stderr = out, err
            try:
                hwp_tool.main()
            except SystemExit as e:
                if e.code is None:
                    code = 0
                elif isinstance(e.code, int):
                    code = e.code
                else:
                    print(e.code, file=sys.stderr)
                    code = 1
            sys.stdout.flush()
            sys.stderr.flush()
        finally:
            sys.argv, sys.stdout, sys.stderr = saved[0], saved[1], saved[2]
            os.chdir(saved[3])
            if saved[4] is None:
                os.environ.pop("HWP_TIMING", None)
            else:
                os.environ["HWP_TIMING"] = saved[4]
        return {"code": code, "out": out.buffer.getvalue().decode("utf-8", "replace"),
                "err": err.buffer.getvalue().decode("utf-8", "replace")}

    def handle(self, r):
        t = time.perf_counter()
        out = {"id": r.get("id") if isinstance(r, dict) else None}
        fn = getattr(self, "op_" + str(r.get("op")), None) if isinstance(r, dict) else None
        if fn is None:
            out.update(ok=False, error=f"모르는 op: {r.get('op') if isinstance(r, dict) else r!r}")
            return out
        buf = io.StringIO()
        try:
            with contextlib.redirect_stderr(buf), contextlib.redirect_stdout(buf):
                res = fn(r)
            out.update(ok=True, **res)
        except SystemExit as e:
            out.update(ok=False, error=str(e.code) if e.code not in (None, 0) else "명령이 멈춤")
        except Exception as e:
            out.update(ok=False, error=f"{type(e).__name__}: {e}")
        if not out["ok"] and not self.alive():
            dead = self.hancom_pid()
            self.drop()
            out["error"] += f" (한컴 pid {dead}이 죽어 다음 요청에서 새로 켭니다)"
        out["lines"] = [l for l in buf.getvalue().splitlines() if l.strip()]
        out["hancom_pid"] = self.hancom_pid()
        out["ms"] = round((time.perf_counter() - t) * 1000)
        return out


def serve(idle):
    import win32file
    import win32pipe
    import win32security
    import ntsecuritycon
    import hwp_hidden
    log = open(os.path.join(state_dir(), "bridge.log"), "a", encoding="utf-8", buffering=1)
    sys.stdout = sys.stderr = log
    if not hwp_hidden.on_hidden():
        print("숨긴 데스크톱이 아니라 멈춤: --spawn으로 띄우세요", flush=True)
        return 2
    name = pipe_name()
    dacl = win32security.ACL()
    dacl.AddAccessAllowedAce(win32security.ACL_REVISION, ntsecuritycon.FILE_ALL_ACCESS, user_sid())
    sd = win32security.SECURITY_DESCRIPTOR()
    sd.SetSecurityDescriptorDacl(1, dacl, 0)
    sa = win32security.SECURITY_ATTRIBUTES()
    sa.SECURITY_DESCRIPTOR = sd
    try:
        h = win32pipe.CreateNamedPipe(name, win32pipe.PIPE_ACCESS_DUPLEX | 0x00080000,
                                      win32pipe.PIPE_TYPE_BYTE | win32pipe.PIPE_READMODE_BYTE | win32pipe.PIPE_WAIT | 0x8,
                                      1, 1 << 16, 1 << 16, 0, sa)
    except Exception as e:
        print(f"{time.ctime()} 파이프를 만들지 못함(이미 서버가 있음?): {e}", flush=True)
        return 1
    print(f"{time.ctime()} 시작 pid={os.getpid()} pipe={name} idle={idle}", flush=True)
    bridge = Bridge()
    state = {"last": time.time(), "connected": False, "stop": False}

    def watchdog():
        while not state["stop"]:
            time.sleep(1)
            if not state["connected"] and time.time() - state["last"] > idle:
                state["stop"] = True
                try:
                    win32file.CloseHandle(win32file.CreateFile(name, win32file.GENERIC_READ | win32file.GENERIC_WRITE, 0, None,
                                                               win32file.OPEN_EXISTING, 0, None))
                except Exception:
                    pass
    threading.Thread(target=watchdog, daemon=True).start()
    while not state["stop"]:
        try:
            win32pipe.ConnectNamedPipe(h, None)
        except Exception as e:
            if getattr(e, "winerror", None) != ERROR_PIPE_CONNECTED:
                print(f"{time.ctime()} 연결 실패: {e}", flush=True)
                time.sleep(0.2)
                continue
        state["connected"] = True
        pending = b""
        try:
            while not state["stop"]:
                try:
                    _, data = win32file.ReadFile(h, 1 << 16)
                except Exception as e:
                    if getattr(e, "winerror", None) in (ERROR_BROKEN_PIPE, ERROR_NO_DATA):
                        break
                    if getattr(e, "winerror", None) == 234:
                        pending += e.args[-1] if isinstance(e.args[-1], bytes) else b""
                        continue
                    raise
                pending += data
                while b"\n" in pending:
                    line, pending = pending.split(b"\n", 1)
                    if not line.strip():
                        continue
                    state["last"] = time.time()
                    try:
                        req = json.loads(line.decode("utf-8"))
                    except Exception as e:
                        req, resp = None, {"id": None, "ok": False, "error": f"JSON이 아님: {e}"}
                    if req is not None:
                        if isinstance(req, dict) and req.get("op") == "shutdown":
                            resp = {"id": req.get("id"), "ok": True, "hancom_pid": bridge.hancom_pid()}
                            state["stop"] = True
                        else:
                            resp = bridge.handle(req)
                            print(f"{time.ctime()} {req.get('op') if isinstance(req, dict) else '?'} ok={resp['ok']} "
                                  f"{resp['ms']}ms hancom={resp['hancom_pid']}", flush=True)
                    win32file.WriteFile(h, (json.dumps(resp, ensure_ascii=False) + "\n").encode("utf-8"))
                    state["last"] = time.time()
        except Exception as e:
            print(f"{time.ctime()} 연결 중 오류: {e}", flush=True)
        finally:
            state["connected"] = False
            state["last"] = time.time()
            try:
                win32file.FlushFileBuffers(h)
            except Exception:
                pass
            try:
                win32pipe.DisconnectNamedPipe(h)
            except Exception:
                pass
    bridge.quit()
    win32file.CloseHandle(h)
    print(f"{time.ctime()} 끝 pid={os.getpid()} 켠 한컴={bridge.started}", flush=True)
    return 0


def main():
    ap = argparse.ArgumentParser()
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument("--serve", action="store_true")
    g.add_argument("--spawn", action="store_true")
    g.add_argument("--pipe-name", action="store_true")
    ap.add_argument("--idle", type=float, default=120)
    a = ap.parse_args()
    if a.pipe_name:
        print(pipe_name())
        return 0
    if a.spawn:
        return spawn(a.idle)
    return serve(a.idle)


if __name__ == "__main__":
    sys.exit(main())
