import glob
import os
import subprocess
import sys
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import olefile
import hwpx2hwp
from hwp5_direct import read_records

RUST = os.path.join(HERE, "bin", "hwpx2hwp.exe" if os.name == "nt" else "hwpx2hwp")
RECORD_STREAMS = ("DocInfo", "BodyText/", "ViewText/")


def streams(path):
    ole = olefile.OleFileIO(path)
    try:
        return {"/".join(e): ole.openstream(e).read() for e in ole.listdir()}
    finally:
        ole.close()


def first_difference(a, b):
    sa, sb = streams(a), streams(b)
    if sorted(sa) != sorted(sb):
        return f"스트림 목록이 다름: Python만 {sorted(set(sa) - set(sb))}, Rust만 {sorted(set(sb) - set(sa))}"
    for name in sorted(sa):
        x, y = sa[name], sb[name]
        if name == "DocInfo" or name.startswith(RECORD_STREAMS):
            rx, ry = read_records(zlib.decompress(x, -15)), read_records(zlib.decompress(y, -15))
            for i, (p, q) in enumerate(zip(rx, ry)):
                if p[0] != q[0] or p[1] != q[1] or bytes(p[2]) != bytes(q[2]):
                    return f"{name} 레코드 {i} 태그 {p[0]}(Rust {q[0]})"
            if len(rx) != len(ry):
                return f"{name} 레코드 수 {len(rx)}(Rust {len(ry)})"
        elif name.startswith("BinData/"):
            if zlib.decompress(x, -15) != zlib.decompress(y, -15):
                return f"{name} 내용이 다름"
        elif x != y:
            return f"{name} 바이트가 다름"
    return None


def main(paths, outdir):
    os.makedirs(outdir, exist_ok=True)
    same = fallback = differ = 0
    for src in paths:
        stem = os.path.splitext(os.path.basename(src))[0]
        py_out, rs_out = os.path.join(outdir, stem + ".py.hwp"), os.path.join(outdir, stem + ".rs.hwp")
        py_warn = hwpx2hwp.convert(src, py_out)
        p = subprocess.run([RUST, src, rs_out], capture_output=True)
        if p.returncode:
            fallback += 1
            print(f"{stem}: Python으로 넘김 ({p.stderr.decode('utf-8', 'replace').strip()})")
            continue
        rs_warn = p.stdout.decode("utf-8").splitlines()
        diff = first_difference(py_out, rs_out)
        if diff is None and rs_warn != py_warn:
            diff = f"경고가 다름: Python {py_warn}, Rust {rs_warn}"
        if diff:
            differ += 1
            print(f"{stem}: 다름 — {diff}")
        else:
            same += 1
            print(f"{stem}: 같음" + (f" (경고 {len(py_warn)}개도 같음)" if py_warn else ""))
    print(f"합계 {len(paths)}개: 같음 {same}, Python으로 넘김 {fallback}, 다름 {differ}")
    return 1 if differ else 0


if __name__ == "__main__":
    root = os.path.dirname(HERE)
    files = sys.argv[1:] or sorted(glob.glob(os.path.join(root, "corpus", "*.hwpx"))
                                   + glob.glob(os.path.join(root, "B_hwpx2hwp", "in", "*.hwpx")))
    sys.exit(main(files, os.path.join(root, "B_hwpx2hwp", "out")))
