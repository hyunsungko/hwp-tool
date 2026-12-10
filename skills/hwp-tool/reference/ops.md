# hwp-tool 고치기 명령(ops) 설명서

`edit <파일|new> -o <새 파일> --ops ops.json` (또는 `--op '{...}'` 여러 번). ops는 위에서부터 차례로 적용한다.
한 명령이라도 실패하면 저장하지 않는다(`--keep-going`이면 실패만 알리고 계속). 같은 ops가 두 엔진에서 같은 뜻으로 돈다.

## 대상 고르기 (글자·문단·스타일·목록·지우기·action)
| 키 | 뜻 |
|---|---|
| `"find": "글"` | 그 글이 나오는 곳 모두. `"nth": 2`면 두 번째만. `"regex": true`면 정규식 |
| `"para": 3` / `"para": [3, 8]` | 본문 문단 번호(0부터, `outline`으로 확인) |
| `"table": 2, "cells": "A1:C1"` | 2번 표(1부터, 문서 순서·셀 안 표 포함)의 셀 범위 |
| `"all": true` | 문서 전체 |

## 넣을 자리 (글·그림·표·누름틀·각주)
`"at": "start"|"end"` · `"after": "글"` · `"before": "글"`(+`"nth"`) · `"para_end": 5` · `"table": 1, "cell": "B2"`(셀 끝)

## 명령
| op | 인자 | 하는 일 |
|---|---|---|
| `p` | `text` 또는 `runs:[{text, bold…}]`, 문단 모양 키, 글자 모양 키, `style` | 끝에 새 문단(서식 함께). 문서를 처음부터 쓸 때 |
| `text` | 자리, `text`(줄바꿈=문단) | 글 넣기 |
| `char` | 대상, `font` `size`(pt) `color` `bold` `italic` `underline` `strike` `shade`(배경색) `spacing`(%) `ratio`(%) `superscript` `subscript` | 글자 모양 |
| `para` | 대상, `align`(left·center·right·justify·distribute·divide) `left_mm` `right_mm` `indent_mm`(음수=내어쓰기) `before_pt` `after_pt` `line_spacing`(%) `page_break_before` `keep_with_next` `keep_lines` `widow_orphan` `word_wrap`(한글 줄 나눔: `word`=어절·`char`=글자) `tabs:[{pos_mm, align(left·right·center·decimal), leader(none·dot·dash·line)}]`(위치는 글 영역 왼쪽 끝에서 잼) `tab_right`(`"dot"` 등: 글 영역 오른쪽 끝에 오른쪽 탭 하나. 글 안의 `	`가 탭) | 문단 모양. `p`와 표 셀(`table`+`cells`)에도 같은 키 |
| `style` | 대상, `name` | 스타일 적용(없는 이름이면 있는 스타일 목록을 알려 줌) |
| `list` | 대상, `type`: bullet·number·none | 글머리표·번호 |
| `replace` | `find` `to`, `regex`, `match_case`, `scope`: `{"table":n}`·`{"para":[a,b]}`·`{"after":"글","before":"글"}` | 찾아 바꾸기(범위 지정) |
| `delete` | 대상 | 글 지우기(표·그림 같은 개체는 남김) |
| `page_break` | 자리, `section`: true면 구역 나누기 | 쪽 나누기 |
| `table.create` | 자리, `data`(2차원) 또는 `rows`·`cols`, `col_widths_mm`, `font` `size` `color` `bold`, `header`(머리줄 굵게·가운데·음영) `header_fill`, `header_rows`(머리줄 줄 수, 2단 머리줄이면 2 — 쪽을 넘으면 그 줄들을 되풀이), `ratio`(장평 %), `cell_margin_mm`(셀 안 좌우 여백, 기본 1.8), `cell_margin_v_mm`(셀 안 위아래 여백), `out_margin_mm`(표 바깥 여백 `{left,right,top,bottom}`), `inline`(true=글자처럼 놓여 쪽을 넘지 않고 통째로 옮김, false=떠 있는 표), `split`(`inline: false`일 때 쪽 넘김: `CELL` 셀 단위로 나눔, `TABLE` 표 단위, `NONE` 나누지 않음), `align`, `pad_pt`(셀 위아래 여백), `word_wrap`(셀 글 한글 줄 나눔 `word`·`char`), `keep_with_next`, `table_align` | 표 만들기 |
| `table.insert_row` / `table.insert_col` | `table`, `cell`, `where`(above·below / left·right), `count` | 줄·셀 넣기 |
| `table.delete_row` / `table.delete_col` | `table`, `cell` | 줄·셀 지우기 |
| `table.merge` | `table`, `cells` | 셀 합치기 |
| `table.split` | `table`, `cell`, `rows`, `cols` | 셀 나누기 |
| `table.fill` | `table`, `cells`, `color`(없으면 배경 지움) | 셀 배경 |
| `table.border` | `table`, `cells`, `line`(solid·dash·dot·double·none) `width`("0.4mm") `color` `sides`(all·outside·inside·left,top…) | 셀 테두리 |
| `table.align` | `table`, `cells`, `h`(left·center·right) `v`(top·middle·bottom) | 셀 정렬 |
| `table.cell_text` | `table`, `cell`, `text` | 셀 글 바꾸기 |
| `image` | 자리, `path`, `width_mm`/`height_mm`(하나만 주면 비율 유지), `float`("front" 글 앞·"behind" 글 뒤), `over`(이 글 위에 겹침, `nth` 기본 마지막), `dx_mm`·`dy_mm`(미세 조정) | 그림 넣기. 도장·서명은 `{"op":"image","path":"도장.png","width_mm":15,"over":"인)"}` — 그 글을 품은 문단에 글 앞으로 띄워 가운데를 맞춘다(직접 경로, 위치는 어림이라 쪽 그림으로 확인) |
| `header` / `footer` | `text`, `page`(both·odd·even), `align` | 머리말·꼬리말(있으면 글을 바꿈) |
| `page_number` | `pos`(bottom-center 등 11가지), `format`(digit·circle·roman·roman-small·latin·latin-small·hangul·hanja), `side`("-") | 쪽 번호 |
| `page_hide` | 자리(기본 첫 쪽), `header` `footer` `page_number` `master` `border` `fill` | 그 쪽 감추기(표지) |
| `page_number_restart` | 자리(`after`·`before`·`para_end`·`at`, 기본 문서 끝), `number`(기본 1) | 그 문단이 놓인 쪽부터 쪽 번호를 새로 셈 |
| `page` | `paper`(A4·A3·A5·B4·B5·Letter·Legal) 또는 `width_mm`·`height_mm`, `landscape`, `margins_mm`{left,right,top,bottom,header,footer,gutter} | 쪽 설정 |
| `field` | 자리, `name`, `text`, `help` | 누름틀 만들기 |
| `fill` | `fields`: {이름: 값} | 누름틀 채우기 |
| `footnote` / `endnote` | 자리, `text` | 각주·미주 |
| `merge` | `file`, `break`(page·section·para) | 다른 문서를 끝에 합치기(붙는 문서의 구역 설정 유지) |
| `memo` | `find`(+`nth`, 기본 첫째) 또는 `para`, `text` | 그 글에 메모 달기. **한컴 경로 전용**(아래 명령 모두 같음, `--engine com`) |
| `bookmark` / `bookmark.list` | 자리나 `find`, `name` / 없음 | 책갈피 넣기(같은 이름이 있으면 실패) / 책갈피 이름 보이기 |
| `ruby` | `find`(+`nth`), `text`, `below`(true면 아래) | 덧말(글 위에 작은 글) |
| `toc` | 자리(기본 문서 처음), `levels`(기본 3), `title`(기본 "차례") | 개요 1~n 스타일·개요 수준 문단으로 차례(제목과 쪽 번호, `차례 n` 스타일). 한컴 차례 필드가 아니라 글로 넣은 차례이고 결과 줄에 그렇게 적는다. `field: true`는 한컴 2024의 MakeContents가 개요 차례에서 멈춰 실패한다 |
| `caption` | `table`: n 또는 `image`: n 또는 `after`: "글"(그 뒤 첫 그림), `text` | 표·그림 캡션(번호는 한글이 붙임) |
| `track_changes` | `do`: state(기본)·accept_all·reject_all·on·off | 변경 내용 기록 상태 보기, 켜기·끄기(`IsTrackChange` 값을 바꿈, 켠 동안 고친 글은 변경으로 기록됨), 모두 받기·버리기 |
| `action` | `name`, `items`(파라미터셋 항목, 하위 셋은 dict), 대상이나 자리 | **한컴 경로 전용.** 한컴 액션 1,667개 중 아무거나. 이름·셋·항목은 `actions <검색어> --items`. `expect`(`{"ctrl":"fn","delta":1}`·`{"chars":"+"}`·`{"pages":0}`·`{"format":true}`·`{"bold":"+"}`·`{"size":"15pt"}`·`{"align":"가운데"}`, 모양 키는 bold·italic·underline·strike·size·color·font·align·line_spacing·indent·left)가 어긋나면 실패, `timeout`(초, 기본 8) 넘게 대화상자가 열려 있으면 닫고 실패 |

`form-map`·`form-fill`은 위 ops를 만들어 주는 단축 명령이다(SKILL.md 「양식 채우기」): 라벨·머리 이름을 `table.cell_text`·`table.insert_row`·`fill`·`replace`로 바꾼다.

## 단위
글자 크기는 pt, 여백·너비는 mm, 문단 위아래 간격은 pt, 줄 간격은 %. 색은 `"#RRGGBB"`.

## 결과 줄 (한컴 경로)
`action`과 위의 새 명령은 앞뒤로 쪽 수·본문 글자 수·개체 수(표·각주·미주·메모·책갈피·덧말·그림 등)를 세어 결과 줄에 바뀐 것을 쓴다. 예: `액션 InsertFootnote: 글자 +7, 자동 번호 +1, 각주 +1`. 글자·문단 모양도 세어 `액션 CharShape: 굵게 +5자`, `크기 15pt +4자`, `정렬 가운데 +22자`처럼 쓰고, 이름을 댈 수 없는 모양 변화는 `글자 모양 바뀜 n자`·`문단 모양 바뀜 n자`로 쓴다. 아무것도 안 바뀌면 `바뀐 것 없음`. 새 명령은 넣은 것이 늘지 않으면 실패한다.
