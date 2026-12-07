//! A small obs-websocket v5 client (OBS 28+ has the server built in): scene
//! switch, record / stream / replay, input mute and volume, and the current
//! state so toggles light up with OBS. Local plain TCP only, no TLS, and no
//! JSON / crypto crates: a tiny JSON reader, SHA-256 and base64 live here.
//!
//! One thread per process blocks on the socket (no polling); other threads
//! send through a cloned stream. When disabled the thread sleeps on a condvar.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::config;

/// Posted to the window given to `configure` when the OBS state changes.
pub const WM_OBS: u32 = 0x8000 + 41;

#[derive(Clone, Default, Debug)]
pub struct State {
    pub connected: bool,
    /// Why we're not connected (shown in settings).
    pub error: String,
    pub recording: bool,
    pub streaming: bool,
    pub scene: String,
    pub scenes: Vec<String>,
    /// Inputs that have audio (mute works on them).
    pub audio: Vec<String>,
    pub muted: HashMap<String, bool>,
    pub volume_db: HashMap<String, f32>,
}

struct Shared {
    cfg: Mutex<(config::Obs, u32)>,
    cv: Condvar,
    state: Mutex<State>,
    writer: Mutex<Option<TcpStream>>,
    hwnd: AtomicIsize,
    posted: AtomicBool,
    next_id: AtomicU32,
}

fn shared() -> &'static Shared {
    static S: OnceLock<Shared> = OnceLock::new();
    S.get_or_init(|| {
        std::thread::spawn(run);
        Shared {
            cfg: Mutex::new((config::Obs { enabled: false, host: String::new(), port: 4455, password: String::new() }, 0)),
            cv: Condvar::new(),
            state: Mutex::new(State::default()),
            writer: Mutex::new(None),
            hwnd: AtomicIsize::new(0),
            posted: AtomicBool::new(false),
            next_id: AtomicU32::new(1),
        }
    })
}

/// Set (or change) the connection. Cheap to call on every config reload:
/// it only reconnects when something changed.
pub fn configure(cfg: &config::Obs, hwnd: HWND) {
    let sh = shared();
    sh.hwnd.store(hwnd.0 as isize, Ordering::Relaxed);
    let mut c = sh.cfg.lock().unwrap();
    if c.0 != *cfg {
        c.0 = cfg.clone();
        c.1 += 1;
        drop(c);
        if let Some(w) = sh.writer.lock().unwrap().as_ref() {
            let _ = w.shutdown(Shutdown::Both);
        }
        sh.cv.notify_all();
    }
}

pub fn state() -> State {
    shared().state.lock().unwrap().clone()
}

fn notify() {
    let sh = shared();
    let h = sh.hwnd.load(Ordering::Relaxed);
    if h != 0 && !sh.posted.swap(true, Ordering::AcqRel) {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as _)), WM_OBS, WPARAM(0), LPARAM(0));
        }
    }
}

/// Call from the window when it handles WM_OBS, so the next change posts again.
pub fn handled() {
    shared().posted.store(false, Ordering::Release);
}

fn send_text(text: &str) -> bool {
    let sh = shared();
    let mut w = sh.writer.lock().unwrap();
    match w.as_mut() {
        Some(s) => s.write_all(&frame(text.as_bytes())).is_ok(),
        None => false,
    }
}

/// Send a request; `data` is a JSON object (or "" for none).
pub fn request(kind: &str, data: &str, id: &str) -> bool {
    let n = shared().next_id.fetch_add(1, Ordering::Relaxed);
    let d = if data.is_empty() { String::new() } else { format!(",\"requestData\":{data}") };
    send_text(&format!("{{\"op\":6,\"d\":{{\"requestType\":\"{kind}\",\"requestId\":{}{d}}}}}", js(&format!("{id}#{n}"))))
}

pub fn set_scene(name: &str) -> bool {
    request("SetCurrentProgramScene", &format!("{{\"sceneName\":{}}}", js(name)), "")
}
pub fn toggle_record() -> bool {
    request("ToggleRecord", "", "")
}
pub fn toggle_stream() -> bool {
    request("ToggleStream", "", "")
}
pub fn save_replay() -> bool {
    request("SaveReplayBuffer", "", "")
}
pub fn toggle_mute(input: &str) -> bool {
    request("ToggleInputMute", &format!("{{\"inputName\":{}}}", js(input)), "")
}

/// Change an input's volume by `step` dB; returns the new dB.
pub fn volume_step(input: &str, step: f32) -> Option<f32> {
    let now = *shared().state.lock().unwrap().volume_db.get(input)?;
    let mut new = if now < -60.0 && step > 0.0 { -60.0 } else { now + step };
    if new < -60.0 {
        new = -100.0;
    }
    new = new.min(0.0);
    shared().state.lock().unwrap().volume_db.insert(input.to_string(), new);
    request("SetInputVolume", &format!("{{\"inputName\":{},\"inputVolumeDb\":{new}}}", js(input)), "").then_some(new)
}

// ---------------------------------------------------------------- the thread

fn run() {
    let sh = shared();
    loop {
        let (cfg, gen) = {
            let mut c = sh.cfg.lock().unwrap();
            while !c.0.enabled {
                c = sh.cv.wait(c).unwrap();
            }
            c.clone()
        };
        let err = session(&cfg).err().unwrap_or_default();
        *sh.writer.lock().unwrap() = None;
        {
            let mut s = sh.state.lock().unwrap();
            let had = s.connected;
            *s = State { error: err, ..State::default() };
            let _ = had;
        }
        notify();
        // Retry in 5 s, or at once if the settings change.
        let c = sh.cfg.lock().unwrap();
        if c.1 == gen {
            let _ = sh.cv.wait_timeout(c, Duration::from_secs(5));
        }
    }
}

fn session(cfg: &config::Obs) -> Result<(), String> {
    let addr = (cfg.host.as_str(), cfg.port)
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .next()
        .ok_or("no address")?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|e| e.to_string())?;
    let _ = s.set_nodelay(true);
    let key = base64(&nonce());
    let req = format!(
        "GET / HTTP/1.1\r\nHost: {}:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: obswebsocket.json\r\n\r\n",
        cfg.host, cfg.port
    );
    s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if s.read(&mut b).map_err(|e| e.to_string())? == 0 || head.len() > 8192 {
            return Err("handshake".into());
        }
        head.push(b[0]);
    }
    if !head.starts_with(b"HTTP/1.1 101") {
        return Err("not a websocket server".into());
    }
    *shared().writer.lock().unwrap() = Some(s.try_clone().map_err(|e| e.to_string())?);

    let mut msg: Vec<u8> = Vec::new();
    loop {
        let (fin, op, payload) = read_frame(&mut s)?;
        match op {
            0x8 => return Err("closed by OBS".into()),
            0x9 => {
                let mut w = shared().writer.lock().unwrap();
                if let Some(w) = w.as_mut() {
                    let _ = w.write_all(&frame_op(0xA, &payload));
                }
                continue;
            }
            0xA => continue,
            _ => {}
        }
        msg.extend_from_slice(&payload);
        if !fin {
            continue;
        }
        let text = String::from_utf8_lossy(&msg).into_owned();
        msg.clear();
        if let Some(j) = Json::parse(&text) {
            handle(&j, cfg)?;
        }
    }
}

fn handle(j: &Json, cfg: &config::Obs) -> Result<(), String> {
    let d = j.get("d");
    match j.get("op").num() as i32 {
        0 => {
            // Hello → Identify (with auth if OBS asks for it).
            let mut auth = String::new();
            let a = d.get("authentication");
            if let (Some(ch), Some(salt)) = (a.get("challenge").str(), a.get("salt").str()) {
                if cfg.password.is_empty() {
                    return Err("password needed".into());
                }
                let secret = base64(&sha256(format!("{}{salt}", cfg.password).as_bytes()));
                let resp = base64(&sha256(format!("{secret}{ch}").as_bytes()));
                auth = format!(",\"authentication\":\"{resp}\"");
            }
            // Scenes (4) | Inputs (8) | Outputs (64): nothing high-volume.
            send_text(&format!("{{\"op\":1,\"d\":{{\"rpcVersion\":1{auth},\"eventSubscriptions\":76}}}}"));
        }
        2 => {
            shared().state.lock().unwrap().connected = true;
            for r in ["GetSceneList", "GetInputList", "GetRecordStatus", "GetStreamStatus"] {
                request(r, "", "");
            }
            notify();
        }
        5 => event(d.get("eventType").str().unwrap_or(""), d.get("eventData")),
        7 => response(d),
        _ => {}
    }
    Ok(())
}

fn event(kind: &str, e: &Json) {
    let sh = shared();
    {
        let mut s = sh.state.lock().unwrap();
        let name = e.get("inputName").str().unwrap_or("").to_string();
        match kind {
            "CurrentProgramSceneChanged" => s.scene = e.get("sceneName").str().unwrap_or("").to_string(),
            "RecordStateChanged" => s.recording = e.get("outputActive").bool(),
            "StreamStateChanged" => s.streaming = e.get("outputActive").bool(),
            "InputMuteStateChanged" => {
                s.muted.insert(name, e.get("inputMuted").bool());
            }
            "InputVolumeChanged" => {
                s.volume_db.insert(name, e.get("inputVolumeDb").num() as f32);
            }
            "SceneCreated" | "SceneRemoved" | "SceneNameChanged" | "SceneListChanged" => {
                drop(s);
                request("GetSceneList", "", "");
                return;
            }
            "InputCreated" | "InputRemoved" | "InputNameChanged" => {
                drop(s);
                request("GetInputList", "", "");
                return;
            }
            _ => return,
        }
    }
    notify();
}

fn response(d: &Json) {
    let ok = d.get("requestStatus").get("result").bool();
    let id = d.get("requestId").str().unwrap_or("");
    let tag = id.rsplit_once('#').map_or(id, |p| p.0);
    let r = d.get("responseData");
    let sh = shared();
    let mut s = sh.state.lock().unwrap();
    match d.get("requestType").str().unwrap_or("") {
        "GetSceneList" if ok => {
            // OBS lists scenes bottom-up; show them like its UI does.
            s.scenes = r.get("scenes").arr().iter().rev().filter_map(|x| x.get("sceneName").str().map(String::from)).collect();
            s.scene = r.get("currentProgramSceneName").str().unwrap_or("").to_string();
        }
        "GetInputList" if ok => {
            s.audio.clear();
            let names: Vec<String> = r.get("inputs").arr().iter().filter_map(|x| x.get("inputName").str().map(String::from)).collect();
            drop(s);
            for n in names {
                let data = format!("{{\"inputName\":{}}}", js(&n));
                request("GetInputMute", &data, &n);
                request("GetInputVolume", &data, &n);
            }
            return;
        }
        "GetInputMute" if ok => {
            if !s.audio.iter().any(|a| a == tag) {
                s.audio.push(tag.to_string());
            }
            s.muted.insert(tag.to_string(), r.get("inputMuted").bool());
        }
        "GetInputVolume" if ok => {
            s.volume_db.insert(tag.to_string(), r.get("inputVolumeDb").num() as f32);
        }
        "GetRecordStatus" if ok => s.recording = r.get("outputActive").bool(),
        "GetStreamStatus" if ok => s.streaming = r.get("outputActive").bool(),
        _ => return,
    }
    drop(s);
    notify();
}

// ---------------------------------------------------------------- websocket

fn nonce() -> [u8; 16] {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let h = sha256(&t.to_le_bytes());
    let mut n = [0u8; 16];
    n.copy_from_slice(&h[..16]);
    n
}

fn frame(payload: &[u8]) -> Vec<u8> {
    frame_op(0x1, payload)
}

/// A client frame: always masked (RFC 6455).
fn frame_op(op: u8, payload: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(payload.len() + 14);
    f.push(0x80 | op);
    let n = payload.len();
    if n < 126 {
        f.push(0x80 | n as u8);
    } else if n < 65536 {
        f.push(0x80 | 126);
        f.extend_from_slice(&(n as u16).to_be_bytes());
    } else {
        f.push(0x80 | 127);
        f.extend_from_slice(&(n as u64).to_be_bytes());
    }
    let mask = nonce();
    f.extend_from_slice(&mask[..4]);
    f.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    f
}

fn read_frame(s: &mut TcpStream) -> Result<(bool, u8, Vec<u8>), String> {
    let mut h = [0u8; 2];
    s.read_exact(&mut h).map_err(|e| e.to_string())?;
    let fin = h[0] & 0x80 != 0;
    let op = h[0] & 0x0f;
    let masked = h[1] & 0x80 != 0;
    let mut n = (h[1] & 0x7f) as u64;
    if n == 126 {
        let mut b = [0u8; 2];
        s.read_exact(&mut b).map_err(|e| e.to_string())?;
        n = u16::from_be_bytes(b) as u64;
    } else if n == 127 {
        let mut b = [0u8; 8];
        s.read_exact(&mut b).map_err(|e| e.to_string())?;
        n = u64::from_be_bytes(b);
    }
    if n > 16 << 20 {
        return Err("frame too big".into());
    }
    let mut mask = [0u8; 4];
    if masked {
        s.read_exact(&mut mask).map_err(|e| e.to_string())?;
    }
    let mut p = vec![0u8; n as usize];
    s.read_exact(&mut p).map_err(|e| e.to_string())?;
    if masked {
        for (i, b) in p.iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
    }
    Ok((fin, op, p))
}

// ---------------------------------------------------------------- base64, SHA-256

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= c.len() {
                o.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                o.push('=');
            }
        }
    }
    o
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be,
        0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa,
        0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85,
        0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3,
        0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f,
        0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut m = data.to_vec();
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in m.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

// ---------------------------------------------------------------- JSON

/// A JSON string literal.
pub fn js(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

static NULL: Json = Json::Null;

impl Json {
    pub fn get(&self, k: &str) -> &Json {
        match self {
            Json::Obj(v) => v.iter().find(|e| e.0 == k).map_or(&NULL, |e| &e.1),
            _ => &NULL,
        }
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn num(&self) -> f64 {
        match self {
            Json::Num(n) => *n,
            _ => 0.0,
        }
    }
    pub fn bool(&self) -> bool {
        matches!(self, Json::Bool(true))
    }
    pub fn arr(&self) -> &[Json] {
        match self {
            Json::Arr(v) => v,
            _ => &[],
        }
    }

    pub fn parse(s: &str) -> Option<Json> {
        let mut p = P { b: s.as_bytes(), i: 0 };
        let v = p.value()?;
        Some(v)
    }
}

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl P<'_> {
    fn ws(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.b.get(self.i).copied()
    }
    fn lit(&mut self, w: &str, v: Json) -> Option<Json> {
        if self.b[self.i..].starts_with(w.as_bytes()) {
            self.i += w.len();
            Some(v)
        } else {
            None
        }
    }
    fn value(&mut self) -> Option<Json> {
        match self.peek()? {
            b'{' => {
                self.i += 1;
                let mut v = Vec::new();
                if self.peek()? == b'}' {
                    self.i += 1;
                    return Some(Json::Obj(v));
                }
                loop {
                    self.peek()?;
                    let k = self.string()?;
                    if self.peek()? != b':' {
                        return None;
                    }
                    self.i += 1;
                    v.push((k, self.value()?));
                    match self.peek()? {
                        b',' => self.i += 1,
                        b'}' => {
                            self.i += 1;
                            return Some(Json::Obj(v));
                        }
                        _ => return None,
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut v = Vec::new();
                if self.peek()? == b']' {
                    self.i += 1;
                    return Some(Json::Arr(v));
                }
                loop {
                    v.push(self.value()?);
                    match self.peek()? {
                        b',' => self.i += 1,
                        b']' => {
                            self.i += 1;
                            return Some(Json::Arr(v));
                        }
                        _ => return None,
                    }
                }
            }
            b'"' => self.string().map(Json::Str),
            b't' => self.lit("true", Json::Bool(true)),
            b'f' => self.lit("false", Json::Bool(false)),
            b'n' => self.lit("null", Json::Null),
            _ => {
                let st = self.i;
                while self.i < self.b.len() && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                    self.i += 1;
                }
                std::str::from_utf8(&self.b[st..self.i]).ok()?.parse().ok().map(Json::Num)
            }
        }
    }
    fn string(&mut self) -> Option<String> {
        if self.b.get(self.i)? != &b'"' {
            return None;
        }
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let c = *self.b.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'u' => {
                            let hex = |p: &mut Self| -> Option<u32> {
                                let s = std::str::from_utf8(p.b.get(p.i..p.i + 4)?).ok()?;
                                p.i += 4;
                                u32::from_str_radix(s, 16).ok()
                            };
                            let mut cp = hex(self)?;
                            if (0xD800..0xDC00).contains(&cp) && self.b.get(self.i..self.i + 2) == Some(b"\\u") {
                                self.i += 2;
                                let lo = hex(self)?;
                                cp = 0x10000 + ((cp - 0xD800) << 10) + (lo.wrapping_sub(0xDC00) & 0x3ff);
                            }
                            let ch = char::from_u32(cp).unwrap_or('\u{fffd}');
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        o => out.push(o),
                    }
                }
                c => out.push(c),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sha_and_b64() {
        let h = sha256(b"abc");
        assert_eq!(h[0], 0xba);
        assert_eq!(h[31], 0xad);
        assert_eq!(base64(b"hello"), "aGVsbG8=");
        assert_eq!(base64(b"hi!"), "aGkh");
    }
    #[test]
    fn json() {
        let j = Json::parse(r#"{"op":7,"d":{"a":[1,{"b":"x\"é"}],"t":true}}"#).unwrap();
        assert_eq!(j.get("op").num(), 7.0);
        assert_eq!(j.get("d").get("a").arr()[1].get("b").str(), Some("x\"é"));
        assert!(j.get("d").get("t").bool());
    }
}
