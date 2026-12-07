//! Key chords: `"Ctrl+Shift+M"`, sequences `"Ctrl+K Ctrl+C"`, sent with
//! SendInput to whatever window has focus (the game), with both the virtual
//! key and the scan code like a real keyboard.

use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// (name, VK, extended key)
const NAMES: &[(&str, u16, bool)] = &[
    ("Ctrl", 0x11, false),
    ("Shift", 0x10, false),
    ("Alt", 0x12, false),
    ("Win", 0x5B, true),
    ("Enter", 0x0D, false),
    ("Space", 0x20, false),
    ("Tab", 0x09, false),
    ("Esc", 0x1B, false),
    ("Backspace", 0x08, false),
    ("Delete", 0x2E, true),
    ("Insert", 0x2D, true),
    ("Home", 0x24, true),
    ("End", 0x23, true),
    ("PageUp", 0x21, true),
    ("PageDown", 0x22, true),
    ("Up", 0x26, true),
    ("Down", 0x28, true),
    ("Left", 0x25, true),
    ("Right", 0x27, true),
    ("PrintScreen", 0x2C, true),
    ("Pause", 0x13, false),
    ("CapsLock", 0x14, false),
    ("NumLock", 0x90, true),
    ("ScrollLock", 0x91, false),
    ("Menu", 0x5D, true),
    ("Num0", 0x60, false),
    ("Num1", 0x61, false),
    ("Num2", 0x62, false),
    ("Num3", 0x63, false),
    ("Num4", 0x64, false),
    ("Num5", 0x65, false),
    ("Num6", 0x66, false),
    ("Num7", 0x67, false),
    ("Num8", 0x68, false),
    ("Num9", 0x69, false),
    ("NumMultiply", 0x6A, false),
    ("NumAdd", 0x6B, false),
    ("NumSubtract", 0x6D, false),
    ("NumDecimal", 0x6E, false),
    ("NumDivide", 0x6F, true),
    ("VolumeUp", 0xAF, true),
    ("VolumeDown", 0xAE, true),
    ("VolumeMute", 0xAD, true),
    ("MediaNext", 0xB0, true),
    ("MediaPrev", 0xB1, true),
    ("MediaStop", 0xB2, true),
    ("MediaPlayPause", 0xB3, true),
    (";", 0xBA, false),
    ("=", 0xBB, false),
    (",", 0xBC, false),
    ("-", 0xBD, false),
    (".", 0xBE, false),
    ("/", 0xBF, false),
    ("`", 0xC0, false),
    ("[", 0xDB, false),
    ("\\", 0xDC, false),
    ("]", 0xDD, false),
    ("'", 0xDE, false),
    ("HanEng", 0x15, false),
    ("Hanja", 0x19, false),
];

const ALIASES: &[(&str, &str)] = &[
    ("control", "Ctrl"),
    ("return", "Enter"),
    ("escape", "Esc"),
    ("del", "Delete"),
    ("ins", "Insert"),
    ("pgup", "PageUp"),
    ("pgdn", "PageDown"),
    ("prtsc", "PrintScreen"),
    ("windows", "Win"),
    ("cmd", "Win"),
    ("option", "Alt"),
    ("plus", "="),
    ("comma", ","),
    ("minus", "-"),
    ("period", "."),
    ("slash", "/"),
    ("playpause", "MediaPlayPause"),
    ("next", "MediaNext"),
    ("prev", "MediaPrev"),
    ("volup", "VolumeUp"),
    ("voldown", "VolumeDown"),
    ("mute", "VolumeMute"),
    ("한영", "HanEng"),
    ("한자", "Hanja"),
];

/// One key name → (vk, extended).
pub fn lookup(name: &str) -> Option<(u16, bool)> {
    let n = name.trim();
    if n.is_empty() {
        return None;
    }
    let n = ALIASES.iter().find(|a| a.0.eq_ignore_ascii_case(n)).map_or(n, |a| a.1);
    if let Some(k) = NAMES.iter().find(|k| k.0.eq_ignore_ascii_case(n)) {
        return Some((k.1, k.2));
    }
    let mut cs = n.chars();
    if let (Some(c), None) = (cs.next(), cs.clone().next()) {
        let c = c.to_ascii_uppercase();
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some((c as u16, false));
        }
    }
    let up = n.to_ascii_uppercase();
    if let Some(f) = up.strip_prefix('F').and_then(|d| d.parse::<u16>().ok()) {
        if (1..=24).contains(&f) {
            return Some((0x6F + f, false));
        }
    }
    None
}

/// A VK back to its name, for the "record" button in settings.
pub fn name_of(vk: u16) -> Option<String> {
    if let Some(k) = NAMES.iter().find(|k| k.1 == vk) {
        return Some(k.0.to_string());
    }
    match vk {
        0x30..=0x39 | 0x41..=0x5A => Some((vk as u8 as char).to_string()),
        0x70..=0x87 => Some(format!("F{}", vk - 0x6F)),
        0x5C => Some("Win".into()),
        0xA0..=0xA1 => Some("Shift".into()),
        0xA2..=0xA3 => Some("Ctrl".into()),
        0xA4..=0xA5 => Some("Alt".into()),
        _ => None,
    }
}

/// Is every chord in the text a valid key combination?
pub fn valid(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty() && chords(t).is_some()
}

fn chords(text: &str) -> Option<Vec<Vec<(u16, bool)>>> {
    text.split_whitespace()
        .map(|chord| {
            // "Ctrl++" = Ctrl and the + key: split on '+' but keep a trailing one.
            let mut parts: Vec<&str> = chord.split('+').collect();
            if chord.ends_with("++") {
                parts.truncate(parts.len() - 2);
                parts.push("=");
            }
            parts.into_iter().filter(|p| !p.is_empty()).map(lookup).collect::<Option<Vec<_>>>()
        })
        .collect()
}

fn ki(vk: u16, ext: bool, up: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    let mut f = KEYBD_EVENT_FLAGS(0);
    if ext {
        f |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        f |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: f, time: 0, dwExtraInfo: 0 } },
    }
}

fn send(v: &[INPUT]) {
    unsafe { SendInput(v, std::mem::size_of::<INPUT>() as i32) };
}

/// Press each chord: keys down in order, a short hold (games that poll once
/// a frame miss a zero-length press), then up in reverse.
pub fn press(text: &str) -> bool {
    let Some(cs) = chords(text) else { return false };
    for (i, chord) in cs.iter().enumerate() {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(30));
        }
        let down: Vec<INPUT> = chord.iter().map(|&(vk, e)| ki(vk, e, false)).collect();
        send(&down);
        std::thread::sleep(Duration::from_millis(25));
        let up: Vec<INPUT> = chord.iter().rev().map(|&(vk, e)| ki(vk, e, true)).collect();
        send(&up);
    }
    true
}

/// Type text as Unicode characters (any language, independent of the IME).
pub fn type_text(text: &str) {
    for ch in text.chars() {
        if ch == '\n' {
            press("Enter");
            continue;
        }
        let mut buf = [0u16; 2];
        let mut v = Vec::with_capacity(4);
        for &u in ch.encode_utf16(&mut buf).iter() {
            for up in [false, true] {
                let mut f = KEYEVENTF_UNICODE;
                if up {
                    f |= KEYEVENTF_KEYUP;
                }
                v.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: u, dwFlags: f, time: 0, dwExtraInfo: 0 } },
                });
            }
        }
        send(&v);
        std::thread::sleep(Duration::from_millis(4));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse() {
        assert!(valid("Ctrl+Shift+M"));
        assert!(valid("ctrl+k ctrl+c"));
        assert!(valid("F13"));
        assert!(valid("Ctrl++"));
        assert!(valid("MediaPlayPause"));
        assert!(!valid("Ctrl+Nope"));
        assert!(!valid(""));
        assert_eq!(lookup("a"), Some((0x41, false)));
    }
}
