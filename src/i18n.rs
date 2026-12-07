//! Language packs: `i18n/lang/<code>.toml` (standard TOML, read by tinytoml),
//! the same format as UFOverlay's.
//!
//! The packs in the repo are compiled in; a file with the same name in
//! `<exe dir>/i18n/lang/` overrides it, and a new name adds a language, with no
//! rebuild. Code asks for stable ids (`tr("settings.open_folder")`); a missing
//! entry falls back to English, then to the id itself.
//!
//! `auto` follows UFOverlay's own language setting when the deck sits in its
//! `addons` folder, else the Windows UI language.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use crate::tinytoml::{self, Table, Value};

pub struct Pack {
    pub code: &'static str,
    pub name: &'static str,
    pub lcids: Vec<u16>,
    map: HashMap<&'static str, &'static str>,
}

const BUILTIN: &[(&str, &str)] = &[
    ("ko", include_str!("../i18n/lang/ko.toml")),
    ("en", include_str!("../i18n/lang/en.toml")),
    ("ja", include_str!("../i18n/lang/ja.toml")),
];

static PACKS: OnceLock<Vec<Pack>> = OnceLock::new();
static CURRENT: AtomicUsize = AtomicUsize::new(usize::MAX);

/// Strings live for the whole run; leaking the few KB of packs once keeps
/// `tr` returning plain `&'static str` with no locking.
fn leak(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

fn flatten(prefix: &str, t: &Table, out: &mut HashMap<&'static str, &'static str>) {
    for (k, v) in t {
        let id = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
        match v {
            Value::Str(s) => {
                out.insert(leak(&id), leak(s));
            }
            Value::Table(sub) => flatten(&id, sub, out),
            _ => {}
        }
    }
}

pub fn parse(code: &str, src: &str) -> Result<Pack, String> {
    let t = tinytoml::parse(src)?;
    let s = |path: &str| tinytoml::get(&t, path).and_then(Value::as_str).map(leak);
    let mut map = HashMap::new();
    for (k, v) in &t {
        if let (false, Value::Table(sub)) = (k == "meta", v) {
            flatten(k, sub, &mut map);
        }
    }
    let lcids = tinytoml::get(&t, "meta.lcid")
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(|x| x.as_int())
        .map(|x| x as u16)
        .collect();
    let code = leak(code);
    Ok(Pack { code, name: s("meta.name").unwrap_or(code), lcids, map })
}

fn user_files(dir: &Path) -> Vec<(String, String)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<(String, String)> = rd
        .flatten()
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("toml"))
        .filter_map(|e| Some((e.path().file_stem()?.to_string_lossy().to_string(), std::fs::read_to_string(e.path()).ok()?)))
        .collect();
    out.sort();
    out
}

fn load(user_dir: Option<&Path>) -> Vec<Pack> {
    let mut packs: Vec<Pack> = BUILTIN.iter().map(|(c, t)| parse(c, t).expect("built-in language pack")).collect();
    for (code, txt) in user_dir.map(user_files).unwrap_or_default() {
        // A broken drop-in file must never take the deck down.
        if let Ok(p) = parse(&code, &txt) {
            match packs.iter().position(|q| q.code == p.code) {
                Some(i) => packs[i] = p,
                None => packs.push(p),
            }
        }
    }
    packs
}

fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default()
}

fn packs() -> &'static [Pack] {
    PACKS.get_or_init(|| load(Some(&exe_dir().join("i18n").join("lang"))))
}

/// Available languages as (code, name), in load order.
pub fn languages() -> Vec<(&'static str, &'static str)> {
    packs().iter().map(|p| (p.code, p.name)).collect()
}

/// UFOverlay's `language = …` when the deck runs from its addons folder
/// (`addons\UfoDeck.exe` or `addons\UfoDeck\UfoDeck.exe`).
fn ufoverlay_language() -> Option<String> {
    let dir = exe_dir();
    for up in [dir.parent(), dir.parent().and_then(Path::parent)].into_iter().flatten() {
        let Ok(txt) = std::fs::read_to_string(up.join("ufoverlay.ini")) else { continue };
        for line in txt.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == "language" {
                    let v = v.trim().trim_matches('"').to_string();
                    return (!v.is_empty() && v != "auto").then_some(v);
                }
            }
        }
    }
    None
}

/// `code` = a pack code, or "auto". `UFODECK_LANG` overrides both (tests).
pub fn set(code: &str) {
    let ps = packs();
    let env = std::env::var("UFODECK_LANG").ok();
    let mut code = env.as_deref().unwrap_or(code).to_string();
    if code == "auto" || code.is_empty() {
        code = ufoverlay_language().unwrap_or_default();
    }
    let en = ps.iter().position(|p| p.code == "en");
    let idx = match ps.iter().position(|p| p.code == code) {
        Some(i) => Some(i),
        None => {
            let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3FF;
            ps.iter().position(|p| p.lcids.contains(&id)).or(en)
        }
    };
    CURRENT.store(idx.unwrap_or(0), Ordering::Relaxed);
}

pub fn current() -> &'static Pack {
    let ps = packs();
    if CURRENT.load(Ordering::Relaxed) == usize::MAX {
        set("auto");
    }
    &ps[CURRENT.load(Ordering::Relaxed).min(ps.len() - 1)]
}

#[cfg(test)]
pub fn code() -> &'static str {
    current().code
}


/// BCP 47 locale for text layout (font fallback), from the pack's code.
pub fn locale() -> &'static str {
    match current().code {
        "ko" => "ko-kr",
        "ja" => "ja-jp",
        "zh" | "zh-cn" => "zh-cn",
        "zh-tw" => "zh-tw",
        "en" => "en-us",
        c => c,
    }
}

/// Text for a stable id like "settings.open_folder": current pack → English → id.
pub fn tr(id: &'static str) -> &'static str {
    if let Some(s) = current().map.get(id) {
        return s;
    }
    packs().iter().find(|p| p.code == "en").and_then(|p| p.map.get(id).copied()).unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys_of(code: &str) -> Vec<&'static str> {
        packs().iter().find(|p| p.code == code).map(|p| p.map.keys().copied().collect()).unwrap_or_default()
    }

    #[test]
    fn builtin_packs_parse_and_switch() {
        let codes: Vec<_> = languages().iter().map(|l| l.0).collect();
        assert!(codes.contains(&"ko") && codes.contains(&"ja") && codes.contains(&"en"));
        set("en");
        assert_eq!(tr("settings.open_folder"), "Open folder");
        assert_eq!(tr("no.such.id"), "no.such.id");
        set("ko");
        assert_eq!(code(), "ko");
        set("ja");
        assert_eq!(code(), "ja");
    }

    /// Every id of the reference pack (English) exists in every built-in pack, and no more.
    #[test]
    fn every_pack_translates_every_key() {
        let reference = keys_of("en");
        assert!(reference.len() > 100);
        for (code, _) in languages() {
            let have = keys_of(code);
            let missing: Vec<_> = reference.iter().filter(|k| !have.contains(k)).collect();
            let extra: Vec<_> = have.iter().filter(|k| !reference.contains(k)).collect();
            assert!(missing.is_empty(), "{code}.toml is missing {missing:?}");
            assert!(extra.is_empty(), "{code}.toml has ids en.toml doesn't: {extra:?}");
        }
    }

    /// Every `tr("…")` id in the code exists in en.toml.
    #[test]
    fn code_uses_only_declared_ids() {
        let reference = keys_of("en");
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            if e.file_name() == "i18n.rs" {
                continue;
            }
            let txt = std::fs::read_to_string(e.path()).unwrap_or_default();
            for part in txt.split("tr(\"").skip(1) {
                let id = &part[..part.find('"').unwrap()];
                if id.is_empty() || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.') {
                    continue; // not an id (e.g. text in a test)
                }
                assert!(reference.contains(&id), "{:?} uses unknown id {id:?}", e.file_name());
            }
        }
    }
}
