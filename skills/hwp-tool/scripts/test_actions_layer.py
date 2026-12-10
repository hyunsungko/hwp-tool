import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import hwp_hidden
from hwp_com import _hwp_pids

NO_WINDOW = 0x08000000
SRC = os.path.join(HERE, "..", "corpus", "short_report.hwpx")
TOOL = os.path.join(HERE, "hwp_tool.py")


def inner():
    sys.stdout.reconfigure(encoding="utf-8")
    from hwp_com import Session, ComDoc, DialogWatch, close_shared
    t = time.time()
    msg = ""
    try:
        with Session() as h:
            h.Open(os.path.abspath(SRC), "", "forceopen:true;versionwarning:false")
            d = ComDoc(h)
            with DialogWatch(d.hwp_pid(), 3):
                h.HAction.Run("StyleImportDlg")
    except RuntimeError as e:
        msg = str(e)
    close_shared()
    print(json.dumps({"msg": msg, "s": round(time.time() - t, 1)}, ensure_ascii=False))


def tool(args):
    r = subprocess.run([sys.executable, TOOL] + args, capture_output=True, text=True, encoding="utf-8",
                       errors="replace", creationflags=NO_WINDOW)
    return r.returncode, r.stdout, r.stderr


def edit(src, out, ops):
    return tool(["edit", src, "-o", out, "--engine", "com", "--no-check"] + sum((["--op", json.dumps(o, ensure_ascii=False)] for o in ops), []))


def section_xml(path):
    with zipfile.ZipFile(path) as z:
        return "".join(z.read(n).decode("utf-8") for n in z.namelist() if n.startswith("Contents/section"))


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    work = tempfile.mkdtemp(prefix="hwptool_actions_")
    src = os.path.join(work, "short_report.hwpx")
    shutil.copy(SRC, src)
    png = os.path.join(work, "pic.png")
    with zipfile.ZipFile(src) as z:
        open(png, "wb").write(z.read("Preview/PrvImage.png"))
    checks = []

    def check(name, ok, detail=""):
        checks.append(ok)
        print(("통과" if ok else "실패") + f" · {name}" + (" · " + " ".join(str(detail).split())[:160] if detail and not ok else ""))

    before = _hwp_pids()
    with hwp_hidden.WindowWatch() as w:
        out = os.path.join(work, "new_ops.hwpx")
        ops = [{"op": "p", "text": "첫째 큰 제목", "style": "개요 1"},
               {"op": "p", "text": "작은 제목 가", "style": "개요 2"},
               {"op": "p", "text": "둘째 큰 제목", "style": "개요 1"},
               {"op": "memo", "find": "운영지원팀", "text": "메모 시험 글"},
               {"op": "bookmark", "name": "첫책갈피", "after": "운영지원팀"},
               {"op": "bookmark.list"},
               {"op": "ruby", "find": "고객센터", "text": "콜센터"},
               {"op": "endnote", "after": "48,210건", "text": "미주 시험 글"},
               {"op": "caption", "table": 2, "text": "상담 건수 표"},
               {"op": "p", "text": "그림 자리"},
               {"op": "image", "at": "end", "path": png, "width_mm": 40},
               {"op": "caption", "image": 1, "text": "미리 보기 그림"},
               {"op": "track_changes"},
               {"op": "track_changes", "do": "accept_all"},
               {"op": "toc", "levels": 2}]
        code, _, err = edit(src, out, ops)
        check("새 명령 한 번에 적용·저장", code == 0 and os.path.exists(out), err[-400:])
        xml = section_xml(out) if os.path.exists(out) else ""
        memo = re.search(r'type="MEMO".*?</hp:fieldBegin>', xml, re.S)
        check("메모 글이 파일에 있음", bool(memo) and "메모 시험 글" in memo.group(0))
        check("책갈피 이름이 파일에 있음", 'bookmark name="첫책갈피"' in xml)
        check("bookmark.list가 이름을 보임", "책갈피 1개: 첫책갈피" in err, err[-300:])
        check("덧말이 파일에 있음", bool(re.search(r"<hp:mainText>고객센터</hp:mainText><hp:subText>콜센터</hp:subText>", xml)))
        en = re.search(r"<hp:endNote .*?</hp:endNote>", xml, re.S)
        check("미주 글이 파일에 있음", bool(en) and "미주 시험 글" in en.group(0))
        caps = re.findall(r"<hp:caption .*?</hp:caption>", xml, re.S)
        check("표 캡션 글이 파일에 있음", any("상담 건수 표" in c for c in caps))
        check("그림 캡션 글이 파일에 있음", any("미리 보기 그림" in c for c in caps) and "<hp:pic" in xml)
        check("변경 내용 기록 상태를 읽음", "변경 내용 기록 꺼짐" in err, err[-300:])
        code, md, _ = tool(["read", out])
        toc = re.findall(r"^(첫째 큰 제목|작은 제목 가|둘째 큰 제목)\t(\d+)$", md, re.M)
        check("차례 줄 3개에 쪽 번호", len(toc) == 3, md[:300])
        check("차례 결과 줄이 직접 만든 차례라고 밝힘", "직접 만든 차례(한컴 차례 필드 아님)" in err, err[-300:])
        check("결과 줄이 바뀐 것을 말함", "메모 +1" in err and "덧말 +1" in err and "미주 +1" in err, err[-400:])
        check("read(md)가 덧말을 본문(덧말)로 보임", "고객센터(콜센터)" in md, md[:200])
        code, js, _ = tool(["read", out, "--format", "json"])
        check("read(json)에 본문과 덧말이 다 있음", "고객센터(콜센터)" in js, js[:300])
        out_hwp = os.path.join(work, "ruby.hwp")
        edit(src, out_hwp, [{"op": "ruby", "find": "고객센터", "text": "콜센터"}])
        code, md5, _ = tool(["read", out_hwp])
        check("read(HWP 5)가 덧말을 본문(덧말)로 보임", "고객센터(콜센터)" in md5, md5[:200])

        code, _, err = edit(src, os.path.join(work, "toc_field.hwpx"), ops[:3] + [{"op": "toc", "field": True}])
        check("toc field는 못 만든다고 한 문장으로 실패", code != 0 and "한컴 차례 필드는 만들 수 없습니다" in err, err[-300:])

        outf = os.path.join(work, "format.hwpx")
        code, _, err = edit(src, outf, [
            {"op": "action", "name": "CharShape", "find": "운영지원팀", "items": {"Bold": 1}, "expect": {"bold": "+", "format": True}},
            {"op": "action", "name": "CharShape", "find": "고객센터", "items": {"Height": 1500}, "expect": {"size": "15pt"}},
            {"op": "action", "name": "CharShape", "find": "48,210건", "items": {"TextColor": 255}, "expect": {"color": "+"}},
            {"op": "action", "name": "ParagraphShape", "find": "운영지원팀", "items": {"AlignType": 3}, "expect": {"align": "가운데"}},
            {"op": "action", "name": "Cancel", "expect": {"format": False}}])
        check("굵게 액션이 '굵게 +5자'로 알림", "액션 CharShape: 굵게 +5자" in err, err[-500:])
        check("크기 액션이 '크기 15pt'로 알림", "크기 15pt +4자" in err, err[-500:])
        check("글자색 액션이 '글자색 #FF0000'으로 알림", "글자색 #FF0000 +7자" in err, err[-500:])
        check("정렬 액션이 '정렬 가운데'로 알림", "정렬 가운데 +" in err, err[-500:])
        check("모양 expect가 맞으면 통과·저장", code == 0 and os.path.exists(outf), err[-300:])
        check("모양을 안 바꾼 액션은 여전히 '바뀐 것 없음'", "액션 Cancel: 바뀐 것 없음" in err, err[-300:])
        for name, op in (("굵게 + 기대인데 Cancel", {"op": "action", "name": "Cancel", "expect": {"bold": "+"}}),
                         ("모양 바뀜 기대인데 Cancel", {"op": "action", "name": "Cancel", "expect": {"format": True}}),
                         ("기울임 + 기대인데 굵게", {"op": "action", "name": "CharShape", "find": "운영지원팀", "items": {"Bold": 1}, "expect": {"italic": "+"}}),
                         ("크기 20pt 기대인데 15pt", {"op": "action", "name": "CharShape", "find": "고객센터", "items": {"Height": 1500}, "expect": {"size": "20pt"}})):
            bad = os.path.join(work, "fmt_bad.hwpx")
            code, _, err = edit(src, bad, [op])
            check(f"모양 expect 어긋나면 실패({name})", code != 0 and "기대와 다름" in err and not os.path.exists(bad), err[-300:])

        out2 = os.path.join(work, "expect_ok.hwpx")
        code, _, err = edit(src, out2, [{"op": "action", "name": "InsertFootnote", "after": "48,210건", "expect": {"ctrl": "fn", "delta": 1}},
                                         {"op": "action", "name": "Cancel"}])
        check("expect 맞으면 통과(각주 +1)", code == 0 and "각주 +1" in err, err[-300:])
        check("바뀐 것이 없으면 '바뀐 것 없음'", "액션 Cancel: 바뀐 것 없음" in err, err[-300:])

        out3 = os.path.join(work, "expect_bad.hwpx")
        code, _, err = edit(src, out3, [{"op": "action", "name": "InsertFootnote", "after": "48,210건", "expect": {"ctrl": "fn", "delta": 2}}])
        check("expect 어긋나면 실패하고 저장 안 함", code != 0 and "기대와 다름" in err and not os.path.exists(out3), err[-300:])

        out4 = os.path.join(work, "expect_chars.hwpx")
        code, _, err = edit(src, out4, [{"op": "action", "name": "Cancel", "expect": {"chars": "+"}}])
        check("expect chars + 가 안 맞으면 실패", code != 0 and "글자 + 기대" in err, err[-300:])

        out5 = os.path.join(work, "dialog.hwpx")
        t = time.time()
        code, _, err = edit(src, out5, [{"op": "action", "name": "StyleImportDlg"}])
        check("대화상자 액션은 미리 막고 대신 쓸 것을 알림", code != 0 and "대화상자를 열어 멈추는" in err and not os.path.exists(out5), err[-300:])
        code, _, err = edit(src, out5, [{"op": "action", "name": "ModifyBaseProperty"}])
        check("막힌 액션이 대신 쓸 액션 이름을 알림", code != 0 and "TablePropertyDialog" in err, err[-300:])

        out6 = os.path.join(work, "track_on.hwpx")
        code, _, err = edit(src, out6, [{"op": "track_changes", "do": "on"},
                                        {"op": "action", "name": "InsertText", "after": "운영지원팀", "items": {"Text": "기록된글"}},
                                        {"op": "track_changes", "do": "off"},
                                        {"op": "action", "name": "InsertText", "after": "48,210건", "items": {"Text": "기록안된글"}}])
        check("변경 내용 기록 켜고 끔", code == 0 and "변경 내용 기록 켜짐" in err and "변경 내용 기록 꺼짐" in err, err[-300:])
        xml6 = section_xml(out6) if os.path.exists(out6) else ""
        ins = re.findall(r"<hp:insertBegin[^>]*/>(.*?)<hp:insertEnd", xml6, re.S)
        check("켠 동안 넣은 글은 변경으로 기록됨", any("기록된글" in s for s in ins), str(ins)[:300])
        check("끈 뒤 넣은 글은 기록되지 않음", "기록안된글" in xml6 and not any("기록안된글" in s for s in ins), str(ins)[:300])
        head = zipfile.ZipFile(out6).read("Contents/header.xml").decode("utf-8") if os.path.exists(out6) else ""
        check("파일에 삽입 변경이 적힘", 'type="Insert"' in head, re.findall(r"<hh:trackChange [^>]*>", head)[:3])

        t = time.time()
        r = subprocess.run([sys.executable, os.path.join(HERE, "hwp_hidden.py"), os.path.abspath(__file__), "--inner"],
                           capture_output=True, text=True, encoding="utf-8", errors="replace", creationflags=NO_WINDOW)
        try:
            got = json.loads(r.stdout.strip().splitlines()[-1])
        except Exception:
            got = {"msg": r.stdout + r.stderr, "s": round(time.time() - t, 1)}
        check("대화상자가 열리면 시간 안에 닫고 오류로 돌아옴", got["msg"].startswith("대화상자가 열려 멈춤") and got["s"] < 30, str(got))
    left = _hwp_pids() - before
    for _ in range(20):
        if not left:
            break
        time.sleep(1)
        left &= _hwp_pids()
    check("이 시험이 띄운 Hwp.exe가 남지 않음", not left, str(sorted(left)))
    res = w.result()
    shown = (res["보이는 한컴 창(최대)"], res["사람 화면의 한컴 창(숨은 창 포함, 최대)"], res["한컴·도구로 간 전경"], res["한컴·도구로 간 포커스"])
    check("사람 화면에 창이 뜨지 않음", shown == (0, 0, 0, 0), str(shown))
    print(f"{sum(checks)}/{len(checks)} 통과 · 작업 폴더 {work}")
    sys.exit(0 if all(checks) else 1)


if __name__ == "__main__":
    if "--inner" in sys.argv:
        inner()
    else:
        main()
