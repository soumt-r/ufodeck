# UFO Deck — 계획 (초안)

UFOverlay 애드온으로 VR에서 쓰는 버튼 덱 + 데스크톱 설정 창. 웹 기술 없이
Rust + Win32 + Direct2D/DirectWrite만 사용. 단일 exe (`UfoDeck.exe`).

## 실행 모드

| 실행 | 동작 |
|---|---|
| `UfoDeck.exe` | VR 덱 (화면 밖 창, 클래스 `UFOverlay.Addon.UfoDeck`) |
| `UfoDeck.exe --settings` | 데스크톱 설정 창 (일반 화면 창) |
| `UfoDeck.exe --onscreen` | 덱을 화면 위에 띄워 헤드셋 없이 확인 |

덱의 톱니 버튼 → `--settings`로 자기 자신을 실행 (이미 열려 있으면 그 창을 앞으로).

## 구조 (src/)

- `main.rs` — 인자 분기, DPI 인식, 단일 인스턴스(이름 있는 뮤텍스)
- `gfx.rs` — D3D11 + 플립 모델 스왑체인 + D2D 디바이스 컨텍스트, ReUI 토큰, 글꼴(Pretendard → Segoe UI), 아이콘(Segoe Fluent Icons → MDL2), PNG 아이콘은 WIC(윈도우 내장)
- `deck.rs` — VR 덱 창: 샘플의 입력 처리(포인터별 hover/press, 휠 누적, MA_NOACTIVATE, PeekMessage 묶음 후 1회 그리기, Present(0))
- `config.rs` — 설정 파일 읽기/쓰기 (UFOverlay의 `tinytoml.rs` 재사용 + 작은 writer)
- `actions.rs` — 액션 실행 (별도 워커 스레드: 지연/시퀀스가 UI를 막지 않게)
- `settings_ui.rs` — 설정 창
- `obs.rs` — (선택) OBS WebSocket v5 클라이언트

## 설정 파일 `UfoDeck.toml` (exe 옆)

```toml
[deck]
cols = 4
rows = 3
start_page = "main"

[[page]]
id = "main"
title = "메인"

[[page.button]]
pos = 0                 # 행 우선 인덱스
kind = "toggle"         # button | toggle | knob
label = "마이크"
icon = "E720"           # Segoe Fluent Icons 코드포인트, 또는 icon_file = "icons/mic.png"
icon_on = "EC54"
label_on = "켜짐"
style = "default"       # default | accent | quiet
actions = [ { hotkey = "Ctrl+Shift+M" } ]
actions_off = [ { hotkey = "Ctrl+Shift+M" } ]   # 토글이 꺼질 때 (생략하면 actions)
```

액션 종류: `hotkey`(조합키, 여러 개면 순서대로), `launch`(앱/파일 + 인자), `url`, `run`(명령, 콘솔 숨김),
`text`(유니코드 입력 — 한글 포함), `page`(페이지 이동/뒤로), `delay`(ms), 그리고 (선택) `obs`.
버튼 하나에 액션 목록 = 멀티 액션 시퀀스.

덱은 파일 변경을 감시(`FindFirstChangeNotification`, 폴링 없음)해서 저장 즉시 다시 그림.

## 덱 화면

- 타일 235×112, 간격 12, 반경 14 (ReUI). 창 크기 = 열/행에서 계산 (0.6 mm/px → 4×3이면 약 61×45 cm 패널; 타일 크기 배율 옵션 제공)
- 상단 줄: 페이지 제목 · 페이지 점 · 뒤로 · 톱니
- 토글: 켜지면 흰 바탕(accent)에 검은 글자. 버튼: 누를 때 잠깐 반전 (샘플과 동일)
- 노브: 휠(120 = 1단계)/드래그로 값 변경, 단계마다 액션 실행

## 측정 목표

릴리스 빌드, BelowNormal, `cargo -j 6`. 유휴 CPU ≈ 0 ms/s (이벤트 대기만), 포인팅 중 CPU ms/s, exe 크기(목표 < 500 KB) 측정해 README에 기록.

## 결정 (2026-12-08)

1. 설정 창: Direct2D로 전체를 그리고, 글자 입력칸만 다크 색을 입힌 Win32 EDIT (한글 IME 그대로)
2. OBS WebSocket v5: 첫 버전에 포함
3. 노브: 단계마다 키 전송, 시스템 마스터 볼륨, 앱별 볼륨, OBS 입력 볼륨

## 상태 (2026-12-08)

첫 버전 구현 완료. 데스크톱에서 검증: 화면 밖 캡처, 두 손 포인터 입력, 액션 실행, 설정 창 편집 → 자동 저장 → 덱 즉시 반영,
가짜 OBS 서버로 WebSocket 인증·상태. 측정은 README 참고. 남은 확인: 실제 VR(UFOverlay), 실제 OBS, 게임에 단축키 입력.

## 방향 바꿈 (2026-12-08): VRChat 일반 유저 먼저

VRChat 유저는 방송인보다 일반인이 많아서, 기본 덱과 문서를 VRChat·Discord 중심으로 바꿈. OBS는 남기되 "고급"으로.

- 새 액션: `vrc-mute`, `vrc-chat`, `vrc-param 이름 [값]`, `osc /주소 [값]` (UDP OSC, `src/osc.rs`)
- 노브 대상 `avatar` (float 파라미터, `param`), `[osc]` 설정 (host, port 9000, receive, receive_port 9001)
- "VRChat 상태 따라가기": 9001에서 받아 MuteSelf·버튼이 쓰는 파라미터만 반영, `/avatar/change`에 초기화
- 빈 칸의 "바로 쓰는 버튼" 10종 (VRChat 마이크·채팅박스·아바타 토글/슬라이더, Discord 마이크·헤드셋·볼륨, VRChat·전체 볼륨, 음악)
- 검증: 포트 9100 리스너로 송신 형식 확인, 가짜 MuteSelf로 수신 확인. 실제 VRChat(9000)에는 보내지 않음.
  남은 확인: 실제 VRChat에서 마이크·채팅박스·파라미터, Discord 단축키.

## 다듬기 (2026-12-08): i18n, OSCQuery, 설정 창 정리

- i18n: UFOverlay와 같은 언어 팩 형식 (`i18n/lang/{ko,en,ja}.toml`, `tr("id")`), exe 옆 `i18n\lang\`로 덮어쓰기·추가.
  `[deck] language = "auto"`는 UFOverlay의 ufoverlay.ini 언어 → Windows 언어 순. 텍스트 로캘도 언어를 따름 (일본어 폰트 대체).
  테스트가 팩마다 빠진 id, 코드가 쓰는 모르는 id를 잡음.
- OSCQuery (`src/oscq.rs`, `[osc] oscquery = true` 기본): Windows DNS-SD API로 `VRChat-Client-*` 찾기 →
  HOST_INFO로 OSC 포트, `/avatar`로 지금 파라미터 값 (시작·아바타 변경 때 맞춤). 덱은 `_oscjson._tcp` + `_osc._udp`
  등록, HTTP는 HOST_INFO와 `/avatar` 트리. Windows mDNS는 PC 자기 이름의 A 레코드(LAN 주소)만 내므로 0.0.0.0에서
  듣고 같은 PC만 받음 → 방화벽 창이 한 번 뜰 수 있음(취소해도 동작).
- 설정 창: 위쪽 탭 [버튼 | 설정]. 버튼 탭은 페이지·미리보기·편집만, 설정 탭은 VRChat·덱·언어·OBS·파일 카드 + 미리보기.
  아이콘 코드 입력칸 대신 "아이콘 고르기". VRChat 파라미터 이름 옆 ▾로 지금 아바타의 파라미터 목록.
- 한 exe 위치마다 덱 하나·설정 창 하나 (경로 해시로 뮤텍스·창 클래스), debug 빌드 창 제목에 "(dev)".
- 검증: 실제 VRChat이 덱을 찾아 `/`, `/?HOST_INFO`를 요청함, 덱이 VRChat에서 MuteSelf를 읽어 시작 상태를 맞춤,
  광고한 임의 포트로 보낸 OSC가 타일에 반영됨, 실제 VRChat이 광고한 포트로 아바타 파라미터를 보냄 (5초 안에 도착).
  VRChat은 HOST_INFO의 127.0.0.1이 아니라 PC의 LAN 주소로 보내므로 0.0.0.0에서 듣는 게 필요함.

## 벤토 타일 (2026-12-08)

- 버튼마다 `size = "WxH"` (`Button.w/h`, 기본 1x1). 버튼 번호는 왼쪽 위 칸. `Page::cover`가 칸 → 주인 슬롯을 계산
  (슬롯 순서로 차지, 겹치면 뒤엣것을 자르거나 숨김 — 손으로 고친 파일도 깨지지 않게). `gfx::tiles`가 그리기·히트 테스트에 씀.
- `Page::place`: 옮기기·키우기. 1×1끼리는 예전처럼 맞바꿈, 아니면 걸리는 타일을 첫 빈 자리로 옮기되 절대 줄이지 않음.
  자리가 없으면 실패 → 설정 창 크기 선택에서 회색. 새 타일은 빈 칸으로만 커짐 (다른 타일을 밀지 않음).
- 크기: 1×1, 2×1, 3×1, 1×2, 2×2, 4×2. 2칸 높이면 아이콘 40·이름 21, 노브 값 34, 막대 6px. 넓으면 노브 값 17·막대 4px.
- 위젯 `type = "clock"`: 시간(GetTimeFormatEx, 초 없음) + 긴 날짜, UI 언어 로캘. 화면에 있을 때만 다음 분까지 타이머 하나.
- 기본 음악 페이지: 재생/일시정지 2×2 강조.
- 검증: 설정 창에서 크기 바꾸기·끌어 옮기기·빈 칸에 시계 추가 (스크린샷), 덱 시계가 입력 없이 분이 바뀌며 다시 그려짐,
  테스트 `bento_cover_and_place`. release 595,968 B, 쉴 때 0.5–0.8 ms/s, 두 손 90 Hz 14.8–18.7 ms/s (이전과 같은 범위).

## 기본 덱 다시 짬 (2026-12-08)

- 4 × 3. 메인: VRChat 마이크 2×2, 전체 볼륨 2×1, VRChat 볼륨 2×1, Discord 마이크·헤드셋, Discord 볼륨 2×1.
  음악: 재생/일시정지 2×2(강조), 이전, 다음, 소리 끄기 2×1, 전체 볼륨 4×1. 채팅: 채팅박스 메시지 6개(2×1).
- 폴더 버튼 대신 위쪽 `‹ ›`로 페이지 이동. 시계는 손목에 있어서 기본 덱에는 넣지 않음 (빈 칸 메뉴에 있음).
- 크기 목록에 4×1 추가. 테스트 `starter_deck_tiles_fit`가 기본 덱 타일이 잘리거나 숨지 않는지 확인.
- README를 스크린샷(docs/images) 중심으로 다시 씀, 긴 참고 내용은 접어 둠.
