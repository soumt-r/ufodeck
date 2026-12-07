//! OSC over UDP, for VRChat: mic mute, chatbox, avatar parameters. Sending
//! needs no connection. Receiving is optional: it lets toggles follow the
//! avatar / mute state. With OSCQuery on (the default) VRChat is found over
//! mDNS and sends to a random port we advertise (see `oscq`); with it off,
//! the classic fixed ports (9000 out, 9001 in) are used. Only parameters the deck uses wake
//! it up, so the constant stream VRChat sends (visemes, velocity) costs only a
//! blocked thread and a hash lookup.

use std::collections::{HashMap, HashSet};
use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU16, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::{config, oscq};

pub const WM_OSC: u32 = 0x8000 + 43;

#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Bool(bool),
    Int(i32),
    Float(f32),
    Str(String),
}

impl Arg {
    /// `true` / `false`, an integer, a number with a dot, else text.
    pub fn parse(s: &str) -> Arg {
        let t = s.trim();
        match t.to_ascii_lowercase().as_str() {
            "true" | "on" => return Arg::Bool(true),
            "false" | "off" => return Arg::Bool(false),
            _ => {}
        }
        if let Ok(i) = t.parse::<i32>() {
            return Arg::Int(i);
        }
        if let Ok(f) = t.parse::<f32>() {
            return Arg::Float(f);
        }
        Arg::Str(t.trim_matches('"').to_string())
    }
    fn as_f32(&self) -> Option<f32> {
        Some(match self {
            Arg::Bool(b) => *b as i32 as f32,
            Arg::Int(i) => *i as f32,
            Arg::Float(f) => *f,
            Arg::Str(_) => return None,
        })
    }
}

struct Shared {
    cfg: Mutex<(config::Osc, u32)>,
    cv: Condvar,
    out: Mutex<Option<UdpSocket>>,
    /// Last known value of each parameter (received, or what we sent).
    params: Mutex<HashMap<String, f32>>,
    watched: Mutex<HashSet<String>>,
    error: Mutex<String>,
    hwnd: AtomicIsize,
    posted: AtomicBool,
    started: AtomicBool,
    /// The port the receiver is bound to (0 = none).
    bound: AtomicU16,
}

fn shared() -> &'static Shared {
    static S: OnceLock<Shared> = OnceLock::new();
    S.get_or_init(|| Shared {
        cfg: Mutex::new((config::Osc::default(), 0)),
        cv: Condvar::new(),
        out: Mutex::new(None),
        params: Mutex::new(HashMap::new()),
        watched: Mutex::new(HashSet::new()),
        error: Mutex::new(String::new()),
        hwnd: AtomicIsize::new(0),
        posted: AtomicBool::new(false),
        started: AtomicBool::new(false),
        bound: AtomicU16::new(0),
    })
}

/// Set the addresses, and (deck only) which parameters to watch for.
/// `listen` is false in the settings window so it never takes the port.
pub fn configure(cfg: &config::Osc, watched: HashSet<String>, hwnd: HWND, listen: bool) {
    let sh = shared();
    sh.hwnd.store(hwnd.0 as isize, Ordering::Relaxed);
    *sh.watched.lock().unwrap() = watched;
    let mut c = sh.cfg.lock().unwrap();
    if c.0 != *cfg {
        c.0 = cfg.clone();
        c.1 += 1;
        drop(c);
        // Wake the receiver so it rebinds or stops.
        let old_port = sh.bound.load(Ordering::Acquire);
        if old_port != 0 {
            if let Ok(s) = UdpSocket::bind("127.0.0.1:0") {
                let _ = s.send_to(&[], ("127.0.0.1", old_port));
            }
        }
        sh.cv.notify_all();
    } else {
        drop(c);
    }
    oscq::discover(cfg.oscquery);
    if listen && cfg.receive && !sh.started.swap(true, Ordering::AcqRel) {
        std::thread::spawn(receive_loop);
    }
}

pub fn error() -> String {
    shared().error.lock().unwrap().clone()
}

pub fn param(name: &str) -> Option<f32> {
    shared().params.lock().unwrap().get(name).copied()
}

pub fn handled() {
    shared().posted.store(false, Ordering::Release);
}

/// Values read from VRChat (OSCQuery): keep the ones a button shows.
pub fn seed(values: Vec<(String, f32)>) {
    let sh = shared();
    let watched = sh.watched.lock().unwrap().clone();
    let mut changed = false;
    let mut p = sh.params.lock().unwrap();
    for (name, v) in values {
        if watched.contains(&name) {
            changed |= p.insert(name, v) != Some(v);
        }
    }
    drop(p);
    if changed {
        notify();
    }
}

/// Where sends go: VRChat as found over OSCQuery, else the configured port.
pub fn target() -> (String, u16, bool) {
    let c = shared().cfg.lock().unwrap().0.clone();
    if c.oscquery {
        if let Some(v) = oscq::vrchat() {
            return (v.ip, v.osc_port, true);
        }
    }
    (c.host, c.port, false)
}

pub fn notify() {
    let sh = shared();
    let h = sh.hwnd.load(Ordering::Relaxed);
    if h != 0 && !sh.posted.swap(true, Ordering::AcqRel) {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as _)), WM_OSC, WPARAM(0), LPARAM(0));
        }
    }
}

// ---------------------------------------------------------------- sending

fn pad(b: &mut Vec<u8>) {
    b.push(0);
    while b.len() % 4 != 0 {
        b.push(0);
    }
}

pub fn encode(addr: &str, args: &[Arg]) -> Vec<u8> {
    let mut b = addr.as_bytes().to_vec();
    pad(&mut b);
    let mut tags = String::from(",");
    let mut data = Vec::new();
    for a in args {
        match a {
            Arg::Bool(true) => tags.push('T'),
            Arg::Bool(false) => tags.push('F'),
            Arg::Int(i) => {
                tags.push('i');
                data.extend_from_slice(&i.to_be_bytes());
            }
            Arg::Float(f) => {
                tags.push('f');
                data.extend_from_slice(&f.to_be_bytes());
            }
            Arg::Str(s) => {
                tags.push('s');
                data.extend_from_slice(s.as_bytes());
                pad(&mut data);
            }
        }
    }
    b.extend_from_slice(tags.as_bytes());
    pad(&mut b);
    b.extend_from_slice(&data);
    b
}

pub fn send(addr: &str, args: &[Arg]) {
    let sh = shared();
    let (host, port, found) = target();
    if !found && sh.cfg.lock().unwrap().0.oscquery {
        oscq::kick(); // VRChat may have just started: look now
    }
    let mut out = sh.out.lock().unwrap();
    if out.is_none() {
        *out = UdpSocket::bind("0.0.0.0:0").ok();
    }
    if let Some(s) = out.as_ref() {
        let _ = s.send_to(&encode(addr, args), (host.as_str(), port));
    }
    // Remember what we set, so knobs and toggles show it without receiving.
    if let Some(name) = addr.strip_prefix("/avatar/parameters/") {
        if let Some(v) = args.first().and_then(Arg::as_f32) {
            sh.params.lock().unwrap().insert(name.to_string(), v);
        }
    }
}

pub fn param_addr(name: &str) -> String {
    format!("/avatar/parameters/{}", name.trim())
}

pub fn set_param(name: &str, v: Arg) {
    send(&param_addr(name), &[v]);
}

/// VRChat's mic toggle: /input/Voice goes 1 then 0.
pub fn toggle_mic() {
    send("/input/Voice", &[Arg::Int(0)]);
    std::thread::sleep(std::time::Duration::from_millis(60));
    send("/input/Voice", &[Arg::Int(1)]);
    std::thread::sleep(std::time::Duration::from_millis(60));
    send("/input/Voice", &[Arg::Int(0)]);
}

/// Put text in the chatbox and send it right away (with the notify sound).
pub fn chat(text: &str) {
    let t: String = text.chars().take(144).collect();
    send("/chatbox/input", &[Arg::Str(t), Arg::Bool(true), Arg::Bool(true)]);
}

/// Step an avatar float parameter by `delta` (0..1 units).
pub fn float_step(name: &str, delta: f32) -> f32 {
    let now = param(name).unwrap_or(0.0);
    let new = (now + delta).clamp(0.0, 1.0);
    set_param(name, Arg::Float(new));
    new
}

// ---------------------------------------------------------------- receiving

fn read_str(b: &[u8], i: &mut usize) -> Option<String> {
    let end = b.get(*i..)?.iter().position(|&c| c == 0)? + *i;
    let s = String::from_utf8_lossy(&b[*i..end]).into_owned();
    *i = (end + 4) & !3;
    Some(s)
}

/// One message → (address, first argument).
pub fn decode(b: &[u8], out: &mut Vec<(String, Arg)>) {
    if b.starts_with(b"#bundle\0") {
        let mut i = 16;
        while i + 4 <= b.len() {
            let n = u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
            i += 4;
            if let Some(e) = b.get(i..i + n) {
                decode(e, out);
            }
            i += n;
        }
        return;
    }
    let mut i = 0;
    let Some(addr) = read_str(b, &mut i) else { return };
    let Some(tags) = read_str(b, &mut i) else { return };
    let num = |i: usize| b.get(i..i + 4).map(|x| [x[0], x[1], x[2], x[3]]);
    let arg = match tags.as_bytes().get(1) {
        Some(b'T') => Arg::Bool(true),
        Some(b'F') => Arg::Bool(false),
        Some(b'i') => match num(i) {
            Some(x) => Arg::Int(i32::from_be_bytes(x)),
            None => return,
        },
        Some(b'f') => match num(i) {
            Some(x) => Arg::Float(f32::from_be_bytes(x)),
            None => return,
        },
        _ => return,
    };
    out.push((addr, arg));
}

fn receive_loop() {
    let sh = shared();
    loop {
        let (cfg, gen) = {
            let mut c = sh.cfg.lock().unwrap();
            if !c.0.receive {
                drop(c);
                oscq::advertise(0);
                sh.bound.store(0, Ordering::Release);
                c = sh.cfg.lock().unwrap();
                while !c.0.receive {
                    c = sh.cv.wait(c).unwrap();
                }
            }
            c.clone()
        };
        // OSCQuery: any free port, advertised (all interfaces, since VRChat
        // may use this PC's LAN address; packets from elsewhere are dropped).
        // Classic: the fixed port on loopback.
        let bind = if cfg.oscquery { ("0.0.0.0", 0) } else { ("127.0.0.1", cfg.receive_port) };
        let sock = match UdpSocket::bind(bind) {
            Ok(s) => {
                sh.error.lock().unwrap().clear();
                let bound = s.local_addr().map(|a| a.port()).unwrap_or(0);
                sh.bound.store(bound, Ordering::Release);
                oscq::advertise(if cfg.oscquery { bound } else { 0 });
                s
            }
            Err(e) => {
                sh.bound.store(0, Ordering::Release);
                oscq::advertise(0);
                *sh.error.lock().unwrap() = e.to_string();
                notify();
                let c = sh.cfg.lock().unwrap();
                let _g = sh.cv.wait_while(c, |c| c.1 == gen);
                continue;
            }
        };
        let mut buf = vec![0u8; 8192];
        let mut msgs = Vec::new();
        loop {
            let Ok((n, from)) = sock.recv_from(&mut buf) else { break };
            if sh.cfg.lock().unwrap().1 != gen {
                break; // settings changed: rebind or stop
            }
            if !oscq::is_local(from.ip()) {
                continue;
            }
            msgs.clear();
            decode(&buf[..n], &mut msgs);
            let mut changed = false;
            for (addr, a) in &msgs {
                let Some(name) = addr.strip_prefix("/avatar/parameters/") else {
                    if addr == "/avatar/change" {
                        sh.params.lock().unwrap().clear();
                        changed = true;
                        if cfg.oscquery {
                            oscq::reseed_soon();
                        }
                    }
                    continue;
                };
                if !sh.watched.lock().unwrap().contains(name) {
                    continue;
                }
                if let Some(v) = a.as_f32() {
                    let old = sh.params.lock().unwrap().insert(name.to_string(), v);
                    changed |= old != Some(v);
                }
            }
            if changed {
                notify();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let b = encode("/avatar/parameters/Hat", &[Arg::Bool(true)]);
        assert_eq!(b.len() % 4, 0);
        let mut v = Vec::new();
        decode(&b, &mut v);
        assert_eq!(v, vec![("/avatar/parameters/Hat".to_string(), Arg::Bool(true))]);
        let b = encode("/a", &[Arg::Float(0.25)]);
        v.clear();
        decode(&b, &mut v);
        assert_eq!(v[0].1, Arg::Float(0.25));
        let c = encode("/chatbox/input", &[Arg::Str("안녕".into()), Arg::Bool(true), Arg::Bool(true)]);
        assert_eq!(&c[16..24], b",sTT\0\0\0\0");
        assert_eq!(Arg::parse("0.5"), Arg::Float(0.5));
        assert_eq!(Arg::parse("3"), Arg::Int(3));
        assert_eq!(Arg::parse("true"), Arg::Bool(true));
    }
}
