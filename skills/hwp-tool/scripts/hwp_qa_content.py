import json
import os
import subprocess
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
EXE = os.path.join(HERE, "bin", "hwp-check.exe" if os.name == "nt" else "hwp-check")
OLD = ["leftover", "default_font", "wide", "unstyled", "totals", "contrast", "pages", "table_pages", "word_cut"]


def load_options(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def content_checks(path, options=None, only=None, skip=None):
    if not os.path.exists(EXE):
        return [{"수준": "경고", "종류": "검수 못 함", "내용": f"내용·구조 검사 프로그램이 없음({EXE}) — rs/hwp-check를 빌드해 bin에 두세요"}]
    args = [EXE, path]
    tmp = None
    if options:
        if isinstance(options, str):
            args += ["--options", options]
        else:
            fd, tmp = tempfile.mkstemp(suffix=".json")
            with os.fdopen(fd, "w", encoding="utf-8") as f:
                json.dump(options, f, ensure_ascii=False)
            args += ["--options", tmp]
    if only:
        args += ["--only", ",".join(only)]
    if not only:
        args += ["--skip", ",".join(list(skip or []) + OLD)]
    try:
        r = subprocess.run(args, capture_output=True, timeout=60)
    finally:
        if tmp:
            os.remove(tmp)
    if r.returncode != 0:
        return [{"수준": "경고", "종류": "검수 못 함", "내용": "내용·구조 검사 실패: " + r.stderr.decode("utf-8", "replace").strip()[:200]}]
    return json.loads(r.stdout.decode("utf-8"))
