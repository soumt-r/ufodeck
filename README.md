# UFO Deck

[한국어](#한국어) · [English](#english)

VR 안에서 손으로 누르는 버튼 덱. VRChat 마이크·채팅박스·아바타 토글, Discord 음소거, 앱별 볼륨을
헤드셋을 벗지 않고 다룹니다. [UFOverlay](https://github.com/soumt-r/UFOverlay) 애드온으로 동작하고,
데스크톱 설정 창에서 버튼을 꾸밉니다. 한국어·English·日本語. Rust + Win32 + Direct2D, 웹 기술 없음, exe 하나 (약 560 KB).

A button deck you press with your hands in VR: VRChat mic, chatbox and avatar toggles, Discord mute
and per-app volume without taking the headset off. It runs as a [UFOverlay](https://github.com/soumt-r/UFOverlay)
add-on and you set it up in a desktop settings window. Korean, English, Japanese. Rust + Win32 + Direct2D, no web runtime, one exe (about 560 KB).

---

## 한국어

### 설치

1. `UfoDeck.exe`를 UFOverlay의 `addons` 폴더에 넣습니다 (설정 → 애드온 → **열기**).
   `addons\UfoDeck.exe` 또는 `addons\UfoDeck\UfoDeck.exe` 둘 다 됩니다.
2. UFOverlay 설정 → 애드온에서 **UfoDeck**을 켭니다. 메뉴의 애드온 목록에 덱이 나타납니다.
3. VRChat에서 **액션 메뉴 → 옵션 → OSC → 켜기**. (마이크·채팅박스·아바타 버튼에 필요)
4. 처음 실행하면 exe 옆에 `UfoDeck.toml`(덱 설정)이 기본 덱으로 만들어집니다.

### 기본 덱

처음 덱에는 바로 쓸 수 있는 버튼이 들어 있습니다.

| 메인 페이지 | |
|---|---|
| VRChat 마이크 | 게임 안 마이크 켜기/끄기 (OSC) |
| Discord 마이크 · Discord 헤드셋 | `Ctrl+Shift+F9` · `Ctrl+Shift+F10` 전송 (아래 Discord 설정 참고) |
| 전체 볼륨 · Discord 볼륨 | 노브. 휠(스틱)로 돌리고, 누르면 음소거 |
| 인사 | 채팅박스에 "안녕하세요!" 띄우기 |
| 아바타 › | 아바타 토글 · 슬라이더 페이지 |
| 음악 › | 이전 · 재생/일시정지 · 다음 · 소리 끄기 |

### VRChat

VRChat의 OSC로 직접 보냅니다. 키보드 단축키가 아니라서 게임 창이 포커스를 잃어도 동작합니다.

- **마이크** (`vrc-mute`): 게임 안 마이크 켜기/끄기.
- **채팅박스** (`vrc-chat 글`): 머리 위 채팅박스에 바로 표시. 최대 144자, `\n`은 줄바꿈.
- **아바타 파라미터** (`vrc-param 이름 [값]`): 옷·소품 토글은 값을 비워 두고 토글 버튼으로 만들면 켤 때 `true`,
  끌 때 `false`를 보냅니다. 값을 쓰면 그 값을 보냅니다 (`true`, `3`, `0.5`).
  슬라이더(float 파라미터)는 노브의 대상을 **아바타**로 두면 휠 한 칸마다 `step`%씩 움직입니다.
- **OSC 직접** (`osc /주소 [값]`): 다른 OSC 앱용.

파라미터 이름은 VRChat 아바타의 Expression Parameters에 있는 이름 그대로 씁니다 (대소문자 구분).
VRChat이 켜져 있으면 이름 칸 옆 `▾` 버튼이 지금 입은 아바타의 파라미터 목록을 보여 줍니다.

**자동 연결 (OSCQuery, 기본으로 켜짐)**: 포트를 맞출 필요가 없습니다. 덱이 VRChat을 찾아 보낼 곳을 알아내고,
자기가 받을 곳도 알려서 VRChat이 덱으로 직접 보내게 합니다. 고정 포트 9001을 쓰지 않으니 심박계, 채팅박스 앱 같은
다른 OSC 앱과 함께 써도 됩니다. 설정 창 → 설정 → VRChat에 "VRChat에 연결됨"이 보이면 된 것입니다.
처음 한 번 Windows 방화벽 창이 뜰 수 있는데, 연결은 이 PC 안에서만 하므로 **취소**해도 동작합니다.

**VRChat 상태 따라가기**: 켜면 게임 안에서 마이크를 끄거나 아바타 메뉴로 토글을 바꿔도 덱의 버튼이 같이 바뀝니다.
덱을 켜거나 아바타를 바꾸면 VRChat에서 지금 값을 읽어 와서 바로 맞춥니다.

자동 연결을 끄면 예전 방식(보내기 9000, 받기 9001)으로 동작합니다. 이때 9001은 한 앱만 쓸 수 있어서, 다른 OSC 앱이
이미 쓰고 있으면 덱 위쪽에 "OSC 받는 포트를 다른 앱이 쓰는 중"이 뜹니다.

### Discord

Discord는 외부 앱이 음소거를 바꾸는 공식 방법이 단축키뿐입니다.

1. Discord → 사용자 설정 → **단축키** → 단축키 추가.
2. 동작 **마이크 음소거 전환** → `Ctrl+Shift+F9`, **헤드셋 음소거 전환** → `Ctrl+Shift+F10`.
   (Discord 단축키는 Discord가 포커스를 갖고 있지 않아도 동작합니다.)
3. 다른 키를 쓰고 싶으면 설정 창에서 버튼의 단축키를 **키 기록**으로 바꾸고 Discord에도 같은 키를 넣습니다.

Discord 볼륨 노브는 Windows 볼륨 믹서에서 `discord.exe`의 소리만 조절합니다 (다른 앱도 같은 방식, 노브 → 앱).

### 설정 창

`UfoDeck.exe --settings`로 열거나, VR 덱 오른쪽 위 **톱니** 버튼을 누르면 데스크톱에 열립니다. 위쪽 탭이 둘입니다.

- **버튼**: 왼쪽은 페이지 목록, 가운데는 실제 덱과 같은 미리보기, 오른쪽은 고른 칸의 편집.
  칸을 눌러 고르고, 끌어서 옮기거나 바꿉니다. 빈 칸을 고르면 **바로 쓰는 버튼** 목록에서 VRChat 마이크, 채팅박스,
  아바타 토글·슬라이더, Discord 마이크·헤드셋·볼륨, 음악 재생 등을 한 번에 넣을 수 있습니다.
- **설정**: VRChat 연결, 덱 크기(가로 최대 8, 세로 최대 6)·위쪽 줄, 언어, OBS, 설정 파일. 옆에 미리보기가 같이 보입니다.
- 바꾸는 즉시 자동 저장되고, VR 덱이 바로 다시 읽습니다.
- 단축키: Ctrl+Z / Ctrl+Y 되돌리기, Ctrl+C / Ctrl+V 버튼 복사, Delete 삭제, 화살표로 칸 이동.

### 버튼 종류

| 종류 | 동작 |
|---|---|
| 버튼 | 누르는 순간 액션 실행, 잠깐 반전 |
| 토글 | 누를 때마다 켜짐/꺼짐. 켜진 동안 흰색. 켤 때와 끌 때 액션을 따로 지정 가능 |
| 노브 | 휠(스틱)이나 위아래 끌기로 조절. 전체 볼륨, 앱 볼륨, 아바타 파라미터, 또는 단계마다 키 전송. 끌지 않고 누르면 음소거(또는 지정한 액션) |

버튼 하나에 액션을 여러 개 넣으면 위에서부터 차례로 실행됩니다 (기다리기 포함).
페이지 이동 액션 하나만 있는 버튼은 폴더처럼 `›` 표시가 붙습니다.

### 액션

| 액션 | 파일에 쓰는 형태 | 설명 |
|---|---|---|
| VRChat 마이크 | `vrc-mute` | OSC |
| VRChat 채팅박스 | `vrc-chat 안녕하세요!` | OSC, 최대 144자 |
| 아바타 파라미터 | `vrc-param Toggle1`, `vrc-param Hat true` | OSC. 값을 비우면 토글 상태를 보냄 |
| 단축키 | `key Ctrl+Shift+M` | 지금 포커스된 앱(게임)에 키 조합 전송. 공백으로 여러 조합: `key Ctrl+K Ctrl+C` |
| 앱·파일 열기 | `launch "C:\경로\앱.exe" 인자` | exe 폴더 기준 상대 경로도 가능 |
| 웹 주소 | `url https://…` | `steam://`, `ms-settings:` 같은 주소도 됨 |
| 글자 입력 | `type 안녕하세요` | 한글 포함 유니코드 입력, `\n` 줄바꿈 |
| 명령 실행 | `run 명령` | cmd로 창 없이 실행 |
| 페이지 | `page 이름`, `page-back`, `page-next`, `page-prev` | |
| 기다리기 | `wait 500` | 밀리초 |
| 소리 끄기 | `mute` | 기본 출력 장치 음소거 전환 |
| OSC | `osc /주소 값` | 값: `true` `false` 정수 실수 또는 글자 |

키 이름: `Ctrl Shift Alt Win`, `A`–`Z`, `0`–`9`, `F1`–`F24`, `Enter Space Tab Esc Backspace Delete Insert Home End PageUp PageDown Up Down Left Right PrintScreen`,
`Num0`–`Num9`, `VolumeUp VolumeDown VolumeMute MediaPlayPause MediaNext MediaPrev MediaStop`, `HanEng Hanja`, 그리고 `` ; = , - . / [ ] \ ' ` ``.
설정 창의 **키 기록**을 누르고 키를 누르면 자동으로 채워집니다.

### 설정 파일

`UfoDeck.toml`은 사람이 읽고 고칠 수 있는 TOML입니다. 저장하면 VR 덱이 바로 반영합니다.

```toml
[deck]
columns = 4
rows = 2
scale = 1.0      # 패널 크기 (1.0 = 타일 235×112 px, 1 px ≈ 0.6 mm)
header = true
language = "auto"      # auto | ko | en | ja | i18n/lang 폴더에 넣은 언어

[osc]
oscquery = true        # VRChat 자동 연결 (끄면 아래 포트를 씀)
host = "127.0.0.1"
port = 9000            # VRChat이 받는 포트
receive = true         # VRChat 상태 따라가기
receive_port = 9001

[page.1]
name = "메인"

[page.1.button.1]          # 1 = 왼쪽 위, 가로 순서
type = "toggle"            # button | toggle | knob
label = "VRChat 마이크"
note = "켜짐"
note_on = "음소거"
icon = "E720"              # Segoe Fluent Icons 코드 (또는 image = "icons/mic.png")
icon_on = "EC54"
style = "default"          # default | accent | quiet
actions = ["vrc-mute"]

[page.1.button.2]
type = "toggle"
label = "모자"
actions = ["vrc-param Hat"]    # 켤 때 true, 끌 때 false

[page.1.button.3]
type = "knob"
label = "Discord 볼륨"
target = "app"             # master | app | avatar | keys | obs
app = "discord.exe"
step = 2.0                 # % (master/app/avatar)

[page.1.button.4]
type = "knob"
label = "머리 색"
target = "avatar"
param = "HairHue"          # float 파라미터 (0–1)
step = 5.0
```

### 언어

한국어, English, 日本語가 들어 있습니다. 설정 → 언어의 **자동**은 덱이 UFOverlay의 `addons` 폴더에 있으면
UFOverlay에서 고른 언어를, 아니면 Windows 언어를 따릅니다. 언어 파일은 UFOverlay와 같은 형식의 TOML
(`i18n/lang/ko.toml` 등)이라, exe 옆 `i18n\lang\` 폴더에 같은 이름으로 넣으면 고쳐 쓸 수 있고 새 이름이면
언어가 하나 늘어납니다 (다시 빌드할 필요 없음). 없는 문장은 영어로 나옵니다.

### 헤드셋 없이 확인

`UfoDeck.exe --onscreen`은 덱을 화면 위에 띄웁니다. 마우스로 누르고 휠을 돌려 볼 수 있습니다.

### 그 밖에: OBS

녹화나 방송을 한다면 OBS 28 이상에 내장된 WebSocket 서버(도구 → WebSocket 서버 설정)를 켜고, 설정 창 왼쪽
**설정 탭 → OBS (녹화·방송) → OBS에 연결**을 켠 뒤 비밀번호를 넣습니다. 그러면 액션 `obs-scene 장면`, `obs-record`, `obs-stream`,
`obs-replay`, `obs-mute 입력`과 노브 대상 **OBS**(입력 볼륨, `step`은 dB)를 쓸 수 있고, 연결되면 장면·입력 목록을
`▾` 버튼으로 고릅니다. 녹화·방송·음소거 토글은 OBS의 실제 상태를 따라 켜지고, 장면 버튼은 그 장면이 송출 중일 때
켜집니다. 로컬 접속 전용(TLS 없음)이며, OBS가 꺼져 있으면 5초마다 다시 연결을 시도합니다.

---

## English

### Install

1. Put `UfoDeck.exe` in UFOverlay's `addons` folder (Settings → Add-ons → **Open**), as
   `addons\UfoDeck.exe` or `addons\UfoDeck\UfoDeck.exe`.
2. Switch **UfoDeck** on under Settings → Add-ons in UFOverlay. The deck shows up in the menu's add-on list.
3. In VRChat, open the **Action Menu → Options → OSC → Enabled** (needed for the mic, chatbox and avatar buttons).
4. On first run it writes `UfoDeck.toml` (the layout) next to the exe, with a starter deck.

### Starter deck

| Main page | |
|---|---|
| VRChat mic | In-game mic on/off (OSC) |
| Discord mic · Discord headset | Sends `Ctrl+Shift+F9` · `Ctrl+Shift+F10` (see Discord below) |
| Master volume · Discord volume | Knobs: turn with the wheel (thumbstick), press to mute |
| Hello | Puts "안녕하세요!" in the chatbox |
| Avatar › | A page of avatar toggles and a slider |
| Music › | Previous · play/pause · next · mute |

### VRChat

Buttons talk to VRChat over OSC, not keyboard shortcuts, so they work even when the game window is not focused.

- **Mic** (`vrc-mute`): toggles the in-game mic.
- **Chatbox** (`vrc-chat text`): shows text in the chatbox above your head. Up to 144 characters, `\n` for a new line.
- **Avatar parameter** (`vrc-param name [value]`): for outfit and prop toggles, leave the value empty on a toggle
  button; it sends `true` when turned on and `false` when turned off. With a value it sends that value
  (`true`, `3`, `0.5`). For sliders (float parameters), set a knob's target to **Avatar**; each wheel notch moves it by `step` %.
- **Raw OSC** (`osc /address [value]`): for other OSC apps.

Parameter names are the ones in the avatar's Expression Parameters, case-sensitive. While VRChat is running,
the `▾` next to the name lists the parameters of the avatar you are wearing.

**Connect automatically (OSCQuery, on by default)**: no ports to set. The deck finds VRChat and where it takes OSC,
and advertises where the deck listens, so VRChat sends straight to it. It doesn't take the fixed port 9001, so other
OSC apps (heart-rate, chatbox apps) keep working alongside. Settings → VRChat shows "Connected to VRChat" when it works.
Windows Firewall may ask once; everything stays on this PC, so **Cancel** is fine.

**Follow VRChat's state**: muting in the game or flipping a toggle from the avatar menu updates the deck too. When
the deck starts or you change avatars, it reads the current values from VRChat and matches them at once.

With automatic connection off, the classic ports are used (send 9000, receive 9001). Only one app can listen on 9001;
if another OSC app already does, the deck's top bar says the receive port is in use.

### Discord

The only supported way for another app to mute Discord is a keybind.

1. Discord → User Settings → **Keybinds** → Add a Keybind.
2. **Toggle Mute** → `Ctrl+Shift+F9`, **Toggle Deafen** → `Ctrl+Shift+F10`.
   (Discord keybinds work while Discord is in the background.)
3. To use other keys, change the button's hotkey with **Record** in the settings window and set the same keys in Discord.

The Discord volume knob changes only `discord.exe` in the Windows volume mixer. Any other app works the same way (knob → App).

### Settings window

Open it with `UfoDeck.exe --settings`, or press the **gear** at the top right of the deck in VR; it opens on the
desktop. It has two tabs:

- **Buttons**: pages on the left, a live preview drawn by the same code as the deck in the middle, the selected slot's
  editor on the right. Click a slot to edit it, drag to move or swap. An empty slot offers **ready-made buttons**:
  VRChat mic, chatbox, avatar toggle and slider, Discord mic, headset and volume, music and more, in one click.
- **Settings**: VRChat connection, deck size (up to 8 × 6) and top bar, language, OBS and the config file, next to the preview.
- Every change saves by itself and the VR deck reloads it at once.
- Keys: Ctrl+Z / Ctrl+Y undo/redo, Ctrl+C / Ctrl+V copy a button, Delete removes, arrow keys move between slots.

### Button kinds

| Kind | What it does |
|---|---|
| Button | Runs its actions on press and flashes |
| Toggle | On / off on each press, lit while on. Separate actions for turning on and off |
| Knob | Turned with the wheel (thumbstick) or by dragging up/down: master volume, an app's volume, an avatar parameter, or keys per step. A press without dragging mutes (or runs its actions) |

Several actions on one button run top to bottom, waits included. A button whose only action is a page
jump gets a `›` like a folder.

### Actions

| Action | In the file | Notes |
|---|---|---|
| VRChat mic | `vrc-mute` | OSC |
| VRChat chatbox | `vrc-chat hello!` | OSC, up to 144 characters |
| Avatar parameter | `vrc-param Toggle1`, `vrc-param Hat true` | OSC. Empty value sends the toggle's state |
| Hotkey | `key Ctrl+Shift+M` | Sent to the focused app (the game). Several chords: `key Ctrl+K Ctrl+C` |
| Open app or file | `launch "C:\path\app.exe" args` | Paths relative to the exe folder work |
| URL | `url https://…` | Also `steam://`, `ms-settings:` and so on |
| Type text | `type hello` | Any Unicode text, `\n` for a new line |
| Command | `run command` | Through cmd, without a window |
| Page | `page name`, `page-back`, `page-next`, `page-prev` | |
| Wait | `wait 500` | Milliseconds |
| Mute | `mute` | Toggles mute on the default output device |
| OSC | `osc /address value` | Value: `true`, `false`, an integer, a float or text |

Key names: `Ctrl Shift Alt Win`, `A`–`Z`, `0`–`9`, `F1`–`F24`, `Enter Space Tab Esc Backspace Delete Insert Home End PageUp PageDown Up Down Left Right PrintScreen`,
`Num0`–`Num9`, `VolumeUp VolumeDown VolumeMute MediaPlayPause MediaNext MediaPrev MediaStop`, `HanEng Hanja`, and `` ; = , - . / [ ] \ ' ` ``.
Or press **Record** in the settings window and press the keys.

### Config file

`UfoDeck.toml` is plain TOML you can edit by hand; the deck picks up every save. See the Korean section
above for an annotated example: `[deck]` (with `language`), `[osc]` (`oscquery`, `host`, `port`, `receive`,
`receive_port`), then `[page.N]`
with `name`, and `[page.N.button.M]` per button (M = 1 at the top left, row by row) with `type`, `label`, `note`,
`icon`, `style`, `actions` and, for knobs, `target` (`master` / `app` / `avatar` / `keys` / `obs`), `step`, `app`,
`param`, `input`, `up`, `down`.

### Language

Korean, English and Japanese are built in. **Automatic** (Settings → Language) follows UFOverlay's language when the
deck sits in its `addons` folder, else Windows'. The language files are TOML in UFOverlay's format
(`i18n/lang/en.toml` is the reference); put one in `i18n\lang\` next to the exe to override a built-in language, or
under a new name to add one, without rebuilding. Missing lines fall back to English.

### Trying it without a headset

`UfoDeck.exe --onscreen` puts the deck on the desktop; click it and use the mouse wheel.

### Also: OBS

If you record or stream, turn on the WebSocket server built into OBS 28+ (Tools → WebSocket Server Settings),
then switch on **Settings tab → OBS (recording, streaming) → Connect to OBS** and enter the password. That adds
the actions `obs-scene scene`, `obs-record`, `obs-stream`, `obs-replay`, `obs-mute input` and the knob target
**OBS** (input volume, `step` in dB); once connected, the `▾` buttons list scenes and inputs. Record, stream and
mute toggles follow OBS's real state, and a scene button lights while its scene is on air. Local connections only
(no TLS); while OBS is closed the deck tries again every 5 seconds.

---

## How it works (for add-on makers)

It follows UFOverlay's [add-on guide](https://github.com/soumt-r/UFOverlay/blob/main/docs/ADDONS.md):

- Window class `UFOverlay.Addon.UfoDeck`, a tool window just past the right edge of the virtual desktop.
- DXGI flip-model swap chain + Direct2D/DirectWrite, `Present(0)`, first frame drawn right away.
- `UFOverlay.Pointer` window property: each hand is its own pointer with its own hover / press / drag.
- Acts on press; knobs add up smooth wheel deltas (120 = one step).
- `MA_NOACTIVATE` + `WS_EX_NOACTIVATE`, so the game keeps focus and hotkeys reach it.
- Drains the message queue, then draws once. No timers or polling at rest: the loop waits on
  messages and a change notification for the config folder. The OSC receiver is a blocking socket on
  its own thread and wakes the deck only for parameters a button shows.
- OSCQuery uses Windows' own mDNS (DNS-SD API): it browses `_oscjson._tcp` for VRChat and registers
  `_oscjson._tcp` + `_osc._udp` for itself, with a tiny HTTP server for HOST_INFO and an `/avatar` tree.
  Windows only publishes an address for the PC's own name (its LAN address), so the HTTP and OSC sockets
  listen on all interfaces and answer only this PC. A thread re-checks VRChat every 30 s while connected.
- Actions run in order on one worker thread, so waits never block input.

## Measurements

Release build (`opt-level = "z"`, LTO, stripped), default 4 × 2 deck, Windows 11:

| | |
|---|---|
| exe size | 577,536 bytes (564 KB), with three language packs built in |
| CPU at rest, VRChat running, OSCQuery on | 0.5 ms/s over 2 minutes (a few 15.6 ms timer ticks; the previous build read 1.0 in the same run) |
| CPU, both hands sweeping across the deck at 90 Hz | 15.6 to 18.0 ms/s with VRChat running; the previous build read 15.6 to 18.7 on the same test |
| Working set | about 56 MB (mostly the Direct3D device) |

## Build

```
cargo build --release
cargo test
```

`build.ps1` builds at below-normal priority with 6 jobs. The only dependencies are the `windows`
crate and `windows-numerics`. `src/tinytoml.rs` and the language pack format come from UFOverlay (MIT).

`cargo test` also checks that every language pack has every line and that every id the code uses exists.
`cargo test -- --ignored live` runs the mDNS tests against Windows' real mDNS (one of them waits for a running
VRChat to send to the deck).

## License

MIT
