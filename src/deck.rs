//! The VR deck: an off-screen UFOverlay add-on window (docs/ADDONS.md in
//! UFOverlay). Flip-model swap chain + Direct2D, Present(0), both hands as
//! separate pointers, act on press, and a redraw only when something changed.
//! Reloads UfoDeck.toml when it changes on disk (a change notification, no
//! polling), so edits in the settings window show up at once.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use windows::core::{w, Interface, HSTRING};
use windows::Win32::Foundation::{HANDLE, HMODULE, HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::Storage::FileSystem::{
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification, FILE_NOTIFY_CHANGE_FILE_NAME,
    FILE_NOTIFY_CHANGE_LAST_WRITE,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::actions::{self, Event, Job};
use crate::config::{self, Action, Button, Config, Kind, Target};
use crate::gfx::{self, Hit, Painter, View};
use crate::{obs, osc};

const FLASH: Duration = Duration::from_millis(160);
const WM_MOUSELEAVE: u32 = 0x02A3;
/// Knob drag: one step per this many base units of vertical travel.
const DRAG_STEP: f32 = 18.0;
/// Who is pointing: 0 = the PC mouse, 1 = left hand, 2 = right hand.
const POINTERS: usize = 3;

struct Gfx {
    ctx: ID2D1DeviceContext,
    swap: IDXGISwapChain1,
    painter: Painter,
    size: (u32, u32),
}

struct Drag {
    slot: usize,
    y0: f32,
    done: i32,
}

#[derive(Default)]
struct Deck {
    cfg: Option<Config>,
    text: String,
    error: String,
    page: usize,
    history: Vec<usize>,
    /// Toggle states, per (page, slot).
    on: HashMap<(usize, usize), bool>,
    flash: HashMap<(usize, usize), Instant>,
    /// Volume levels from the action thread: key → (0..1, muted).
    levels: HashMap<String, (f32, bool)>,
    obs: obs::State,
    hover: [Option<Hit>; POINTERS],
    pressed: [Option<Hit>; POINTERS],
    drag: [Option<Drag>; POINTERS],
    wheel: [i32; POINTERS],
    dirty: bool,
    gfx: Option<Gfx>,
    hwnd: HWND,
}

thread_local! {
    static ST: RefCell<Deck> = RefCell::new(Deck::default());
}

fn pointer_msg() -> u32 {
    static MSG: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w!("UFOverlay.Pointer")) })
}

fn xy(lp: LPARAM) -> (i32, i32) {
    ((lp.0 & 0xffff) as i16 as i32, ((lp.0 >> 16) & 0xffff) as i16 as i32)
}

fn pixel_size(c: &Config) -> (u32, u32) {
    let (w, h) = gfx::deck_size(c);
    ((w * c.scale).round() as u32, (h * c.scale).round() as u32)
}

impl Deck {
    fn cfg(&self) -> &Config {
        self.cfg.as_ref().unwrap()
    }

    fn page_buttons(&self) -> &[Button] {
        &self.cfg().pages[self.page].buttons
    }

    fn button(&self, slot: usize) -> Option<&Button> {
        self.cfg().pages[self.page].at(slot)
    }

    /// Client pixels → deck base units.
    fn to_base(&self, x: i32, y: i32) -> (f32, f32) {
        let s = self.cfg().scale;
        (x as f32 / s, y as f32 / s)
    }

    fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        let (x, y) = self.to_base(x, y);
        gfx::hit_test(self.cfg(), &self.cfg().pages[self.page], !self.history.is_empty(), x, y)
    }

    fn is_on(&self, b: &Button) -> bool {
        if let Some(a) = b.obs_bound() {
            return match a {
                Action::ObsRecord => self.obs.recording,
                Action::ObsStream => self.obs.streaming,
                Action::ObsMute(i) => self.obs.muted.get(i).copied().unwrap_or(false),
                _ => false,
            };
        }
        // A scene button stays lit while its scene is on air.
        if let [Action::ObsScene(sc)] = b.actions.as_slice() {
            if b.kind == Kind::Button && self.obs.connected && self.obs.scene == *sc {
                return true;
            }
        }
        // Following VRChat (when receiving OSC): the mic and avatar toggles.
        if let Some(name) = b.osc_bound() {
            if let Some(v) = osc::param(&name).filter(|_| self.cfg().osc.receive) {
                return v > 0.5;
            }
        }
        let k = (self.page, b.slot);
        match b.kind {
            Kind::Toggle => self.on.get(&k).copied().unwrap_or(false),
            _ => self.flash.get(&k).is_some_and(|t| t.elapsed() < FLASH),
        }
    }

    fn knob_value(&self, b: &Button) -> Option<(f32, String, bool)> {
        let muted_s = crate::tr("deck.muted");
        match b.target {
            Target::Keys => None,
            Target::Avatar => {
                let v = osc::param(&b.param).unwrap_or(0.0);
                Some((v, format!("{:.0}%", v * 100.0), false))
            }
            Target::Master | Target::App => {
                let (l, m) = *self.levels.get(&actions::knob_key(b.target, &b.app))?;
                Some((l, if m { muted_s.into() } else { format!("{:.0}%", l * 100.0) }, m))
            }
            Target::Obs => {
                let db = *self.obs.volume_db.get(&b.input)?;
                let m = self.obs.muted.get(&b.input).copied().unwrap_or(false);
                let level = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
                let t = if m {
                    muted_s.into()
                } else if db <= -100.0 {
                    "-∞ dB".into()
                } else {
                    format!("{db:.1} dB")
                };
                Some((level, t, m))
            }
        }
    }

    /// Ask the action thread for the volume knobs on this page.
    fn query_levels(&self) {
        for b in self.page_buttons() {
            if b.kind == Kind::Knob && matches!(b.target, Target::Master | Target::App) {
                actions::submit(Job::Query { target: b.target, app: b.app.clone() });
            }
        }
    }

    fn go_page(&mut self, to: usize, remember: bool) {
        let n = self.cfg().pages.len();
        let to = to.min(n - 1);
        if to == self.page {
            return;
        }
        if remember {
            self.history.push(self.page);
            if self.history.len() > 32 {
                self.history.remove(0);
            }
        }
        self.page = to;
        self.hover = [None; POINTERS];
        self.pressed = [None; POINTERS];
        self.drag = Default::default();
        self.query_levels();
        self.dirty = true;
    }

    fn page_action(&mut self, a: &Action) {
        let n = self.cfg().pages.len();
        match a {
            Action::Page(name) => {
                if let Some(i) = self.cfg().page_index(name) {
                    self.go_page(i, true);
                }
            }
            Action::PageBack => {
                if let Some(p) = self.history.pop() {
                    self.go_page(p, false);
                }
            }
            Action::PageNext => self.go_page((self.page + 1) % n, false),
            Action::PagePrev => self.go_page((self.page + n - 1) % n, false),
            _ => {}
        }
    }

    /// Apply a new config text (from disk). Keeps the page by name.
    fn apply(&mut self, text: String) {
        if text == self.text && self.cfg.is_some() {
            return;
        }
        match config::parse(&text) {
            Ok(c) => {
                let old_name = self.cfg.as_ref().and_then(|o| o.pages.get(self.page)).map(|p| p.name.clone());
                self.page = old_name.and_then(|n| c.page_index(&n)).unwrap_or(0).min(c.pages.len() - 1);
                self.history.retain(|&p| p < c.pages.len());
                crate::i18n::set(&c.language);
                obs::configure(&c.obs, self.hwnd);
                osc::configure(&c.osc, c.watched_params(), self.hwnd, true);
                self.cfg = Some(c);
                self.text = text;
                self.error.clear();
                if let Some(g) = self.gfx.as_mut() {
                    g.painter.forget_images();
                }
                self.query_levels();
            }
            Err(e) => {
                self.error = e;
                if self.cfg.is_none() {
                    self.cfg = Some(Config::default_layout());
                }
            }
        }
        self.dirty = true;
    }
}

// ---------------------------------------------------------------- drawing

unsafe fn make_gfx(hwnd: HWND, size: (u32, u32)) -> Option<Gfx> {
    unsafe {
        let mut dev = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut dev),
            None,
            None,
        )
        .ok()?;
        let dev: ID3D11Device = dev?;
        let factory: IDXGIFactory2 = CreateDXGIFactory1().ok()?;
        // Flip model: whole frames go to DWM, so the window has content even
        // where no monitor is (an HWND render target only paints the visible part).
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: size.0,
            Height: size.1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            ..Default::default()
        };
        let swap = factory.CreateSwapChainForHwnd(&dev, hwnd, &desc, None, None).ok()?;
        let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()?;
        let ctx = d2d.CreateDevice(&dev.cast::<IDXGIDevice>().ok()?).ok()?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE).ok()?;
        bind_target(&ctx, &swap)?;
        let painter = Painter::new(ctx.cast().ok()?);
        Some(Gfx { ctx, swap, painter, size })
    }
}

unsafe fn bind_target(ctx: &ID2D1DeviceContext, swap: &IDXGISwapChain1) -> Option<()> {
    unsafe {
        let surface: IDXGISurface = swap.GetBuffer(0).ok()?;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let target = ctx.CreateBitmapFromDxgiSurface(&surface, Some(&props)).ok()?;
        ctx.SetTarget(&target);
        ctx.SetDpi(96.0, 96.0);
        Some(())
    }
}

const CLOCK_TIMER: usize = 2;

fn draw_now() {
    ST.with_borrow_mut(|st| {
        st.dirty = false;
        let want = pixel_size(st.cfg());
        // Window size follows the grid: resize window + swap chain together.
        if st.gfx.as_ref().is_some_and(|g| g.size != want) {
            let g = st.gfx.as_mut().unwrap();
            unsafe {
                g.ctx.SetTarget(None);
                let ok = g.swap.ResizeBuffers(0, want.0, want.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0)).is_ok()
                    && bind_target(&g.ctx, &g.swap).is_some();
                if ok {
                    g.size = want;
                } else {
                    st.gfx = None;
                }
                let _ = SetWindowPos(st.hwnd, None, 0, 0, want.0 as i32, want.1 as i32, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        if st.gfx.is_none() {
            st.gfx = unsafe { make_gfx(st.hwnd, want) };
        }
        let Some(mut g) = st.gfx.take() else { return };
        let ok = unsafe { render(st, &mut g) };
        // A clock on screen: draw again when the minute changes.
        if st.page_buttons().iter().any(|b| b.kind == Kind::Clock) {
            unsafe { SetTimer(Some(st.hwnd), CLOCK_TIMER, gfx::ms_to_next_minute(), None) };
        }
        if ok {
            st.gfx = Some(g);
        } else {
            st.dirty = true; // device lost: rebuild on the next frame
        }
    });
}

unsafe fn render(st: &Deck, g: &mut Gfx) -> bool {
    let c = st.cfg();
    let status = if !st.error.is_empty() {
        crate::tr("deck.config_error")
    } else if c.osc.receive && !osc::error().is_empty() {
        crate::tr("deck.osc_receive_port_is_in_use")
    } else {
        ""
    };
    let lit = |b: &Button| st.is_on(b);
    let knob = |b: &Button| st.knob_value(b);
    let view = View {
        cfg: c,
        page: st.page,
        can_back: !st.history.is_empty(),
        hover: &st.hover,
        pressed: &st.pressed,
        lit: &lit,
        knob: &knob,
        selected: None,
        edit: false,
        status,
    };
    unsafe {
        g.ctx.BeginDraw();
        g.ctx.SetTransform(&gfx::scale_matrix(c.scale, 0.0, 0.0));
        g.ctx.Clear(Some(&gfx::rgb(gfx::BG)));
        gfx::draw_deck(&mut g.painter, &view);
        if g.ctx.EndDraw(None, None).is_err() {
            return false;
        }
        // Don't wait for vblank: the message thread must stay free for input.
        g.swap.Present(0, DXGI_PRESENT(0)).is_ok()
    }
}

// ---------------------------------------------------------------- input

fn press(st: &mut Deck, slot: usize) {
    let Some(b) = st.button(slot).cloned() else { return };
    let k = (st.page, slot);
    match b.kind {
        Kind::Toggle => {
            let was = st.is_on(&b);
            if b.obs_bound().is_none() {
                st.on.insert(k, !was);
            }
            let list = if was && !b.actions_off.is_empty() { b.actions_off.clone() } else { b.actions.clone() };
            actions::submit(Job::Run(list, Some(!was)));
        }
        Kind::Button => {
            st.flash.insert(k, Instant::now());
            unsafe { SetTimer(Some(st.hwnd), 1, FLASH.as_millis() as u32 + 10, None) };
            actions::submit(Job::Run(b.actions.clone(), None));
        }
        Kind::Knob => {} // knobs act on release (a press may start a drag)
        Kind::Clock => {}
    }
}

/// A knob released without dragging: its actions, or mute for volume knobs.
fn knob_click(st: &Deck, slot: usize) {
    let Some(b) = st.button(slot) else { return };
    if !b.actions.is_empty() {
        actions::submit(Job::Run(b.actions.clone(), None));
    } else if matches!(b.target, Target::Master | Target::App | Target::Obs) {
        actions::submit(Job::KnobMute { target: b.target, app: b.app.clone(), input: b.input.clone() });
    }
}

fn knob_turn(st: &Deck, slot: usize, steps: i32) {
    let Some(b) = st.button(slot) else { return };
    if b.kind != Kind::Knob || steps == 0 {
        return;
    }
    actions::submit(Job::Knob {
        target: b.target,
        steps,
        step: b.step,
        up: b.up.clone(),
        down: b.down.clone(),
        app: b.app.clone(),
        input: b.input.clone(),
        param: b.param.clone(),
    });
}

fn on_down(p: usize, x: i32, y: i32) {
    let gear = ST.with_borrow_mut(|st| {
        let h = st.hit(x, y);
        st.pressed[p] = h;
        st.dirty = true;
        match h {
            // Act on press: the trigger pull is when people expect a reaction.
            Some(Hit::Tile(s)) => {
                if st.button(s).is_some_and(|b| b.kind == Kind::Knob) {
                    let (_, by) = st.to_base(x, y);
                    st.drag[p] = Some(Drag { slot: s, y0: by, done: 0 });
                } else {
                    press(st, s);
                }
            }
            Some(Hit::Back) => st.page_action(&Action::PageBack),
            Some(Hit::Next) => st.page_action(&Action::PageNext),
            Some(Hit::Prev) => st.page_action(&Action::PagePrev),
            Some(Hit::Gear) => return true,
            None => {}
        }
        false
    });
    if gear {
        crate::open_settings();
    }
}

fn on_up(p: usize) {
    ST.with_borrow_mut(|st| {
        if let Some(d) = st.drag[p].take() {
            if d.done == 0 {
                knob_click(st, d.slot);
            }
        }
        st.pressed[p] = None;
        st.dirty = true;
    });
}

fn on_move(p: usize, x: i32, y: i32) {
    ST.with_borrow_mut(|st| {
        let h = st.hit(x, y);
        if std::mem::replace(&mut st.hover[p], h) != h {
            st.wheel[p] = 0;
            st.dirty = true;
        }
        let (_, by) = st.to_base(x, y);
        if let Some(d) = st.drag[p].as_mut() {
            let want = ((d.y0 - by) / DRAG_STEP) as i32;
            let (slot, diff) = (d.slot, want - d.done);
            if diff != 0 {
                d.done = want;
                knob_turn(st, slot, diff);
            }
        }
    });
}

fn on_leave(p: usize) {
    ST.with_borrow_mut(|st| {
        st.hover[p] = None;
        st.pressed[p] = None;
        st.drag[p] = None;
        st.wheel[p] = 0;
        st.dirty = true;
    });
}

/// Smooth sub-notch wheel deltas add up; one knob step per 120. Over a
/// non-knob tile the wheel flips pages.
fn on_wheel(p: usize, d: i32) {
    ST.with_borrow_mut(|st| {
        st.wheel[p] += d;
        let steps = st.wheel[p] / 120;
        if steps == 0 {
            return;
        }
        st.wheel[p] -= steps * 120;
        match st.hover[p] {
            Some(Hit::Tile(s)) if st.button(s).is_some_and(|b| b.kind == Kind::Knob) => knob_turn(st, s, steps),
            _ => {}
        }
    });
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe { BeginPaint(hwnd, &mut ps) };
            ST.with_borrow_mut(|st| st.dirty = true);
            let _ = unsafe { EndPaint(hwnd, &ps) };
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            let (x, y) = xy(lp);
            on_down(0, x, y);
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            on_up(0);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy(lp);
            on_move(0, x, y);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            on_leave(0);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            on_wheel(0, ((wp.0 >> 16) & 0xffff) as i16 as i32);
            LRESULT(0)
        }
        WM_TIMER => {
            let _ = unsafe { KillTimer(Some(hwnd), wp.0) };
            ST.with_borrow_mut(|st| {
                st.flash.retain(|_, t| t.elapsed() < FLASH);
                st.dirty = true;
            });
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        actions::WM_ACTION => {
            for e in actions::take_events() {
                ST.with_borrow_mut(|st| match e {
                    Event::Page(a) => st.page_action(&a),
                    Event::Level(k, l, m) => {
                        st.levels.insert(k, (l, m));
                        st.dirty = true;
                    }
                });
            }
            LRESULT(0)
        }
        osc::WM_OSC => {
            osc::handled();
            ST.with_borrow_mut(|st| st.dirty = true);
            LRESULT(0)
        }
        obs::WM_OBS => {
            obs::handled();
            ST.with_borrow_mut(|st| {
                st.obs = obs::state();
                st.dirty = true;
            });
            LRESULT(0)
        }
        m if m == pointer_msg() => {
            let p = 1 + (wp.0 & 0xf).min(1);
            let (x, y) = xy(lp);
            match (wp.0 >> 4) & 0xf {
                1 => on_move(p, x, y),
                2 => {
                    on_move(p, x, y);
                    on_down(p, x, y)
                }
                3 => on_up(p),
                4 => on_wheel(p, ((wp.0 >> 16) & 0xffff) as i16 as i32),
                5 => on_leave(p),
                _ => {}
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn read_config() -> String {
    match std::fs::read_to_string(config::path()) {
        Ok(s) => s,
        Err(_) => {
            let c = Config::default_layout();
            let _ = config::save(&c);
            config::to_toml(&c)
        }
    }
}

pub fn run(onscreen: bool, mouse_only: bool) {
    unsafe {
        let inst = GetModuleHandleW(None).unwrap();
        let class = w!("UFOverlay.Addon.UfoDeck");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let text = read_config();
        let cfg = config::parse(&text).unwrap_or_else(|_| Config::default_layout());
        let (w, h) = pixel_size(&cfg);
        // Just past the right edge of the whole virtual desktop.
        let right = GetSystemMetrics(SM_XVIRTUALSCREEN) + GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let (x, y) = if onscreen { (100, 100) } else { (right + 200, GetSystemMetrics(SM_YVIRTUALSCREEN) + 100) };
        let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(ex, class, if cfg!(debug_assertions) { w!("UFO Deck (dev)") } else { w!("UFO Deck") }, WS_POPUP | WS_VISIBLE, x, y, w as i32, h as i32, None, None, Some(inst.into()), None)
            .expect("CreateWindowExW");
        if !mouse_only {
            // Both hands as separate pointers (UFOverlay.Pointer messages).
            let _ = SetPropW(hwnd, w!("UFOverlay.Pointer"), Some(HANDLE(1 as _)));
        }
        actions::init(hwnd);
        ST.with_borrow_mut(|st| {
            st.hwnd = hwnd;
            st.apply(text);
        });
        draw_now(); // first frame: no WM_PAINT ever comes off-screen

        let dir = config::path().parent().map(|d| HSTRING::from(d.as_os_str())).unwrap_or_default();
        let watch = FindFirstChangeNotificationW(&dir, false, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME).ok();

        let mut msg = MSG::default();
        'run: loop {
            let handles: Vec<HANDLE> = watch.iter().copied().collect();
            let r = MsgWaitForMultipleObjects(Some(&handles), false, INFINITE, QS_ALLINPUT);
            if !handles.is_empty() && r == WAIT_OBJECT_0 {
                let _ = FindNextChangeNotification(handles[0]);
                // The settings window renames a finished temp file into place;
                // a short wait also covers editors that write in two steps.
                std::thread::sleep(Duration::from_millis(30));
                if let Ok(t) = std::fs::read_to_string(config::path()) {
                    ST.with_borrow_mut(|st| st.apply(t));
                }
            }
            // Handle everything queued, then draw at most once.
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'run;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if ST.with_borrow(|st| st.dirty) {
                draw_now();
            }
        }
        if let Some(h) = watch {
            let _ = FindCloseChangeNotification(h);
        }
    }
}
