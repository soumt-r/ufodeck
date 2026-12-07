<p align="center">
  <img src="assets/ufodeck.png" width="128" alt="UFO Deck 마스코트: 작은 버튼 덱에 빔을 쏘는 UFOverlay 외계인">
</p>

<h1 align="center">UFO Deck</h1>
<p align="center">VR 안에서 손으로 누르는 작은 버튼 덱이에요. <a href="https://github.com/soumt-r/UFOverlay">UFOverlay</a> 애드온으로 동작해요.<br>
헤드셋을 벗지 않고 마이크, 볼륨, Discord를 다룰 수 있어요.</p>
<p align="center"><a href="README.md">English</a></p>

<p align="center">
  <img src="docs/images/deck-main-ko.png" width="640" alt="기본 덱: 큰 VRChat 마이크, 전체·VRChat·Discord 볼륨 노브, Discord 마이크와 헤드셋">
</p>

> 아직 초기 단계의 개인 프로젝트예요. 제 환경에서는 잘 돌아가지만 여러 환경에서
> 충분히 테스트하지는 못했어요. 버그 제보나 의견은 언제든 환영해요.

## 할 수 있는 것

- **큼직한 VRChat 마이크 버튼.** OSC로 직접 보내서 게임 창이 포커스를 잃어도 동작하고, 게임 안에서 음소거하면 덱 버튼도 같이 바뀌어요.
- **볼륨 노브.** PC 전체, VRChat, Discord, 또는 Windows 볼륨 믹서에 있는 아무 앱이나. 스틱으로 돌리고, 누르면 음소거예요.
- **Discord 마이크·헤드셋 음소거.** Discord 단축키를 거쳐요.
- **채팅박스 메시지.** 마이크를 끈 날에: 인사, 자리 비움, 고마워요, 잘 자요 …
- **음악 조작**, 아바타 토글·슬라이더, 단축키, 앱이나 링크 열기도 돼요.
- **VRChat을 알아서 찾아요** (OSCQuery). 포트를 맞출 필요가 없고, 다른 OSC 앱과 같이 써도 돼요.
- **PC에서 꾸미기.** 미리보기가 있는 설정 창에서 버튼을 1×1부터 4×2 크기로 배치해요.
- **한국어 · 日本語 · English.** 다른 언어는 TOML 파일로 추가할 수 있어요.

<p align="center">
  <img src="docs/images/deck-music-ko.png" width="400" alt="음악 페이지: 큰 재생/일시정지, 이전, 다음, 소리 끄기, 전체 볼륨">
  &nbsp;
  <img src="docs/images/deck-chat-ko.png" width="400" alt="채팅 페이지: 채팅박스 메시지 여섯 개">
</p>
<p align="center"><img src="docs/images/settings.png" width="640" alt="설정 창: 페이지 목록, 미리보기, 고른 버튼 편집"></p>

## 가볍게 유지하기

UFOverlay처럼 게임하는 동안 자원을 최대한 적게 쓰는 게 목표예요. 작은 exe 하나(약 610 KB)에,
Direct2D로 직접 그리고 브라우저나 UI 프레임워크는 쓰지 않아요.

제 컴퓨터에서 잰 값이에요(RTX 4060 노트북, release 빌드, VRChat 실행 중). 환경마다 다를 수 있어요.

| 상태 | CPU | 메모리 |
|---|---|---|
| 아무것도 안 할 때 | 초당 ~0.5–0.8 ms | ~56 MB |
| 두 손으로 덱 위를 90 Hz로 훑을 때 | 초당 ~15–19 ms | ~56 MB |

메모리는 대부분 그래픽 드라이버 몫이에요. 주된 방법은 이래요.

- 바뀐 게 없으면 다시 그리지 않아요. 계속 확인하지 않고 메시지가 올 때까지 기다려요.
- OSC 수신은 따로 쉬고 있다가, 버튼이 보여 주는 값이 왔을 때만 덱을 깨워요.
- 액션은 작업 스레드에서 돌아서, 오래 걸리는 액션이 손 입력을 막지 않아요.

## 설치

필요한 것: Windows 10 또는 11, SteamVR, [UFOverlay](https://github.com/soumt-r/UFOverlay).

1. [Releases](https://github.com/soumt-r/ufodeck/releases)에서 `UfoDeck.exe`를 받아요.
2. UFOverlay의 `addons` 폴더에 넣어요 (UFOverlay 설정 → 애드온 → **열기**).
3. 같은 목록에서 **UfoDeck**을 켜면 UFOverlay 메뉴에 덱이 나타나요.
4. VRChat: 액션 메뉴 → 옵션 → OSC → **켜기**.
5. Discord 버튼을 쓰려면 Discord에 단축키 두 개를 추가해요 (사용자 설정 → 단축키):
   **마이크 음소거 전환** → `Ctrl+Shift+F9`, **헤드셋 음소거 전환** → `Ctrl+Shift+F10`.

`UfoDeck.exe`를 더블클릭처럼 직접 실행하면, UFOverlay가 켜는 애드온이라 정말 실행할지 먼저 물어봐요. 덱이 이미 켜져 있을 때 더블클릭하면 설정 창이 열려요.

처음 켤 때 Windows 방화벽 창이 한 번 뜰 수 있어요. 연결은 이 PC 안에서만 하니까 **취소**해도 괜찮아요.

## 조작

| 하고 싶은 것 | 방법 |
|---|---|
| 버튼 누르기 | 가리키고 트리거 |
| 노브 돌리기 | 가리키고 스틱 위/아래 (또는 트리거를 누른 채 위아래로 끌기) |
| 노브로 음소거 | 끌지 않고 누르기 |
| 페이지 넘기기 | 위쪽 `‹` `›` |
| 설정 열기 | 오른쪽 위 ⚙ (PC 화면에 열려요) |

두 손을 동시에 쓸 수 있어요. 헤드셋 없이 보고 싶으면 `UfoDeck.exe --onscreen`으로 실행해요.

## 기본 덱

| 페이지 | 들어 있는 것 |
|---|---|
| 메인 | VRChat 마이크 · 전체 볼륨 · VRChat 볼륨 · Discord 마이크 / 헤드셋 · Discord 볼륨 |
| 음악 | 재생/일시정지 · 이전 곡 · 다음 곡 · 소리 끄기 · 전체 볼륨 |
| 채팅 | 채팅박스 메시지 여섯 개: 인사, "마이크가 꺼져 있어서 채팅으로 말할게요", 자리 비움, 다녀옴, 고마워요, 잘 자요 |

전부 설정 창(`UfoDeck.exe --settings` 또는 덱의 ⚙)에서 바꿀 수 있어요. 칸을 눌러 고치고, 끌어서 옮기고,
**크기**를 고르면 돼요. 빈 칸을 고르면 바로 쓰는 버튼 목록이 나와요. 바꾸는 즉시 저장되고 VR 덱이 바로 다시 읽어요.

## 버튼과 액션

종류: **버튼**(액션 실행), **토글**(켜짐/꺼짐, 켜진 동안 흰색), **노브**(볼륨, 아바타 파라미터, 단계마다 키 전송),
**시계**. 버튼 하나에 액션을 여러 개 넣으면 차례로 실행돼요.

| 액션 | 파일에 쓰는 형태 |
|---|---|
| VRChat 마이크 | `vrc-mute` |
| VRChat 채팅박스 | `vrc-chat 안녕하세요!` |
| 아바타 파라미터 | `vrc-param Hat` (토글이면 true/false), `vrc-param Hat true` |
| 단축키 | `key Ctrl+Shift+M` (설정 창의 **키 기록**으로도) |
| 앱·파일·링크 열기 | `launch "C:\경로\앱.exe" 인자`, `url https://…` |
| 글자 입력, 명령 실행 | `type 안녕하세요`, `run 명령` |
| 페이지 | `page 이름`, `page-back`, `page-next`, `page-prev` |
| 기다리기, PC 소리 끄기 | `wait 500`, `mute` |
| OSC 직접 | `osc /주소 값` |

VRChat이 켜져 있으면 파라미터 이름 옆 `▾`가 지금 입은 아바타의 파라미터 목록을 보여 줘요.
방송이나 녹화를 한다면 설정 창에서 OBS에 연결할 수도 있어요 (장면, 녹화/방송, 입력 음소거와 볼륨).

<details>
<summary>배치 파일</summary>

배치는 exe 옆 `UfoDeck.toml`에 저장되고, 직접 고쳐도 돼요.

```toml
[deck]
columns = 4
rows = 3
language = "auto"        # auto | ko | en | ja

[osc]
oscquery = true          # VRChat 자동 연결; 끄면 보내기 9000, 받기 9001

[page.1]
name = "메인"

[page.1.button.1]        # 1 = 왼쪽 위, 가로 순서. 큰 타일은 왼쪽 위 칸 번호
type = "toggle"          # button | toggle | knob | clock
size = "2x2"             # 가로 x 세로 칸 수
label = "VRChat 마이크"
note = "켜짐"
note_on = "음소거"
icon = "E720"            # Segoe Fluent Icons 코드, 또는 image = "icons/mic.png"
icon_on = "EC54"
actions = ["vrc-mute"]

[page.1.button.3]
type = "knob"
size = "2x1"
label = "Discord 볼륨"
target = "app"           # master | app | avatar | keys | obs
app = "discord.exe"
step = 2.0
```
</details>

## 언어

UI 문장은 [`i18n/lang/`](i18n/lang/)의 TOML 파일에 있고, UFOverlay와 같은 형식이에요. exe 옆 `i18n/lang/`에 파일을
넣으면 다시 빌드하지 않고 번역을 고치거나 언어를 추가할 수 있어요. **자동**은 UFOverlay의 언어를, 없으면 Windows
언어를 따라요.

## 소스에서 빌드

```powershell
cargo build --release        # target\release\UfoDeck.exe
cargo test
```

Rust(MSVC 툴체인)만 있으면 돼요. `cargo test -- --ignored live`는 Windows의 실제 mDNS로 테스트해요
(하나는 실행 중인 VRChat을 기다려요).

애드온을 만드는 분께: UFOverlay의 [애드온 가이드](https://github.com/soumt-r/UFOverlay/blob/main/docs/ADDONS.md)를
따라요. 소스 구조는 [English README](README.md#build-from-source)에 있어요.

## 알려진 한계

- 지금까지는 주로 PC 한 대에서 VRChat으로만 테스트했어요.
- Discord 음소거는 위 단축키로만 돼요. Discord가 다른 앱에 다른 방법을 열어 두지 않았어요.
- 단축키 버튼은 포커스된 창(보통 게임)으로 가요.
- 기본 배치와 타일 크기가 모든 헤드셋에 맞지는 않을 수 있어요.

## 라이선스

MIT, [LICENSE](LICENSE)를 보세요. windows-rs(MIT)와 UFOverlay(MIT)의 코드를 써요.

UFO Deck은 독립 프로젝트이며 VRChat Inc. 또는 Discord Inc.와 관계가 없고 보증받지 않았어요.
