import json, os, re, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import hwp_tool
import hwpx_direct as X
import hwp_qa

HANCOM = hwp_tool.hancom_installed()


def run(*args):
    p = subprocess.run([sys.executable, os.path.join(HERE, "hwp_tool.py"), *args], capture_output=True, text=True,
                       encoding="utf-8", errors="replace", creationflags=0x08000000)
    return p.returncode, p.stdout, p.stderr


def cell_info(d, tbl):
    aligns = {pp.get("id"): pp.find(X.HH + "align").get("horizontal") for pp in d.reflist("paraProperties")}
    bolds = {cp.get("id"): cp.find(X.HH + "bold") is not None for cp in d.reflist("charProperties")}
    out = {}
    for tc in tbl.iter(X.HP + "tc"):
        a, s = tc.find(X.HP + "cellAddr"), tc.find(X.HP + "cellSpan")
        p = tc.find(f"{X.HP}subList/{X.HP}p")
        runs = [r for r in tc.iter(X.HP + "run") if "".join(t.text or "" for t in r.findall(X.HP + "t")).strip()]
        out[(int(a.get("rowAddr")), int(a.get("colAddr")))] = (
            "".join(X.para_text(q) for q in tc.iter(X.HP + "p")), int(s.get("rowSpan")), aligns.get(p.get("paraPrIDRef")),
            any(bolds.get(r.get("charPrIDRef")) for r in runs))
    return out


def main(out):
    os.makedirs(out, exist_ok=True)
    ok = True

    def check(name, cond, detail=""):
        nonlocal ok
        print(("통과 " if cond else "실패 ") + name + (f" — {detail}" if detail and not cond else ""))
        ok &= bool(cond)

    doc = os.path.join(out, "write_sample.hwpx")
    code, _, err = run("write", os.path.join(HERE, "data", "write_sample.md"), "-o", doc, "--check", os.path.join(out, "qa1"))
    check("write 종료 코드 0·검수 오류 0", code == 0 and "검수: 오류 0건" in err, err[-600:])
    d = X.Hwpx(doc)
    check("서식 검사(바탕 글꼴·서식 없는 표·남은 기호) 0", not hwp_qa.xml_checks(d, strict=True), hwp_qa.xml_checks(d))
    text = d.plain_text()
    check("따옴표 그대로", '"상담", "추천", ‘지원’' in text and "&" not in text)
    tables = d.tables()

    def table_with(s):
        return next(t for t in tables if s in "".join(X.para_text(p) for p in t.iter(X.HP + "p")))
    kv = cell_info(d, table_with("사업장 소재지"))
    check("2열 표: 이름뿐인 머리줄 뺌·이름표 굵게 가운데", kv[(0, 0)][0] == "상호" and kv[(0, 0)][2] == "CENTER" and kv[(0, 0)][3],
          kv.get((0, 0)))
    budget = table_with("광고 수입")
    b = cell_info(d, budget)
    check("같은 분류 세로 합침", b[(1, 0)][0] == "수입" and b[(1, 0)][1] == 3 and b[(4, 0)][0] == "지출" and b[(4, 0)][1] == 4,
          {k: v for k, v in b.items() if k[1] == 0})
    check("숫자 열 가운데", all(b[(r, 2)][2] == "CENTER" for r in range(1, 8)), [b[(r, 2)] for r in range(1, 8)])
    check("합계 줄 굵게", b[(3, 1)][3] and b[(3, 2)][3] and b[(7, 2)][3])
    check("머리줄 가운데·굵게", b[(0, 0)][2] == "CENTER" and b[(0, 2)][3])

    if HANCOM:
        code, _, err = run("write", os.path.join(HERE, "data", "write_sample.md"), "-o", os.path.join(out, "com.hwpx"),
                           "--engine", "com")
        check("한컴 HTML 길: 검수가 막음(코드 3, 서식 없는 표)", code == 3 and "서식 없는 표" in err, err[-400:])
        check("한컴 HTML 길: & 로 깨진 따옴표 없음", "& 로 깨진" not in err and "&" not in X.Hwpx(os.path.join(out, "com.hwpx")).plain_text())

    leak = [{"op": "p", "text": "첫 장 본문 문단", "font": "맑은 고딕", "size": 11},
            {"op": "p", "text": "2. 둘째 장", "font": "맑은 고딕", "size": 14, "bold": True, "page_break_before": True,
             "keep_with_next": True},
            {"op": "table.create", "at": "end", "data": [["항목", "내용"], ["가", "나"], ["다", "라"]], "font": "맑은 고딕",
             "size": 10, "header": True},
            {"op": "p", "text": "표 다음 문단", "font": "맑은 고딕", "size": 11}]
    ops = os.path.join(out, "leak_ops.json")
    json.dump(leak, open(ops, "w", encoding="utf-8"), ensure_ascii=False)
    code, _, err = run("edit", "new", "-o", os.path.join(out, "leak.hwpx"), "--ops", ops)
    d = X.Hwpx(os.path.join(out, "leak.hwpx"))
    pbb = {pp.get("id") for pp in d.reflist("paraProperties")
           if pp.find(X.HH + "breakSetting") is not None and pp.find(X.HH + "breakSetting").get("pageBreakBefore") == "1"}
    marked = [X.para_text(p).replace(X.OBJ, "[표]") for p in d.body() if p.get("paraPrIDRef") in pbb]
    check("쪽 나눔은 제목 문단에만", marked == ["2. 둘째 장"], marked)
    if HANCOM:
        check("새는 쪽 없음(2쪽·검수 오류 0)", code == 0 and re.search(r"검수: 오류 0건 · 경고 \d+건 · 2쪽", err), err[-400:])

        bad = [{"op": "p", "text": "본문 하나", "font": "맑은 고딕", "size": 11},
               {"op": "p", "text": "외톨이 장 제목", "font": "맑은 고딕", "size": 16, "bold": True, "page_break_before": True},
               {"op": "p", "text": "다음 쪽 본문", "font": "맑은 고딕", "size": 11, "page_break_before": True}]
        json.dump(bad, open(ops, "w", encoding="utf-8"), ensure_ascii=False)
        code, _, err = run("edit", "new", "-o", os.path.join(out, "bad.hwpx"), "--ops", ops)
        check("제목만 있는 쪽을 검수가 잡음(코드 3)", code == 3 and "제목만 있는 쪽" in err, err[-400:])

    form = os.path.join(HERE, "data", "gov24_별지27_빈양식.hwp")
    code, _, err = run("convert", form, "-o", os.path.join(out, "form.hwpx"), "--engine", "direct")
    check("정부24 양식 direct 변환", code == 0, err[-400:])
    code, md, err = run("read", form)
    check("정부24 양식 읽기", code == 0 and "직업정보제공 사업신고서" in md, err[-400:])

    from PIL import Image, ImageDraw
    seal = os.path.join(out, "seal.png")
    im = Image.new("RGBA", (200, 200), (0, 0, 0, 0))
    ImageDraw.Draw(im).ellipse((8, 8, 192, 192), outline=(210, 30, 30, 255), width=12)
    im.save(seal)
    sealed = os.path.join(out, "sealed.hwpx")
    code, _, err = run("edit", form, "-o", sealed, "--op", json.dumps({"op": "image", "path": seal, "width_mm": 15, "over": "인)"}))
    pics = X.Hwpx(sealed).sections[0].iter(X.HP + "pic")
    pic = next(pics, None)
    pos = pic.find(X.HP + "pos") if pic is not None else None
    check("도장 글 앞 띄움", code == 0 and pos is not None and pos.get("treatAsChar") == "0" and
          pic.get("textWrap") == "IN_FRONT_OF_TEXT" and "위에 겹침" in err, err[-400:])
    front_checks(out, check)
    print("모두 통과" if ok else "실패 있음")
    return 0 if ok else 1


DEFAULT_OPS_SHA = "b2024458366ee201cfd2a8dc699b83ea7d1774ea303f236e783d66ce50a728cb"
FRONT_MD = """---
theme: teal
cover: yes
toc: 2
org: 시험지원팀
date: 2026. 12. 10.
---
# 시험 운영 결과 보고

## 개요

- (기간) 2026. 7. 1. ~ 11. 30.
- (대상) 전체 상담 4,821건

### 추진 배경

상담 창구를 하나로 모은 뒤 처음 내는 결과 보고다.

분기별 상담 건수는 아래와 같다.

| 구분 | 1분기 | 2분기 |
|---|---|---|
| 전화 | 120 | 130 |
| 채팅 | 90 | 110 |
| 합계 | 210 | 240 |

> 채팅 상담이 늘어 전화 대기 시간이 줄었다.

<!-- 쪽 -->

## 다음 계획

### 인력 배치

상담원 두 명을 채팅으로 옮긴다.

# 붙임 1. 세부 자료

## 월별 건수

| 월 | 건수 |
|---|---|
| 7월 | 950 |
| 8월 | 980 |
| 9월 | 1,020 |
"""
FRONT_HEADS = [("1", "개요"), ("", "추진 배경"), ("2", "다음 계획"), ("", "인력 배치"), ("붙임 1", "세부 자료"), ("1", "월별 건수")]


def colors_of(d):
    fills, lines = set(), set()
    for bf in d.reflist("borderFills"):
        wb = bf.find(f"{X.HC}fillBrush/{X.HC}winBrush")
        if wb is not None and wb.get("faceColor", "none").lower() != "none":
            fills.add(wb.get("faceColor").upper())
        for side in ("leftBorder", "rightBorder", "topBorder", "bottomBorder"):
            b = bf.find(X.HH + side)
            if b is not None and b.get("type") != "NONE":
                lines.add(b.get("color", "").upper())
    texts = {cp.get("textColor", "").upper() for cp in d.reflist("charProperties")}
    return fills, lines, texts


def front_checks(out, check):
    import hashlib
    import md_write
    ops = md_write.to_ops(open(os.path.join(HERE, "data", "write_sample.md"), encoding="utf-8").read(), None,
                          os.path.join(HERE, "data"))
    sha = hashlib.sha256(json.dumps(ops, ensure_ascii=False, sort_keys=True).encode()).hexdigest()
    check("기본 출력 그대로(옵션 없을 때 ops 해시)", sha == DEFAULT_OPS_SHA, sha)
    t = md_write.theme_of("#FFD700")
    check("#RRGGBB 색: 흰 글자·옅은 바탕 대비 4.5 이상", md_write.contrast(t.main, "#FFFFFF") >= 4.5 and
          md_write.contrast(t.main, t.tint) >= 4.5, t)

    src = os.path.join(out, "front.md")
    open(src, "w", encoding="utf-8").write(FRONT_MD)
    doc = os.path.join(out, "front.hwpx")
    code, _, err = run("write", src, "-o", doc, "--check", os.path.join(out, "qa_front"))
    check("표지·차례 문서 write 종료 코드 0·검수 오류 0", code == 0 and (not HANCOM or "검수: 오류 0건" in err), err[-600:])
    d = X.Hwpx(doc)
    th = md_write.THEMES["teal"]
    navy = md_write.THEMES["navy"]
    fills, lines, texts = colors_of(d)
    check("색 이름 teal: 채움·선·글자에 teal 색", {th.main, th.tint} <= fills and {th.main, th.hair} <= lines and th.main in texts,
          (fills, lines))
    check("색 이름 teal: 기본 남색이 남지 않음", not ({navy.main, navy.tint, navy.hair} & (fills | lines | texts)), (fills, lines))
    ctrls = [c.tag.split("}")[1] for sec in d.sections for c in sec.iter() if c.tag in (X.HP + "pageHiding", X.HP + "newNum")]
    check("표지·차례 쪽 감추기 2곳과 본문 쪽 번호 새로 시작", ctrls.count("pageHiding") == 2 and ctrls.count("newNum") == 1, ctrls)
    labels = [(f"{tag}. {t}" if tag.isdigit() else f"{tag} {t}").strip() for tag, t in FRONT_HEADS]
    rows = [[re.sub(r"\s+", " ", a).strip(), b.strip()] for a, b in
            ((X.para_text(p).split("\t") + [""])[:2] for p in d.body())]
    rows = [r for r in rows if r[0] in labels][:len(labels)]
    tabs = [t for sec in d.sections for t in sec.iter(X.HP + "tab")]
    check("차례: 항목마다 오른쪽 탭(점선 채움) 하나", not HANCOM or (len(tabs) == len(FRONT_HEADS) and
          all(t.get("type") == "2" and t.get("leader") == "2" for t in tabs)), [dict(t.attrib) for t in tabs])
    want = [(f"{tag}. {t}" if tag.isdigit() else f"{tag} {t}").strip() for tag, t in FRONT_HEADS]
    check("차례 항목이 실제 제목과 같음", [r[0] for r in rows] == want, rows)
    if not HANCOM:
        return
    probe, dump = os.path.join(out, "page_texts_probe.py"), os.path.join(out, "page_texts.json")
    open(probe, "w", encoding="utf-8").write(
        "import json, sys\nsys.path.insert(0, %r)\nimport hwp_hidden\nhwp_hidden.reexec_hidden()\nimport hwp_tool\n"
        "json.dump(hwp_tool.page_texts(sys.argv[1]), open(sys.argv[2], 'w', encoding='utf-8'), ensure_ascii=False)\n" % HERE)
    subprocess.run([sys.executable, probe, doc, dump], creationflags=0x08000000)
    texts = json.load(open(dump, encoding="utf-8"))
    sq = [[re.sub(r"\s+", "", t) for t in pg] for pg in texts]
    footer = [next((int(m.group(1)) for t in pg if (m := re.fullmatch(r"-(\d+)-", t))), None) for pg in sq]
    check("표지: 1쪽에 제목, 쪽 번호 없음", "시험운영결과보고" in "".join(sq[0]) and footer[0] is None, (sq[0], footer))
    check("차례 쪽: 쪽 번호 없음, 본문 첫 쪽이 1", sq[1][0] == "차례" and footer[1] is None and footer[2] == 1, footer)
    flat = [(k, s) for k, pg in enumerate(sq) if k >= 2 for s in pg]
    at, got = 0, []
    for tag, t in FRONT_HEADS:
        key, tg = re.sub(r"\s+", "", t), re.sub(r"\s+", "", tag)
        while at < len(flat) and not flat[at][1].startswith((key, tg + key)):
            at += 1
        got.append(footer[flat[at][0]] if at < len(flat) else None)
        at += 1
    printed = [int(r[1]) if r[1].isdigit() else None for r in rows]
    check("차례 쪽 번호 = 제목이 실제로 놓인 쪽의 번호", printed == got and None not in got, (printed, got))


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.exit(main(sys.argv[1] if len(sys.argv) > 1 else tempfile.mkdtemp(prefix="hwp_write_test_")))
