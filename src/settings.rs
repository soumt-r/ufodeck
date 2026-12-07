//! The desktop settings window: edit the deck, see it live, saved to
//! UfoDeck.toml (the VR deck reloads it). Drawn with Direct2D in the ReUI dark
//! look; only the text boxes are native EDIT controls, so typing, Korean IME,
//! copy/paste and undo inside a box all work like any Windows text box.
//!
//! Immediate-mode layout: every paint lays out and draws the whole window and
//! records where the clickable things and text boxes are. Text boxes are kept
//! in a pool keyed by what they edit, created / moved / removed after a paint.

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::core::{w, Interface, BOOL, HSTRING, PCSTR, PCWSTR, PWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OPENFILENAMEW};
use windows::Win32::UI::Controls::{EM_SETMARGINS, EM_SETSEL};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::config::{self, Action, Button, Config, Kind, Page, Style, Target, VERBS};
use crate::gfx::{self, inside, rect, rgb, rgba, Align, Hit, Painter, View};
use crate::{keys, obs, tr};

type Rect = D2D_RECT_F;

const TOP: f32 = 64.0;
const LEFT_W: f32 = 248.0;
const RIGHT_W: f32 = 420.0;
const M: f32 = 16.0;
const ROW: f32 = 36.0;
const R: f32 = 10.0;
const SAVE_TIMER: usize = 7;

/// The two views: editing buttons, and everything else.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Edit,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum List {
    On,
    Off,
}

/// What a text box edits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FKey {
    PageName,
    ObsHost,
    ObsPort,
    ObsPass,
    OscPort,
    OscRecvPort,
    Label,
    Note,
    NoteOn,
    Image,
    Up,
    Down,
    App,
    Input,
    Param,
    Step,
    Arg(List, usize),
    Args(List, usize),
}

/// Something clickable.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Id {
    Tab(Tab),
    OscQuery,
    Language,
    Cols(i32),
    Rows(i32),
    Scale(i32),
    Header,
    Page(usize),
    PageAdd,
    PageDel,
    PageUp,
    PageDown,
    ObsEnable,
    OscReceive,
    Template(usize),
    OpenFile,
    OpenFolder,
    Slot(usize),
    DeckHead(Hit),
    SetKind(Kind),
    SetSize(usize, usize),
    SetStyle(Style),
    SetTarget(Target),
    New(Kind),
    NewFolder,
    IconPick(bool),
    ImagePick,
    ImageClear,
    ActAdd(List),
    ActType(List, usize),
    ActUp(List, usize),
    ActDel(List, usize),
    Record(FKey),
    Browse(List, usize),
    Choose(FKey),
    DeleteButton,
    PreviewOn,
    Glyph(char),
    PickerClose,
    PickerBg,
    Nothing,
}

struct Field {
    key: FKey,
    r: Rect,
    clip: Rect,
    text: String,
    password: bool,
}

#[derive(Default)]
struct Frame {
    hits: Vec<(Id, Rect)>,
    fields: Vec<Field>,
}

enum Modal {
    Menu { items: Vec<String>, checked: Option<usize>, at: (f32, f32), then: MenuFor },
    File { image: bool, then: Option<(List, usize)> },
}

#[derive(Clone, Copy)]
enum MenuFor {
    Language,
    ActType(List, usize),
    AddAction(List),
    Choose(FKey),
}

struct App {
    hwnd: HWND,
    tab: Tab,
    p: Option<Painter>,
    rt: Option<ID2D1HwndRenderTarget>,
    dpi: f32,
    cfg: Config,
    page: usize,
    sel: Option<usize>,
    /// Scroll offsets: 0 = left panel, 1 = inspector, 2 = icon picker.
    scroll: [f32; 3],
    max_scroll: [f32; 3],
    mouse: (f32, f32),
    pressed: Option<Id>,
    drag: Option<(usize, (f32, f32), bool)>,
    frame: Frame,
    edits: Vec<(FKey, HWND)>,
    font: HFONT,
    recording: Option<FKey>,
    picker: Option<bool>,
    glyphs: Vec<char>,
    preview_on: bool,
    obs: obs::State,
    dirty_save: bool,
    status: String,
    undo: Vec<Config>,
    redo: Vec<Config>,
    /// The text box whose typing is already covered by an undo snapshot.
    undo_field: Option<FKey>,
    clip: Option<Button>,
    /// Preview placement: origin and scale, for mapping clicks.
    pv: (f32, f32, f32),
    syncing: bool,
}

thread_local! {
    static ST: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Run `f` on the app unless it's already borrowed (re-entrant messages from
/// modal loops or our own EDIT updates): those are simply skipped.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    ST.with(|s| s.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

static EDIT_BRUSH: AtomicIsize = AtomicIsize::new(0);

fn colorref(c: u32) -> COLORREF {
    COLORREF(((c & 0xff) << 16) | (c & 0xff00) | ((c >> 16) & 0xff))
}

fn verb_name(v: &str) -> &'static str {
    match v {
        "key" => tr("settings.press_a_hotkey"),
        "vrc-mute" => tr("settings.vrchat_mic_on_off"),
        "vrc-chat" => tr("settings.vrchat_chatbox_message"),
        "vrc-param" => tr("settings.vrchat_avatar_parameter"),
        "osc" => tr("settings.osc_message_advanced"),
        "launch" => tr("settings.open_app_or_file"),
        "url" => tr("settings.open_a_url"),
        "run" => tr("settings.run_a_command"),
        "type" => tr("settings.type_text"),
        "page" => tr("settings.go_to_page"),
        "page-back" => tr("settings.go_back"),
        "page-next" => tr("settings.next_page"),
        "page-prev" => tr("settings.previous_page"),
        "wait" => tr("settings.wait"),
        "mute" => tr("settings.mute_unmute_sound"),
        "obs-scene" => tr("settings.obs_switch_scene"),
        "obs-record" => tr("settings.obs_start_stop_recording"),
        "obs-stream" => tr("settings.obs_start_stop_streaming"),
        "obs-replay" => tr("settings.obs_save_replay"),
        "obs-mute" => tr("settings.obs_mute_input"),
        _ => "?",
    }
}

/// Fluent icons people reach for first; the rest of the font follows.
const COMMON: &[u32] = &[
    0xE720, 0xEC54, 0xE767, 0xE74F, 0xE768, 0xE769, 0xE71A, 0xE892, 0xE893, 0xE8D6, 0xE7C8, 0xE714, 0xE722, 0xE7F4, 0xE7FC, 0xE713, 0xE80F,
    0xE72B, 0xE72A, 0xE710, 0xE711, 0xE74D, 0xE70F, 0xE70B, 0xE8BD, 0xE715, 0xE774, 0xE71B, 0xE756, 0xE8A7, 0xE8B7, 0xE8E5, 0xE74E,
    0xE8C8, 0xE77F, 0xE7A7, 0xE7A6, 0xE72C, 0xE721, 0xE734, 0xE735, 0xEB51, 0xE7BA, 0xE946, 0xE897, 0xE72E, 0xE785, 0xE77B, 0xE716,
    0xE717, 0xE945, 0xE706, 0xE708, 0xE7E8, 0xE823, 0xE916, 0xE787, 0xE8B9, 0xE790, 0xE7C1, 0xE909, 0xE707, 0xE8AB, 0xE8EE, 0xE8B1,
    0xE7F5, 0xE7F6, 0xE701, 0xE702, 0xE8A9, 0xE8FD, 0xE7BE, 0xE8F2, 0xE7E7, 0xE81C, 0xEA8F, 0xE9CA, 0xE95F, 0xE8D9,
];

fn icon_font(dw: &IDWriteFactory, family: PCWSTR) -> Option<IDWriteFont> {
    unsafe {
        let mut coll = None;
        dw.GetSystemFontCollection(&mut coll, false).ok()?;
        let coll = coll?;
        let (mut idx, mut found) = (0u32, BOOL(0));
        coll.FindFamilyName(family, &mut idx, &mut found).ok()?;
        if !found.as_bool() {
            return None;
        }
        coll.GetFontFamily(idx).ok()?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()
    }
}

// ---------------------------------------------------------------- drawing kit

struct Ctx<'a> {
    p: &'a mut Painter,
    fr: &'a mut Frame,
    clip: Rect,
    mouse: (f32, f32),
    pressed: Option<Id>,
    modal: bool,
}

impl Ctx<'_> {
    fn hot(&self, r: &Rect) -> bool {
        !self.modal && inside(r, self.mouse.0, self.mouse.1) && inside(&self.clip, self.mouse.0, self.mouse.1)
    }
    fn hit(&mut self, id: Id, r: Rect) {
        // Only the visible part of a scrolled panel is clickable.
        let c = D2D_RECT_F {
            left: r.left.max(self.clip.left),
            top: r.top.max(self.clip.top),
            right: r.right.min(self.clip.right),
            bottom: r.bottom.min(self.clip.bottom),
        };
        if c.right > c.left && c.bottom > c.top {
            self.fr.hits.push((id, c));
        }
    }
    fn surface(&self, r: Rect, id: Id, radius: f32) -> bool {
        let hot = self.hot(&r);
        let down = hot && self.pressed == Some(id);
        let c = if down {
            gfx::SURFACE_3
        } else if hot {
            0x2c2c31
        } else {
            gfx::SURFACE_2
        };
        self.p.fill(r, radius, rgb(c));
        self.p.hairline(r, radius);
        hot
    }
    fn button(&mut self, id: Id, r: Rect, label: &str) {
        self.surface(r, id, R);
        self.p.text(label, &self.p.f.callout, r, rgb(gfx::TEXT), Align::Center);
        self.hit(id, r);
    }
    fn primary(&mut self, id: Id, r: Rect, label: &str) {
        let hot = self.hot(&r);
        self.p.fill(r, R, rgb(if hot { 0xffffff } else { gfx::ACCENT }));
        self.p.text(label, &self.p.f.callout, r, rgb(gfx::ON_ACCENT), Align::Center);
        self.hit(id, r);
    }
    fn icon_button(&mut self, id: Id, r: Rect, g: char) {
        let hot = self.surface(r, id, 8.0);
        self.p.glyph(g, &self.p.f.icon_sm, r, rgb(if hot { gfx::TEXT } else { gfx::TEXT_2 }), Align::Center);
        self.hit(id, r);
    }
    fn label(&self, s: &str, r: Rect) {
        self.p.text(s, &self.p.f.callout, r, rgb(gfx::TEXT_2), Align::Left);
    }
    fn heading(&self, s: &str, x: f32, y: f32, w: f32) {
        self.p.text(s, &self.p.f.headline, rect(x, y, w, 24.0), rgb(gfx::TEXT), Align::Left);
    }
    fn field(&mut self, key: FKey, r: Rect, text: String, password: bool) {
        self.p.fill(r, R, rgb(gfx::SURFACE_2));
        self.p.hairline(r, R);
        self.fr.fields.push(Field { key, r, clip: self.clip, text, password });
    }
    fn dropdown(&mut self, id: Id, r: Rect, value: &str) {
        let hot = self.surface(r, id, R);
        let trc = D2D_RECT_F { left: r.left + 12.0, right: r.right - 32.0, ..r };
        self.p.text(value, &self.p.f.callout, trc, rgb(gfx::TEXT), Align::Left);
        let gr = D2D_RECT_F { left: r.right - 32.0, ..r };
        self.p.glyph('\u{E70D}', &self.p.f.icon_sm, gr, rgb(if hot { gfx::TEXT } else { gfx::TEXT_2 }), Align::Center);
        self.hit(id, r);
    }
    fn switch(&mut self, id: Id, r: Rect, label: &str, on: bool) {
        self.p.text(label, &self.p.f.callout, r, rgb(gfx::TEXT), Align::Left);
        let pill = rect(r.right - 40.0, r.top + (r.bottom - r.top - 24.0) / 2.0, 40.0, 24.0);
        let hot = self.hot(&r);
        self.p.fill(pill, 12.0, rgb(if on { gfx::ACCENT } else if hot { 0x34343a } else { gfx::SURFACE_3 }));
        let kx = if on { pill.right - 21.0 } else { pill.left + 3.0 };
        self.p.fill(rect(kx, pill.top + 3.0, 18.0, 18.0), 9.0, rgb(if on { gfx::ON_ACCENT } else { gfx::TEXT_2 }));
        self.hit(id, r);
    }
    /// A row of choices, one selected.
    fn segmented(&mut self, r: Rect, items: &[(Id, &str)], sel: usize) {
        self.p.fill(r, R, rgb(gfx::SURFACE_2));
        self.p.hairline(r, R);
        let w = (r.right - r.left - 4.0) / items.len() as f32;
        for (i, (id, label)) in items.iter().enumerate() {
            let s = rect(r.left + 2.0 + i as f32 * w, r.top + 2.0, w, r.bottom - r.top - 4.0);
            if i == sel {
                self.p.fill(s, R - 2.0, rgb(gfx::ACCENT));
                self.p.text(label, &self.p.f.callout, s, rgb(gfx::ON_ACCENT), Align::Center);
            } else {
                if self.hot(&s) {
                    self.p.fill(s, R - 2.0, rgb(gfx::SURFACE_3));
                }
                self.p.text(label, &self.p.f.callout, s, rgb(gfx::TEXT_2), Align::Center);
            }
            self.hit(*id, s);
        }
    }
    /// Tile sizes as little shapes; `ok[i]` false = no room (not clickable).
    fn size_picker(&mut self, r: Rect, sizes: &[(usize, usize)], ok: &[bool], sel: Option<usize>) {
        self.p.fill(r, R, rgb(gfx::SURFACE_2));
        self.p.hairline(r, R);
        let w = (r.right - r.left - 4.0) / sizes.len() as f32;
        for (i, &(sw, sh)) in sizes.iter().enumerate() {
            let s = rect(r.left + 2.0 + i as f32 * w, r.top + 2.0, w, r.bottom - r.top - 4.0);
            let on = sel == Some(i);
            if on {
                self.p.fill(s, R - 2.0, rgb(gfx::ACCENT));
            } else if ok[i] && self.hot(&s) {
                self.p.fill(s, R - 2.0, rgb(gfx::SURFACE_3));
            }
            // The shape: cells of 7 x 5 with 2 px gaps, centred.
            let (cw, ch, g) = (7.0, 5.0, 2.0);
            let (bw, bh) = (sw as f32 * cw + (sw as f32 - 1.0) * g, sh as f32 * ch + (sh as f32 - 1.0) * g);
            let cx0 = (s.left + s.right) / 2.0;
            let shape = rect(cx0 - bw / 2.0, (s.top + s.bottom) / 2.0 - bh / 2.0 - 5.0, bw, bh);
            let col = if on { gfx::ON_ACCENT } else if ok[i] { gfx::TEXT_2 } else { gfx::TEXT_3 };
            self.p.fill(shape, 2.0, rgba(col, if ok[i] || on { 0.9 } else { 0.5 }));
            let label = format!("{sw}\u{00d7}{sh}");
            let lr = rect(s.left, shape.bottom + 1.0, s.right - s.left, 14.0);
            self.p.text(&label, &self.p.f.callout, lr, rgb(col), Align::Center);
            if ok[i] {
                self.hit(Id::SetSize(sw, sh), s);
            }
        }
    }
    fn stepper(&mut self, r: Rect, label: &str, value: &str, minus: Id, plus: Id) {
        self.p.text(label, &self.p.f.callout, r, rgb(gfx::TEXT), Align::Left);
        let b2 = rect(r.right - 32.0, r.top + 2.0, 32.0, 32.0);
        let b1 = rect(b2.left - 32.0 - 56.0, r.top + 2.0, 32.0, 32.0);
        self.icon_button(minus, b1, '\u{E738}');
        self.icon_button(plus, b2, '\u{E710}');
        self.p.text(value, &self.p.f.callout, rect(b1.right, r.top, 56.0, r.bottom - r.top), rgb(gfx::TEXT), Align::Center);
    }
}

fn panel(p: &Painter, r: Rect) {
    p.fill(r, gfx::RADIUS, rgb(gfx::SURFACE_1));
    p.hairline(r, gfx::RADIUS);
}

impl App {
    fn page(&self) -> &Page {
        &self.cfg.pages[self.page]
    }
    fn button(&self) -> Option<&Button> {
        self.page().at(self.sel?)
    }
    fn button_mut(&mut self) -> Option<&mut Button> {
        let s = self.sel?;
        self.cfg.pages[self.page].at_mut(s)
    }
    fn list(&self, l: List) -> Option<&Vec<Action>> {
        let b = self.button()?;
        Some(if l == List::On { &b.actions } else { &b.actions_off })
    }
    fn list_mut(&mut self, l: List) -> Option<&mut Vec<Action>> {
        let b = self.button_mut()?;
        Some(if l == List::On { &mut b.actions } else { &mut b.actions_off })
    }

    fn size(&self) -> (f32, f32) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        (rc.right as f32 * 96.0 / self.dpi, rc.bottom as f32 * 96.0 / self.dpi)
    }

    fn field_text(&self, k: FKey) -> String {
        let b = self.button();
        let bs = |f: fn(&Button) -> &String| b.map(|b| f(b).clone()).unwrap_or_default();
        match k {
            FKey::PageName => self.page().name.clone(),
            FKey::ObsHost => self.cfg.obs.host.clone(),
            FKey::ObsPort => self.cfg.obs.port.to_string(),
            FKey::ObsPass => self.cfg.obs.password.clone(),
            FKey::OscPort => self.cfg.osc.port.to_string(),
            FKey::OscRecvPort => self.cfg.osc.receive_port.to_string(),
            FKey::Label => bs(|b| &b.label),
            FKey::Note => bs(|b| &b.note),
            FKey::NoteOn => bs(|b| &b.note_on),
            FKey::Image => bs(|b| &b.image),
            FKey::Up => bs(|b| &b.up),
            FKey::Down => bs(|b| &b.down),
            FKey::App => bs(|b| &b.app),
            FKey::Input => bs(|b| &b.input),
            FKey::Param => bs(|b| &b.param),
            FKey::Step => b.map(|b| fmt_num(b.step)).unwrap_or_default(),
            FKey::Arg(l, i) => self.list(l).and_then(|v| v.get(i)).and_then(Action::arg).unwrap_or_default(),
            FKey::Args(l, i) => self.list(l).and_then(|v| v.get(i)).and_then(Action::arg2).unwrap_or_default(),
        }
    }

    /// A text box changed: write it into the config.
    fn set_field(&mut self, k: FKey, v: &str) {
        if self.undo_field != Some(k) {
            self.snapshot();
            self.undo_field = Some(k);
        }
        match k {
            FKey::PageName => {
                let old = self.page().name.clone();
                let new = v.trim().to_string();
                // Keep `page` actions pointing at the renamed page.
                for p in &mut self.cfg.pages {
                    for b in &mut p.buttons {
                        for a in b.actions.iter_mut().chain(b.actions_off.iter_mut()) {
                            if let Action::Page(n) = a {
                                if *n == old {
                                    *n = new.clone();
                                }
                            }
                        }
                    }
                }
                self.cfg.pages[self.page].name = new;
            }
            FKey::ObsHost => self.cfg.obs.host = v.trim().to_string(),
            FKey::ObsPort => self.cfg.obs.port = v.trim().parse().unwrap_or(4455),
            FKey::ObsPass => self.cfg.obs.password = v.to_string(),
            FKey::OscPort => self.cfg.osc.port = v.trim().parse().unwrap_or(9000),
            FKey::OscRecvPort => self.cfg.osc.receive_port = v.trim().parse().unwrap_or(9001),
            FKey::Arg(l, i) => {
                if let Some(a) = self.list_mut(l).and_then(|x| x.get_mut(i)) {
                    a.set_arg(v);
                }
            }
            FKey::Args(l, i) => {
                if let Some(a) = self.list_mut(l).and_then(|x| x.get_mut(i)) {
                    a.set_arg2(v);
                }
            }
            _ => {
                let Some(b) = self.button_mut() else { return };
                let s = v.to_string();
                match k {
                    FKey::Label => b.label = s,
                    FKey::Note => b.note = s,
                    FKey::NoteOn => b.note_on = s,
                    FKey::Image => b.image = s.trim().to_string(),
                    FKey::Up => b.up = s,
                    FKey::Down => b.down = s,
                    FKey::App => b.app = s.trim().to_string(),
                    FKey::Input => b.input = s,
                    FKey::Param => b.param = s.trim().to_string(),
                    FKey::Step => b.step = s.trim().replace(',', ".").parse::<f32>().unwrap_or(2.0).clamp(0.1, 50.0),
                    _ => {}
                }
            }
        }
        self.changed(false);
    }

    fn snapshot(&mut self) {
        self.undo.push(self.cfg.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// The config changed: save soon, repaint. `rebuild` = the text boxes no
    /// longer match (selection / structure changed), so recreate them.
    fn changed(&mut self, rebuild: bool) {
        self.dirty_save = true;
        self.status = tr("settings.saving").into();
        if rebuild {
            self.reset_fields();
        }
        unsafe {
            SetTimer(Some(self.hwnd), SAVE_TIMER, 250, None);
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
        obs::configure(&self.cfg.obs, self.hwnd);
        crate::osc::configure(&self.cfg.osc, Default::default(), self.hwnd, false);
    }

    fn structural(&mut self) {
        self.snapshot();
        self.undo_field = None;
    }

    fn save_now(&mut self) {
        if !self.dirty_save {
            return;
        }
        self.dirty_save = false;
        self.status = match config::save(&self.cfg) {
            Ok(()) => tr("settings.saved").into(),
            Err(e) => format!("{}: {e}", tr("settings.save_failed")),
        };
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn reset_fields(&mut self) {
        self.syncing = true;
        for (_, h) in self.edits.drain(..) {
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
        self.syncing = false;
        self.undo_field = None;
    }

    fn select(&mut self, slot: Option<usize>) {
        if self.sel != slot {
            self.sel = slot;
            self.scroll[1] = 0.0;
            self.recording = None;
            self.reset_fields();
        }
    }

    fn go_page(&mut self, i: usize) {
        let i = i.min(self.cfg.pages.len() - 1);
        if i != self.page {
            self.page = i;
            self.sel = None;
            self.scroll[1] = 0.0;
            self.reset_fields();
        }
    }

    fn undo_redo(&mut self, redo: bool) {
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some(c) = from.pop() {
            to.push(std::mem::replace(&mut self.cfg, c));
            self.page = self.page.min(self.cfg.pages.len() - 1);
            self.undo_field = None;
            self.changed(true);
        }
    }
}

fn fmt_num(v: f32) -> String {
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v}")
    }
}

// ---------------------------------------------------------------- layout + draw

fn draw(app: &mut App) {
    let Some(mut p) = app.p.take() else { return };
    let (w, h) = app.size();
    let mut fr = Frame::default();
    unsafe {
        p.rt.BeginDraw();
        p.rt.SetTransform(&gfx::scale_matrix(1.0, 0.0, 0.0));
        p.rt.Clear(Some(&rgb(gfx::BG)));
    }
    let modal = app.picker.is_some();
    {
        let full = rect(0.0, 0.0, w, h);
        let mut cx = Ctx { p: &mut p, fr: &mut fr, clip: full, mouse: app.mouse, pressed: app.pressed, modal };
        top_bar(app, &mut cx, w);
        if app.tab == Tab::Edit {
            pages_panel(app, &mut cx, h);
            inspector(app, &mut cx, w, h);
        } else {
            settings_panel(app, &mut cx, w, h);
        }
    }
    let area = if app.tab == Tab::Edit {
        rect(LEFT_W + 2.0 * M, TOP, w - LEFT_W - RIGHT_W - 4.0 * M, h - TOP - M)
    } else {
        let sw = settings_w(w) + 2.0 * M;
        rect(sw + M, TOP + 8.0, w - sw - 2.0 * M, h - TOP - M)
    };
    preview(app, &mut p, &mut fr, area);
    if let Some(on) = app.picker {
        let full = rect(0.0, 0.0, w, h);
        let mut cx = Ctx { p: &mut p, fr: &mut fr, clip: full, mouse: app.mouse, pressed: app.pressed, modal: false };
        picker(app, &mut cx, w, h, on);
    }
    unsafe {
        if p.rt.EndDraw(None, None).is_err() {
            // Device lost: rebuild the target on the next paint.
            app.rt = None;
            app.frame = fr;
            return;
        }
    }
    app.p = Some(p);
    app.frame = fr;
    sync_fields(app);
}

fn top_bar(app: &App, cx: &mut Ctx, w: f32) {
    cx.p.text("UFO Deck", &cx.p.f.title, rect(M + 4.0, 0.0, 200.0, TOP), rgb(gfx::TEXT), Align::Left);
    let tw = cx.p.measure("UFO Deck", &cx.p.f.title);
    let tx = M + 4.0 + tw + 28.0;
    let tabs = [(Id::Tab(Tab::Edit), tr("settings.tab_buttons")), (Id::Tab(Tab::Settings), tr("settings.tab_settings"))];
    cx.segmented(rect(tx, 14.0, 232.0, ROW), &tabs, (app.tab == Tab::Settings) as usize);
    let hint = if app.recording.is_some() { tr("settings.press_the_key_combination") } else { &app.status };
    let hx = tx + 232.0 + 2.0 * M;
    cx.p.text(hint, &cx.p.f.callout, rect(hx, 0.0, w - hx - M, TOP), rgb(gfx::TEXT_2), Align::Right);
}

/// Edit tab, left: the pages and nothing else.
fn pages_panel(app: &mut App, cx: &mut Ctx, h: f32) {
    let pr = rect(M, TOP, LEFT_W, h - TOP - M);
    panel(cx.p, pr);
    let clip = gfx::inset(pr, 1.0);
    cx.clip = clip;
    unsafe { cx.p.rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    let x = pr.left + M;
    let iw = LEFT_W - 2.0 * M;
    let mut y = pr.top + M - app.scroll[0];

    cx.heading(tr("settings.pages"), x, y, iw - 40.0);
    let ib = 28.0;
    cx.icon_button(Id::PageAdd, rect(x + iw - ib, y - 2.0, ib, ib), '\u{E710}');
    y += 34.0;
    let n = app.cfg.pages.len();
    for i in 0..n {
        let r = rect(x, y, iw, ROW);
        let selected = i == app.page;
        let hot = cx.hot(&r);
        if selected {
            cx.p.fill(r, R, rgb(gfx::SURFACE_3));
        } else if hot {
            cx.p.fill(r, R, rgb(gfx::SURFACE_2));
        }
        cx.p.text(&format!("{}", i + 1), &cx.p.f.callout, rect(x, y, 24.0, ROW), rgb(gfx::TEXT_3), Align::Right);
        let name_r = rect(x + 34.0, y, iw - 70.0, ROW);
        cx.p.text(&app.cfg.pages[i].name, &cx.p.f.callout, name_r, rgb(if selected { gfx::TEXT } else { gfx::TEXT_2 }), Align::Left);
        let cnt = app.cfg.pages[i].buttons.iter().filter(|b| b.slot < app.cfg.slots()).count();
        cx.p.text(&cnt.to_string(), &cx.p.f.callout, rect(x, y, iw - 12.0, ROW), rgb(gfx::TEXT_3), Align::Right);
        cx.hit(Id::Page(i), r);
        y += ROW + 4.0;
    }
    y += 16.0;
    cx.label(tr("settings.this_page_s_name"), rect(x, y, iw, 20.0));
    y += 22.0;
    let text = app.field_text(FKey::PageName);
    cx.field(FKey::PageName, rect(x, y, iw, ROW), text, false);
    y += ROW + 8.0;
    let bw = (iw - 16.0) / 3.0;
    cx.icon_button(Id::PageUp, rect(x, y, bw, 32.0), '\u{E70E}');
    cx.icon_button(Id::PageDown, rect(x + bw + 8.0, y, bw, 32.0), '\u{E70D}');
    cx.icon_button(Id::PageDel, rect(x + 2.0 * (bw + 8.0), y, bw, 32.0), '\u{E74D}');
    y += 32.0 + M;
    let content = y + app.scroll[0] - pr.top;
    app.max_scroll[0] = (content - (pr.bottom - pr.top)).max(0.0);
    unsafe { cx.p.rt.PopAxisAlignedClip() };
    cx.clip = rect(0.0, 0.0, 1e5, 1e5);
}

/// Settings tab: width of the settings column.
fn settings_w(w: f32) -> f32 {
    (w * 0.5).clamp(420.0, 600.0)
}

/// Outline around a settings section drawn from `top` to `y`.
fn card(cx: &Ctx, x: f32, top: f32, w: f32, y: f32) {
    cx.p.stroke(gfx::inset(rect(x, top, w, y - top), 0.5), gfx::RADIUS, rgba(0xffffff, 0.10), 1.0);
}

/// A label with a dimmer line under it, for switches that need a word of explanation.
fn switch_with_hint(cx: &mut Ctx, id: Id, x: f32, y: f32, iw: f32, label: &str, hint: &str, on: bool) -> f32 {
    cx.switch(id, rect(x, y, iw, ROW), label, on);
    cx.p.text(hint, &cx.p.f.callout, rect(x, y + ROW - 4.0, iw - 56.0, 20.0), rgb(gfx::TEXT_3), Align::Left);
    y + ROW + 24.0
}

/// Settings tab, left: everything that isn't a button.
fn settings_panel(app: &mut App, cx: &mut Ctx, w: f32, h: f32) {
    let sw = settings_w(w);
    let area = rect(0.0, TOP, sw + 2.0 * M, h - TOP);
    cx.clip = area;
    unsafe { cx.p.rt.PushAxisAlignedClip(&area, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    let cx0 = M;
    let pad = 20.0;
    let x = cx0 + pad;
    let iw = sw - 2.0 * pad;
    let mut y = TOP - app.scroll[0];

    // VRChat
    let top = y;
    y += pad;
    cx.heading("VRChat", x, y, iw);
    y += 34.0;
    let osc = app.cfg.osc.clone();
    let (dot, line1, line2) = if osc.oscquery {
        match crate::oscq::vrchat() {
            Some(v) => (true, tr("settings.vrc_found").replace("{p}", &v.osc_port.to_string()), String::new()),
            None => (false, tr("settings.vrc_searching").to_string(), tr("settings.vrchat_action_menu_osc").to_string()),
        }
    } else {
        (true, tr("settings.vrc_manual").replace("{a}", &format!("{}:{}", osc.host, osc.port)), tr("settings.vrchat_action_menu_osc").to_string())
    };
    cx.p.fill(rect(x + 2.0, y + 6.0, 8.0, 8.0), 4.0, rgb(if dot { gfx::ACCENT } else { gfx::TEXT_3 }));
    cx.p.text(&line1, &cx.p.f.callout, rect(x + 18.0, y, iw - 18.0, 20.0), rgb(gfx::TEXT), Align::Left);
    y += 22.0;
    if !line2.is_empty() {
        cx.p.text(&line2, &cx.p.f.callout, rect(x + 18.0, y, iw - 18.0, 20.0), rgb(gfx::TEXT_3), Align::Left);
        y += 22.0;
    }
    y += 12.0;
    y = switch_with_hint(cx, Id::OscReceive, x, y, iw, tr("settings.follow_vrchat_s_state"), tr("settings.follow_hint"), osc.receive);
    y = switch_with_hint(cx, Id::OscQuery, x, y, iw, tr("settings.oscquery"), tr("settings.oscquery_hint"), osc.oscquery);
    if osc.oscquery {
        cx.p.text(tr("settings.oscquery_fw"), &cx.p.f.callout, rect(x, y - 6.0, iw, 20.0), rgb(gfx::TEXT_3), Align::Left);
        y += 18.0;
    } else {
        cx.label(tr("settings.send_port"), rect(x, y, iw - 100.0, ROW));
        let port = app.field_text(FKey::OscPort);
        cx.field(FKey::OscPort, rect(x + iw - 92.0, y, 92.0, ROW), port, false);
        y += ROW + 8.0;
        if osc.receive {
            cx.label(tr("settings.receive_port"), rect(x, y, iw - 100.0, ROW));
            let rp = app.field_text(FKey::OscRecvPort);
            cx.field(FKey::OscRecvPort, rect(x + iw - 92.0, y, 92.0, ROW), rp, false);
            y += ROW + 4.0;
            cx.p.text(tr("settings.no_other_osc_app_may_use"), &cx.p.f.callout, rect(x, y, iw, 20.0), rgb(gfx::TEXT_3), Align::Left);
            y += 24.0;
        }
    }
    y += pad - 8.0;
    card(cx, cx0, top, sw, y);
    y += M;

    // Deck
    let top = y;
    y += pad;
    cx.heading(tr("settings.deck"), x, y, iw);
    y += 34.0;
    let c = &app.cfg;
    let (cols, rows, scale, header) = (c.cols, c.rows, c.scale, c.header);
    cx.stepper(rect(x, y, iw, ROW), tr("settings.columns"), &cols.to_string(), Id::Cols(-1), Id::Cols(1));
    y += ROW + 8.0;
    cx.stepper(rect(x, y, iw, ROW), tr("settings.rows"), &rows.to_string(), Id::Rows(-1), Id::Rows(1));
    y += ROW + 8.0;
    cx.stepper(rect(x, y, iw, ROW), tr("settings.size"), &format!("{:.0}%", scale * 100.0), Id::Scale(-1), Id::Scale(1));
    y += ROW + 8.0;
    cx.switch(Id::Header, rect(x, y, iw, ROW), tr("settings.top_bar_pages_settings"), header);
    y += ROW + 6.0;
    let (pw, ph) = gfx::deck_size(&app.cfg);
    let mm = |px: f32| px * scale * 0.6 / 10.0;
    cx.p.text(&format!("{} {:.0} × {:.0} cm", tr("settings.size_in_vr"), mm(pw), mm(ph)), &cx.p.f.callout, rect(x, y, iw, 20.0), rgb(gfx::TEXT_3), Align::Left);
    y += 20.0 + pad;
    card(cx, cx0, top, sw, y);
    y += M;

    // Language
    let top = y;
    y += pad;
    cx.heading(tr("settings.sec_language"), x, y, iw);
    y += 34.0;
    let cur = if app.cfg.language == "auto" {
        format!("{} ({})", tr("settings.lang_auto"), crate::i18n::current().name)
    } else {
        crate::i18n::languages().iter().find(|l| l.0 == app.cfg.language).map_or(app.cfg.language.clone(), |l| l.1.to_string())
    };
    cx.dropdown(Id::Language, rect(x, y, iw, ROW), &cur);
    y += ROW + 6.0;
    cx.p.text(tr("settings.lang_auto_hint"), &cx.p.f.callout, rect(x, y, iw, 20.0), rgb(gfx::TEXT_3), Align::Left);
    y += 20.0 + pad;
    card(cx, cx0, top, sw, y);
    y += M;

    // OBS (for people who record or stream)
    let top = y;
    y += pad;
    cx.heading(tr("settings.sec_obs"), x, y, iw);
    y += 34.0;
    let en = app.cfg.obs.enabled;
    cx.switch(Id::ObsEnable, rect(x, y, iw, ROW), tr("settings.obs_switch"), en);
    y += ROW + 6.0;
    if en {
        let st = &app.obs;
        let s = if st.connected {
            format!("{} · {} {}", tr("settings.connected"), st.scenes.len(), tr("settings.scenes"))
        } else if !st.error.is_empty() {
            format!("{} · {}", tr("settings.not_connected"), st.error)
        } else {
            tr("settings.connecting").to_string()
        };
        cx.p.text(&s, &cx.p.f.callout, rect(x, y, iw, 20.0), rgb(gfx::TEXT_3), Align::Left);
        y += 28.0;
        cx.label(tr("settings.host_port"), rect(x, y, iw, 20.0));
        y += 22.0;
        let host = app.field_text(FKey::ObsHost);
        cx.field(FKey::ObsHost, rect(x, y, iw - 100.0, ROW), host, false);
        let port = app.field_text(FKey::ObsPort);
        cx.field(FKey::ObsPort, rect(x + iw - 92.0, y, 92.0, ROW), port, false);
        y += ROW + 10.0;
        cx.label(tr("settings.password_obs_tools_websocket"), rect(x, y, iw, 20.0));
        y += 22.0;
        let pass = app.field_text(FKey::ObsPass);
        cx.field(FKey::ObsPass, rect(x, y, iw, ROW), pass, true);
        y += ROW + 6.0;
    } else {
        cx.p.text(tr("settings.obs_hint"), &cx.p.f.callout, rect(x, y, iw, 20.0), rgb(gfx::TEXT_3), Align::Left);
        y += 20.0;
    }
    y += pad;
    card(cx, cx0, top, sw, y);
    y += M;

    // File
    let top = y;
    y += pad;
    cx.heading(tr("settings.sec_file"), x, y, iw);
    y += 34.0;
    let bw = (iw - 8.0) / 2.0;
    cx.button(Id::OpenFile, rect(x, y, bw, ROW), tr("settings.open_file"));
    cx.button(Id::OpenFolder, rect(x + bw + 8.0, y, bw, ROW), tr("settings.open_folder"));
    y += ROW + 8.0;
    cx.p.text(&config::path().to_string_lossy(), &cx.p.f.callout, rect(x, y, iw, 20.0), rgb(gfx::TEXT_3), Align::Left);
    y += 20.0 + pad;
    card(cx, cx0, top, sw, y);
    y += M;

    let content = y + app.scroll[0] - TOP;
    app.max_scroll[0] = (content - (h - TOP)).max(0.0);
    unsafe { cx.p.rt.PopAxisAlignedClip() };
    cx.clip = rect(0.0, 0.0, 1e5, 1e5);
}

fn preview(app: &mut App, p: &mut Painter, fr: &mut Frame, area: Rect) {
    let c = &app.cfg;
    let (dw, dh) = gfx::deck_size(c);
    let s = ((area.right - area.left) / dw).min((area.bottom - area.top - 40.0) / dh).min(1.0).max(0.1);
    let ox = area.left + ((area.right - area.left) - dw * s) / 2.0;
    let oy = area.top + 8.0;
    app.pv = (ox, oy, s);
    let deck = rect(ox, oy, dw * s, dh * s);
    // The deck sits on its own background, like in VR.
    p.fill(gfx::inset(deck, -1.0), gfx::RADIUS * s + 1.0, rgba(0xffffff, 0.06));
    p.fill(deck, gfx::RADIUS * s, rgb(gfx::BG));

    let mx = (app.mouse.0 - ox) / s;
    let my = (app.mouse.1 - oy) / s;
    let over = if app.picker.is_none() && inside(&deck, app.mouse.0, app.mouse.1) { gfx::hit_test(c, &c.pages[app.page.min(c.pages.len() - 1)], false, mx, my) } else { None };
    let hover = [over];
    let pressed_hit = match (app.pressed, app.drag) {
        (Some(Id::Slot(sl)), _) => Some(Hit::Tile(sl)),
        _ => None,
    };
    let pressed = [pressed_hit];
    let sel = app.sel;
    let preview_on = app.preview_on;
    let lit = |b: &Button| preview_on && Some(b.slot) == sel && matches!(b.kind, Kind::Button | Kind::Toggle);
    let obs_state = &app.obs;
    let knob = |b: &Button| -> Option<(f32, String, bool)> {
        match b.target {
            Target::Keys => None,
            Target::Obs => obs_state.volume_db.get(&b.input).map(|db| (((db + 60.0) / 60.0).clamp(0.0, 1.0), format!("{db:.1} dB"), false)),
            _ => Some((0.6, "60%".into(), false)),
        }
    };
    let v = View {
        cfg: c,
        page: app.page,
        can_back: false,
        hover: &hover,
        pressed: &pressed,
        lit: &lit,
        knob: &knob,
        selected: sel,
        edit: true,
        status: "",
    };
    unsafe {
        p.rt.PushAxisAlignedClip(&deck, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        p.rt.SetTransform(&gfx::scale_matrix(s, ox, oy));
    }
    gfx::draw_deck(p, &v);
    unsafe {
        p.rt.SetTransform(&gfx::scale_matrix(1.0, 0.0, 0.0));
        p.rt.PopAxisAlignedClip();
    }
    // Clickable: every slot, and the page arrows in the header.
    for (slot, r, _) in gfx::tiles(c, &c.pages[app.page.min(c.pages.len() - 1)]) {
        fr.hits.push((Id::Slot(slot), rect(ox + r.left * s, oy + r.top * s, (r.right - r.left) * s, (r.bottom - r.top) * s)));
    }
    for (hh, r) in gfx::header_hits(c, false) {
        fr.hits.push((Id::DeckHead(hh), rect(ox + r.left * s, oy + r.top * s, (r.right - r.left) * s, (r.bottom - r.top) * s)));
    }
    let hint = tr("settings.click_a_slot_to_edit_drag_to");
    p.text(hint, &p.f.callout, rect(area.left, deck.bottom + 8.0, area.right - area.left, 28.0), rgb(gfx::TEXT_3), Align::Center);
}

fn action_card(app: &App, cx: &mut Ctx, l: List, i: usize, a: &Action, x: f32, y: f32, iw: f32) -> f32 {
    let top = y;
    let mut y = y + 10.0;
    let ix = x + 10.0;
    let cw = iw - 20.0;
    let ib = 32.0;
    cx.dropdown(Id::ActType(l, i), rect(ix, y, cw - 2.0 * (ib + 6.0), ROW), verb_name(a.verb()));
    cx.icon_button(Id::ActUp(l, i), rect(ix + cw - 2.0 * ib - 6.0, y + 2.0, ib, ib), '\u{E70E}');
    cx.icon_button(Id::ActDel(l, i), rect(ix + cw - ib, y + 2.0, ib, ib), '\u{E711}');
    y += ROW + 8.0;
    let key = FKey::Arg(l, i);
    let text = app.field_text(key);
    let side = 84.0;
    match a {
        Action::Key(k) => {
            cx.field(key, rect(ix, y, cw - side - 8.0, ROW), text, false);
            let rec = app.recording == Some(key);
            if rec {
                cx.primary(Id::Record(key), rect(ix + cw - side, y, side, ROW), tr("settings.press"));
            } else {
                cx.button(Id::Record(key), rect(ix + cw - side, y, side, ROW), tr("settings.record"));
            }
            y += ROW;
            if !k.trim().is_empty() && !keys::valid(k) {
                cx.label(tr("settings.unknown_key_name"), rect(ix, y + 4.0, cw, 20.0));
                y += 24.0;
            }
        }
        Action::Launch { .. } => {
            cx.field(key, rect(ix, y, cw - side - 8.0, ROW), text, false);
            cx.button(Id::Browse(l, i), rect(ix + cw - side, y, side, ROW), tr("settings.browse"));
            y += ROW + 6.0;
            cx.label(tr("settings.arguments_optional"), rect(ix, y, cw, 20.0));
            y += 22.0;
            let args = app.field_text(FKey::Args(l, i));
            cx.field(FKey::Args(l, i), rect(ix, y, cw, ROW), args, false);
            y += ROW;
        }
        Action::Page(_) | Action::ObsScene(_) | Action::ObsMute(_) => {
            cx.field(key, rect(ix, y, cw - ROW - 8.0, ROW), text, false);
            cx.icon_button(Id::Choose(key), rect(ix + cw - ROW, y, ROW, ROW), '\u{E70D}');
            y += ROW;
        }
        Action::VrcParam { .. } | Action::Osc { .. } => {
            let param = matches!(a, Action::VrcParam { .. });
            let (l1, l2) = if param {
                (tr("settings.parameter_name"), tr("settings.value"))
            } else {
                (tr("settings.address_starts_with"), tr("settings.value"))
            };
            let vw = 96.0;
            cx.label(l1, rect(ix, y, cw - vw - 8.0, 20.0));
            cx.label(l2, rect(ix + cw - vw, y, vw, 20.0));
            y += 22.0;
            if param {
                cx.field(key, rect(ix, y, cw - vw - ROW - 16.0, ROW), text, false);
                cx.icon_button(Id::Choose(key), rect(ix + cw - vw - ROW - 8.0, y, ROW, ROW), '\u{E70D}');
            } else {
                cx.field(key, rect(ix, y, cw - vw - 8.0, ROW), text, false);
            }
            let v = app.field_text(FKey::Args(l, i));
            cx.field(FKey::Args(l, i), rect(ix + cw - vw, y, vw, ROW), v, false);
            y += ROW;
            let hint = if param {
                tr("settings.empty_value_toggles_send_on")
            } else {
                tr("settings.value_true_false_an_integer")
            };
            cx.label(hint, rect(ix, y + 4.0, cw, 20.0));
            y += 24.0;
        }
        Action::VrcChat(_) => {
            cx.field(key, rect(ix, y, cw, ROW), text, false);
            y += ROW;
            cx.label(tr("settings.shown_above_your_head_at"), rect(ix, y + 4.0, cw, 20.0));
            y += 24.0;
        }
        Action::VrcMute => {
            cx.label(tr("settings.needs_osc_on_in_vrchat_s"), rect(ix, y, cw, 20.0));
            y += 20.0;
        }
        Action::Wait(_) => {
            cx.field(key, rect(ix, y, 120.0, ROW), text, false);
            cx.label(tr("settings.milliseconds_1000_1_s"), rect(ix + 132.0, y, cw - 132.0, ROW));
            y += ROW;
        }
        Action::Url(_) | Action::Run(_) | Action::Type(_) => {
            cx.field(key, rect(ix, y, cw, ROW), text, false);
            y += ROW;
            let hint = match a {
                Action::Url(_) => tr("settings.https_or_steam_ms_settings"),
                Action::Run(_) => tr("settings.a_cmd_command_runs_without_a"),
                _ => tr("settings.typed_into_the_focused"),
            };
            cx.label(hint, rect(ix, y + 4.0, cw, 20.0));
            y += 24.0;
        }
        _ => y -= 8.0,
    }
    y += 10.0;
    let card = rect(x, top, iw, y - top);
    cx.p.stroke(gfx::inset(card, 0.5), R, rgba(0xffffff, 0.10), 1.0);
    y
}

fn action_list(app: &App, cx: &mut Ctx, l: List, title: &str, hint: &str, x: f32, mut y: f32, iw: f32) -> f32 {
    cx.heading(title, x, y, iw);
    y += 28.0;
    if !hint.is_empty() {
        cx.label(hint, rect(x, y, iw, 20.0));
        y += 24.0;
    }
    let list = app.list(l).cloned().unwrap_or_default();
    for (i, a) in list.iter().enumerate() {
        y = action_card(app, cx, l, i, a, x, y, iw) + 8.0;
    }
    cx.button(Id::ActAdd(l), rect(x, y, iw, ROW), tr("settings.add_action"));
    y + ROW + 20.0
}

fn icon_row(app: &mut App, cx: &mut Ctx, on: bool, x: f32, y: f32, iw: f32) {
    let b = app.button().unwrap();
    let g = b.glyph(on);
    let r = rect(x, y, ROW + 8.0, ROW + 8.0);
    let hot = cx.surface(r, Id::IconPick(on), R);
    if let Some(g) = g {
        cx.p.glyph(g, &cx.p.f.icon, r, rgb(gfx::TEXT), Align::Center);
    } else {
        cx.p.glyph('\u{E710}', &cx.p.f.icon_sm, r, rgb(if hot { gfx::TEXT } else { gfx::TEXT_3 }), Align::Center);
    }
    cx.hit(Id::IconPick(on), r);
    let bx = x + ROW + 16.0;
    let bw = (iw - ROW - 16.0 - 8.0) / 2.0;
    cx.button(Id::IconPick(on), rect(bx, y + 4.0, bw, ROW), tr("settings.choose_icon"));
    if !on {
        cx.button(Id::ImagePick, rect(bx + bw + 8.0, y + 4.0, bw, ROW), tr("settings.image_file"));
    }
}

fn inspector(app: &mut App, cx: &mut Ctx, w: f32, h: f32) {
    let pr = rect(w - M - RIGHT_W, TOP, RIGHT_W, h - TOP - M);
    panel(cx.p, pr);
    let clip = gfx::inset(pr, 1.0);
    cx.clip = clip;
    unsafe { cx.p.rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    let x = pr.left + M;
    let iw = RIGHT_W - 2.0 * M;
    let mut y = pr.top + M - app.scroll[1];

    match (app.sel, app.button().cloned()) {
        (None, _) => {
            cx.heading(tr("settings.edit_a_button"), x, y, iw);
            y += 32.0;
            cx.label(tr("settings.pick_a_slot_in_the_preview"), rect(x, y, iw, 20.0));
            y += 40.0;
        }
        (Some(slot), None) => {
            cx.heading(&format!("{} {}", tr("settings.empty_slot"), slot + 1), x, y, iw);
            y += 32.0;
            cx.label(tr("settings.what_should_go_here"), rect(x, y, iw, 20.0));
            y += 32.0;
            let items: [(Id, char, &str, &str); 5] = [
                (Id::New(Kind::Button), '\u{E8B0}', tr("settings.button"), tr("settings.runs_actions_when_pressed")),
                (Id::New(Kind::Toggle), '\u{E8EB}', tr("settings.toggle"), tr("settings.on_off_lit_while_on")),
                (Id::New(Kind::Knob), '\u{E9E9}', tr("settings.knob"), tr("settings.wheel_or_drag_volume_or_keys")),
                (Id::New(Kind::Clock), '\u{E917}', tr("settings.clock"), tr("settings.clock_desc")),
                (Id::NewFolder, '\u{E8B7}', tr("settings.folder"), tr("settings.a_new_page_and_a_button_to")),
            ];
            for (id, g, name, desc) in items {
                let r = rect(x, y, iw, 64.0);
                let hot = cx.surface(r, id, gfx::RADIUS);
                cx.p.glyph(g, &cx.p.f.icon, rect(x + 16.0, y, 40.0, 64.0), rgb(if hot { gfx::TEXT } else { gfx::TEXT_2 }), Align::Left);
                cx.p.text(name, &cx.p.f.headline, rect(x + 60.0, y + 10.0, iw - 70.0, 24.0), rgb(gfx::TEXT), Align::Left);
                cx.p.text(desc, &cx.p.f.callout, rect(x + 60.0, y + 32.0, iw - 70.0, 20.0), rgb(gfx::TEXT_2), Align::Left);
                cx.hit(id, r);
                y += 72.0;
            }
            if app.clip.is_some() {
                cx.label(tr("settings.ctrl_v_pastes_the_copied"), rect(x, y + 4.0, iw, 20.0));
                y += 28.0;
            }
            y += 16.0;
            cx.heading(tr("settings.ready_made"), x, y, iw);
            y += 32.0;
            for (i, (name, desc, b)) in config::templates().iter().enumerate() {
                let id = Id::Template(i);
                let r = rect(x, y, iw, 52.0);
                let hot = cx.surface(r, id, R);
                if let Some(g) = b.glyph(false) {
                    cx.p.glyph(g, &cx.p.f.icon_sm, rect(x + 14.0, y, 30.0, 52.0), rgb(if hot { gfx::TEXT } else { gfx::TEXT_2 }), Align::Left);
                }
                cx.p.text(name, &cx.p.f.callout, rect(x + 48.0, y + 7.0, iw - 56.0, 20.0), rgb(gfx::TEXT), Align::Left);
                cx.p.text(desc, &cx.p.f.callout, rect(x + 48.0, y + 26.0, iw - 56.0, 20.0), rgb(gfx::TEXT_2), Align::Left);
                cx.hit(id, r);
                y += 58.0;
            }
        }
        (Some(slot), Some(b)) => {
            let title = format!("{} {}", tr("settings.slot"), slot + 1);
            cx.heading(&title, x, y, iw - 40.0);
            cx.icon_button(Id::DeleteButton, rect(x + iw - 32.0, y - 4.0, 32.0, 32.0), '\u{E74D}');
            y += 34.0;
            let kinds = [
                (Id::SetKind(Kind::Button), tr("settings.button")),
                (Id::SetKind(Kind::Toggle), tr("settings.toggle")),
                (Id::SetKind(Kind::Knob), tr("settings.knob")),
                (Id::SetKind(Kind::Clock), tr("settings.clock")),
            ];
            let ks = match b.kind {
                Kind::Button => 0,
                Kind::Toggle => 1,
                Kind::Knob => 2,
                Kind::Clock => 3,
            };
            cx.segmented(rect(x, y, iw, ROW), &kinds, ks);
            y += ROW + 16.0;

            cx.label(tr("settings.size"), rect(x, y, iw, 20.0));
            y += 22.0;
            let ok: Vec<bool> = config::SIZES.iter().map(|&(w, h)| size_fits(app, slot, w, h).is_some()).collect();
            let cur = app.page().span(app.cfg.cols, app.cfg.rows, slot).unwrap_or((1, 1));
            let sel = config::SIZES.iter().position(|&z| z == cur);
            cx.size_picker(rect(x, y, iw, 52.0), &config::SIZES, &ok, sel);
            y += 52.0 + 16.0;

            let clock = b.kind == Kind::Clock;
            cx.label(if clock { tr("settings.clock_caption") } else { tr("settings.label") }, rect(x, y, iw, 20.0));
            y += 22.0;
            let text = app.field_text(FKey::Label);
            cx.field(FKey::Label, rect(x, y, iw, ROW), text, false);
            y += ROW + 10.0;
            if clock {
                y += 4.0;
            } else if b.kind == Kind::Toggle {
                let hw = (iw - 8.0) / 2.0;
                cx.label(tr("settings.note_when_off"), rect(x, y, hw, 20.0));
                cx.label(tr("settings.note_when_on"), rect(x + hw + 8.0, y, hw, 20.0));
                y += 22.0;
                let n1 = app.field_text(FKey::Note);
                cx.field(FKey::Note, rect(x, y, hw, ROW), n1, false);
                let n2 = app.field_text(FKey::NoteOn);
                cx.field(FKey::NoteOn, rect(x + hw + 8.0, y, hw, ROW), n2, false);
            } else {
                cx.label(tr("settings.note_small_text"), rect(x, y, iw, 20.0));
                y += 22.0;
                let n1 = app.field_text(FKey::Note);
                cx.field(FKey::Note, rect(x, y, iw, ROW), n1, false);
            }
            if !clock {
                y += ROW + 14.0;
                cx.label(tr("settings.icon"), rect(x, y, iw, 20.0));
                y += 24.0;
                icon_row(app, cx, false, x, y, iw);
                y += ROW + 16.0;
            }
            if !clock && !b.image.is_empty() {
                let text = app.field_text(FKey::Image);
                cx.field(FKey::Image, rect(x, y, iw - ROW - 8.0, ROW), text, false);
                cx.icon_button(Id::ImageClear, rect(x + iw - ROW, y, ROW, ROW), '\u{E711}');
                y += ROW + 6.0;
                cx.label(tr("settings.the_image_is_shown_instead"), rect(x, y, iw, 20.0));
                y += 26.0;
            }
            if b.kind == Kind::Toggle {
                cx.label(tr("settings.icon_when_on_empty_same"), rect(x, y, iw, 20.0));
                y += 24.0;
                icon_row(app, cx, true, x, y, iw);
                y += ROW + 16.0;
            }
            cx.label(tr("settings.style"), rect(x, y, iw, 20.0));
            y += 22.0;
            let styles = [(Id::SetStyle(Style::Default), tr("settings.default")), (Id::SetStyle(Style::Accent), tr("settings.accent")), (Id::SetStyle(Style::Quiet), tr("settings.quiet"))];
            let ss = match b.style {
                Style::Default => 0,
                Style::Accent => 1,
                Style::Quiet => 2,
            };
            cx.segmented(rect(x, y, iw, ROW), &styles, ss);
            y += ROW + 10.0;
            if matches!(b.kind, Kind::Button | Kind::Toggle) {
                cx.switch(Id::PreviewOn, rect(x, y, iw, ROW), tr("settings.show_lit_in_the_preview"), app.preview_on);
                y += ROW + 10.0;
            }
            y += 14.0;

            if b.kind == Kind::Knob {
                cx.heading(tr("settings.when_turned"), x, y, iw);
                y += 30.0;
                let targets = [
                    (Id::SetTarget(Target::Master), tr("settings.master")),
                    (Id::SetTarget(Target::App), tr("settings.app")),
                    (Id::SetTarget(Target::Avatar), tr("config.avatar")),
                    (Id::SetTarget(Target::Keys), tr("settings.keys")),
                    (Id::SetTarget(Target::Obs), "OBS"),
                ];
                let ts = match b.target {
                    Target::Master => 0,
                    Target::App => 1,
                    Target::Avatar => 2,
                    Target::Keys => 3,
                    Target::Obs => 4,
                };
                cx.segmented(rect(x, y, iw, ROW), &targets, ts);
                y += ROW + 12.0;
                match b.target {
                    Target::Keys => {
                        for (k, label) in [(FKey::Up, tr("settings.up_wheel_up_drag_up")), (FKey::Down, tr("settings.down"))] {
                            cx.label(label, rect(x, y, iw, 20.0));
                            y += 22.0;
                            let text = app.field_text(k);
                            cx.field(k, rect(x, y, iw - 92.0, ROW), text, false);
                            if app.recording == Some(k) {
                                cx.primary(Id::Record(k), rect(x + iw - 84.0, y, 84.0, ROW), tr("settings.press"));
                            } else {
                                cx.button(Id::Record(k), rect(x + iw - 84.0, y, 84.0, ROW), tr("settings.record"));
                            }
                            y += ROW + 10.0;
                        }
                    }
                    Target::App | Target::Obs => {
                        let (k, label) = if b.target == Target::App {
                            (FKey::App, tr("settings.app_exe_e_g_discord_exe"))
                        } else {
                            (FKey::Input, tr("settings.obs_audio_input_name"))
                        };
                        cx.label(label, rect(x, y, iw, 20.0));
                        y += 22.0;
                        let text = app.field_text(k);
                        cx.field(k, rect(x, y, iw - ROW - 8.0, ROW), text, false);
                        cx.icon_button(Id::Choose(k), rect(x + iw - ROW, y, ROW, ROW), '\u{E70D}');
                        y += ROW + 10.0;
                    }
                    Target::Avatar => {
                        cx.label(tr("settings.float_parameter_name_0_to_1"), rect(x, y, iw, 20.0));
                        y += 22.0;
                        let text = app.field_text(FKey::Param);
                        cx.field(FKey::Param, rect(x, y, iw - ROW - 8.0, ROW), text, false);
                        cx.icon_button(Id::Choose(FKey::Param), rect(x + iw - ROW, y, ROW, ROW), '\u{E70D}');
                        y += ROW + 10.0;
                    }
                    Target::Master => {}
                }
                if b.target != Target::Keys {
                    let unit = if b.target == Target::Obs { "dB" } else { "%" };
                    cx.label(tr("settings.per_step"), rect(x, y, 120.0, ROW));
                    let text = app.field_text(FKey::Step);
                    cx.field(FKey::Step, rect(x + 120.0, y, 80.0, ROW), text, false);
                    cx.label(unit, rect(x + 210.0, y, 60.0, ROW));
                    y += ROW + 20.0;
                }
                let hint = if matches!(b.target, Target::Keys | Target::Avatar) {
                    tr("settings.press_runs_the_actions_below")
                } else {
                    tr("settings.press_mutes_or_runs_actions")
                };
                y = action_list(app, cx, List::On, tr("settings.when_pressed"), hint, x, y, iw);
            } else if b.kind == Kind::Toggle {
                y = action_list(app, cx, List::On, tr("settings.when_turned_on"), "", x, y, iw);
                y = action_list(app, cx, List::Off, tr("settings.when_turned_off"), tr("settings.empty_same_as_turning_on"), x, y, iw);
                let bound = b.obs_bound().is_some();
                if bound {
                    cx.label(tr("settings.follows_the_obs_state"), rect(x, y - 8.0, iw, 20.0));
                    y += 20.0;
                }
            } else if b.kind == Kind::Button {
                y = action_list(app, cx, List::On, tr("settings.when_pressed"), tr("settings.run_top_to_bottom"), x, y, iw);
            }
        }
    }
    let content = y + app.scroll[1] - pr.top;
    app.max_scroll[1] = (content - (pr.bottom - pr.top)).max(0.0);
    unsafe { cx.p.rt.PopAxisAlignedClip() };
    cx.clip = rect(0.0, 0.0, 1e5, 1e5);
}

fn picker(app: &mut App, cx: &mut Ctx, w: f32, h: f32, on: bool) {
    if app.glyphs.is_empty() {
        if let Some(font) = icon_font(&cx.p.f.dw, cx.p.f.icons) {
            let has = |c: u32| unsafe { font.HasCharacter(c).map(|b| b.as_bool()).unwrap_or(false) };
            let mut v: Vec<char> = COMMON.iter().copied().filter(|&c| has(c)).filter_map(char::from_u32).collect();
            for c in 0xE700u32..=0xF8FF {
                if !COMMON.contains(&c) && has(c) {
                    v.extend(char::from_u32(c));
                }
            }
            app.glyphs = v;
        }
    }
    let full = rect(0.0, 0.0, w, h);
    cx.p.fill(full, 0.0, rgba(0x000000, 0.6));
    cx.fr.hits.push((Id::PickerBg, full));
    let pw = (w - 160.0).min(820.0);
    let ph = (h - 120.0).min(640.0);
    let pr = rect((w - pw) / 2.0, (h - ph) / 2.0, pw, ph);
    cx.p.fill(pr, gfx::RADIUS, rgb(gfx::SURFACE_1));
    cx.p.hairline(pr, gfx::RADIUS);
    // Clicks on the panel itself do nothing (outside it closes the picker).
    cx.fr.hits.push((Id::Nothing, pr));
    let title = if on { tr("settings.icon_when_on") } else { tr("settings.choose_an_icon") };
    cx.heading(title, pr.left + M, pr.top + M, pw - 80.0);
    cx.icon_button(Id::PickerClose, rect(pr.right - M - 32.0, pr.top + 12.0, 32.0, 32.0), '\u{E711}');
    let grid = rect(pr.left + M, pr.top + 56.0, pw - 2.0 * M, ph - 56.0 - M);
    let cell = 52.0;
    let gap = 6.0;
    let cols = ((grid.right - grid.left + gap) / (cell + gap)).floor().max(1.0) as usize;
    let used = cols as f32 * (cell + gap) - gap;
    let grid = D2D_RECT_F { left: grid.left + ((grid.right - grid.left) - used) / 2.0, right: grid.left + ((grid.right - grid.left) - used) / 2.0 + used, ..grid };
    let rows = app.glyphs.len().div_ceil(cols);
    app.max_scroll[2] = (rows as f32 * (cell + gap) - (grid.bottom - grid.top)).max(0.0);
    let sc = app.scroll[2].min(app.max_scroll[2]);
    cx.clip = grid;
    unsafe { cx.p.rt.PushAxisAlignedClip(&grid, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    let first = (sc / (cell + gap)) as usize;
    let visible = ((grid.bottom - grid.top) / (cell + gap)) as usize + 2;
    let current = app.button().and_then(|b| b.glyph(on));
    for row in first..(first + visible).min(rows) {
        for col in 0..cols {
            let i = row * cols + col;
            let Some(&g) = app.glyphs.get(i) else { break };
            let r = rect(grid.left + col as f32 * (cell + gap), grid.top + row as f32 * (cell + gap) - sc, cell, cell);
            let hot = cx.hot(&r);
            if Some(g) == current {
                cx.p.fill(r, R, rgb(gfx::ACCENT));
                cx.p.glyph(g, &cx.p.f.icon, r, rgb(gfx::ON_ACCENT), Align::Center);
            } else {
                cx.p.fill(r, R, rgb(if hot { gfx::SURFACE_3 } else { gfx::SURFACE_2 }));
                cx.p.glyph(g, &cx.p.f.icon, r, rgb(if hot { gfx::TEXT } else { gfx::TEXT_2 }), Align::Center);
            }
            cx.hit(Id::Glyph(g), r);
        }
    }
    unsafe { cx.p.rt.PopAxisAlignedClip() };
    cx.clip = rect(0.0, 0.0, 1e5, 1e5);
}

// ---------------------------------------------------------------- text boxes

fn sync_fields(app: &mut App) {
    let hide_all = app.picker.is_some();
    let k = app.dpi / 96.0;
    let fields = std::mem::take(&mut app.frame.fields);
    app.syncing = true;
    // Drop boxes no longer on screen.
    let keep: Vec<FKey> = fields.iter().map(|f| f.key).collect();
    app.edits.retain(|(key, h)| {
        if keep.contains(key) {
            true
        } else {
            unsafe {
                let _ = DestroyWindow(*h);
            }
            false
        }
    });
    let inst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    for f in &fields {
        // Inside the box frame, vertically centered.
        let fh = 20.0;
        let x = f.r.left + 10.0;
        let y = f.r.top + ((f.r.bottom - f.r.top) - fh) / 2.0;
        let wd = f.r.right - f.r.left - 20.0;
        let visible = !hide_all && f.r.top >= f.clip.top && f.r.bottom <= f.clip.bottom;
        let (px, py, pw, ph) = ((x * k).round() as i32, (y * k).round() as i32, (wd * k).round() as i32, (fh * k).round() as i32);
        let existing = app.edits.iter().find(|e| e.0 == f.key).map(|e| e.1);
        let h = match existing {
            Some(h) => h,
            None => unsafe {
                let mut style = WINDOW_STYLE(ES_AUTOHSCROLL as u32) | WS_CHILD;
                if f.password {
                    style |= WINDOW_STYLE(ES_PASSWORD as u32);
                }
                let Ok(h) = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("EDIT"),
                    &HSTRING::from(f.text.as_str()),
                    style,
                    px,
                    py,
                    pw,
                    ph,
                    Some(app.hwnd),
                    Some(HMENU(1000 as _)),
                    Some(inst.into()),
                    None,
                ) else {
                    continue;
                };
                SendMessageW(h, WM_SETFONT, Some(WPARAM(app.font.0 as usize)), Some(LPARAM(1)));
                SendMessageW(h, EM_SETMARGINS, Some(WPARAM(3)), Some(LPARAM(0)));
                app.edits.push((f.key, h));
                h
            },
        };
        unsafe {
            let _ = SetWindowPos(h, None, px, py, pw, ph, SWP_NOZORDER | SWP_NOACTIVATE | if visible { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW });
        }
    }
    app.syncing = false;
    app.frame.fields = fields;
}

fn edit_text(h: HWND) -> String {
    let mut buf = vec![0u16; 4096];
    let n = unsafe { GetWindowTextW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn set_edit(app: &mut App, k: FKey, text: &str) {
    if let Some(&(_, h)) = app.edits.iter().find(|e| e.0 == k) {
        app.syncing = true;
        unsafe {
            let _ = SetWindowTextW(h, &HSTRING::from(text));
            SendMessageW(h, EM_SETSEL, Some(WPARAM(usize::MAX)), Some(LPARAM(-1)));
        }
        app.syncing = false;
    }
}

// ---------------------------------------------------------------- actions

fn hit_at(app: &App, x: f32, y: f32) -> Option<Id> {
    // Last drawn wins (overlays are drawn last).
    app.frame.hits.iter().rev().find(|(_, r)| inside(r, x, y)).map(|h| h.0)
}

fn new_page_name(c: &Config) -> String {
    let base = tr("settings.new_page");
    let mut n = c.pages.len() + 1;
    loop {
        let s = format!("{base} {n}");
        if c.page_index(&s).is_none() || s.parse::<usize>().is_ok() {
            if !c.pages.iter().any(|p| p.name == s) {
                return s;
            }
        }
        n += 1;
    }
}

/// Handle a click; returns a modal (menu / file dialog) to run outside the borrow.
fn click(app: &mut App, id: Id) -> Option<Modal> {
    let cols = app.cfg.cols;
    match id {
        Id::Cols(d) => {
            app.structural();
            app.cfg.cols = (cols as i32 + d).clamp(1, config::MAX_COLS as i32) as usize;
            app.changed(false);
        }
        Id::Rows(d) => {
            app.structural();
            app.cfg.rows = (app.cfg.rows as i32 + d).clamp(1, config::MAX_ROWS as i32) as usize;
            app.changed(false);
        }
        Id::Scale(d) => {
            app.structural();
            app.cfg.scale = ((app.cfg.scale * 10.0).round() + d as f32).clamp(5.0, 25.0) / 10.0;
            app.changed(false);
        }
        Id::Header => {
            app.structural();
            app.cfg.header = !app.cfg.header;
            app.changed(false);
        }
        Id::Page(i) => app.go_page(i),
        Id::PageAdd => {
            app.structural();
            let name = new_page_name(&app.cfg);
            app.cfg.pages.push(Page { name, buttons: Vec::new() });
            let n = app.cfg.pages.len() - 1;
            app.go_page(n);
            app.changed(true);
        }
        Id::PageDel => {
            if app.cfg.pages.len() > 1 {
                app.structural();
                app.cfg.pages.remove(app.page);
                let p = app.page.min(app.cfg.pages.len() - 1);
                app.page = usize::MAX;
                app.go_page(p);
                app.changed(true);
            }
        }
        Id::PageUp | Id::PageDown => {
            let i = app.page;
            let j = if id == Id::PageUp { i.checked_sub(1) } else { Some(i + 1).filter(|&j| j < app.cfg.pages.len()) };
            if let Some(j) = j {
                app.structural();
                app.cfg.pages.swap(i, j);
                app.page = j;
                app.changed(true);
            }
        }
        Id::Tab(t) => {
            if app.tab != t {
                app.tab = t;
                app.scroll[0] = 0.0;
                app.recording = None;
            }
        }
        Id::OscQuery => {
            app.structural();
            app.cfg.osc.oscquery = !app.cfg.osc.oscquery;
            app.changed(true);
        }
        Id::Language => {
            let langs = crate::i18n::languages();
            let mut items = vec![tr("settings.lang_auto").to_string()];
            items.extend(langs.iter().map(|l| l.1.to_string()));
            let checked = if app.cfg.language == "auto" { Some(0) } else { langs.iter().position(|l| l.0 == app.cfg.language).map(|i| i + 1) };
            return Some(Modal::Menu { items, checked, at: app.mouse, then: MenuFor::Language });
        }
        Id::OscReceive => {
            app.structural();
            app.cfg.osc.receive = !app.cfg.osc.receive;
            app.changed(true);
        }
        Id::Template(i) => {
            let Some(s) = app.sel else { return None };
            app.structural();
            let mut b = config::templates().swap_remove(i).2;
            b.slot = s;
            put(app, b, (1, 1));
            app.changed(true);
        }
        Id::ObsEnable => {
            app.structural();
            app.cfg.obs.enabled = !app.cfg.obs.enabled;
            app.changed(true);
        }
        Id::OpenFile => {
            app.save_now();
            open(&config::path().to_string_lossy());
        }
        Id::OpenFolder => {
            if let Some(d) = config::path().parent() {
                open(&d.to_string_lossy());
            }
        }
        Id::Slot(s) => {
            app.tab = Tab::Edit;
            app.select(Some(s));
        }
        Id::DeckHead(Hit::Next) => app.go_page((app.page + 1) % app.cfg.pages.len()),
        Id::DeckHead(Hit::Prev) => app.go_page((app.page + app.cfg.pages.len() - 1) % app.cfg.pages.len()),
        Id::DeckHead(_) => {}
        Id::New(kind) => {
            let Some(s) = app.sel else { return None };
            app.structural();
            let mut b = Button::new(s, kind);
            b.label = match kind {
                Kind::Button => tr("settings.new_button"),
                Kind::Toggle => tr("settings.new_toggle"),
                Kind::Knob => tr("settings.volume"),
                Kind::Clock => "",
            }
            .into();
            b.icon = match kind {
                Kind::Button => "E8B0",
                Kind::Toggle => "E8EB",
                Kind::Knob => "E767",
                Kind::Clock => "",
            }
            .into();
            // A clock starts wide when there is room.
            let want = if kind == Kind::Clock { (2, 1) } else { (1, 1) };
            put(app, b, want);
            app.changed(true);
        }
        Id::NewFolder => {
            let Some(s) = app.sel else { return None };
            app.structural();
            let name = new_page_name(&app.cfg);
            let mut back = Button::new(0, Kind::Button);
            back.label = tr("config.back").into();
            back.icon = "E72B".into();
            back.actions = vec![Action::PageBack];
            app.cfg.pages.push(Page { name: name.clone(), buttons: vec![back] });
            let mut b = Button::new(s, Kind::Button);
            b.label = name.clone();
            b.icon = "E8B7".into();
            b.actions = vec![Action::Page(name)];
            app.cfg.pages[app.page].buttons.push(b);
            app.changed(true);
        }
        Id::SetKind(k) => {
            app.structural();
            if let Some(b) = app.button_mut() {
                b.kind = k;
            }
            app.changed(true);
        }
        Id::SetSize(w, h) => {
            let Some(s) = app.sel else { return None };
            if let Some(to) = size_fits(app, s, w, h) {
                app.structural();
                let (cols, rows) = (app.cfg.cols, app.cfg.rows);
                app.cfg.pages[app.page].place(cols, rows, s, to, w, h);
                app.sel = None;
                app.select(Some(to));
                app.changed(true);
            }
        }
        Id::SetStyle(st) => {
            app.structural();
            if let Some(b) = app.button_mut() {
                b.style = st;
            }
            app.changed(false);
        }
        Id::SetTarget(tg) => {
            app.structural();
            if let Some(b) = app.button_mut() {
                b.target = tg;
                if tg == Target::Obs && b.step > 6.0 {
                    b.step = 2.0;
                }
            }
            app.changed(true);
        }
        Id::IconPick(on) => {
            app.picker = Some(on);
            app.scroll[2] = 0.0;
        }
        Id::Glyph(g) => {
            let on = app.picker.unwrap_or(false);
            app.structural();
            if let Some(b) = app.button_mut() {
                let hex = format!("{:04X}", g as u32);
                if on {
                    b.icon_on = hex;
                } else {
                    b.icon = hex;
                    b.image.clear();
                }
            }
            app.picker = None;
            app.changed(true);
        }
        Id::PickerClose | Id::PickerBg => {
            app.picker = None;
        }
        Id::ImagePick => return Some(Modal::File { image: true, then: None }),
        Id::ImageClear => {
            app.structural();
            if let Some(b) = app.button_mut() {
                b.image.clear();
            }
            app.changed(true);
        }
        Id::ActAdd(l) => {
            let items = VERBS.iter().map(|v| verb_name(v.0).to_string()).collect();
            return Some(Modal::Menu { items, checked: None, at: app.mouse, then: MenuFor::AddAction(l) });
        }
        Id::ActType(l, i) => {
            let cur = app.list(l).and_then(|v| v.get(i)).map(|a| a.verb());
            let items = VERBS.iter().map(|v| verb_name(v.0).to_string()).collect();
            let checked = cur.and_then(|c| VERBS.iter().position(|v| v.0 == c));
            return Some(Modal::Menu { items, checked, at: app.mouse, then: MenuFor::ActType(l, i) });
        }
        Id::ActUp(l, i) => {
            if i > 0 {
                app.structural();
                if let Some(v) = app.list_mut(l) {
                    v.swap(i, i - 1);
                }
                app.changed(true);
            }
        }
        Id::ActDel(l, i) => {
            app.structural();
            if let Some(v) = app.list_mut(l) {
                if i < v.len() {
                    v.remove(i);
                }
            }
            app.changed(true);
        }
        Id::Record(k) => {
            app.recording = if app.recording == Some(k) { None } else { Some(k) };
            unsafe {
                let _ = SetFocus(Some(app.hwnd));
            }
        }
        Id::Browse(l, i) => return Some(Modal::File { image: false, then: Some((l, i)) }),
        Id::Choose(k) => {
            let items: Vec<String> = match k {
                FKey::Arg(l, i) => match app.list(l).and_then(|v| v.get(i)) {
                    Some(Action::Page(_)) => app.cfg.pages.iter().map(|p| p.name.clone()).collect(),
                    Some(Action::ObsScene(_)) => app.obs.scenes.clone(),
                    Some(Action::ObsMute(_)) => app.obs.audio.clone(),
                    Some(Action::VrcParam { .. }) => crate::oscq::avatar_params(None),
                    _ => Vec::new(),
                },
                FKey::Param => crate::oscq::avatar_params(Some('f')),
                FKey::App => crate::audio::session_apps(),
                FKey::Input => app.obs.audio.clone(),
                _ => Vec::new(),
            };
            let items = if items.is_empty() {
                let vrc = match k {
                    FKey::Param => true,
                    FKey::Arg(l, i) => matches!(app.list(l).and_then(|v| v.get(i)), Some(Action::VrcParam { .. })),
                    _ => false,
                };
                vec![match k {
                    FKey::App => tr("settings.no_app_is_playing_sound"),
                    _ if vrc => tr("settings.no_vrchat_params"),
                    _ => tr("settings.not_connected_to_obs"),
                }
                .to_string()]
            } else {
                items
            };
            return Some(Modal::Menu { items, checked: None, at: app.mouse, then: MenuFor::Choose(k) });
        }
        Id::DeleteButton => delete_selected(app),
        Id::PreviewOn => app.preview_on = !app.preview_on,
        Id::Nothing => {}
    }
    None
}

fn delete_selected(app: &mut App) {
    if let Some(s) = app.sel {
        if app.page().at(s).is_some() {
            app.structural();
            app.cfg.pages[app.page].buttons.retain(|b| b.slot != s);
            app.changed(true);
        }
    }
}

fn menu_result(app: &mut App, then: MenuFor, i: usize, label: String) {
    match then {
        MenuFor::AddAction(l) => {
            app.structural();
            if let Some(v) = app.list_mut(l) {
                v.push(Action::new(VERBS[i].0));
            }
            app.changed(true);
        }
        MenuFor::Language => {
            let langs = crate::i18n::languages();
            let code = if i == 0 { "auto".to_string() } else { langs.get(i - 1).map_or("auto".into(), |l| l.0.to_string()) };
            if code != app.cfg.language {
                app.structural();
                app.cfg.language = code;
                crate::i18n::set(&app.cfg.language);
                // Fonts carry the locale: rebuild them on the next paint.
                app.rt = None;
                app.changed(true);
            }
        }
        MenuFor::ActType(l, idx) => {
            app.structural();
            if let Some(a) = app.list_mut(l).and_then(|v| v.get_mut(idx)) {
                let old = a.arg();
                *a = Action::new(VERBS[i].0);
                // Keep the text when switching between kinds that have one.
                if let (Some(o), true) = (old, VERBS[i].1) {
                    if !matches!(a, Action::Wait(_)) {
                        a.set_arg(&o);
                    }
                }
            }
            app.changed(true);
        }
        MenuFor::Choose(k) => {
            if label.starts_with('(') {
                return;
            }
            app.set_field(k, &label);
            set_edit(app, k, &label);
        }
    }
}

fn open(target: &str) {
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(target), None, None, SW_SHOWNORMAL);
    }
}

unsafe fn run_modal(hwnd: HWND, m: Modal) {
    match m {
        Modal::Menu { items, checked, at, then } => {
            let dpi = unsafe { GetDpiForWindow(hwnd) } as f32;
            let mut pt = POINT { x: (at.0 * dpi / 96.0) as i32, y: (at.1 * dpi / 96.0) as i32 };
            unsafe {
                let _ = ClientToScreen(hwnd, &mut pt);
                let Ok(menu) = CreatePopupMenu() else { return };
                for (i, s) in items.iter().enumerate() {
                    let mut f = MF_STRING;
                    if checked == Some(i) {
                        f |= MF_CHECKED;
                    }
                    let _ = AppendMenuW(menu, f, i + 1, &HSTRING::from(s.as_str()));
                }
                let r = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_LEFTALIGN | TPM_TOPALIGN, pt.x, pt.y, None, hwnd, None);
                let _ = DestroyMenu(menu);
                let r = r.0 as usize;
                if r >= 1 && r <= items.len() {
                    let label = items[r - 1].clone();
                    with(|a| menu_result(a, then, r - 1, label));
                }
            }
        }
        Modal::File { image, then } => {
            let mut buf = vec![0u16; 1024];
            let filter: Vec<u16> = if image {
                "Images\0*.png;*.jpg;*.jpeg;*.bmp;*.ico;*.gif\0All\0*.*\0\0"
            } else {
                "Programs\0*.exe;*.lnk;*.bat;*.cmd;*.url\0All\0*.*\0\0"
            }
            .encode_utf16()
            .collect();
            let mut ofn = OPENFILENAMEW {
                lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
                hwndOwner: hwnd,
                lpstrFilter: PCWSTR(filter.as_ptr()),
                lpstrFile: PWSTR(buf.as_mut_ptr()),
                nMaxFile: buf.len() as u32,
                Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
                ..Default::default()
            };
            if unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() {
                let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
                let mut path = String::from_utf16_lossy(&buf[..n]);
                // Files next to the exe are stored relative, so the folder can move.
                if let Some(dir) = config::path().parent() {
                    let d = format!("{}\\", dir.to_string_lossy());
                    if path.to_lowercase().starts_with(&d.to_lowercase()) {
                        path = path[d.len()..].to_string();
                    }
                }
                with(|a| {
                    let key = match then {
                        Some((l, i)) => FKey::Arg(l, i),
                        None => FKey::Image,
                    };
                    a.set_field(key, &path);
                    if then.is_none() {
                        a.reset_fields();
                    } else {
                        set_edit(a, key, &path);
                    }
                    if let Some(p) = a.p.as_mut() {
                        p.forget_images();
                    }
                });
            }
        }
    }
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

/// A key while recording a hotkey: modifiers + the key, as text.
fn record_key(app: &mut App, vk: u16) -> bool {
    let Some(k) = app.recording else { return false };
    if vk == 0x1B {
        app.recording = None;
        return true;
    }
    if matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5) {
        return true; // wait for the main key
    }
    let down = |v: u16| unsafe { GetKeyState(v as i32) } < 0;
    let mut parts: Vec<String> = Vec::new();
    if down(0x11) {
        parts.push("Ctrl".into());
    }
    if down(0x10) {
        parts.push("Shift".into());
    }
    if down(0x12) {
        parts.push("Alt".into());
    }
    if down(0x5B) || down(0x5C) {
        parts.push("Win".into());
    }
    let Some(name) = keys::name_of(vk) else { return true };
    parts.push(name);
    let text = parts.join("+");
    app.recording = None;
    app.set_field(k, &text);
    set_edit(app, k, &text);
    true
}

fn key_down(app: &mut App, vk: u16) {
    let ctrl = unsafe { GetKeyState(0x11) } < 0;
    match (ctrl, vk) {
        (_, 0x1B) if app.picker.is_some() => app.picker = None,
        (true, 0x5A) => app.undo_redo(false),
        (true, 0x59) => app.undo_redo(true),
        (true, 0x53) => app.save_now(),
        (true, 0x43) => app.clip = app.button().cloned(),
        (true, 0x56) => {
            if let (Some(s), Some(mut b)) = (app.sel, app.clip.clone()) {
                app.structural();
                b.slot = s;
                let want = (b.w, b.h);
                put(app, b, want);
                app.changed(true);
            }
        }
        (false, 0x2E) => delete_selected(app),
        (false, 0x25..=0x28) => {
            let n = app.cfg.slots();
            let cols = app.cfg.cols;
            let s = app.sel.unwrap_or(0);
            let m = app.page().cover(cols, app.cfg.rows);
            let own = |c: usize| m.get(c).copied().flatten().unwrap_or(c);
            let me = own(s);
            let mut t = s;
            let to = loop {
                let next = match vk {
                    0x25 if t % cols > 0 => t.checked_sub(1),
                    0x27 if t % cols + 1 < cols => Some(t + 1),
                    0x26 => t.checked_sub(cols),
                    0x28 => Some(t + cols),
                    _ => None,
                };
                match next.filter(|&c| c < n) {
                    Some(c) if own(c) == me => t = c,
                    Some(c) => break Some(own(c)),
                    None => break None,
                }
            };
            if let Some(t) = to {
                app.select(Some(t));
            }
        }
        _ => return,
    }
    unsafe {
        let _ = InvalidateRect(Some(app.hwnd), None, false);
    }
}

/// Drop a dragged tile on another slot: move, or swap with what's there.
fn drop_tile(app: &mut App, from: usize, to: usize) {
    if from == to || app.page().at(from).is_none() {
        return;
    }
    let (cols, rows) = (app.cfg.cols, app.cfg.rows);
    let (w, h) = app.page().span(cols, rows, from).unwrap_or((1, 1));
    // Keep the tile on the grid: a wide tile dropped near the edge slides in.
    let (c0, r0) = ((to % cols).min(cols - w), (to / cols).min(rows - h));
    let at = r0 * cols + c0;
    let mut page = app.cfg.pages[app.page].clone();
    if !page.place(cols, rows, from, at, w, h) {
        return;
    }
    app.structural();
    app.cfg.pages[app.page] = page;
    app.sel = None;
    app.select(Some(at));
    app.changed(true);
}

/// Where the button at `slot` goes when resized to `w` x `h` (pulled left /
/// up to stay on the grid), or None when there is no room for it.
fn size_fits(app: &App, slot: usize, w: usize, h: usize) -> Option<usize> {
    let (cols, rows) = (app.cfg.cols, app.cfg.rows);
    if w > cols || h > rows || slot >= cols * rows {
        return None;
    }
    let to = (slot / cols).min(rows - h) * cols + (slot % cols).min(cols - w);
    let mut page = app.page().clone();
    page.place(cols, rows, slot, to, w, h).then_some(to)
}

/// Put a new button in the selected empty slot, at `want` size if it fits.
fn put(app: &mut App, mut b: Button, want: (usize, usize)) {
    let s = b.slot;
    (b.w, b.h) = (1, 1);
    let page = &mut app.cfg.pages[app.page];
    page.buttons.retain(|x| x.slot != s);
    page.buttons.push(b);
    if want != (1, 1) {
        // Only into empty cells: adding a tile never shoves the others.
        let (cols, rows) = (app.cfg.cols, app.cfg.rows);
        let m = app.page().cover(cols, rows);
        let to = (s / cols).min(rows.saturating_sub(want.1)) * cols + (s % cols).min(cols.saturating_sub(want.0));
        let empty = (0..want.1).all(|y| (0..want.0).all(|x| m.get(to + y * cols + x).is_some_and(|c| c.is_none() || *c == Some(s))));
        if let Some(to) = size_fits(app, s, want.0, want.1).filter(|&t| t == to && empty) {
            let (cols, rows) = (app.cfg.cols, app.cfg.rows);
            app.cfg.pages[app.page].place(cols, rows, s, to, want.0, want.1);
            app.sel = None;
            app.select(Some(to));
        }
    }
}

// ---------------------------------------------------------------- window

fn make_target(app: &mut App) {
    if app.rt.is_some() {
        return;
    }
    unsafe {
        let Ok(f) = D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) else { return };
        let mut rc = RECT::default();
        let _ = GetClientRect(app.hwnd, &mut rc);
        let props = D2D1_RENDER_TARGET_PROPERTIES { dpiX: app.dpi, dpiY: app.dpi, ..Default::default() };
        let hp = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd: app.hwnd,
            pixelSize: D2D_SIZE_U { width: rc.right.max(1) as u32, height: rc.bottom.max(1) as u32 },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        let Ok(rt) = f.CreateHwndRenderTarget(&props, &hp) else { return };
        app.p = Some(Painter::new(rt.cast().unwrap()));
        app.rt = Some(rt);
    }
}

fn make_font(dpi: f32, face: PCWSTR) -> HFONT {
    unsafe {
        CreateFontW(
            -(14.0 * dpi / 96.0).round() as i32,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            face,
        )
    }
}

unsafe fn dark_menus() {
    // uxtheme's (undocumented but stable) SetPreferredAppMode(ForceDark) +
    // FlushMenuThemes: dark popup menus to match the window.
    unsafe {
        if let Ok(h) = LoadLibraryW(w!("uxtheme.dll")) {
            if let Some(f) = GetProcAddress(h, PCSTR(135 as _)) {
                let f: extern "system" fn(i32) -> i32 = std::mem::transmute(f);
                f(2);
            }
            if let Some(f) = GetProcAddress(h, PCSTR(136 as _)) {
                let f: extern "system" fn() = std::mem::transmute(f);
                f();
            }
        }
    }
}

fn to_dip(lp: LPARAM, dpi: f32) -> (f32, f32) {
    let x = (lp.0 & 0xffff) as i16 as f32;
    let y = ((lp.0 >> 16) & 0xffff) as i16 as f32;
    (x * 96.0 / dpi, y * 96.0 / dpi)
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let inval = || unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    };
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe { BeginPaint(hwnd, &mut ps) };
            with(|a| {
                make_target(a);
                draw(a);
            });
            let _ = unsafe { EndPaint(hwnd, &ps) };
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            with(|a| {
                if let Some(rt) = &a.rt {
                    let w = (lp.0 & 0xffff) as u32;
                    let h = ((lp.0 >> 16) & 0xffff) as u32;
                    let _ = unsafe { rt.Resize(&D2D_SIZE_U { width: w.max(1), height: h.max(1) }) };
                }
                a.scroll = [a.scroll[0].min(a.max_scroll[0]), a.scroll[1].min(a.max_scroll[1]), a.scroll[2]];
            });
            inval();
            LRESULT(0)
        }
        WM_DPICHANGED => {
            with(|a| {
                a.dpi = (wp.0 & 0xffff) as f32;
                a.rt = None;
                a.p = None;
                let face = PCWSTR(w!("Segoe UI").as_ptr());
                unsafe {
                    let _ = DeleteObject(a.font.into());
                }
                a.font = make_font(a.dpi, face);
                a.reset_fields();
            });
            let r = unsafe { &*(lp.0 as *const RECT) };
            unsafe {
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            inval();
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mm = unsafe { &mut *(lp.0 as *mut MINMAXINFO) };
            let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
            mm.ptMinTrackSize = POINT { x: (1060.0 * dpi / 96.0) as i32, y: (640.0 * dpi / 96.0) as i32 };
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            with(|a| {
                a.mouse = to_dip(lp, a.dpi);
                if let Some(d) = a.drag.as_mut() {
                    if (a.mouse.0 - d.1 .0).abs() + (a.mouse.1 - d.1 .1).abs() > 6.0 {
                        d.2 = true;
                    }
                }
                // Hover changes are cheap to draw; keep it simple and repaint.
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                unsafe {
                    let _ = TrackMouseEvent(&mut tme);
                }
            });
            inval();
            LRESULT(0)
        }
        0x02A3 => {
            // WM_MOUSELEAVE
            with(|a| a.mouse = (-1.0, -1.0));
            inval();
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            unsafe {
                let _ = SetFocus(Some(hwnd));
                SetCapture(hwnd);
            }
            with(|a| {
                a.mouse = to_dip(lp, a.dpi);
                let h = hit_at(a, a.mouse.0, a.mouse.1);
                a.pressed = h;
                if let Some(Id::Slot(s)) = h {
                    a.drag = Some((s, a.mouse, false));
                }
            });
            inval();
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            let modal = with(|a| {
                a.mouse = to_dip(lp, a.dpi);
                let pressed = a.pressed.take();
                let drag = a.drag.take();
                let now = hit_at(a, a.mouse.0, a.mouse.1);
                if let (Some((from, _, true)), Some(Id::Slot(to))) = (drag, now) {
                    drop_tile(a, from, to);
                    return None;
                }
                match (pressed, now) {
                    (Some(p), Some(n)) if p == n => click(a, n),
                    _ => None,
                }
            })
            .flatten();
            if let Some(m) = modal {
                unsafe { run_modal(hwnd, m) };
            }
            inval();
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let d = ((wp.0 >> 16) & 0xffff) as i16 as f32;
            let mut pt = POINT { x: (lp.0 & 0xffff) as i16 as i32, y: ((lp.0 >> 16) & 0xffff) as i16 as i32 };
            unsafe {
                let _ = ScreenToClient(hwnd, &mut pt);
            }
            with(|a| {
                let x = pt.x as f32 * 96.0 / a.dpi;
                let (w, _) = a.size();
                let i = if a.picker.is_some() {
                    2
                } else if a.tab == Tab::Settings {
                    if x < settings_w(w) + 2.0 * M {
                        0
                    } else {
                        return;
                    }
                } else if x < LEFT_W + M {
                    0
                } else if x > w - M - RIGHT_W {
                    1
                } else {
                    return;
                };
                a.scroll[i] = (a.scroll[i] - d * 0.5).clamp(0.0, a.max_scroll[i]);
            });
            inval();
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let handled = with(|a| {
                if record_key(a, wp.0 as u16) {
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    return true;
                }
                if msg == WM_KEYDOWN {
                    key_down(a, wp.0 as u16);
                }
                false
            })
            .unwrap_or(false);
            if handled || msg == WM_KEYDOWN {
                return LRESULT(0);
            }
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        WM_KEYUP | WM_SYSKEYUP => {
            // Print Screen only ever arrives as a key-up.
            if wp.0 == 0x2C {
                with(|a| record_key(a, 0x2C));
                inval();
            }
            if msg == WM_SYSKEYUP {
                return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
            }
            LRESULT(0)
        }
        WM_SYSCHAR => LRESULT(0),
        WM_COMMAND => {
            let code = ((wp.0 >> 16) & 0xffff) as u32;
            let ctl = HWND(lp.0 as _);
            if code == EN_CHANGE {
                with(|a| {
                    if a.syncing {
                        return;
                    }
                    if let Some(&(k, h)) = a.edits.iter().find(|e| e.1 == ctl) {
                        let s = edit_text(h);
                        a.set_field(k, &s);
                    }
                });
            } else if code == EN_SETFOCUS {
                with(|a| a.recording = None);
                inval();
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wp.0 as _);
            unsafe {
                SetTextColor(hdc, colorref(gfx::TEXT));
                SetBkColor(hdc, colorref(gfx::SURFACE_2));
            }
            LRESULT(EDIT_BRUSH.load(Ordering::Relaxed))
        }
        WM_TIMER => {
            if wp.0 == SAVE_TIMER {
                let _ = unsafe { KillTimer(Some(hwnd), SAVE_TIMER) };
                with(|a| a.save_now());
            }
            LRESULT(0)
        }
        crate::osc::WM_OSC => {
            crate::osc::handled();
            inval();
            LRESULT(0)
        }
        obs::WM_OBS => {
            obs::handled();
            with(|a| a.obs = obs::state());
            inval();
            LRESULT(0)
        }
        WM_CLOSE => {
            with(|a| a.save_now());
            let _ = unsafe { DestroyWindow(hwnd) };
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

pub fn run() {
    // One settings window per copy of the exe: bring the open one forward.
    let class = HSTRING::from(format!("UfoDeck.Settings.{}", crate::instance_id()));
    let class = PCWSTR(class.as_ptr());
    unsafe {
        if let Ok(h) = FindWindowW(class, None) {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(h);
            return;
        }
        dark_menus();
        let inst = GetModuleHandleW(None).unwrap();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            // The mascot icon embedded by build.rs (resource id 1).
            hIcon: LoadIconW(Some(inst.into()), PCWSTR(1 as _)).unwrap_or_default(),
            hbrBackground: CreateSolidBrush(colorref(gfx::BG)),
            ..Default::default()
        };
        RegisterClassW(&wc);
        EDIT_BRUSH.store(CreateSolidBrush(colorref(gfx::SURFACE_2)).0 as isize, Ordering::Relaxed);

        let (cfg, status) = match std::fs::read_to_string(config::path()) {
            Ok(s) => match config::parse(&s) {
                Ok(c) => (c, String::new()),
                Err(e) => (Config::default_layout(), format!("{}: {e}", tr("settings.couldn_t_read_the_config"))),
            },
            Err(_) => {
                let c = Config::default_layout();
                let _ = config::save(&c);
                (c, String::new())
            }
        };

        crate::i18n::set(&cfg.language);

        // Size for the monitor the cursor is on.
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let _ = windows::Win32::UI::HiDpi::GetDpiForMonitor(mon, windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        let k = dpi_x as f32 / 96.0;
        let wa = mi.rcWork;
        let ww = ((1320.0 * k) as i32).min(wa.right - wa.left);
        let wh = ((860.0 * k) as i32).min(wa.bottom - wa.top);
        let x = wa.left + (wa.right - wa.left - ww) / 2;
        let y = wa.top + (wa.bottom - wa.top - wh) / 2;

        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            &HSTRING::from(format!("{}{}", tr("settings.ufo_deck_settings"), if cfg!(debug_assertions) { " (dev)" } else { "" })),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            x,
            y,
            ww,
            wh,
            None,
            None,
            Some(inst.into()),
            None,
        )
        .expect("settings window");
        // Dark title bar (DWMWA_USE_IMMERSIVE_DARK_MODE).
        let on: i32 = 1;
        let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(20), &on as *const i32 as _, 4);
        let dpi = GetDpiForWindow(hwnd).max(96) as f32;
        let app = App {
            hwnd,
            p: None,
            rt: None,
            dpi,
            page: 0,
            sel: None,
            scroll: [0.0; 3],
            max_scroll: [0.0; 3],
            mouse: (-1.0, -1.0),
            pressed: None,
            drag: None,
            frame: Frame::default(),
            edits: Vec::new(),
            font: make_font(dpi, w!("Segoe UI")),
            recording: None,
            picker: None,
            tab: Tab::Edit,
            glyphs: Vec::new(),
            preview_on: false,
            obs: obs::State::default(),
            dirty_save: false,
            status: if status.is_empty() { format!("{} · {}", tr("settings.saves_automatically"), config::path().file_name().unwrap().to_string_lossy()) } else { status },
            undo: Vec::new(),
            redo: Vec::new(),
            undo_field: None,
            clip: None,
            pv: (0.0, 0.0, 1.0),
            syncing: false,
            cfg,
        };
        obs::configure(&app.cfg.obs, hwnd);
        crate::osc::configure(&app.cfg.osc, Default::default(), hwnd, false);
        ST.with(|s| *s.borrow_mut() = Some(app));
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            // Tab / Enter in a text box: move on like a dialog would.
            if msg.message == WM_KEYDOWN && (msg.wParam.0 == 0x0D || msg.wParam.0 == 0x1B) && GetParent(msg.hwnd).ok() == Some(hwnd) {
                let _ = SetFocus(Some(hwnd));
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
