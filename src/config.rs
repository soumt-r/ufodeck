//! The deck layout: `UfoDeck.toml` next to the exe. Human-readable TOML in the
//! subset `tinytoml` reads (tables + strings/numbers/arrays). Actions are short
//! one-line commands like `"key Ctrl+Shift+M"` so the file reads like a list.

use crate::tinytoml::{self, Table, Value};
use crate::tr;
use std::fmt::Write as _;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Button,
    Toggle,
    Knob,
    /// A widget: the time and date. No actions.
    Clock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Default,
    Accent,
    Quiet,
}

/// What a knob turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Keys,
    Master,
    App,
    /// A VRChat avatar float parameter (0..1) over OSC.
    Avatar,
    Obs,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Key(String),
    /// VRChat mic on/off (OSC /input/Voice).
    VrcMute,
    /// VRChat chatbox message.
    VrcChat(String),
    /// An avatar parameter. Empty value: a toggle sends its on/off state, a
    /// button sends true then false.
    VrcParam { name: String, value: String },
    /// Any OSC message: address and one value.
    Osc { addr: String, value: String },
    Launch { path: String, args: String },
    Url(String),
    Run(String),
    Type(String),
    Page(String),
    PageBack,
    PageNext,
    PagePrev,
    Wait(u32),
    Mute,
    ObsScene(String),
    ObsRecord,
    ObsStream,
    ObsReplay,
    ObsMute(String),
}

/// Every action kind, in menu order: (file verb, has a text argument).
/// OBS stays available but sits at the end.
pub const VERBS: &[(&str, bool)] = &[
    ("key", true),
    ("vrc-mute", false),
    ("vrc-chat", true),
    ("vrc-param", true),
    ("launch", true),
    ("url", true),
    ("type", true),
    ("run", true),
    ("page", true),
    ("page-back", false),
    ("page-next", false),
    ("page-prev", false),
    ("wait", true),
    ("mute", false),
    ("osc", true),
    ("obs-scene", true),
    ("obs-record", false),
    ("obs-stream", false),
    ("obs-replay", false),
    ("obs-mute", true),
];

fn split_first(s: &str) -> (String, String) {
    let s = s.trim();
    match s.find(char::is_whitespace) {
        Some(i) => (s[..i].to_string(), s[i..].trim().to_string()),
        None => (s.to_string(), String::new()),
    }
}

fn join2(a: &str, b: &str) -> String {
    if b.is_empty() {
        a.to_string()
    } else {
        format!("{a} {b}")
    }
}

impl Action {
    pub fn verb(&self) -> &'static str {
        match self {
            Action::Key(_) => "key",
            Action::VrcMute => "vrc-mute",
            Action::VrcChat(_) => "vrc-chat",
            Action::VrcParam { .. } => "vrc-param",
            Action::Osc { .. } => "osc",
            Action::Launch { .. } => "launch",
            Action::Url(_) => "url",
            Action::Run(_) => "run",
            Action::Type(_) => "type",
            Action::Page(_) => "page",
            Action::PageBack => "page-back",
            Action::PageNext => "page-next",
            Action::PagePrev => "page-prev",
            Action::Wait(_) => "wait",
            Action::Mute => "mute",
            Action::ObsScene(_) => "obs-scene",
            Action::ObsRecord => "obs-record",
            Action::ObsStream => "obs-stream",
            Action::ObsReplay => "obs-replay",
            Action::ObsMute(_) => "obs-mute",
        }
    }

    /// A fresh action of the given verb, with an empty argument.
    pub fn new(verb: &str) -> Action {
        Action::parse(verb).unwrap_or(Action::Key(String::new()))
    }

    pub fn parse(s: &str) -> Option<Action> {
        let s = s.trim();
        let (verb, rest) = match s.find(char::is_whitespace) {
            Some(i) => (&s[..i], s[i..].trim()),
            None => (s, ""),
        };
        let r = rest.to_string();
        Some(match verb {
            "key" => Action::Key(r),
            "vrc-mute" => Action::VrcMute,
            "vrc-chat" => Action::VrcChat(unescape_line(rest)),
            "vrc-param" => {
                let (name, value) = split_first(rest);
                Action::VrcParam { name, value }
            }
            "osc" => {
                let (addr, value) = split_first(rest);
                Action::Osc { addr, value }
            }
            "launch" => {
                let (path, args) = split_command(rest);
                Action::Launch { path, args }
            }
            "url" => Action::Url(r),
            "run" => Action::Run(r),
            "type" => Action::Type(unescape_line(rest)),
            "page" => Action::Page(r),
            "page-back" => Action::PageBack,
            "page-next" => Action::PageNext,
            "page-prev" => Action::PagePrev,
            "wait" => Action::Wait(rest.trim_end_matches("ms").trim().parse().unwrap_or(0)),
            "mute" => Action::Mute,
            "obs-scene" => Action::ObsScene(r),
            "obs-record" => Action::ObsRecord,
            "obs-stream" => Action::ObsStream,
            "obs-replay" => Action::ObsReplay,
            "obs-mute" => Action::ObsMute(r),
            _ => return None,
        })
    }

    pub fn to_line(&self) -> String {
        let arg = match self {
            Action::Key(s) | Action::Url(s) | Action::Run(s) | Action::Page(s) | Action::ObsScene(s) | Action::ObsMute(s) => s.clone(),
            Action::Type(s) | Action::VrcChat(s) => escape_line(s),
            Action::VrcParam { name, value } => join2(name, value),
            Action::Osc { addr, value } => join2(addr, value),
            Action::Launch { path, args } => {
                let p = if path.contains(' ') { format!("\"{path}\"") } else { path.clone() };
                join2(&p, args)
            }
            Action::Wait(ms) => ms.to_string(),
            _ => String::new(),
        };
        join2(self.verb(), &arg)
    }

    /// The main editable text, if this kind has one.
    pub fn arg(&self) -> Option<String> {
        Some(match self {
            Action::Key(s)
            | Action::Url(s)
            | Action::Run(s)
            | Action::Type(s)
            | Action::VrcChat(s)
            | Action::Page(s)
            | Action::ObsScene(s)
            | Action::ObsMute(s) => s.clone(),
            Action::VrcParam { name, .. } => name.clone(),
            Action::Osc { addr, .. } => addr.clone(),
            Action::Launch { path, .. } => path.clone(),
            Action::Wait(ms) => ms.to_string(),
            _ => return None,
        })
    }

    pub fn set_arg(&mut self, v: &str) {
        match self {
            Action::Key(s)
            | Action::Url(s)
            | Action::Run(s)
            | Action::Type(s)
            | Action::VrcChat(s)
            | Action::Page(s)
            | Action::ObsScene(s)
            | Action::ObsMute(s) => *s = v.to_string(),
            Action::VrcParam { name, .. } => *name = v.trim().replace(' ', "_"),
            Action::Osc { addr, .. } => *addr = v.trim().replace(' ', "_"),
            Action::Launch { path, .. } => *path = v.trim().trim_matches('"').to_string(),
            Action::Wait(ms) => *ms = v.trim().parse().unwrap_or(0),
            _ => {}
        }
    }

    /// The second text (launch arguments, parameter / OSC value).
    pub fn arg2(&self) -> Option<String> {
        match self {
            Action::Launch { args, .. } => Some(args.clone()),
            Action::VrcParam { value, .. } | Action::Osc { value, .. } => Some(value.clone()),
            _ => None,
        }
    }

    pub fn set_arg2(&mut self, v: &str) {
        match self {
            Action::Launch { args, .. } => *args = v.trim().to_string(),
            Action::VrcParam { value, .. } | Action::Osc { value, .. } => *value = v.trim().to_string(),
            _ => {}
        }
    }
}

/// `"C:\Program Files\x.exe" --a b` → (path, args).
fn split_command(s: &str) -> (String, String) {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return (rest[..end].to_string(), rest[end + 1..].trim().to_string());
        }
        return (rest.to_string(), String::new());
    }
    match s.find(char::is_whitespace) {
        Some(i) => (s[..i].to_string(), s[i..].trim().to_string()),
        None => (s.to_string(), String::new()),
    }
}

/// `type` text keeps line breaks as `\n` so an action stays one line.
fn escape_line(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "")
}

fn unescape_line(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => out.push('\n'),
                Some('\\') => out.push('\\'),
                Some(o) => {
                    out.push('\\');
                    out.push(o)
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    /// 0-based, row-major. Slots past the grid are kept, just not shown.
    pub slot: usize,
    pub kind: Kind,
    pub label: String,
    pub note: String,
    pub note_on: String,
    /// Segoe Fluent Icons code point in hex, e.g. "E720". Empty = none.
    pub icon: String,
    pub icon_on: String,
    /// An image file instead of a glyph (png / jpg / ico), relative to the exe.
    pub image: String,
    pub style: Style,
    pub actions: Vec<Action>,
    /// Toggle only: run when it turns off. Empty = run `actions` again.
    pub actions_off: Vec<Action>,
    pub target: Target,
    pub up: String,
    pub down: String,
    pub app: String,
    pub input: String,
    /// Knob: the avatar parameter it turns.
    pub param: String,
    pub step: f32,
    /// Size in grid cells (bento tiles): `slot` is the top-left cell.
    pub w: usize,
    pub h: usize,
}

/// Tile sizes the settings window offers.
pub const SIZES: [(usize, usize); 7] = [(1, 1), (2, 1), (3, 1), (4, 1), (1, 2), (2, 2), (4, 2)];

impl Button {
    pub fn new(slot: usize, kind: Kind) -> Button {
        Button {
            slot,
            kind,
            label: String::new(),
            note: String::new(),
            note_on: String::new(),
            icon: String::new(),
            icon_on: String::new(),
            image: String::new(),
            style: Style::Default,
            actions: Vec::new(),
            actions_off: Vec::new(),
            target: Target::Master,
            up: String::new(),
            down: String::new(),
            app: String::new(),
            input: String::new(),
            param: String::new(),
            step: 2.0,
            w: 1,
            h: 1,
        }
    }

    /// The glyph to draw (on = toggle lit).
    pub fn glyph(&self, on: bool) -> Option<char> {
        let s = if on && !self.icon_on.is_empty() { &self.icon_on } else { &self.icon };
        glyph_of(s)
    }

    /// A single page jump: drawn with a chevron like a folder.
    pub fn is_folder(&self) -> bool {
        self.kind == Kind::Button && self.actions.len() == 1 && matches!(self.actions[0], Action::Page(_))
    }

    /// Toggles that mirror an OBS state instead of keeping their own.
    pub fn obs_bound(&self) -> Option<&Action> {
        if self.kind != Kind::Toggle || self.actions.len() != 1 {
            return None;
        }
        match &self.actions[0] {
            a @ (Action::ObsRecord | Action::ObsStream | Action::ObsMute(_)) => Some(a),
            _ => None,
        }
    }

    /// The VRChat avatar parameter this toggle mirrors (when receiving OSC):
    /// `MuteSelf` for the mic toggle, or the parameter it sets.
    pub fn osc_bound(&self) -> Option<String> {
        if self.kind != Kind::Toggle || self.actions.len() != 1 {
            return None;
        }
        match &self.actions[0] {
            Action::VrcMute => Some("MuteSelf".into()),
            Action::VrcParam { name, value } if value.is_empty() && !name.is_empty() => Some(name.clone()),
            _ => None,
        }
    }
}

pub fn glyph_of(s: &str) -> Option<char> {
    let s = s.trim().trim_start_matches("U+").trim_start_matches("u+").trim_start_matches("0x");
    if s.is_empty() {
        return None;
    }
    u32::from_str_radix(s, 16).ok().and_then(char::from_u32)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub name: String,
    pub buttons: Vec<Button>,
}

impl Page {
    pub fn at(&self, slot: usize) -> Option<&Button> {
        self.buttons.iter().find(|b| b.slot == slot)
    }
    pub fn at_mut(&mut self, slot: usize) -> Option<&mut Button> {
        self.buttons.iter_mut().find(|b| b.slot == slot)
    }

    /// Which button's tile covers each cell of a `cols` x `rows` grid (by its
    /// slot). Buttons claim cells in slot order; a tile that would land on
    /// cells already taken is cut to what is free in its first row/column,
    /// and one whose own cell is taken is hidden (kept in the file).
    pub fn cover(&self, cols: usize, rows: usize) -> Vec<Option<usize>> {
        let mut m = vec![None; cols * rows];
        let mut bs: Vec<&Button> = self.buttons.iter().filter(|b| b.slot < cols * rows).collect();
        bs.sort_by_key(|b| b.slot);
        for b in bs {
            if m[b.slot].is_some() {
                continue;
            }
            let (w, h) = fit_span(&m, cols, rows, b.slot, b.w, b.h);
            for y in 0..h {
                for x in 0..w {
                    m[b.slot + y * cols + x] = Some(b.slot);
                }
            }
        }
        m
    }

    /// The span a button gets on this grid (cut at the edges and at other
    /// tiles), or None when it is hidden.
    pub fn span(&self, cols: usize, rows: usize, slot: usize) -> Option<(usize, usize)> {
        let m = self.cover(cols, rows);
        if m.get(slot).copied().flatten() != Some(slot) {
            return None;
        }
        let (c0, r0) = (slot % cols, slot / cols);
        let w = (c0..cols).take_while(|&x| m[r0 * cols + x] == Some(slot)).count();
        let h = (r0..rows).take_while(|&y| m[y * cols + c0] == Some(slot)).count();
        Some((w, h))
    }

    /// Put the button at `slot` at cell `to` with size `w` x `h`, moving the
    /// tiles it lands on to the first free cells where they fit at their size.
    /// False (and no change) when there is no room.
    pub fn place(&mut self, cols: usize, rows: usize, slot: usize, to: usize, w: usize, h: usize) -> bool {
        let n = cols * rows;
        if to >= n || self.at(slot).is_none() {
            return false;
        }
        let (c0, r0) = (to % cols, to / cols);
        if c0 + w > cols || r0 + h > rows || w == 0 || h == 0 {
            return false;
        }
        let mut page = self.clone();
        // Plain swap of two single cells keeps the old drag-to-swap feel.
        let other = page.at(to).filter(|o| o.slot != slot).map(|o| (o.slot, o.w, o.h));
        let me = page.at(slot).map(|b| (b.w, b.h)).unwrap();
        if let Some((os, 1, 1)) = other {
            if me == (1, 1) && (w, h) == (1, 1) {
                for b in &mut page.buttons {
                    if b.slot == slot {
                        b.slot = to;
                    } else if b.slot == os {
                        b.slot = slot;
                    }
                }
                *self = page;
                return true;
            }
        }
        let mut m = vec![None; n];
        let mut mine = Vec::new();
        let i = page.buttons.iter().position(|b| b.slot == slot).unwrap();
        let mut b = page.buttons.remove(i);
        b.slot = to;
        b.w = w;
        b.h = h;
        for y in 0..h {
            for x in 0..w {
                m[to + y * cols + x] = Some(to);
            }
        }
        // Everything else keeps its place if it can; the rest moves.
        let mut rest: Vec<Button> = std::mem::take(&mut page.buttons);
        rest.sort_by_key(|b| b.slot);
        let mut moved = Vec::new();
        for mut o in rest {
            if o.slot >= n {
                mine.push(o); // off-grid buttons stay as they are
                continue;
            }
            let (ow, oh) = (o.w.min(cols - o.slot % cols), o.h.min(rows - o.slot / cols));
            if free(&m, cols, o.slot, ow, oh) {
                claim(&mut m, cols, o.slot, ow, oh);
                mine.push(o);
            } else {
                o.w = ow;
                o.h = oh;
                moved.push(o);
            }
        }
        for mut o in moved {
            // Never shrinks another tile: no room at its size = no change.
            let spot = (0..n).find(|&c| c % cols + o.w <= cols && c / cols + o.h <= rows && free(&m, cols, c, o.w, o.h));
            let Some(c) = spot else { return false };
            o.slot = c;
            claim(&mut m, cols, c, o.w, o.h);
            mine.push(o);
        }
        mine.push(b);
        mine.sort_by_key(|b| b.slot);
        page.buttons = mine;
        *self = page;
        true
    }
}

fn free(m: &[Option<usize>], cols: usize, at: usize, w: usize, h: usize) -> bool {
    (0..h).all(|y| (0..w).all(|x| m.get(at + y * cols + x).is_some_and(|c| c.is_none())))
}

fn claim(m: &mut [Option<usize>], cols: usize, at: usize, w: usize, h: usize) {
    for y in 0..h {
        for x in 0..w {
            m[at + y * cols + x] = Some(at);
        }
    }
}

/// The largest span up to `w` x `h` at `slot` over free cells: first along
/// the row, then as many full rows of that width as are free.
fn fit_span(m: &[Option<usize>], cols: usize, rows: usize, slot: usize, w: usize, h: usize) -> (usize, usize) {
    let (c0, r0) = (slot % cols, slot / cols);
    let w = (c0..(c0 + w.max(1)).min(cols)).take_while(|&x| m[r0 * cols + x].is_none()).count().max(1);
    let h = (r0..(r0 + h.max(1)).min(rows)).take_while(|&y| (c0..c0 + w).all(|x| m[y * cols + x].is_none())).count().max(1);
    (w, h)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Obs {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub password: String,
}

/// VRChat OSC: where to send, and whether to listen for its state.
#[derive(Clone, Debug, PartialEq)]
pub struct Osc {
    pub host: String,
    pub port: u16,
    pub receive: bool,
    pub receive_port: u16,
    /// Find VRChat and receive through OSCQuery (mDNS) instead of fixed ports.
    pub oscquery: bool,
}

impl Default for Osc {
    fn default() -> Osc {
        Osc { host: "127.0.0.1".into(), port: 9000, receive: true, receive_port: 9001, oscquery: true }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub cols: usize,
    pub rows: usize,
    /// Size of everything on the panel; 1.0 = 235 x 112 px tiles.
    pub scale: f32,
    pub header: bool,
    /// UI language pack code, or "auto".
    pub language: String,
    pub osc: Osc,
    pub obs: Obs,
    pub pages: Vec<Page>,
}

pub const MAX_COLS: usize = 8;
pub const MAX_ROWS: usize = 6;


/// Ready-made buttons for the "new button" list in settings (and the
/// default deck): (name, description, button).
pub fn templates() -> Vec<(String, String, Button)> {
    let mut v = Vec::new();
    let mut add = |name: String, desc: String, b: Button| v.push((name, desc, b));

    let mut b = Button::new(0, Kind::Toggle);
    b.label = tr("config.vrchat_mic").to_string();
    b.note = tr("config.on").to_string();
    b.note_on = tr("config.muted").to_string();
    b.icon = "E720".into();
    b.icon_on = "EC54".into();
    b.actions = vec![Action::VrcMute];
    add(tr("config.vrchat_mic").to_string(), tr("config.in_game_mic_on_off_osc").to_string(), b);

    let mut b = Button::new(0, Kind::Button);
    b.label = tr("config.hello").to_string();
    b.note = tr("config.chatbox_hi_everyone").to_string();
    b.icon = "E8BD".into();
    b.actions = vec![Action::VrcChat(tr("config.hi_everyone").to_string())];
    add(tr("config.chatbox_message").to_string(), tr("config.show_text_in_the_chatbox").to_string(), b);

    let mut b = Button::new(0, Kind::Toggle);
    b.label = tr("config.avatar_toggle").to_string();
    b.note = tr("config.set_the_parameter_name").to_string();
    b.icon = "E734".into();
    b.icon_on = "E735".into();
    b.actions = vec![Action::VrcParam { name: "Toggle1".into(), value: String::new() }];
    add(tr("config.avatar_toggle").to_string(), tr("config.outfit_prop_on_off_bool").to_string(), b);

    let mut b = Button::new(0, Kind::Knob);
    b.label = tr("config.avatar_slider").to_string();
    b.note = tr("config.float_parameter").to_string();
    b.icon = "E790".into();
    b.target = Target::Avatar;
    b.param = "Slider1".into();
    b.step = 5.0;
    add(tr("config.avatar_slider").to_string(), tr("config.a_float_parameter_color_size").to_string(), b);

    let mut b = Button::new(0, Kind::Toggle);
    b.label = tr("config.discord_mic").to_string();
    b.note = tr("config.discord_keybind_ctrl_shift").to_string();
    b.note_on = tr("config.muted").to_string();
    b.icon = "E720".into();
    b.icon_on = "EC54".into();
    b.actions = vec![Action::Key("Ctrl+Shift+F9".into())];
    add(
        tr("config.discord_mic").to_string(),
        tr("config.bind_toggle_mute_to_the_same").to_string(),
        b,
    );

    let mut b = Button::new(0, Kind::Toggle);
    b.label = tr("config.discord_deafen").to_string();
    b.note = tr("config.discord_keybind_ctrl_shift_2").to_string();
    b.note_on = tr("config.deafened").to_string();
    b.icon = "E7F6".into();
    b.actions = vec![Action::Key("Ctrl+Shift+F10".into())];
    add(
        tr("config.discord_deafen").to_string(),
        tr("config.bind_toggle_deafen_to_the").to_string(),
        b,
    );

    let mut b = Button::new(0, Kind::Knob);
    b.label = tr("config.discord_volume").to_string();
    b.note = tr("config.press_to_mute").to_string();
    b.icon = "E767".into();
    b.target = Target::App;
    b.app = "discord.exe".into();
    add(tr("config.discord_volume").to_string(), tr("config.call_volume_app_volume").to_string(), b);

    let mut b = Button::new(0, Kind::Knob);
    b.label = tr("config.vrchat_volume").to_string();
    b.note = tr("config.press_to_mute").to_string();
    b.icon = "E7FC".into();
    b.target = Target::App;
    b.app = "VRChat.exe".into();
    add(tr("config.vrchat_volume").to_string(), tr("config.game_volume_app_volume").to_string(), b);

    let mut b = Button::new(0, Kind::Knob);
    b.label = tr("config.volume").to_string();
    b.note = tr("config.press_to_mute").to_string();
    b.icon = "E995".into();
    b.target = Target::Master;
    add(tr("config.master_volume").to_string(), tr("config.the_whole_pc").to_string(), b);

    let mut b = Button::new(0, Kind::Button);
    b.label = tr("config.play_pause").to_string();
    b.icon = "E768".into();
    b.actions = vec![Action::Key("MediaPlayPause".into())];
    add(tr("config.music_play_pause").to_string(), tr("config.media_key_for_spotify").to_string(), b);
    v
}

fn template(i: usize, slot: usize) -> Button {
    let mut b = templates().swap_remove(i).2;
    b.slot = slot;
    b
}

impl Config {
    pub fn slots(&self) -> usize {
        self.cols * self.rows
    }

    pub fn page_index(&self, name: &str) -> Option<usize> {
        let n = name.trim();
        self.pages.iter().position(|p| p.name == n).or_else(|| {
            // `page 2` also works: 1-based number.
            n.parse::<usize>().ok().filter(|&i| i >= 1 && i <= self.pages.len()).map(|i| i - 1)
        })
    }

    /// Avatar parameters the deck shows a state for (OSC receive filter).
    pub fn watched_params(&self) -> std::collections::HashSet<String> {
        let mut s = std::collections::HashSet::new();
        for b in self.pages.iter().flat_map(|p| &p.buttons) {
            if let Some(n) = b.osc_bound() {
                s.insert(n);
            }
            if b.kind == Kind::Knob && b.target == Target::Avatar && !b.param.is_empty() {
                s.insert(b.param.clone());
            }
        }
        s
    }

    /// The starter deck, for everyday VRChat: a big mic tile, game and PC
    /// volume, Discord; a music page; a page of chatbox messages.
    pub fn default_layout() -> Config {
        let sized = |mut b: Button, w: usize, h: usize| {
            (b.w, b.h) = (w, h);
            b
        };

        // Main (4 x 3):  [ mic 2x2 ][ PC volume 2x1     ]
        //                [         ][ VRChat volume 2x1 ]
        //                [ D mic ][ D deafen ][ Discord volume 2x1 ]
        let mut main = Page { name: tr("config.main").to_string(), buttons: Vec::new() };
        main.buttons.push(sized(template(0, 0), 2, 2)); // VRChat mic
        let mut pc = sized(template(8, 2), 2, 1);
        pc.label = tr("config.master_volume").to_string();
        main.buttons.push(pc);
        main.buttons.push(sized(template(7, 6), 2, 1)); // VRChat volume
        main.buttons.push(template(4, 8)); // Discord mic
        main.buttons.push(template(5, 9)); // Discord deafen
        main.buttons.push(sized(template(6, 10), 2, 1)); // Discord volume

        // Music:  [ play/pause 2x2 ][ prev ][ next ]
        //         [                ][ mute 2x1     ]
        //         [ PC volume 4x1                  ]
        let mut media = Page { name: tr("config.music").to_string(), buttons: Vec::new() };
        let keys: [(usize, (usize, usize), &str, &str, &str); 4] = [
            (0, (2, 2), tr("config.media_play"), "E768", "MediaPlayPause"),
            (2, (1, 1), tr("config.media_prev"), "E892", "MediaPrev"),
            (3, (1, 1), tr("config.media_next"), "E893", "MediaNext"),
            (6, (2, 1), tr("config.media_mute"), "E74F", ""),
        ];
        for (slot, (w, h), label, icon, key) in keys {
            let mut b = sized(Button::new(slot, Kind::Button), w, h);
            b.label = label.to_string();
            b.icon = icon.to_string();
            b.actions = if key.is_empty() { vec![Action::Mute] } else { vec![Action::Key(key.to_string())] };
            if slot == 0 {
                b.style = Style::Accent;
            }
            media.buttons.push(b);
        }
        let mut pc = sized(template(8, 8), 4, 1);
        pc.label = tr("config.master_volume").to_string();
        media.buttons.push(pc);

        // Chat: six chatbox messages, 2 x 1 each.
        let mut chat = Page { name: tr("config.page_chat").to_string(), buttons: Vec::new() };
        let msgs = [
            ("config.msg_hello_l", "config.msg_hello", "E8BD"),
            ("config.msg_nomic_l", "config.msg_nomic", "EC54"),
            ("config.msg_brb_l", "config.msg_brb", "E916"),
            ("config.msg_back_l", "config.msg_back", "E72A"),
            ("config.msg_thanks_l", "config.msg_thanks", "EB51"),
            ("config.msg_night_l", "config.msg_night", "E708"),
        ];
        for (i, (label, text, icon)) in msgs.into_iter().enumerate() {
            let mut b = sized(Button::new(i * 2, Kind::Button), 2, 1);
            b.label = tr(label).to_string();
            b.note = tr(text).to_string();
            b.icon = icon.into();
            b.actions = vec![Action::VrcChat(tr(text).to_string())];
            chat.buttons.push(b);
        }

        Config {
            cols: 4,
            rows: 3,
            scale: 1.0,
            header: true,
            language: "auto".into(),
            osc: Osc::default(),
            obs: Obs { enabled: false, host: "127.0.0.1".into(), port: 4455, password: String::new() },
            pages: vec![main, media, chat],
        }
    }
}

pub fn path() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.with_file_name("UfoDeck.toml")
}

/// Write via a temp file + rename, so the deck never reads half a file.
pub fn save(c: &Config) -> std::io::Result<()> {
    let p = path();
    let tmp = p.with_extension("toml.tmp");
    std::fs::write(&tmp, to_toml(c))?;
    std::fs::rename(&tmp, &p)
}

fn s(t: &Table, k: &str) -> String {
    t.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

fn num(t: &Table, k: &str) -> Option<f64> {
    t.get(k).and_then(|v| v.as_float().or_else(|| v.as_int().map(|i| i as f64)))
}

fn actions(t: &Table, k: &str) -> Vec<Action> {
    match t.get(k) {
        Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str()).filter_map(Action::parse).collect(),
        Some(Value::Str(s)) => Action::parse(s).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// Numbered sub-tables (`[page.1]`, `[page.1.button.3]`) in number order.
fn numbered(t: Option<&Value>) -> Vec<(usize, &Table)> {
    let mut v: Vec<(usize, &Table)> = t
        .and_then(Value::as_table)
        .map(|t| t.iter().filter_map(|(k, v)| Some((k.parse::<usize>().ok()?, v.as_table()?))).collect())
        .unwrap_or_default();
    v.sort_by_key(|e| e.0);
    v
}

pub fn parse(src: &str) -> Result<Config, String> {
    let root = tinytoml::parse(src)?;
    let mut c = Config::default_layout();
    let empty = Table::new();
    let deck = root.get("deck").and_then(Value::as_table).unwrap_or(&empty);
    c.cols = num(deck, "columns").unwrap_or(4.0).clamp(1.0, MAX_COLS as f64) as usize;
    c.rows = num(deck, "rows").unwrap_or(2.0).clamp(1.0, MAX_ROWS as f64) as usize;
    c.scale = num(deck, "scale").unwrap_or(1.0).clamp(0.5, 2.5) as f32;
    c.header = deck.get("header").and_then(Value::as_bool).unwrap_or(true);
    let lang = s(deck, "language");
    c.language = if lang.is_empty() { "auto".into() } else { lang };
    if let Some(o) = root.get("osc").and_then(Value::as_table) {
        let h = s(o, "host");
        if !h.is_empty() {
            c.osc.host = h;
        }
        c.osc.port = num(o, "port").unwrap_or(9000.0) as u16;
        c.osc.receive = o.get("receive").and_then(Value::as_bool).unwrap_or(true);
        c.osc.oscquery = o.get("oscquery").and_then(Value::as_bool).unwrap_or(true);
        c.osc.receive_port = num(o, "receive_port").unwrap_or(9001.0) as u16;
    }
    if let Some(o) = root.get("obs").and_then(Value::as_table) {
        c.obs.enabled = o.get("enabled").and_then(Value::as_bool).unwrap_or(false);
        let h = s(o, "host");
        if !h.is_empty() {
            c.obs.host = h;
        }
        c.obs.port = num(o, "port").unwrap_or(4455.0) as u16;
        c.obs.password = s(o, "password");
    }
    let pages = numbered(root.get("page"));
    if !pages.is_empty() {
        c.pages.clear();
    }
    for (n, pt) in pages {
        let mut name = s(pt, "name");
        if name.is_empty() {
            name = n.to_string();
        }
        let mut page = Page { name, buttons: Vec::new() };
        for (slot, bt) in numbered(pt.get("button")) {
            if slot == 0 || slot > 512 {
                continue;
            }
            let kind = match s(bt, "type").as_str() {
                "toggle" => Kind::Toggle,
                "knob" => Kind::Knob,
                "clock" => Kind::Clock,
                _ => Kind::Button,
            };
            let mut b = Button::new(slot - 1, kind);
            // size = "2x1": columns x rows.
            let size = s(bt, "size");
            if let Some((a, z)) = size.trim().split_once(['x', 'X', '*']) {
                b.w = a.trim().parse::<usize>().unwrap_or(1).clamp(1, MAX_COLS);
                b.h = z.trim().parse::<usize>().unwrap_or(1).clamp(1, MAX_ROWS);
            }
            b.label = s(bt, "label");
            b.note = s(bt, "note");
            b.note_on = s(bt, "note_on");
            b.icon = s(bt, "icon");
            b.icon_on = s(bt, "icon_on");
            b.image = s(bt, "image");
            b.style = match s(bt, "style").as_str() {
                "accent" => Style::Accent,
                "quiet" => Style::Quiet,
                _ => Style::Default,
            };
            b.actions = actions(bt, "actions");
            b.actions_off = actions(bt, "actions_off");
            b.target = match s(bt, "target").as_str() {
                "keys" => Target::Keys,
                "app" => Target::App,
                "obs" => Target::Obs,
                "avatar" => Target::Avatar,
                _ => Target::Master,
            };
            b.up = s(bt, "up");
            b.down = s(bt, "down");
            b.app = s(bt, "app");
            b.input = s(bt, "input");
            b.param = s(bt, "param");
            b.step = num(bt, "step").unwrap_or(2.0).clamp(0.1, 50.0) as f32;
            page.buttons.push(b);
        }
        c.pages.push(page);
    }
    if c.pages.is_empty() {
        c.pages.push(Page { name: "1".into(), buttons: Vec::new() });
    }
    Ok(c)
}

/// A TOML string: literal `'…'` when that needs no escapes (paths stay
/// readable), else a basic `"…"` string.
fn q(s: &str) -> String {
    if !s.contains('\'') && !s.contains('\n') && s.contains('\\') && !s.chars().any(char::is_control) {
        return format!("'{s}'");
    }
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(o, "\\u{:04X}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn fnum(v: f32) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r.fract() == 0.0 {
        format!("{r:.1}")
    } else {
        format!("{r}")
    }
}

fn write_actions(o: &mut String, key: &str, a: &[Action]) {
    if a.is_empty() {
        return;
    }
    let items: Vec<String> = a.iter().map(|x| q(&x.to_line())).collect();
    let _ = writeln!(o, "{key} = [{}]", items.join(", "));
}

pub fn to_toml(c: &Config) -> String {
    let mut o = String::new();
    o.push_str(tr("config.file_header"));
    o.push_str("

");
    let _ = writeln!(
        o,
        "[deck]\ncolumns = {}\nrows = {}\nscale = {}\nheader = {}\nlanguage = {}\n",
        c.cols,
        c.rows,
        fnum(c.scale),
        c.header,
        q(&c.language)
    );
    let _ = writeln!(
        o,
        "[osc]\noscquery = {}\nhost = {}\nport = {}\nreceive = {}\nreceive_port = {}\n",
        c.osc.oscquery,
        q(&c.osc.host),
        c.osc.port,
        c.osc.receive,
        c.osc.receive_port
    );
    let _ = writeln!(
        o,
        "[obs]\nenabled = {}\nhost = {}\nport = {}\npassword = {}\n",
        c.obs.enabled,
        q(&c.obs.host),
        c.obs.port,
        q(&c.obs.password)
    );
    for (pi, p) in c.pages.iter().enumerate() {
        let _ = writeln!(o, "[page.{}]\nname = {}\n", pi + 1, q(&p.name));
        let mut bs: Vec<&Button> = p.buttons.iter().collect();
        bs.sort_by_key(|b| b.slot);
        for b in bs {
            let _ = writeln!(o, "[page.{}.button.{}]", pi + 1, b.slot + 1);
            let kind = match b.kind {
                Kind::Button => "button",
                Kind::Toggle => "toggle",
                Kind::Knob => "knob",
                Kind::Clock => "clock",
            };
            let _ = writeln!(o, "type = \"{kind}\"");
            if (b.w, b.h) != (1, 1) {
                let _ = writeln!(o, "size = \"{}x{}\"", b.w, b.h);
            }
            for (k, v) in [("label", &b.label), ("note", &b.note), ("icon", &b.icon), ("image", &b.image)] {
                if !v.is_empty() {
                    let _ = writeln!(o, "{k} = {}", q(v));
                }
            }
            if b.kind == Kind::Toggle {
                for (k, v) in [("note_on", &b.note_on), ("icon_on", &b.icon_on)] {
                    if !v.is_empty() {
                        let _ = writeln!(o, "{k} = {}", q(v));
                    }
                }
            }
            match b.style {
                Style::Accent => o.push_str("style = \"accent\"\n"),
                Style::Quiet => o.push_str("style = \"quiet\"\n"),
                Style::Default => {}
            }
            if b.kind == Kind::Knob {
                let t = match b.target {
                    Target::Keys => "keys",
                    Target::Master => "master",
                    Target::App => "app",
                    Target::Obs => "obs",
                    Target::Avatar => "avatar",
                };
                let _ = writeln!(o, "target = \"{t}\"\nstep = {}", fnum(b.step));
                match b.target {
                    Target::Keys => {
                        let _ = writeln!(o, "up = {}\ndown = {}", q(&b.up), q(&b.down));
                    }
                    Target::App => {
                        let _ = writeln!(o, "app = {}", q(&b.app));
                    }
                    Target::Obs => {
                        let _ = writeln!(o, "input = {}", q(&b.input));
                    }
                    Target::Avatar => {
                        let _ = writeln!(o, "param = {}", q(&b.param));
                    }
                    Target::Master => {}
                }
            }
            write_actions(&mut o, "actions", &b.actions);
            if b.kind == Kind::Toggle {
                write_actions(&mut o, "actions_off", &b.actions_off);
            }
            o.push('\n');
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_default() {
        let c = Config::default_layout();
        let s = to_toml(&c);
        toml::from_str::<toml::Table>(&s).expect("standard TOML");
        let back = parse(&s).unwrap();
        assert_eq!(c, back);
    }

    fn grid(p: &Page, cols: usize, rows: usize) -> String {
        p.cover(cols, rows)
            .chunks(cols)
            .map(|r| r.iter().map(|c| c.map_or(".".to_string(), |s| s.to_string())).collect::<Vec<_>>().join(""))
            .collect::<Vec<_>>()
            .join("/")
    }

    #[test]
    fn bento_cover_and_place() {
        let mut p = Page { name: "t".into(), buttons: (0..8).map(|i| Button::new(i, Kind::Button)).collect() };
        assert_eq!(grid(&p, 4, 2), "0123/4567");
        // Growing 0 to 2x2 would move 1, 4, 5, but no cell is free.
        assert!(!p.place(4, 2, 0, 0, 2, 2));
        p.buttons.retain(|b| b.slot != 7 && b.slot != 6 && b.slot != 3);
        assert_eq!(grid(&p, 4, 2), "012./45..");
        assert!(p.place(4, 2, 0, 0, 2, 2));
        assert_eq!(grid(&p, 4, 2), "0023/0067");
        assert_eq!(p.span(4, 2, 0), Some((2, 2)));
        // Moving it right pushes the small tiles left.
        assert!(p.place(4, 2, 0, 2, 2, 2));
        assert_eq!(grid(&p, 4, 2), "0122/4522");
        // Two singles still just swap.
        assert!(p.place(4, 2, 0, 4, 1, 1));
        assert_eq!(grid(&p, 4, 2), "0122/4522");
        // Overlapping spans in a hand-edited file: the later one is cut.
        let mut q = Page { name: "q".into(), buttons: vec![Button::new(0, Kind::Button), Button::new(1, Kind::Button)] };
        q.buttons[0].w = 3;
        q.buttons[1].h = 2;
        assert_eq!(grid(&q, 4, 2), "000./....");
        assert_eq!(q.span(4, 2, 1), None);
        // A wide tile in the way is moved whole, never shrunk.
        let mut w = Page { name: "w".into(), buttons: vec![Button::new(0, Kind::Button), Button::new(1, Kind::Knob), Button::new(6, Kind::Button)] };
        w.buttons[1].w = 2;
        assert_eq!(grid(&w, 4, 2), "011./..6.");
        assert!(w.place(4, 2, 0, 0, 2, 1));
        assert_eq!(grid(&w, 4, 2), "0022/..6.");
        // ...and when it has no room at its size, the resize is refused.
        w.buttons.push(Button::new(4, Kind::Button));
        w.buttons.push(Button::new(7, Kind::Button));
        let before = w.clone();
        assert!(!w.place(4, 2, 0, 0, 3, 1));
        assert_eq!(w, before);
        // Cut at the grid edge.
        let mut e = Page { name: "e".into(), buttons: vec![Button::new(3, Kind::Clock)] };
        e.buttons[0].w = 2;
        assert_eq!(e.span(4, 2, 3), Some((1, 1)));
    }

    #[test]
    fn starter_deck_tiles_fit() {
        let c = Config::default_layout();
        for p in &c.pages {
            for b in &p.buttons {
                assert_eq!(p.span(c.cols, c.rows, b.slot), Some((b.w, b.h)), "{} / {}", p.name, b.label);
            }
        }
    }

    #[test]
    fn tricky_strings() {
        let mut c = Config::default_layout();
        let b = &mut c.pages[0].buttons[0];
        b.label = "a \"q\" \\ 'x'".into();
        b.actions = vec![
            Action::Launch { path: r"C:\Program Files\Game\game.exe".into(), args: "--fast".into() },
            Action::VrcChat("hi
there".into()),
            Action::VrcParam { name: "Hat".into(), value: "true".into() },
            Action::VrcParam { name: "Glow".into(), value: String::new() },
            Action::Osc { addr: "/input/Jump".into(), value: "1".into() },
            Action::Type("line1\nline2 \\ end".into()),
            Action::Run(r#"echo "hi" > C:\t.txt"#.into()),
        ];
        let s = to_toml(&c);
        toml::from_str::<toml::Table>(&s).expect("standard TOML");
        assert_eq!(parse(&s).unwrap(), c);
    }
}
