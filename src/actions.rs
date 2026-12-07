//! Runs button actions on one worker thread, in order, so a sequence with
//! waits never blocks the deck's drawing or input. Results the deck must show
//! (page jumps, knob values) come back as posted messages.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::System::Threading::{CreateProcessW, CREATE_NO_WINDOW, PROCESS_INFORMATION, STARTUPINFOW};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL};

use crate::config::{Action, Target};
use crate::osc::{self, Arg};
use crate::{audio, keys, obs};

pub const WM_ACTION: u32 = 0x8000 + 42;

pub enum Job {
    /// Actions in order. For a toggle: the state it just turned to.
    Run(Vec<Action>, Option<bool>),
    /// Turn a knob `steps` steps (+ up, - down).
    Knob { target: Target, steps: i32, step: f32, up: String, down: String, app: String, input: String, param: String },
    /// Press on a volume knob without actions: toggle mute.
    KnobMute { target: Target, app: String, input: String },
    /// Read a knob's current value for display.
    Query { target: Target, app: String },
}

pub enum Event {
    Page(Action),
    /// key ("master" / "app:<name>"), level 0..1, muted
    Level(String, f32, bool),
}

struct Shared {
    tx: Mutex<Sender<Job>>,
    events: Mutex<VecDeque<Event>>,
    hwnd: AtomicIsize,
}

fn shared() -> &'static Shared {
    static S: OnceLock<Shared> = OnceLock::new();
    S.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        std::thread::spawn(move || {
            unsafe {
                // STA: ShellExecute wants it; Core Audio works in either.
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            }
            for job in rx {
                run(job);
            }
        });
        Shared { tx: Mutex::new(tx), events: Mutex::new(VecDeque::new()), hwnd: AtomicIsize::new(0) }
    })
}

pub fn init(hwnd: HWND) {
    shared().hwnd.store(hwnd.0 as isize, Ordering::Relaxed);
}

pub fn submit(job: Job) {
    let _ = shared().tx.lock().unwrap().send(job);
}

pub fn take_events() -> Vec<Event> {
    shared().events.lock().unwrap().drain(..).collect()
}

fn post(e: Event) {
    let sh = shared();
    sh.events.lock().unwrap().push_back(e);
    let h = sh.hwnd.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as _)), WM_ACTION, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn knob_key(target: Target, app: &str) -> String {
    match target {
        Target::Master => "master".into(),
        Target::App => format!("app:{}", app.trim().to_lowercase()),
        _ => String::new(),
    }
}

fn level(target: Target, app: &str, v: Option<(f32, bool)>) {
    if let Some((l, m)) = v {
        post(Event::Level(knob_key(target, app), l, m));
    }
}

fn run(job: Job) {
    match job {
        Job::Run(list, state) => {
            for a in list {
                run_one(&a, state);
            }
        }
        Job::Knob { target, steps, step, up, down, app, input, param } => match target {
            Target::Avatar => {
                osc::float_step(&param, steps as f32 * step / 100.0);
                post(Event::Level(String::new(), 0.0, false));
            }
            Target::Keys => {
                let k = if steps > 0 { &up } else { &down };
                for _ in 0..steps.unsigned_abs() {
                    keys::press(k);
                }
            }
            Target::Master => level(target, &app, audio::master_step(steps as f32 * step / 100.0)),
            Target::App => level(target, &app, audio::app_step(&app, steps as f32 * step / 100.0)),
            Target::Obs => {
                obs::volume_step(&input, steps as f32 * step);
            }
        },
        Job::KnobMute { target, app, input } => match target {
            Target::Master => level(target, &app, audio::master_toggle_mute()),
            Target::App => level(target, &app, audio::app_toggle_mute(&app)),
            Target::Obs => {
                obs::toggle_mute(&input);
            }
            Target::Keys | Target::Avatar => {}
        },
        Job::Query { target, app } => match target {
            Target::Master => level(target, &app, audio::master()),
            Target::App => level(target, &app, audio::app(&app)),
            _ => {}
        },
    }
}

/// A path relative to the exe's folder if such a file exists there, else as
/// given (so `notepad.exe` is found on PATH).
fn resolve(path: &str) -> String {
    let p = std::path::Path::new(path);
    if p.is_relative() {
        if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf())) {
            let full = dir.join(p);
            if full.exists() {
                return full.to_string_lossy().into_owned();
            }
        }
    }
    path.to_string()
}

fn shell_open(target: &str, args: &str) {
    if target.trim().is_empty() {
        return;
    }
    let dir = std::path::Path::new(target).parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    unsafe {
        let a = HSTRING::from(args);
        let d = HSTRING::from(dir.as_str());
        ShellExecuteW(
            None,
            &HSTRING::from("open"),
            &HSTRING::from(target),
            if args.is_empty() { PCWSTR::null() } else { PCWSTR(a.as_ptr()) },
            if dir.is_empty() { PCWSTR::null() } else { PCWSTR(d.as_ptr()) },
            SW_SHOWNORMAL,
        );
    }
}

/// A command line through cmd.exe, without a console window.
fn run_hidden(cmd: &str) {
    if cmd.trim().is_empty() {
        return;
    }
    let line = format!("cmd.exe /d /c {cmd}");
    let mut w: Vec<u16> = line.encode_utf16().chain([0]).collect();
    let dir = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| HSTRING::from(d.as_os_str())));
    let si = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut pi = PROCESS_INFORMATION::default();
    unsafe {
        if CreateProcessW(
            None,
            Some(PWSTR(w.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NO_WINDOW,
            None,
            dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
            &si,
            &mut pi,
        )
        .is_ok()
        {
            let _ = CloseHandle(pi.hThread);
            let _ = CloseHandle(pi.hProcess);
        }
    }
}

fn run_one(a: &Action, state: Option<bool>) {
    match a {
        Action::VrcMute => osc::toggle_mic(),
        Action::VrcChat(t) => osc::chat(t),
        Action::VrcParam { name, value } => {
            if name.is_empty() {
                return;
            }
            if !value.is_empty() {
                osc::set_param(name, Arg::parse(value));
            } else if let Some(on) = state {
                osc::set_param(name, Arg::Bool(on));
            } else {
                // A button: a short pulse, like holding an expression button.
                osc::set_param(name, Arg::Bool(true));
                std::thread::sleep(Duration::from_millis(150));
                osc::set_param(name, Arg::Bool(false));
            }
        }
        Action::Osc { addr, value } => {
            if addr.starts_with('/') {
                let args = if value.is_empty() { vec![] } else { vec![Arg::parse(value)] };
                osc::send(addr, &args);
            }
        }
        Action::Key(k) => {
            keys::press(k);
        }
        Action::Launch { path, args } => shell_open(&resolve(path), args),
        Action::Url(u) => shell_open(u.trim(), ""),
        Action::Run(c) => run_hidden(c),
        Action::Type(t) => keys::type_text(t),
        Action::Page(_) | Action::PageBack | Action::PageNext | Action::PagePrev => post(Event::Page(a.clone())),
        Action::Wait(ms) => std::thread::sleep(Duration::from_millis((*ms).min(60_000) as u64)),
        Action::Mute => level(Target::Master, "", audio::master_toggle_mute()),
        Action::ObsScene(s) => {
            obs::set_scene(s);
        }
        Action::ObsRecord => {
            obs::toggle_record();
        }
        Action::ObsStream => {
            obs::toggle_stream();
        }
        Action::ObsReplay => {
            obs::save_replay();
        }
        Action::ObsMute(i) => {
            obs::toggle_mute(i);
        }
    }
}
