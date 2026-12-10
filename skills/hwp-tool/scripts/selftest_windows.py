import json
import os
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import hwp_hidden
from hwp_com import _hwp_pids

NO_WINDOW = 0x08000000


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    src = os.path.abspath(sys.argv[1])
    out = sys.argv[2] if len(sys.argv) > 2 else tempfile.mkdtemp(prefix="hwptool_selftest_")
    os.makedirs(out, exist_ok=True)
    ops = os.path.join(out, "ops.json")
    json.dump([{"op": "replace", "find": "2024", "to": "2026"},
               {"op": "header", "text": "시험 머리말", "align": "right"},
               {"op": "page_number", "pos": "bottom-center"}], open(ops, "w", encoding="utf-8"), ensure_ascii=False)
    new_ops = os.path.join(out, "new_ops.json")
    json.dump([{"op": "p", "text": "새 문서 시험", "size": 14, "bold": True, "font": "맑은 고딕"},
               {"op": "table.create", "data": [["가", "나"], ["1", "2"]], "header": True, "font": "맑은 고딕"}],
              open(new_ops, "w", encoding="utf-8"), ensure_ascii=False)
    tool = os.path.join(HERE, "hwp_tool.py")
    steps = [
        ("읽기", ["read", src, "-o", os.path.join(out, "read.md")]),
        ("HWP 고치기(한컴)", ["edit", src, "-o", os.path.join(out, "edit.hwpx"), "--ops", ops]),
        ("HWP 바꾸기(직접)", ["edit", src, "-o", os.path.join(out, "replace.hwp"), "--op", '{"op":"replace","find":"2024","to":"2026"}']),
        ("새 HWPX(직접)", ["edit", "new", "-o", os.path.join(out, "new.hwpx"), "--ops", new_ops]),
        ("쪽 그림", ["render", os.path.join(out, "edit.hwpx"), "-o", os.path.join(out, "png"), "--pages", "1-2"]),
        ("다시 열기·왕복", ["check", os.path.join(out, "edit.hwpx"), "--roundtrip", os.path.join(out, "rt")]),
    ]
    before = _hwp_pids()
    rows = []
    with hwp_hidden.WindowWatch() as w:
        for name, args in steps:
            t = time.time()
            r = subprocess.run([sys.executable, tool] + args, capture_output=True, text=True, encoding="utf-8",
                               errors="replace", creationflags=NO_WINDOW)
            rows.append({"단계": name, "종료 코드": r.returncode, "초": round(time.time() - t, 1),
                         "오류": r.stderr.strip().splitlines()[-1][:160] if r.returncode else ""})
    time.sleep(1)
    left = _hwp_pids() - before
    res = w.result()
    ok = (res["보이는 한컴 창(최대)"] == 0 and res["사람 화면의 한컴 창(숨은 창 포함, 최대)"] == 0
          and res["한컴·도구로 간 전경"] == 0 and res["한컴·도구로 간 포커스"] == 0
          and not left and all(x["종료 코드"] == 0 for x in rows))
    rep = {"통과": ok, "단계": rows, **{k: v for k, v in res.items() if k != "자세히"}, "남은 Hwp.exe": sorted(left),
           "자세히": res["자세히"], "출력": out}
    print(json.dumps(rep, ensure_ascii=False, indent=1))
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
