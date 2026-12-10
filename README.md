# HwpA (hwp-tool)

한글 문서(HWP·HWPX)를 읽고, 고치고, 새로 쓰는 도구입니다. Claude Code 스킬로 쓰거나 명령줄에서 바로 씁니다.

Read, edit, create and convert Korean HWP/HWPX documents — from Claude Code or the command line. HWPX works without Hancom Office on Windows, Linux and macOS.

![hwp-tool 시연: Gemini 딥리서치 Markdown → 한글 보고서·논문](docs/demo/hwp-tool-demo.webp)

[시연 영상 (MP4, 35초)](docs/demo/hwp-tool-demo.mp4)

## 할 수 있는 것

| 하고 싶은 일 | 명령 | 한컴오피스 필요 |
|---|---|---|
| Markdown → 보고서 모양 한글 문서 | `write 글.md -o 보고서.hwp --engine direct` | 아니오 (.hwp 쓰기는 윈도) |
| Markdown → 2단 논문 모양 | `write 글.md -o 논문.hwp --engine direct --style paper` | 아니오 |
| 줄 끝 낱말 잘림 다듬기 | `write … --polish` | 예 |
| 내용 읽기 (Markdown, 표 유지 — 병합 칸·안쪽 표는 HTML 표. 자동 번호·글머리표를 살리고, 머리말·꼬리말은 `> 머리말:`로 따로, 각주는 `[^1]`) | `read 파일.hwp` | 아니오 |
| HWP 3·HWPML·PDF·XLS(X)·DOCX·PPTX·그림(OCR) 읽기, RAG용 청크(`--format chunks`) | `read 파일.pdf` | 아니오 (Node.js 20+, kordoc) |
| 두 문서 글 비교 (문단·표 칸 단위, 띄어쓰기만 다른 곳은 따로 셈) | `diff 원본 새파일` | 아니오 |
| 공문서 표기법 검수 · 개인정보 마스킹 | `lint`·`redact` | 아니오 (Node.js 20+, kordoc) |
| 고치기·새로 쓰기 (글자·문단·표·그림·머리말·쪽 번호·각주·누름틀 등) | `edit 파일 -o 새파일 --ops ops.json` | HWPX는 아니오 |
| HWP ↔ HWPX 변환 | `convert 파일.hwp -o 파일.hwpx` | 아니오 (HWPX → HWP는 윈도) |
| 쪽 모양 그대로 HTML로 (2단·머리말·쪽 번호 포함) | `convert 파일.hwpx -o 파일.html` | 아니오 (Node.js 20+, kordoc). 한컴 「HTML+」는 `--engine com` |
| PDF·DOCX 등으로 변환, 쪽 그림, 두 문서 비교 | `convert`·`render`·`compare` | 예 (`render`는 한컴이 없으면 kordoc 조판) |
| 조판(단 나누기, 낱말 잘림, 쪽 끝 제목, N쪽에 맞추기) | `typeset 파일 -o 결과 --all` | 예 |
| 내용·구조 검수(표 구조, 수치, 안 채운 자리, 참조 번호 등 20가지) | `write`·`edit` 뒤 저절로 | 아니오 |

명령과 ops 목록 전체: [skills/hwp-tool/SKILL.md](skills/hwp-tool/SKILL.md), [reference/ops.md](skills/hwp-tool/reference/ops.md)

### 보고서 (`--style report`)
- 색은 남색 하나로 맞춥니다. `# 제목` → 굵은 선 아래 제목, `## 장` → 번호 상자 + 밑줄 제목, `### 소제목` → 남색 굵은 글, `- 항목` → ■
- 표 → 세로 선 없는 표(머리줄 옅은 바탕, 합계 줄 굵게). 언제나 본문 폭이고, 넓으면 글자를 줄여 맞춥니다. 긴 표는 줄 단위로 다음 쪽에 이어지고 머리줄이 다시 나옵니다.
- `> 인용` → 강조 상자, `![캡션](그림.png)` → 그림과 [그림 n], ```` ```chart ```` 블록 → 막대·꺾은선 차트
- ```` ```kpi ```` 블록 → 표 안에 표로 만든 지표 상자
- 몇 줄만 다음 쪽으로 넘어가면 줄 간격을 조금 줄여 앞 쪽에 넣습니다(한컴이 있을 때).
- 글꼴: 맑은 고딕

### 논문 (`--style paper`)
- 제목·영문 제목·국문 요약·Abstract는 1단, 본문은 2단
- `[^1]` 각주, `<표 n>` 표 제목(위)·`자료:` 출처(아래), 3선 표, 그림 제목(아래)
- `## 참고문헌` 아래 목록은 내어쓰기, `*기울임*`
- 예시 원고: [examples/sample_paper.md](examples/sample_paper.md)

### 다듬기 (`--polish`, 한컴이 있는 윈도)
- 본문과 표 칸은 어절 단위로 줄을 나눕니다.
- 그래도 줄 끝에서 낱말이 잘리는 문단만 문단 전체의 자간·장평을 조금씩 줄입니다.
- 양쪽 정렬에서 띄어쓰기가 벌어진 줄도 같은 방법으로 줄입니다.
- 쪽 끝에 표 머리 줄만 남으면 그 표를 다음 쪽에서 시작합니다.

## 설치

Claude Code 플러그인:

```
/plugin marketplace add hyunsungko/hwp-tool
/plugin install hwp-tool@hwp-tool
```

명령줄에서 바로:

```
git clone https://github.com/hyunsungko/hwp-tool
cd hwp-tool
pip install -r requirements.txt
python skills/hwp-tool/scripts/hwp_tool.py write examples/sample_report.md -o report.hwpx --engine direct
```

필요: Python 3.10 이상, `lxml`, `olefile`, `pillow`. 윈도에서 HWP 파일을 쓰거나 한컴 경로를 쓰려면 `pywin32`도 필요합니다.

선택: HWP·HWPX 밖의 형식(HWP 3·PDF·오피스·그림), HTML 변환, `lint`·`redact`는 [kordoc](https://github.com/chrisryugj/kordoc)(MIT)을 버전을 고정해 부릅니다. Node.js 20 이상이 있으면 처음 쓸 때 `npx`가 kordoc 4.24.6을 받습니다. HTML 변환에서 한컴과 다르게 그리던 곳(쪽 번호, 홀짝 머리말, 다단에서 단을 넘는 표, 밑줄 친 빈칸, 단 구분선)은 hwp-tool이 고정판 kordoc에 덧대어 고칩니다(`kordoc_patch.py`, 원본은 `.orig`로 남김). 이 덧댐은 아래처럼 미리 깔아 둔 kordoc에만 들어갑니다:

```
npm install --prefix ~/.hwp-tool/kordoc-4.24.6 kordoc@4.24.6
```

## 한컴오피스가 있을 때: 창을 띄우지 않습니다

쪽 그림, PDF·DOCX 변환, 누름틀, `--polish`처럼 한컴이 필요한 일은 PC에 설치된 한컴오피스를 COM으로 부릅니다. 이때 도구가 **숨긴 데스크톱**을 따로 만들어 그 안에서 한글을 띄웁니다. 그래서 사용자 화면에 한글 창·대화상자·트레이 아이콘이 뜨지 않고, 작업 중인 창의 포커스와 키보드 입력도 빼앗지 않습니다. 끝나면 도구가 띄운 한글 프로세스만 닫습니다.

## 한계

- 직접 경로가 아직 옮기지 못하는 개체: OLE·글맵시·차트·비디오·개체 연결선·캔버스·그림 효과. 만나면 경고로 알립니다.
- HWP 파일 쓰기(HWPX → HWP, HWP 직접 고치기)는 윈도에서만 됩니다. 읽기와 HWP → HWPX는 모든 OS에서 됩니다.
- 암호가 걸린 문서와 배포용 문서는 열지 않습니다.
- 글꼴이 없는 PC에서는 한컴이 대체 글꼴로 보여 줍니다.

## 시험

- `python -m unittest discover -s tests` — 한컴 없이 돕니다. GitHub Actions에서 윈도·리눅스·맥 × Python 3.10·3.13으로 돌립니다.
- 한컴이 있는 윈도에서 더 하는 시험: [docs/TESTING.md](docs/TESTING.md)

## 라이선스

MIT. 함께 쓰는 꾸러미와 그 라이선스(kordoc 포함): [docs/THIRD_PARTY.md](docs/THIRD_PARTY.md). 이 저장소에는 외부 코드와 한컴 프로그램·형식 문서를 넣지 않았습니다.

"한글", "한컴오피스"는 한글과컴퓨터의 상표입니다. 이 프로젝트는 한글과컴퓨터와 관계가 없습니다.
