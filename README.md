<p align="center">
  <img src="assets/ufodeck.png" width="128" alt="UFO Deck mascot: the UFOverlay alien beaming down onto a little button deck">
</p>

<h1 align="center">UFO Deck</h1>
<p align="center">A small button deck you press with your hands in VR, as a <a href="https://github.com/soumt-r/UFOverlay">UFOverlay</a> add-on.<br>
Mic, volume and Discord without taking the headset off.</p>
<p align="center"><a href="README.ko.md">한국어</a></p>

<p align="center">
  <img src="docs/images/deck-main.png" width="640" alt="The starter deck: a big VRChat mic tile, master, VRChat and Discord volume knobs, Discord mic and deafen">
</p>

> UFO Deck is an early hobby project. It works well on my setup, but it has
> only been tested on a few machines — bug reports and feedback are very welcome.

## What it does

- **VRChat mic, the big button.** It talks to VRChat over OSC, so it works even when the game isn't focused, and it follows the game: mute in VRChat and the tile changes too.
- **Volume knobs.** The whole PC, VRChat, Discord, or any app in the Windows volume mixer. Turn with the stick, press to mute.
- **Discord mute and deafen** through Discord's own keybinds.
- **Chatbox messages** for when your mic is off: hello, be right back, thanks, good night, ...
- **Music controls**, avatar toggles and sliders, hotkeys, opening apps and links.
- **Finds VRChat by itself** (OSCQuery): no ports to set, and other OSC apps keep working alongside.
- **Arrange it on your PC.** A settings window with a live preview; tiles from 1×1 up to 4×2.
- **Korean, Japanese and English.** Other languages can be added as TOML files.

<p align="center">
  <img src="docs/images/deck-music.png" width="400" alt="Music page: big play/pause, previous, next, mute, master volume">
  &nbsp;
  <img src="docs/images/deck-chat.png" width="400" alt="Chat page: six chatbox messages">
</p>
<p align="center"><img src="docs/images/settings.png" width="640" alt="Settings window: pages, live preview and the selected button's editor"></p>

## Keeping it light

Like UFOverlay, it tries to use as little as possible while you play: one small exe (about 610 KB), native
Direct2D drawing, no browser or UI framework.

Numbers from my machine (RTX 4060 Laptop, release build, VRChat running). Yours will differ:

| State | CPU | Memory |
|---|---|---|
| Not touching it | ~0.5–0.8 ms per second | ~56 MB |
| Both hands sweeping across it at 90 Hz | ~15–19 ms per second | ~56 MB |

Most of the memory is the graphics driver. The main ideas:

- Nothing is redrawn when nothing changes; it waits on messages instead of polling.
- The OSC receiver sleeps on its own thread and only wakes the deck for values a button shows.
- Actions run on a worker thread, so a slow action never blocks your hands.

## Install

Requirements: Windows 10 or 11, SteamVR, [UFOverlay](https://github.com/soumt-r/UFOverlay).

1. Download `UfoDeck.exe` from [Releases](https://github.com/soumt-r/ufodeck/releases).
2. Put it in UFOverlay's `addons` folder (UFOverlay settings → Add-ons → **Open**).
3. Switch **UfoDeck** on in the same list. The deck shows up in UFOverlay's menu.
4. In VRChat: Action Menu → Options → OSC → **Enabled**.
5. For the Discord buttons, add two keybinds in Discord (User Settings → Keybinds):
   **Toggle Mute** → `Ctrl+Shift+F9`, **Toggle Deafen** → `Ctrl+Shift+F10`.

If you start `UfoDeck.exe` yourself instead (say, by double-clicking it), it asks first whether to run it,
since it's meant to be started by UFOverlay. Double-clicking it while the deck is already running opens the
settings window instead.

Windows Firewall may ask once when the deck first starts. Everything stays on your PC, so **Cancel** is fine.

## Controls

| Do | How |
|---|---|
| Press a button | Point at it, trigger |
| Turn a knob | Point at it, stick up / down (or hold the trigger and drag up / down) |
| Mute with a knob | Press it without dragging |
| Change page | `‹` `›` at the top |
| Open the settings | ⚙ at the top right; it opens on your PC screen |

Both hands work at the same time. To try it without a headset, run `UfoDeck.exe --onscreen`.

## The starter deck

| Page | What's on it |
|---|---|
| Main | VRChat mic · master volume · VRChat volume · Discord mic / deafen · Discord volume |
| Music | Play / pause · previous · next · mute · master volume |
| Chat | Six chatbox messages: hello, "My mic is off, I'll type here", BRB, I'm back, thanks, good night |

Everything can be changed in the settings window (`UfoDeck.exe --settings` or ⚙ on the deck). Pick a slot to
edit it, drag to move it, choose its **size**; an empty slot offers ready-made buttons. Changes save right away
and the deck in VR reloads them.

## Buttons and actions

Kinds: **button** (runs its actions), **toggle** (on / off, lit while on), **knob** (volume, an avatar parameter,
or keys per step) and **clock**. Several actions on one button run in order.

| Action | In the file |
|---|---|
| VRChat mic | `vrc-mute` |
| VRChat chatbox | `vrc-chat hello!` |
| Avatar parameter | `vrc-param Hat` (a toggle sends true / false), `vrc-param Hat true` |
| Hotkey | `key Ctrl+Shift+M` (or press **Record** in the settings window) |
| Open an app, file or link | `launch "C:\path\app.exe" args`, `url https://…` |
| Type text, run a command | `type hello`, `run command` |
| Pages | `page name`, `page-back`, `page-next`, `page-prev` |
| Wait, mute the PC | `wait 500`, `mute` |
| Raw OSC | `osc /address value` |

While VRChat is running, `▾` next to a parameter name lists the parameters of the avatar you're wearing.
If you stream or record, the settings window can also connect to OBS (scenes, record / stream, input mute and volume).

<details>
<summary>The layout file</summary>

The layout is saved in `UfoDeck.toml` next to the exe, which you can also edit by hand:

```toml
[deck]
columns = 4
rows = 3
language = "auto"        # auto | ko | en | ja

[osc]
oscquery = true          # find VRChat by itself; off = send 9000, receive 9001

[page.1]
name = "Main"

[page.1.button.1]        # 1 = top left, row by row; a big tile uses its top-left cell
type = "toggle"          # button | toggle | knob | clock
size = "2x2"             # columns x rows
label = "VRChat mic"
note = "On"
note_on = "Muted"
icon = "E720"            # Segoe Fluent Icons code point, or image = "icons/mic.png"
icon_on = "EC54"
actions = ["vrc-mute"]

[page.1.button.3]
type = "knob"
size = "2x1"
label = "Discord volume"
target = "app"           # master | app | avatar | keys | obs
app = "discord.exe"
step = 2.0
```
</details>

## Languages

UI text lives in TOML files in [`i18n/lang/`](i18n/lang/), in the same format as UFOverlay's. Drop a file into
`i18n/lang/` next to the exe to fix a translation or add a language, without rebuilding. **Automatic** follows
UFOverlay's language, then Windows'.

## Build from source

```powershell
cargo build --release        # target\release\UfoDeck.exe
cargo test
```

You only need Rust (MSVC toolchain). `cargo test -- --ignored live` also runs the mDNS tests against Windows'
real mDNS (one waits for a running VRChat).

<details>
<summary>Source layout</summary>

```
src/main.rs      entry: deck, settings window or on-screen mode
src/deck.rs      the VR panel: window, pointers, drawing loop
src/settings.rs  the desktop settings window
src/gfx.rs       drawing shared by both: tiles, knobs, clock
src/config.rs    UfoDeck.toml, starter deck, tile layout
src/actions.rs   action worker          src/keys.rs     hotkeys, text input
src/audio.rs     master / per-app volume
src/osc.rs       OSC send / receive     src/oscq.rs     OSCQuery over Windows mDNS
src/obs.rs       OBS WebSocket          src/i18n.rs     language packs
src/tinytoml.rs  small TOML reader (from UFOverlay)
build.rs         embeds assets/ufodeck.ico as the exe icon
tools/make_icon.py  draws the mascot (assets/ufodeck.png, .ico)
```
</details>

For add-on makers: it follows UFOverlay's [add-on guide](https://github.com/soumt-r/UFOverlay/blob/main/docs/ADDONS.md)
(window class `UFOverlay.Addon.UfoDeck`, a flip-model swap chain, one pointer per hand through the
`UFOverlay.Pointer` property, `WS_EX_NOACTIVATE` so the game keeps focus).

## Known limitations

- So far it has mainly been tested with VRChat on one PC.
- Discord mute only works through the keybinds above; Discord offers no other way for apps to do it.
- Hotkey buttons go to the focused window, which is usually the game.
- The default layout and tile size may not suit every headset yet.

## License

MIT, see [LICENSE](LICENSE). It uses windows-rs (MIT) and code from UFOverlay (MIT).

UFO Deck is an independent project, not affiliated with or endorsed by VRChat Inc. or Discord Inc.
