"""read의 문단 번호·글머리표·글자 겹치기·머리말·꼬리말·각주 회귀 시험(0.1.5). python test_read_heads.py

- heads_notes.hwp(.hwpx): 한글로 만든 1쪽. 자동 번호 3줄, 머리말·꼬리말, 「물 주기」 뒤 각주 1개. .hwpx는 한글이 저장한 것.
- bullets.hwp: hwp-tool로 만든 글머리표 3줄(한글 기본 글머리표 = Wingdings 글자).
"""
import os, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import hwp_tool  # noqa: E402
from lxml import etree  # noqa: E402

DATA = os.path.join(HERE, "data")
NS = 'xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head"'


def run(*a):
    p = subprocess.run([sys.executable, os.path.join(HERE, "hwp_tool.py"), *a], capture_output=True)
    return p.returncode, p.stdout.decode("utf-8", "replace")


def main():
    ok = True

    def check(name, cond, detail=""):
        nonlocal ok
        print(("통과 " if cond else "실패 ") + name + (f" — {detail}" if detail and not cond else ""))
        ok &= bool(cond)

    for ext in ("hwp", "hwpx"):
        code, md = run("read", os.path.join(DATA, "heads_notes." + ext), "--engine", "direct")
        lines = md.splitlines()
        body = [l for l in lines if l and not l.startswith(">") and not l.startswith("[^")]
        check(f"{ext}: 자동 번호 1~3", all(f"{n}. {t}" in lines or f"{n}. {t}[^1]" in lines
                                          for n, t in ((1, "장갑 준비"), (2, "모종 나누기"), (3, "물 주기"))), md)
        check(f"{ext}: 머리말·꼬리말은 표시해 본문 밖에", "> 머리말: 머리말 시험 글자" in lines and "> 꼬리말: 꼬리말 시험 글자" in lines
              and not any("시험 글자" in l for l in body), md)
        check(f"{ext}: 각주는 그 자리에 [^1], 글은 끝에", "3. 물 주기[^1]" in lines and lines[-1] == "[^1]: 공휴일이면 다음 날에 엽니다."
              and not any("공휴일" in l for l in body), md)
        code, txt = run("read", os.path.join(DATA, "heads_notes." + ext), "--engine", "direct", "--format", "json")
        check(f"{ext}: JSON에 머리말·각주 종류", '"종류": "header"' in txt and '"종류": "note"' in txt)

    code, md = run("read", os.path.join(DATA, "bullets.hwp"), "--engine", "direct")
    check("글머리표(Wingdings l)는 ●", "● 예산 3,200만원 승인" in md and "" not in md, md)

    # 글자 겹치기: 글이 composeText 속성에만 있다(공고문의 ①②③)
    p = etree.fromstring(f'<hp:p {NS} paraPrIDRef="0"><hp:run><hp:t> </hp:t><hp:compose composeText="①"/><hp:t> 본문</hp:t></hp:run></hp:p>')
    check("글자 겹치기 글", hwp_tool.hwpx_para(p)[0] == ("p", " ① 본문"))

    # 번호 모양과 수준: 2수준이 오면 3수준은 다시 시작, 「^1.^2」처럼 윗수준 번호도 쓴다
    head = etree.fromstring(
        f'<hh:head {NS}><hh:numbering id="1">'
        '<hh:paraHead level="1" start="1" numFormat="CIRCLED_DIGIT">^1</hh:paraHead>'
        '<hh:paraHead level="2" start="1" numFormat="HANGUL_SYLLABLE">^2.</hh:paraHead>'
        '<hh:paraHead level="3" start="1" numFormat="ROMAN_SMALL">^1-^3)</hh:paraHead></hh:numbering>'
        '<hh:paraPr id="1"><hh:heading type="NUMBER" idRef="1" level="0"/></hh:paraPr>'
        '<hh:paraPr id="2"><hh:heading type="NUMBER" idRef="1" level="1"/></hh:paraPr>'
        '<hh:paraPr id="3"><hh:heading type="NUMBER" idRef="1" level="2"/></hh:paraPr></hh:head>')
    ctx = hwp_tool.Heads(head)
    seq = [ctx.prefix(etree.fromstring(f'<hp:p {NS} paraPrIDRef="{i}"/>')) for i in (1, 2, 3, 3, 2, 3, 1, 2)]
    check("번호 모양·수준", seq == ["① ", "가. ", "①-i) ", "①-ii) ", "나. ", "①-i) ", "② ", "가. "], seq)

    print("모두 통과" if ok else "실패 있음")
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
