//! Volume knobs: the default output device (master) and per-app sessions,
//! through Core Audio. Called from the action thread (COM initialized there).

use windows::core::Interface;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};

fn device() -> windows::core::Result<IMMDevice> {
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        en.GetDefaultAudioEndpoint(eRender, eConsole)
    }
}

fn endpoint() -> Option<IAudioEndpointVolume> {
    unsafe { device().ok()?.Activate(CLSCTX_ALL, None).ok() }
}

/// Master volume 0..1 and mute.
pub fn master() -> Option<(f32, bool)> {
    let v = endpoint()?;
    unsafe { Some((v.GetMasterVolumeLevelScalar().ok()?, v.GetMute().ok()?.as_bool())) }
}

/// Change master volume by `delta` (0..1 units); returns the new level.
pub fn master_step(delta: f32) -> Option<(f32, bool)> {
    let v = endpoint()?;
    unsafe {
        let now = v.GetMasterVolumeLevelScalar().ok()?;
        let new = (now + delta).clamp(0.0, 1.0);
        let _ = v.SetMasterVolumeLevelScalar(new, std::ptr::null());
        Some((new, v.GetMute().ok()?.as_bool()))
    }
}

pub fn master_toggle_mute() -> Option<(f32, bool)> {
    let v = endpoint()?;
    unsafe {
        let m = !v.GetMute().ok()?.as_bool();
        let _ = v.SetMute(m, std::ptr::null());
        Some((v.GetMasterVolumeLevelScalar().ok()?, m))
    }
}

fn exe_name(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Some(path.rsplit('\\').next().unwrap_or("").to_lowercase())
    }
}

fn matches(app: &str, exe: &str) -> bool {
    let a = app.trim().to_lowercase();
    let a = a.rsplit('\\').next().unwrap_or("");
    !a.is_empty() && (exe == a || exe.strip_suffix(".exe") == Some(a))
}

/// Every audio session of `app` (e.g. "discord" or "Discord.exe").
fn sessions(app: &str) -> Vec<ISimpleAudioVolume> {
    let mut out = Vec::new();
    unsafe {
        let Ok(dev) = device() else { return out };
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { return out };
        let Ok(en) = mgr.GetSessionEnumerator() else { return out };
        let n = en.GetCount().unwrap_or(0);
        for i in 0..n {
            let Ok(ctl) = en.GetSession(i) else { continue };
            let Ok(c2) = ctl.cast::<IAudioSessionControl2>() else { continue };
            let Ok(pid) = c2.GetProcessId() else { continue };
            if pid == 0 {
                continue;
            }
            if exe_name(pid).is_some_and(|e| matches(app, &e)) {
                if let Ok(v) = ctl.cast::<ISimpleAudioVolume>() {
                    out.push(v);
                }
            }
        }
    }
    out
}

pub fn app(app: &str) -> Option<(f32, bool)> {
    let s = sessions(app);
    let v = s.first()?;
    unsafe { Some((v.GetMasterVolume().ok()?, v.GetMute().ok()?.as_bool())) }
}

pub fn app_step(app: &str, delta: f32) -> Option<(f32, bool)> {
    let s = sessions(app);
    let first = s.first()?;
    unsafe {
        let new = (first.GetMasterVolume().ok()? + delta).clamp(0.0, 1.0);
        for v in &s {
            let _ = v.SetMasterVolume(new, std::ptr::null());
        }
        Some((new, first.GetMute().ok()?.as_bool()))
    }
}

pub fn app_toggle_mute(app: &str) -> Option<(f32, bool)> {
    let s = sessions(app);
    let first = s.first()?;
    unsafe {
        let m = !first.GetMute().ok()?.as_bool();
        for v in &s {
            let _ = v.SetMute(m, std::ptr::null());
        }
        Some((first.GetMasterVolume().ok()?, m))
    }
}

/// Apps that have an audio session right now (exe names), for the knob picker.
pub fn session_apps() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    unsafe {
        let Ok(dev) = device() else { return out };
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { return out };
        let Ok(en) = mgr.GetSessionEnumerator() else { return out };
        for i in 0..en.GetCount().unwrap_or(0) {
            let Ok(ctl) = en.GetSession(i) else { continue };
            let Ok(c2) = ctl.cast::<IAudioSessionControl2>() else { continue };
            let pid = c2.GetProcessId().unwrap_or(0);
            if pid == 0 {
                continue;
            }
            if let Some(e) = exe_name(pid) {
                if !out.contains(&e) {
                    out.push(e);
                }
            }
        }
    }
    out.sort();
    out
}
