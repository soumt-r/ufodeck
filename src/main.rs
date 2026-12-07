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
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return;
    }
    deck::run(has("--onscreen"), has("--mouse-only"));
}
