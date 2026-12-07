//! OSCQuery for VRChat, through Windows' own mDNS (DNS-SD API, Windows 10+).
//!
//! Two jobs:
//! - **Find VRChat**: browse `_oscjson._tcp` for `VRChat-Client-…`, ask its
//!   HTTP server for HOST_INFO (where it takes OSC) and, to start in sync, for
//!   the current avatar parameter values.
//! - **Be found** (only while following VRChat's state): a tiny HTTP server on
//!   127.0.0.1 answers HOST_INFO and an address tree with `/avatar`, advertised
//!   as `_oscjson._tcp` and `_osc._udp`. VRChat then sends avatar changes and
//!   parameters to our own random UDP port, so no fixed port (9001) is taken
//!   and other OSC apps keep working side by side.
//!
//! The discovery thread sleeps on a condvar: it re-checks VRChat every 30 s
//! while connected and browses with a growing pause (5 → 30 s) while not, and
//! a VRChat button press wakes it at once.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::NetworkManagement::Dns::*;

use crate::obs::Json;

/// DNS_REQUEST_PENDING (winerror.h): the call went async, the callback follows.
const DNS_REQUEST_PENDING: u32 = 9506;

/// What we know about the running VRChat.
#[derive(Clone, Debug, PartialEq)]
pub struct Vrc {
    pub ip: String,
    pub osc_port: u16,
    http: SocketAddr,
}

struct St {
    on: Mutex<bool>,
    vrc: Mutex<Option<Vrc>>,
    wake: Mutex<bool>,
    cv: Condvar,
    started: AtomicBool,
    /// Our advertised UDP port (0 = not advertising) and HTTP port.
    udp: AtomicU16,
    http: AtomicU16,
    reg: Mutex<Vec<Reg>>,
    /// Seed avatar values from VRChat at this time (after an avatar change).
    seed_at: Mutex<Option<Instant>>,
}

fn st() -> &'static St {
    static S: OnceLock<St> = OnceLock::new();
    S.get_or_init(|| St {
        on: Mutex::new(false),
        vrc: Mutex::new(None),
        wake: Mutex::new(false),
        cv: Condvar::new(),
        started: AtomicBool::new(false),
        udp: AtomicU16::new(0),
        http: AtomicU16::new(0),
        reg: Mutex::new(Vec::new()),
        seed_at: Mutex::new(None),
    })
}

/// Turn VRChat discovery on or off (follows `[osc] oscquery`).
pub fn discover(on: bool) {
    let s = st();
    *s.on.lock().unwrap() = on;
    if !on {
        *s.vrc.lock().unwrap() = None;
    }
    if on && !s.started.swap(true, Ordering::AcqRel) {
        std::thread::spawn(discovery_loop);
    }
    kick();
}

/// Look again now (a VRChat button was pressed while VRChat is unknown).
pub fn kick() {
    let s = st();
    *s.wake.lock().unwrap() = true;
    s.cv.notify_all();
}

pub fn vrchat() -> Option<Vrc> {
    st().vrc.lock().unwrap().clone()
}

/// Re-read avatar values from VRChat shortly (its avatar changed).
pub fn reseed_soon() {
    *st().seed_at.lock().unwrap() = Some(Instant::now() + Duration::from_millis(1500));
    kick();
}

fn sleep_or_kick(d: Duration) {
    let s = st();
    let deadline = Instant::now() + d;
    let mut w = s.wake.lock().unwrap();
    loop {
        if *w {
            *w = false;
            return;
        }
        let now = Instant::now();
        // Wake early for a pending re-seed.
        let until = s.seed_at.lock().unwrap().map_or(deadline, |t| t.min(deadline));
        if now >= until {
            return;
        }
        w = s.cv.wait_timeout(w, until - now).unwrap().0;
    }
}

fn discovery_loop() {
    let s = st();
    let mut pause = 5u64;
    loop {
        if !*s.on.lock().unwrap() {
            sleep_or_kick(Duration::from_secs(3600));
            continue;
        }
        let due = s.seed_at.lock().unwrap().is_some_and(|t| Instant::now() >= t);
        let known = s.vrc.lock().unwrap().clone();
        let found = match known {
            Some(v) => host_info(v.http).map(|(ip, port)| Vrc { ip, osc_port: port, http: v.http }),
            None => find_vrchat(),
        };
        let changed = found != *s.vrc.lock().unwrap();
        let fresh = changed && found.is_some();
        *s.vrc.lock().unwrap() = found.clone();
        if changed {
            crate::osc::notify();
        }
        if let Some(v) = &found {
            if fresh || due {
                *s.seed_at.lock().unwrap() = None;
                crate::osc::seed(avatar_values(v.http));
            }
            pause = 5;
            sleep_or_kick(Duration::from_secs(30));
        } else {
            *s.seed_at.lock().unwrap() = None;
            sleep_or_kick(Duration::from_secs(pause));
            pause = (pause * 2).min(30);
        }
    }
}

// ---------------------------------------------------------------- HTTP

/// GET → body (handles chunked replies).
fn http_get(addr: SocketAddr, path: &str) -> Option<String> {
    let mut c = TcpStream::connect_timeout(&addr, Duration::from_millis(800)).ok()?;
    c.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    // One write: a request split over packets can make a quick server reply early and reset.
    c.write_all(format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n").as_bytes()).ok()?;
    let mut buf = Vec::new();
    let _ = c.read_to_end(&mut buf);
    let split = buf.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&buf[..split]).to_ascii_lowercase();
    if !head.starts_with("http/1.") || !head.split(' ').nth(1).is_some_and(|c| c.starts_with('2')) {
        return None;
    }
    let mut body = buf[split + 4..].to_vec();
    if head.contains("transfer-encoding: chunked") {
        body = dechunk(&body);
    }
    String::from_utf8(body).ok()
}

fn dechunk(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(nl) = b[i..].windows(2).position(|w| w == b"\r\n") {
        let size = std::str::from_utf8(&b[i..i + nl]).ok().and_then(|s| usize::from_str_radix(s.split(';').next()?.trim(), 16).ok());
        let Some(n) = size.filter(|&n| n > 0) else { break };
        i += nl + 2;
        out.extend_from_slice(b.get(i..i + n).unwrap_or(&[]));
        i += n + 2;
        if i >= b.len() {
            break;
        }
    }
    out
}

/// VRChat's HOST_INFO → (OSC ip, OSC port).
fn host_info(http: SocketAddr) -> Option<(String, u16)> {
    let j = Json::parse(&http_get(http, "/?HOST_INFO")?)?;
    let port = j.get("OSC_PORT").num() as u16;
    let ip = j.get("OSC_IP").str().unwrap_or("127.0.0.1").to_string();
    (port != 0).then_some((ip, port))
}

/// Current `/avatar/parameters/*` values from VRChat's address tree.
fn avatar_values(http: SocketAddr) -> Vec<(String, f32)> {
    let mut out = Vec::new();
    if let Some(j) = http_get(http, "/avatar").and_then(|b| Json::parse(&b)) {
        walk(&j, &mut out);
    }
    out
}

/// Parameter names of the avatar VRChat is wearing now, optionally only one
/// OSC type (`'f'` float, `'T'` bool, `'i'` int); empty if VRChat isn't found.
pub fn avatar_params(only: Option<char>) -> Vec<String> {
    let Some(v) = vrchat() else { return Vec::new() };
    let Some(j) = http_get(v.http, "/avatar/parameters").and_then(|b| Json::parse(&b)) else { return Vec::new() };
    let mut out = Vec::new();
    collect_params(&j, only, &mut out);
    out.sort_by_key(|n| n.to_lowercase());
    out
}

/// Names (paths under /avatar/parameters/, so "Go/Hue" stays whole) of nodes with a value.
fn collect_params(n: &Json, only: Option<char>, out: &mut Vec<String>) {
    if let Some(name) = n.get("FULL_PATH").str().and_then(|p| p.strip_prefix("/avatar/parameters/")) {
        let t = n.get("TYPE").str().unwrap_or("");
        if !n.get("VALUE").arr().is_empty() && only.is_none_or(|c| t.starts_with(c)) {
            out.push(name.to_string());
        }
    }
    if let Json::Obj(kids) = n.get("CONTENTS") {
        for (_, k) in kids {
            collect_params(k, only, out);
        }
    }
}

fn walk(n: &Json, out: &mut Vec<(String, f32)>) {
    if let Some(name) = n.get("FULL_PATH").str().and_then(|p| p.strip_prefix("/avatar/parameters/")) {
        let v = match n.get("VALUE").arr().first() {
            Some(Json::Bool(b)) => Some(*b as i32 as f32),
            Some(Json::Num(x)) => Some(*x as f32),
            _ => None,
        };
        if let Some(v) = v {
            out.push((name.to_string(), v));
        }
    }
    if let Json::Obj(kids) = n.get("CONTENTS") {
        for (_, k) in kids {
            walk(k, out);
        }
    }
}

// ---------------------------------------------------------------- mDNS

static BROWSE_SINK: Mutex<Option<Sender<String>>> = Mutex::new(None);
static RESOLVE_SINK: Mutex<Option<Sender<(u16, Option<Ipv4Addr>)>>> = Mutex::new(None);

unsafe fn wide(p: PWSTR) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { p.to_string().unwrap_or_default() }
    }
}

unsafe extern "system" fn on_browse(_status: u32, _ctx: *const core::ffi::c_void, rec: *const DNS_RECORDW) {
    let mut r = rec;
    while !r.is_null() {
        let x = unsafe { &*r };
        if x.wType == DNS_TYPE_PTR.0 {
            let name = unsafe { wide(x.Data.PTR.pNameHost) };
            if let Some(tx) = BROWSE_SINK.lock().unwrap().as_ref() {
                let _ = tx.send(name);
            }
        }
        r = x.pNext;
    }
    if !rec.is_null() {
        unsafe { DnsFree(Some(rec as _), DnsFreeRecordList) };
    }
}

unsafe extern "system" fn on_resolve(_status: u32, _ctx: *const core::ffi::c_void, inst: *const DNS_SERVICE_INSTANCE) {
    if inst.is_null() {
        return;
    }
    let i = unsafe { &*inst };
    let ip = (!i.ip4Address.is_null()).then(|| Ipv4Addr::from(unsafe { *i.ip4Address }.to_ne_bytes()));
    if let Some(tx) = RESOLVE_SINK.lock().unwrap().as_ref() {
        let _ = tx.send((i.wPort, ip));
    }
    unsafe { DnsServiceFreeInstance(inst) };
}

/// Instance names seen for `service` (e.g. "_oscjson._tcp.local") within `wait`.
pub fn browse(service: &str, wait: Duration) -> Vec<String> {
    let (tx, rx) = channel();
    *BROWSE_SINK.lock().unwrap() = Some(tx);
    let q = HSTRING::from(service);
    let req = DNS_SERVICE_BROWSE_REQUEST {
        Version: DNS_QUERY_REQUEST_VERSION1.0,
        InterfaceIndex: 0,
        QueryName: PCWSTR(q.as_ptr()),
        Anonymous: DNS_SERVICE_BROWSE_REQUEST_0 { pBrowseCallback: Some(on_browse) },
        pQueryContext: std::ptr::null_mut(),
    };
    let mut cancel = DNS_SERVICE_CANCEL::default();
    let mut out = Vec::new();
    if unsafe { DnsServiceBrowse(&req, &mut cancel) } == DNS_REQUEST_PENDING as i32 {
        let end = Instant::now() + wait;
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(n) if !out.contains(&n) => out.push(n),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        unsafe { DnsServiceBrowseCancel(&cancel) };
    }
    *BROWSE_SINK.lock().unwrap() = None;
    out
}

/// Instance name → (port, IPv4 address if given).
fn resolve(instance: &str, wait: Duration) -> Option<(u16, Option<Ipv4Addr>)> {
    let (tx, rx) = channel();
    *RESOLVE_SINK.lock().unwrap() = Some(tx);
    let mut name: Vec<u16> = instance.encode_utf16().chain(Some(0)).collect();
    let req = DNS_SERVICE_RESOLVE_REQUEST {
        Version: DNS_QUERY_REQUEST_VERSION1.0,
        InterfaceIndex: 0,
        QueryName: PWSTR(name.as_mut_ptr()),
        pResolveCompletionCallback: Some(on_resolve),
        pQueryContext: std::ptr::null_mut(),
    };
    let mut cancel = DNS_SERVICE_CANCEL::default();
    let mut got = None;
    if unsafe { DnsServiceResolve(&req, &mut cancel) } == DNS_REQUEST_PENDING as i32 {
        got = rx.recv_timeout(wait).ok();
        if got.is_none() {
            unsafe { DnsServiceResolveCancel(&cancel) };
        }
    }
    *RESOLVE_SINK.lock().unwrap() = None;
    got.filter(|g| g.0 != 0)
}

fn find_vrchat() -> Option<Vrc> {
    for name in browse("_oscjson._tcp.local", Duration::from_secs(2)) {
        if !name.to_ascii_lowercase().starts_with("vrchat-client") {
            continue;
        }
        let Some((port, ip)) = resolve(&name, Duration::from_secs(2)) else { continue };
        // Same PC first: VRChat's OSCQuery only answers local apps on Windows.
        for a in [Some(Ipv4Addr::LOCALHOST), ip].into_iter().flatten() {
            let http = SocketAddr::from((a, port));
            if let Some((ip, osc_port)) = host_info(http) {
                return Some(Vrc { ip, osc_port, http });
            }
        }
    }
    None
}

// ---------------------------------------------------------------- being found

/// One registered service; the request must live until it is deregistered.
struct Reg {
    req: Box<DNS_SERVICE_REGISTER_REQUEST>,
    _strings: Vec<HSTRING>,
}
unsafe impl Send for Reg {}

static REG_STATUS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);

unsafe extern "system" fn on_register(status: u32, _ctx: *const core::ffi::c_void, inst: *const DNS_SERVICE_INSTANCE) {
    REG_STATUS.store(status, Ordering::Release);
    if !inst.is_null() {
        unsafe { DnsServiceFreeInstance(inst) };
    }
}

fn register(instance: &str, host: &str, port: u16) -> Option<Reg> {
    let inst = HSTRING::from(instance);
    let host = HSTRING::from(host);
    let ip = u32::from_ne_bytes(Ipv4Addr::LOCALHOST.octets());
    let si = unsafe { DnsServiceConstructInstance(PCWSTR(inst.as_ptr()), PCWSTR(host.as_ptr()), Some(&ip), None, port, 0, 0, 0, std::ptr::null(), std::ptr::null()) };
    if si.is_null() {
        return None;
    }
    let req = Box::new(DNS_SERVICE_REGISTER_REQUEST {
        Version: DNS_QUERY_REQUEST_VERSION1.0,
        InterfaceIndex: 0,
        pServiceInstance: si,
        pRegisterCompletionCallback: Some(on_register),
        pQueryContext: std::ptr::null_mut(),
        hCredentials: Default::default(),
        unicastEnabled: false.into(),
    });
    if unsafe { DnsServiceRegister(&*req, None) } != DNS_REQUEST_PENDING {
        unsafe { DnsServiceFreeInstance(si) };
        return None;
    }
    Some(Reg { req, _strings: vec![inst, host] })
}

fn deregister(r: Reg) {
    unsafe {
        DnsServiceDeRegister(&*r.req, None);
        DnsServiceFreeInstance(r.req.pServiceInstance);
    }
}

/// Advertise that we take OSC on `udp_port` (0 = stop advertising).
pub fn advertise(udp_port: u16) {
    let s = st();
    if s.udp.swap(udp_port, Ordering::AcqRel) == udp_port {
        return;
    }
    for r in s.reg.lock().unwrap().drain(..) {
        deregister(r);
    }
    if udp_port == 0 {
        return;
    }
    if s.http.load(Ordering::Acquire) == 0 {
        // Windows' mDNS only publishes an address for this PC's own name, and
        // that is its LAN address, so listen on all interfaces; `answer` only
        // talks to this same PC.
        let Ok(l) = TcpListener::bind("0.0.0.0:0") else { return };
        let port = l.local_addr().map(|a| a.port()).unwrap_or(0);
        s.http.store(port, Ordering::Release);
        std::thread::spawn(move || serve(l));
    }
    let id = format!("UfoDeck-{:04X}", std::process::id() & 0xFFFF);
    let host = format!("{}.local", std::env::var("COMPUTERNAME").unwrap_or_else(|_| "localhost".into()).to_lowercase());
    let http = s.http.load(Ordering::Acquire);
    let mut regs = s.reg.lock().unwrap();
    regs.extend(register(&format!("{id}._oscjson._tcp.local"), &host, http));
    regs.extend(register(&format!("{id}._osc._udp.local"), &host, udp_port));
}

fn serve(l: TcpListener) {
    for c in l.incoming().flatten() {
        let _ = answer(c);
    }
}

fn node(path: &str, access: u8, typ: Option<&str>, contents: &str) -> String {
    let mut o = format!("{{\"FULL_PATH\":\"{path}\",\"ACCESS\":{access}");
    if let Some(t) = typ {
        o += &format!(",\"TYPE\":\"{t}\"");
    }
    if !contents.is_empty() {
        o += &format!(",\"CONTENTS\":{{{contents}}}");
    }
    o + "}"
}

fn tree(path: &str) -> Option<String> {
    let change = node("/avatar/change", 2, Some("s"), "");
    let params = node("/avatar/parameters", 0, None, "");
    let avatar = node("/avatar", 0, None, &format!("\"change\":{change},\"parameters\":{params}"));
    Some(match path {
        "/" | "" => node("/", 0, None, &format!("\"avatar\":{avatar}")),
        "/avatar" => avatar,
        "/avatar/change" => change,
        "/avatar/parameters" => params,
        _ => return None,
    })
}

/// This PC's own addresses, learned from local HTTP clients (VRChat connects
/// to each of them); the OSC receiver accepts packets only from these.
static OWN: Mutex<Vec<std::net::IpAddr>> = Mutex::new(Vec::new());

fn remember_own(ip: std::net::IpAddr) {
    let mut v = OWN.lock().unwrap();
    if !ip.is_loopback() && !v.contains(&ip) {
        v.push(ip);
    }
}

pub fn is_local(ip: std::net::IpAddr) -> bool {
    ip.is_loopback() || OWN.lock().unwrap().contains(&ip)
}

pub fn host_info_json(udp: u16) -> String {
    format!(
        "{{\"NAME\":\"UfoDeck\",\"EXTENSIONS\":{{\"ACCESS\":true,\"CLIPMODE\":false,\"RANGE\":true,\"TYPE\":true,\"VALUE\":true}},\
         \"OSC_IP\":\"127.0.0.1\",\"OSC_PORT\":{udp},\"OSC_TRANSPORT\":\"UDP\"}}"
    )
}

fn answer(mut c: TcpStream) -> std::io::Result<()> {
    // Same PC only: loopback, or our own address on both ends.
    let (peer, me) = (c.peer_addr()?.ip(), c.local_addr()?.ip());
    if !peer.is_loopback() && peer != me {
        return Ok(());
    }
    remember_own(peer);
    c.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    // Read the whole request head; replying early would reset the connection.
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 8192 {
        let n = c.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let req = String::from_utf8_lossy(&buf);
    if std::env::var_os("UFODECK_DEBUG").is_some() {
        eprintln!("oscquery http {peer} -> {me}: {}", req.lines().next().unwrap_or(""));
    }
    let target = req.split(' ').nth(1).unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let body = if query.contains("HOST_INFO") {
        Some(host_info_json(st().udp.load(Ordering::Acquire)))
    } else {
        tree(path.trim_end_matches('/').is_empty().then_some("/").unwrap_or(path.trim_end_matches('/')))
    };
    let (status, body) = match body {
        Some(b) => ("200 OK", b),
        None => ("404 Not Found", String::new()),
    };
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    c.write_all((head + &body).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_and_values() {
        assert!(tree("/").unwrap().contains("\"FULL_PATH\":\"/avatar/change\""));
        assert!(tree("/nope").is_none());
        let h = Json::parse(&host_info_json(9123)).expect("host info parses");
        assert_eq!(h.get("OSC_PORT").num() as u16, 9123);
        let j = Json::parse(
            r#"{"FULL_PATH":"/avatar","CONTENTS":{"parameters":{"FULL_PATH":"/avatar/parameters","CONTENTS":{
                "MuteSelf":{"FULL_PATH":"/avatar/parameters/MuteSelf","TYPE":"T","VALUE":[true]},
                "Hue":{"FULL_PATH":"/avatar/parameters/Hue","TYPE":"f","VALUE":[0.25]}}}}}"#,
        )
        .unwrap();
        let mut v = Vec::new();
        walk(&j, &mut v);
        v.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(v, vec![("Hue".to_string(), 0.25), ("MuteSelf".to_string(), 1.0)]);
        let mut names = Vec::new();
        collect_params(&j, Some('f'), &mut names);
        assert_eq!(names, vec!["Hue".to_string()]);
        assert_eq!(dechunk(b"4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n"), b"Wikipedia");
    }

    /// Registers a fake VRChat over real mDNS and finds it again. Needs the
    /// network stack, so run by hand: `cargo test -- --ignored live`.
    #[test]
    #[ignore]
    fn live_mdns_roundtrip() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                let mut b = Vec::new();
                let mut k = [0u8; 256];
                while !b.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = c.read(&mut k).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    b.extend_from_slice(&k[..n]);
                }
                let r = String::from_utf8_lossy(&b).to_string();
                let body = if r.contains("HOST_INFO") {
                    host_info_json(9123)
                } else {
                    r#"{"FULL_PATH":"/avatar","CONTENTS":{"parameters":{"FULL_PATH":"/avatar/parameters","CONTENTS":{"MuteSelf":{"FULL_PATH":"/avatar/parameters/MuteSelf","VALUE":[false]}}}}}"#.to_string()
                };
                let _ = c.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes());
            }
        });
        let reg = register("VRChat-Client-TEST01._oscjson._tcp.local", "VRChat-Client-TEST01.local", port).expect("register");
        std::thread::sleep(Duration::from_millis(1000));
        assert_eq!(REG_STATUS.load(Ordering::Acquire), 0, "registered");
        let names = browse("_oscjson._tcp.local", Duration::from_secs(3));
        assert!(names.iter().any(|n| n.starts_with("VRChat-Client-TEST01")), "visible over mDNS: {names:?}");
        // (Windows won't resolve its own registration back, so talk to it directly.)
        let http = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        assert_eq!(host_info(http), Some(("127.0.0.1".to_string(), 9123)));
        assert_eq!(avatar_values(http), vec![("MuteSelf".to_string(), 0.0)]);
        deregister(reg);
    }

    /// With VRChat running: advertise a port and wait for VRChat to send to it.
    /// Receive-only. `cargo test -- --ignored live_vrchat --nocapture`
    #[test]
    #[ignore]
    fn live_vrchat_sends_to_us() {
        let sock = std::net::UdpSocket::bind("0.0.0.0:0").unwrap(); // like the deck
        let port = sock.local_addr().unwrap().port();
        advertise(port);
        sock.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        let mut b = [0u8; 4096];
        let n = sock.recv(&mut b).expect("VRChat sent us OSC within 60 s");
        let mut v = Vec::new();
        crate::osc::decode(&b[..n], &mut v);
        eprintln!("first packet: {v:?}");
        advertise(0);
    }
}
