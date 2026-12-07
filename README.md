# UFO Deck

**A small button deck you press with your hands in VR.** VRChat mic, game and Discord volume, chatbox
messages, without taking the headset off. It runs as an add-on for [UFOverlay](https://github.com/soumt-r/UFOverlay).

**VR 안에서 손으로 누르는 작은 버튼 덱.** VRChat 마이크, 게임·Discord 볼륨, 채팅박스 메시지를 헤드셋을 벗지 않고 다룹니다.
[UFOverlay](https://github.com/soumt-r/UFOverlay) 애드온으로 동작합니다.

<p align="center">
  <img src="docs/images/deck-main.png" width="720" alt="The starter deck: a big VRChat mic tile, master, VRChat and Discord volume knobs, Discord mic and deafen">
</p>

<p align="center">
  <img src="docs/images/deck-music.png" width="356" alt="Music page: big play/pause, previous, next, mute, master volume">
  <img src="docs/images/deck-chat.png" width="356" alt="Chat page: six chatbox messages">
</p>

- Talks to VRChat over **OSC**, so the mic button works even when the game isn't focused. It **finds VRChat by
  itself** (OSCQuery) and follows the in-game state: mute in the game and the tile changes too.
- **Volume knobs** per app: the whole PC, VRChat, Discord, or anything in the Windows volume mixer.
- **Bento tiles**: buttons from 1×1 up to 4×2, laid out in a desktop settings window with a live preview.
- Native Rust + Direct2D, one exe of about 580 KB, next to no CPU when you're not touching it.
- 한국어 · English · 日本語.

[한국어](#한국어) · [English](#english)

---

## 한국어

### 시작하기

UFOverlay(SteamVR 데스크톱 오버레이)가 필요합니다. Windows 10/11 전용입니다.

1. [Releases](../../releases)에서 `UfoDeck.exe`를 받거나 [직접 빌드](#build)합니다.
2. UFOverlay의 `addons` 폴더에 넣습니다 (UFOverlay 설정 → 애드온 → **열기**).
   `addons\UfoDeck.exe` 또는 `addons\UfoDeck\UfoDeck.exe` 둘 다 됩니다.
3. UFOverlay 설정 → 애드온에서 **UfoDeck**을 켭니다. 메뉴의 애드온 목록에 덱이 나타납니다.
4. VRChat에서 **액션 메뉴 → 옵션 → OSC → 켜기**. 마이크·채팅박스·아바타 버튼에 필요합니다.
5. Discord 버튼을 쓰려면 [Discord 단축키](#discord)를 한 번 등록합니다.

처음 실행하면 exe 옆에 `UfoDeck.toml`(덱 설정)이 기본 덱으로 만들어집니다.

### 기본 덱

<img src="docs/images/deck-main-ko.png" width="600" alt="기본 덱 메인 페이지">

| 페이지 | 들어 있는 것 |
|---|---|
| 메인 | 큰 **VRChat 마이크** (게임 안에서 음소거하면 같이 바뀜) · **전체 볼륨** · **VRChat 볼륨** · **Discord 마이크 / 헤드셋** · **Discord 볼륨** |
| 음악 | 큰 재생/일시정지 · 이전 곡 · 다음 곡 · 소리 끄기 · 전체 볼륨 |
| 채팅 | 채팅박스 메시지 여섯 개: 인사, "마이크가 꺼져 있어서 채팅으로 말할게요", 자리 비움, 다녀옴, 고마워요, 잘 자요 |

노브는 휠(스틱)로 돌리거나 위아래로 끌고, 누르면 음소거입니다. 위쪽 `‹ ›`로 페이지를 넘깁니다.
전부 설정 창에서 바꾸거나 지울 수 있습니다.

### 설정 창

<img src="docs/images/settings.png" width="760" alt="설정 창: 페이지 목록, 미리보기, 고른 버튼 편집">

`UfoDeck.exe --settings`로 열거나, VR 덱 오른쪽 위 **톱니**를 누르면 데스크톱에 열립니다.

- **버튼** 탭: 왼쪽은 페이지, 가운데는 실제 덱과 같은 미리보기, 오른쪽은 고른 칸의 편집입니다.
  칸을 눌러 고르고 끌어서 옮깁니다. **크기**로 타일을 1×1부터 4×2까지 키우고, 자리가 없는 크기는 회색으로 막힙니다.
  빈 칸을 고르면 **바로 쓰는 버튼**(VRChat 마이크, 채팅박스, 아바타 토글·슬라이더, Discord, 음악 등)을 한 번에 넣을 수 있습니다.
- **설정** 탭: VRChat 연결, 덱 크기(가로 최대 8, 세로 최대 6), 언어, OBS, 설정 파일.
- 바꾸는 즉시 저장되고 VR 덱이 바로 다시 읽습니다. Ctrl+Z 되돌리기, Ctrl+C/V 복사, Delete 삭제, 화살표로 이동.

### 버튼 종류

| 종류 | 동작 |
|---|---|
| 버튼 | 누르는 순간 액션 실행 |
| 토글 | 누를 때마다 켜짐/꺼짐, 켜진 동안 흰색. 켤 때와 끌 때 액션을 따로 지정 가능 |
| 노브 | 휠·끌기로 조절: 전체 볼륨, 앱 볼륨, 아바타 파라미터, 또는 단계마다 키 전송. 끌지 않고 누르면 음소거(또는 지정한 액션) |
| 시계 | 시간과 날짜를 크게 보여 주는 위젯 |

큰 타일은 내용도 커집니다. 버튼 하나에 액션을 여러 개 넣으면 위에서부터 차례로 실행됩니다 (기다리기 포함).

### VRChat

키보드 단축키가 아니라 OSC로 직접 보내서, 게임 창이 포커스를 잃어도 동작합니다.

- **마이크** (`vrc-mute`), **채팅박스** (`vrc-chat 글`, 최대 144자)
- **아바타 파라미터** (`vrc-param 이름 [값]`): 값을 비운 토글은 켤 때 `true`, 끌 때 `false`를 보냅니다.
  float 파라미터는 노브의 대상을 **아바타**로 두면 휠 한 칸마다 `step`%씩 움직입니다.
  VRChat이 켜져 있으면 이름 칸 옆 `▾`가 지금 입은 아바타의 파라미터 목록을 보여 줍니다.
- **OSC 직접** (`osc /주소 [값]`): 다른 OSC 앱용.

**자동 연결 (OSCQuery, 기본으로 켜짐)**: 포트를 맞출 필요가 없습니다. 덱이 VRChat을 찾아 보낼 곳을 알아내고, 자기가 받을
곳도 알립니다. 고정 포트 9001을 쓰지 않으니 심박계·채팅박스 앱 같은 다른 OSC 앱과 함께 써도 됩니다.
덱을 켜거나 아바타를 바꾸면 VRChat에서 지금 값을 읽어 와 버튼 상태를 맞춥니다.
처음 한 번 Windows 방화벽 창이 뜰 수 있는데, 연결은 이 PC 안에서만 하므로 **취소**해도 됩니다.

자동 연결을 끄면 예전 방식(보내기 9000, 받기 9001)으로 동작합니다.

### Discord

Discord는 다른 앱이 음소거를 바꾸는 공식 방법이 단축키뿐이라, 한 번 등록해 두어야 합니다.

1. Discord → 사용자 설정 → **단축키** → 단축키 추가.
2. **마이크 음소거 전환** → `Ctrl+Shift+F9`, **헤드셋 음소거 전환** → `Ctrl+Shift+F10`.
   (Discord가 뒤에 있어도 동작합니다.)
3. 다른 키를 쓰려면 설정 창에서 버튼의 단축키를 **키 기록**으로 바꾸고 Discord에도 같은 키를 넣습니다.

Discord 볼륨 노브는 Windows 볼륨 믹서에서 `discord.exe`만 조절합니다. 다른 앱도 같은 방식(노브 → 앱)입니다.

<details>
<summary><b>액션 목록과 키 이름</b></summary>

| 액션 | 파일에 쓰는 형태 | 설명 |
|---|---|---|
| VRChat 마이크 | `vrc-mute` | OSC |
| VRChat 채팅박스 | `vrc-chat 안녕하세요!` | OSC, 최대 144자, `\n` 줄바꿈 |
| 아바타 파라미터 | `vrc-param Toggle1`, `vrc-param Hat true` | OSC. 값을 비우면 토글 상태를 보냄 |
| 단축키 | `key Ctrl+Shift+M` | 지금 포커스된 앱(게임)에 전송. 여러 조합: `key Ctrl+K Ctrl+C` |
| 앱·파일 열기 | `launch "C:\경로\앱.exe" 인자` | exe 폴더 기준 상대 경로도 가능 |
| 웹 주소 | `url https://…` | `steam://`, `ms-settings:`도 됨 |
| 글자 입력 | `type 안녕하세요` | 유니코드, `\n` 줄바꿈 |
| 명령 실행 | `run 명령` | cmd로 창 없이 실행 |
| 페이지 | `page 이름`, `page-back`, `page-next`, `page-prev` | |
| 기다리기 | `wait 500` | 밀리초 |
| 소리 끄기 | `mute` | 기본 출력 장치 음소거 전환 |
| OSC | `osc /주소 값` | 값: `true` `false` 정수 실수 또는 글자 |

키 이름: `Ctrl Shift Alt Win`, `A`–`Z`, `0`–`9`, `F1`–`F24`, `Enter Space Tab Esc Backspace Delete Insert Home End PageUp PageDown Up Down Left Right PrintScreen`,
`Num0`–`Num9`, `VolumeUp VolumeDown VolumeMute MediaPlayPause MediaNext MediaPrev MediaStop`, `HanEng Hanja`, 그리고 `` ; = , - . / [ ] \ ' ` ``.
설정 창의 **키 기록**을 누르고 키를 누르면 자동으로 채워집니다.

</details>

<details>
<summary><b>설정 파일 <code>UfoDeck.toml</code></b></summary>

사람이 읽고 고칠 수 있는 TOML입니다. 저장하면 VR 덱이 바로 반영합니다.

```toml
[deck]
columns = 4
rows = 3
scale = 1.0            # 패널 크기 (1.0 = 타일 235×112 px)
header = true
language = "auto"      # auto | ko | en | ja | i18n/lang 폴더에 넣은 언어

[osc]
oscquery = true        # VRChat 자동 연결 (끄면 아래 포트를 씀)
host = "127.0.0.1"
port = 9000
receive = true         # VRChat 상태 따라가기
receive_port = 9001

[page.1]
name = "메인"

[page.1.button.1]          # 1 = 왼쪽 위, 가로 순서. 큰 타일은 왼쪽 위 칸 번호
type = "toggle"            # button | toggle | knob | clock
size = "2x2"               # 가로x세로 칸 수 (없으면 1x1)
label = "VRChat 마이크"
note = "켜짐"
note_on = "음소거"
icon = "E720"              # Segoe Fluent Icons 코드 (또는 image = "icons/mic.png")
icon_on = "EC54"
style = "default"          # default | accent | quiet
actions = ["vrc-mute"]

[page.1.button.3]
type = "knob"
size = "2x1"
label = "Discord 볼륨"
target = "app"             # master | app | avatar | keys | obs
app = "discord.exe"
step = 2.0                 # % (master/app/avatar)

[page.1.button.9]
type = "toggle"
label = "모자"
actions = ["vrc-param Hat"]    # 켤 때 true, 끌 때 false
```

</details>

<details>
<summary><b>언어, 헤드셋 없이 확인, OBS</b></summary>

**언어**: 한국어, English, 日本語가 들어 있습니다. **자동**은 덱이 UFOverlay의 `addons` 폴더에 있으면 UFOverlay의 언어를,
아니면 Windows 언어를 따릅니다. 언어 파일은 UFOverlay와 같은 형식(`i18n/lang/ko.toml` 등)이라 exe 옆 `i18n\lang\`에
같은 이름으로 넣으면 고쳐 쓸 수 있고, 새 이름이면 언어가 하나 늘어납니다. 없는 문장은 영어로 나옵니다.

**헤드셋 없이 확인**: `UfoDeck.exe --onscreen`은 덱을 화면에 띄웁니다. 마우스로 누르고 휠을 돌려 볼 수 있습니다.

**OBS**: 녹화나 방송을 한다면 OBS 28 이상의 WebSocket 서버(도구 → WebSocket 서버 설정)를 켜고, 설정 탭 → OBS에서
연결하세요. 장면 전환, 녹화·방송·리플레이, 입력 음소거, 입력 볼륨 노브를 쓸 수 있고, 토글은 OBS의 실제 상태를 따릅니다.
로컬 접속 전용입니다.

</details>

### 알려진 한계

- Windows + SteamVR + UFOverlay 전용입니다.
- Discord 음소거는 단축키를 거칩니다. 위 단축키를 등록하지 않으면 동작하지 않습니다.
- 개인 프로젝트이고 주로 VRChat 한 PC에서 써 보며 만들었습니다. 이상한 점은 이슈로 알려 주시면 고맙겠습니다.

---

## English

### Getting started

You need UFOverlay (a SteamVR desktop overlay) on Windows 10/11.

1. Grab `UfoDeck.exe` from [Releases](../../releases), or [build it](#build).
2. Put it in UFOverlay's `addons` folder (UFOverlay Settings → Add-ons → **Open**), as `addons\UfoDeck.exe`
   or `addons\UfoDeck\UfoDeck.exe`.
3. Switch **UfoDeck** on under Settings → Add-ons. The deck shows up in the menu's add-on list.
4. In VRChat, **Action Menu → Options → OSC → Enabled** (for the mic, chatbox and avatar buttons).
5. For the Discord buttons, set up the [Discord keybinds](#discord-1) once.

On first run it writes `UfoDeck.toml` (the layout) next to the exe, with the starter deck.

### Starter deck

| Page | What's on it |
|---|---|
| Main | A big **VRChat mic** (follows the in-game mute) · **Master volume** · **VRChat volume** · **Discord mic / deafen** · **Discord volume** |
| Music | Big play/pause · previous · next · mute · master volume |
| Chat | Six chatbox messages: hello, "My mic is off, I'll type here", BRB, I'm back, thanks, good night |

Turn knobs with the wheel (thumbstick) or by dragging; press one to mute. `‹ ›` at the top flips pages.
Everything can be changed or removed in the settings window.

### Settings window

Open it with `UfoDeck.exe --settings`, or press the **gear** at the top right of the deck in VR.

- **Buttons** tab: pages on the left, a live preview in the middle (drawn by the same code as the deck), the selected
  slot's editor on the right. Click a slot to edit it, drag to move it. **Size** makes a tile 1×1 up to 4×2; sizes
  with no room are greyed out. An empty slot offers **ready-made buttons** (VRChat mic, chatbox, avatar toggle and
  slider, Discord, music and more).
- **Settings** tab: VRChat connection, deck size (up to 8 × 6), language, OBS, the config file.
- Changes save right away and the VR deck reloads them. Ctrl+Z undo, Ctrl+C/V copy, Delete, arrow keys.

### Button kinds

| Kind | What it does |
|---|---|
| Button | Runs its actions on press |
| Toggle | On / off on each press, lit while on. Separate actions for on and off |
| Knob | Wheel or drag: master volume, an app's volume, an avatar parameter, or keys per step. A press without dragging mutes (or runs its actions) |
| Clock | A widget with the time and date |

Bigger tiles show bigger content. Several actions on one button run top to bottom, waits included.

### VRChat

Buttons use OSC, not keyboard shortcuts, so they work while the game isn't focused.

- **Mic** (`vrc-mute`), **chatbox** (`vrc-chat text`, up to 144 characters).
- **Avatar parameter** (`vrc-param name [value]`): a toggle with no value sends `true` when on and `false` when off.
  For float parameters, set a knob's target to **Avatar**; each notch moves it by `step` %. While VRChat is
  running, `▾` next to the name lists the parameters of the avatar you're wearing.
- **Raw OSC** (`osc /address [value]`) for other OSC apps.

**Automatic connection (OSCQuery, on by default)**: no ports to set. The deck finds VRChat and advertises where it
listens, so it doesn't take the fixed port 9001 and other OSC apps (heart rate, chatbox apps) keep working.
When the deck starts or you change avatars, it reads the current values from VRChat and matches them.
Windows Firewall may ask once; everything stays on this PC, so **Cancel** is fine.

With automatic connection off, the classic ports are used (send 9000, receive 9001).

### Discord

The only supported way for another app to mute Discord is a keybind, so set it up once:

1. Discord → User Settings → **Keybinds** → Add a Keybind.
2. **Toggle Mute** → `Ctrl+Shift+F9`, **Toggle Deafen** → `Ctrl+Shift+F10` (they work while Discord is in the background).
3. To use other keys, change the button's hotkey with **Record** and set the same keys in Discord.

The Discord volume knob changes only `discord.exe` in the Windows volume mixer. Any other app works the same way.

<details>
<summary><b>Actions and key names</b></summary>

| Action | In the file | Notes |
|---|---|---|
| VRChat mic | `vrc-mute` | OSC |
| VRChat chatbox | `vrc-chat hello!` | OSC, up to 144 characters, `\n` for a new line |
| Avatar parameter | `vrc-param Toggle1`, `vrc-param Hat true` | OSC. Empty value sends the toggle's state |
| Hotkey | `key Ctrl+Shift+M` | Sent to the focused app (the game). Several chords: `key Ctrl+K Ctrl+C` |
| Open app or file | `launch "C:\path\app.exe" args` | Paths relative to the exe folder work |
| URL | `url https://…` | Also `steam://`, `ms-settings:` |
| Type text | `type hello` | Any Unicode text, `\n` for a new line |
| Command | `run command` | Through cmd, without a window |
| Page | `page name`, `page-back`, `page-next`, `page-prev` | |
| Wait | `wait 500` | Milliseconds |
| Mute | `mute` | Toggles mute on the default output device |
| OSC | `osc /address value` | `true`, `false`, an integer, a float or text |

Key names: `Ctrl Shift Alt Win`, `A`–`Z`, `0`–`9`, `F1`–`F24`, `Enter Space Tab Esc Backspace Delete Insert Home End PageUp PageDown Up Down Left Right PrintScreen`,
`Num0`–`Num9`, `VolumeUp VolumeDown VolumeMute MediaPlayPause MediaNext MediaPrev MediaStop`, `HanEng Hanja`, and `` ; = , - . / [ ] \ ' ` ``.
Or press **Record** in the settings window and press the keys.

</details>

<details>
<summary><b>Config file <code>UfoDeck.toml</code></b></summary>

Plain TOML you can edit by hand; the deck picks up every save. See the annotated example in the Korean section:
`[deck]` (`columns`, `rows`, `scale`, `header`, `language`), `[osc]` (`oscquery`, `host`, `port`, `receive`,
`receive_port`), then `[page.N]` with `name`, and `[page.N.button.M]` per button (M = 1 at the top left, row by row;
for a big tile, its top-left cell) with `type` (`button` / `toggle` / `knob` / `clock`), `size` (`"2x1"` = columns x
rows), `label`, `note`, `note_on`, `icon`, `icon_on`, `image`, `style`, `actions`, `actions_off` and, for knobs,
`target` (`master` / `app` / `avatar` / `keys` / `obs`), `step`, `app`, `param`, `input`, `up`, `down`.

</details>

<details>
<summary><b>Language, trying it without a headset, OBS</b></summary>

**Language**: Korean, English and Japanese are built in. **Automatic** follows UFOverlay's language when the deck sits
in its `addons` folder, else Windows'. Language files use UFOverlay's format (`i18n/lang/en.toml` is the reference);
put one in `i18n\lang\` next to the exe to override a language, or under a new name to add one. Missing lines fall
back to English.

**Without a headset**: `UfoDeck.exe --onscreen` puts the deck on the desktop; click it and use the mouse wheel.

**OBS**: if you record or stream, turn on the WebSocket server in OBS 28+ (Tools → WebSocket Server Settings) and
connect from Settings tab → OBS. You get scene switching, record / stream / replay, input mute and input volume
knobs, and toggles follow OBS's real state. Local connections only.

</details>

### Known limits

- Windows + SteamVR + UFOverlay only.
- Discord mute goes through keybinds; without the keybinds above those buttons do nothing.
- It's a personal project, mostly tried with VRChat on one PC. If something looks off, an issue is very welcome.

---

## How it works (for add-on makers)

It follows UFOverlay's [add-on guide](https://github.com/soumt-r/UFOverlay/blob/main/docs/ADDONS.md):

- Window class `UFOverlay.Addon.UfoDeck`, a tool window just past the right edge of the virtual desktop.
- DXGI flip-model swap chain + Direct2D/DirectWrite, `Present(0)`, first frame drawn right away.
- `UFOverlay.Pointer` window property: each hand is its own pointer with its own hover / press / drag.
- Acts on press; knobs add up smooth wheel deltas (120 = one step).
- `MA_NOACTIVATE` + `WS_EX_NOACTIVATE`, so the game keeps focus and hotkeys reach it.
- Drains the message queue, then draws once. No polling at rest: the loop waits on messages and a change
  notification for the config folder (a clock tile on screen adds one timer per minute). The OSC receiver is a
  blocking socket on its own thread and wakes the deck only for parameters a button shows.
- OSCQuery uses Windows' own mDNS (DNS-SD API): it browses `_oscjson._tcp` for VRChat and registers
  `_oscjson._tcp` + `_osc._udp` for itself, with a tiny HTTP server for HOST_INFO and an `/avatar` tree.
  Windows only publishes an address for the PC's own name (its LAN address), so the HTTP and OSC sockets
  listen on all interfaces and answer only this PC.
- Actions run in order on one worker thread, so waits never block input.

### Measurements

Release build (`opt-level = "z"`, LTO, stripped), 4 × 3 deck with bento tiles, Windows 11, VRChat running:

| | |
|---|---|
| exe size | about 580 KB, three language packs built in |
| CPU at rest | 0.5 to 0.8 ms/s |
| CPU, both hands sweeping across the deck at 90 Hz | 14.8 to 18.7 ms/s |
| Working set | about 56 MB (mostly the Direct3D device) |

## Build

```
cargo build --release
cargo test
```

`build.ps1` builds at below-normal priority. The only dependencies are the `windows` crate and `windows-numerics`.
`src/tinytoml.rs` and the language pack format come from UFOverlay (MIT).

`cargo test` also checks that every language pack has every line and that every id the code uses exists.
`cargo test -- --ignored live` runs the mDNS tests against Windows' real mDNS (one waits for a running VRChat).

## License

MIT
