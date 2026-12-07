//! UFO Deck: a customizable button deck that lives in VR as a UFOverlay
//! add-on, plus a desktop window to set it up.
//!
//!   UfoDeck.exe               the VR deck (off-screen add-on window)
//!   UfoDeck.exe --settings    the settings window
//!   UfoDeck.exe --onscreen    the deck on the desktop, to try without a headset

#![windows_subsystem = "windows"]

mod actions;
mod audio;
mod config;
mod deck;
mod gfx;
mod i18n;
mod keys;
mod obs;
mod osc;
mod oscq;
mod settings;
mod tinytoml;

pub use i18n::tr;

use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// A short id for where this exe lives: each copy has its own config, so
/// each gets its own deck and settings window.
pub fn instance_id() -> String {
    let p = std::env::current_exe().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default();
    let h = p.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
    format!("{h:08x}")
}

/// Start (or bring forward) the settings window, from the deck's gear button.
pub fn open_settings() {
    if let Ok(exe) = std::env::current_exe() {
        unsafe {
            ShellExecuteW(None, w!("open"), &HSTRING::from(exe.as_os_str()), w!("--settings"), None, SW_SHOWNORMAL);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    unsafe {
        // Real pixels, so the capture is 1:1 and sharp, and settings is crisp.
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
    if has("--settings") {
        settings::run();
        return;
    }
    // One deck per copy of the exe (UFOverlay may start it while one is already open).
    let name = HSTRING::from(format!("Local\\UfoDeck.Deck.{}", instance_id()));
    let _guard = unsafe { CreateMutexW(None, false, &name) };
    let test_mode = has("--onscreen") || has("--mouse-only");
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // Double-clicked while the deck already runs: that's most likely a wish to
        // change it, so open the settings window (or bring it forward).
        if !test_mode && !started_by_ufoverlay() {
            settings::run();
        }
        return;
    }
    // Started by hand (double-click)? It's an add-on: ask first, in the system language.
    if !test_mode && !started_by_ufoverlay() && !confirm_manual_start() {
        return;
    }
    deck::run(has("--onscreen"), has("--mouse-only"));
}

/// Whether our parent process is UFOverlay (which starts enabled add-ons).
fn started_by_ufoverlay() -> bool {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Threading::GetCurrentProcessId;
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut procs = Vec::new();
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                procs.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase()));
                if Process32NextW(snap, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = windows::Win32::Foundation::CloseHandle(snap);
        let me = GetCurrentProcessId();
        let parent = procs.iter().find(|p| p.0 == me).map(|p| p.1);
        parent.and_then(|pp| procs.iter().find(|p| p.0 == pp)).is_some_and(|p| p.2.starts_with("ufoverlay"))
    }
}

/// "This is an add-on, run it anyway?" in the Windows display language.
fn confirm_manual_start() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::*;
    i18n::set("system");
    let text = HSTRING::from(tr("deck.not_from_ufoverlay"));
    let r = unsafe { MessageBoxW(None, &text, w!("UFO Deck"), MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND) };
    r == IDYES
}
