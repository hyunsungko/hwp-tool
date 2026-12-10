import glob
import io
import os
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import hwp5_to_hwpx

EXE = os.path.join(HERE, "bin", "hwp2hwpx.exe" if os.name == "nt" else "hwp2hwpx")
ROOT = os.path.dirname(HERE)


def inputs():
    found = []
    for d in sys.argv[1:] or [os.path.join(ROOT, "corpus"), os.path.join(ROOT, "gen_a")]:
        found += sorted(glob.glob(os.path.join(d, "*.hwp")))
    return found


def norm(t):
    return (t or "").strip()


def first_diff(a, b, path):
    if a.tag != b.tag:
        return f"{path}: 태그 {a.tag} ≠ {b.tag}"
    here = f"{path}/{a.tag.split('}')[-1]}"
    if a.attrib != b.attrib:
        keys = sorted(set(a.attrib) | set(b.attrib))
        k = next(k for k in keys if a.attrib.get(k) != b.attrib.get(k))
        return f"{here}@{k}: {a.attrib.get(k)!r} ≠ {b.attrib.get(k)!r}"
    if norm(a.text) != norm(b.text):
        return f"{here} 글: {norm(a.text)[:40]!r} ≠ {norm(b.text)[:40]!r}"
    if norm(a.tail) != norm(b.tail):
        return f"{here} 꼬리 글: {norm(a.tail)[:40]!r} ≠ {norm(b.tail)[:40]!r}"
    ka, kb = list(a), list(b)
    for i, (x, y) in enumerate(zip(ka, kb)):
        d = first_diff(x, y, f"{here}[{i}]")
        if d:
            return d
    if len(ka) != len(kb):
        return f"{here}: 자식 수 {len(ka)} ≠ {len(kb)}"
    return None


def compare(pa, pb):
    za, zb = zipfile.ZipFile(pa), zipfile.ZipFile(pb)
    na, nb = za.namelist(), zb.namelist()
    if na != nb:
        return f"항목 목록이 다름: Python {na} / Rust {nb}"
    for n in na:
        a, b = za.read(n), zb.read(n)
        if n.endswith(".xml") or n.endswith(".hpf"):
            try:
                ta, tb = ET.fromstring(a), ET.fromstring(b)
            except ET.ParseError as e:
                if a != b:
                    return f"{n}: XML을 못 읽고 바이트도 다름({e})"
                continue
            d = first_diff(ta, tb, n)
            if d:
                return d
        elif a != b:
            return f"{n}: 바이트가 다름({len(a)} / {len(b)} 바이트)"
    return None


def run_rust(src, dst):
    p = subprocess.run([EXE, src, dst], capture_output=True)
    return p.returncode, p.stdout.decode("utf-8", "replace").splitlines(), p.stderr.decode("utf-8", "replace").strip()


def main():
    if not os.path.exists(EXE):
        print(f"Rust 실행 파일이 없음: {EXE}")
        return 2
    files = inputs()
    same = fallback = bad = 0
    tmp = tempfile.mkdtemp(prefix="hwp2hwpx_test_")
    sizes = []
    for i, src in enumerate(files):
        name = os.path.relpath(src, ROOT)
        py_out, rs_out = os.path.join(tmp, f"{i}_py.hwpx"), os.path.join(tmp, f"{i}_rs.hwpx")
        try:
            py_warn = hwp5_to_hwpx.convert(src, py_out)
            py_err = None
        except Exception as e:
            py_warn, py_err = None, f"{type(e).__name__}: {e}"
        code, rs_warn, rs_err = run_rust(src, rs_out)
        if code != 0:
            if py_err:
                print(f"같음  {name}  (둘 다 실패: Python {py_err[:60]} / Rust {rs_err[:60]})")
                same += 1
            else:
                print(f"Python으로 넘김  {name}  ({rs_err})")
                fallback += 1
            continue
        if py_err:
            print(f"다름  {name}  Python은 실패({py_err[:80]}) Rust는 성공")
            bad += 1
            continue
        d = compare(py_out, rs_out)
        if d is None and py_warn != rs_warn:
            d = f"경고가 다름: Python {py_warn} / Rust {rs_warn}"
        if d:
            print(f"다름  {name}  {d}")
            bad += 1
        else:
            print(f"같음  {name}" + (f"  (경고 {len(py_warn)}개 같음)" if py_warn else ""))
            same += 1
            sizes.append((os.path.getsize(src), src))
    print(f"합계: {len(files)}개 중 같음 {same}, Python으로 넘김 {fallback}, 다름 {bad}")
    if sizes:
        size, big = max(sizes)
        t = time.perf_counter()
        hwp5_to_hwpx.convert(big, os.path.join(tmp, "t_py.hwpx"))
        tp = time.perf_counter() - t
        t = time.perf_counter()
        run_rust(big, os.path.join(tmp, "t_rs.hwpx"))
        tr = time.perf_counter() - t
        print(f"시간(가장 큰 파일 {os.path.relpath(big, ROOT)}, {size:,} 바이트, 한 번씩 잼): "
              f"Python 함수 호출 {tp * 1000:.0f} ms, Rust 실행 파일(프로세스 시작 포함) {tr * 1000:.0f} ms")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.exit(main())
