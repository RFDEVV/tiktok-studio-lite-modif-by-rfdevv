//! Phone remote control: a small LAN web server (std only) with QR + 6 digit pairing code.
//!
//! The page is a single embedded HTML file. The phone pairs once, receives a random bearer
//! token, then polls the state and sends commands (soundboard, TTS, reply, start/end LIVE).

use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU16, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const INDEX_HTML: &str = include_str!("remote_index.html");
const MAX_REQUEST: usize = 16 * 1024;
const MAX_CONNECTIONS: usize = 8;
const MAX_DEVICES: usize = 4;
const MAX_WRONG_CODES: u32 = 5;
const LOCKOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteSettings {
    pub enabled: bool,
    pub port: u16,
    pub allow_live_control: bool,
    pub allow_reply: bool,
    /// Lets a paired phone stream its microphone to this PC.
    pub allow_mic: bool,
    /// Output device index for the phone mic (-1 = Windows default).
    pub mic_device: i32,
    pub mic_gain: u16,
}

impl Default for RemoteSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 8765,
            allow_live_control: false,
            allow_reply: true,
            allow_mic: false,
            mic_device: -1,
            mic_gain: 100,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteCommand {
    StartLive,
    EndLive,
    TtsToggle,
    TtsStop,
    TtsSpeak(String),
    ReplyChat(String),
    PlayClip(String),
    StopSounds,
    SwitchScene(usize),
    SetTransition { kind: String, ms: u32 },
    SubathonStart,
    SubathonPause,
    SubathonReset,
    SubathonAdd(i64),
}

struct Inner {
    code: String,
    snapshot: Mutex<String>,
    tokens: Mutex<Vec<String>>,
    wrong: Mutex<(u32, Option<Instant>)>,
    tx: Mutex<Sender<RemoteCommand>>,
    stop: AtomicBool,
    active: AtomicUsize,
    mic: Mutex<crate::mic_out::MicOut>,
    mic_allowed: AtomicBool,
    mic_device: AtomicI32,
    mic_gain: AtomicU16,
}

pub struct RemoteServer {
    inner: Arc<Inner>,
    rx: Receiver<RemoteCommand>,
    pub port: u16,
    pub ip: Ipv4Addr,
}

fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    if studio_core::random_bytes(&mut buf).is_err() {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        for (i, b) in buf.iter_mut().enumerate() {
            *b = (t >> ((i % 16) * 8)) as u8 ^ (i as u8).wrapping_mul(31);
        }
    }
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

fn random_code() -> String {
    let mut b = [0u8; 4];
    let _ = studio_core::random_bytes(&mut b);
    format!("{:06}", u32::from_le_bytes(b) % 1_000_000)
}

fn ct_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = (a.len() != b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        diff |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    diff == 0
}

pub fn lan_ip() -> Ipv4Addr {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("8.8.8.8:80")?;
            s.local_addr()
        })
        .ok()
        .and_then(|a| match a.ip() {
            IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_unspecified() => Some(v4),
            _ => None,
        })
        .unwrap_or(Ipv4Addr::LOCALHOST)
}

struct Request {
    method: String,
    path: String,
    query: HashMap<String, String>,
    token: Option<String>,
    body: Vec<u8>,
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let head_end = loop {
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p;
        }
        if buf.len() > MAX_REQUEST {
            return None;
        }
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split_whitespace();
    let method = first.next()?.to_string();
    let target = first.next()?.to_string();
    let mut content_len = 0usize;
    let mut token = None;
    for l in lines {
        let Some((k, v)) = l.split_once(':') else {
            continue;
        };
        let v = v.trim();
        match k.trim().to_ascii_lowercase().as_str() {
            "content-length" => content_len = v.parse().ok()?,
            "authorization" => token = v.strip_prefix("Bearer ").map(str::to_string),
            _ => {}
        }
    }
    if content_len > 4096 {
        return None;
    }
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < content_len {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        body.extend_from_slice(&chunk[..n]);
        if body.len() > 4096 + 1024 {
            return None;
        }
    }
    body.truncate(content_len);
    let (path, q) = target.split_once('?').unwrap_or((&target, ""));
    let query = q
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    Some(Request {
        method,
        path: path.to_string(),
        query,
        token,
        body,
    })
}

fn respond(stream: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
}

fn json_reply(stream: &mut TcpStream, status: &str, v: &Value) {
    respond(
        stream,
        status,
        "application/json; charset=utf-8",
        v.to_string().as_bytes(),
    );
}

fn handle(inner: &Inner, stream: &mut TcpStream) {
    let Some(req) = read_request(stream) else {
        respond(stream, "400 Bad Request", "text/plain", b"bad request");
        return;
    };
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") => respond(
            stream,
            "200 OK",
            "text/html; charset=utf-8",
            INDEX_HTML.as_bytes(),
        ),
        ("POST", "/api/pair") => {
            let code = serde_json::from_slice::<Value>(&req.body)
                .ok()
                .and_then(|v| v["code"].as_str().map(str::to_string))
                .unwrap_or_default();
            let now = Instant::now();
            {
                let Ok(mut w) = inner.wrong.lock() else {
                    return;
                };
                if let Some(at) = w.1 {
                    if now.duration_since(at) < LOCKOUT {
                        json_reply(
                            stream,
                            "429 Too Many Requests",
                            &json!({"error":"locked","retry_secs":LOCKOUT.as_secs()}),
                        );
                        return;
                    }
                    *w = (0, None);
                }
            }
            if ct_eq(code.trim(), &inner.code) {
                let Ok(mut t) = inner.tokens.lock() else {
                    return;
                };
                if t.len() >= MAX_DEVICES {
                    t.remove(0);
                }
                let token = random_hex(16);
                t.push(token.clone());
                json_reply(stream, "200 OK", &json!({"token": token}));
            } else {
                if let Ok(mut w) = inner.wrong.lock() {
                    w.0 += 1;
                    if w.0 >= MAX_WRONG_CODES {
                        w.1 = Some(now);
                    }
                }
                json_reply(stream, "401 Unauthorized", &json!({"error":"wrong code"}));
            }
        }
        (_, path) if path.starts_with("/api/") => {
            let authed = req.token.as_deref().is_some_and(|t| {
                inner
                    .tokens
                    .lock()
                    .map(|v| v.iter().any(|x| ct_eq(x, t)))
                    .unwrap_or(false)
            });
            if !authed {
                json_reply(stream, "401 Unauthorized", &json!({"error":"unauthorized"}));
                return;
            }
            match (req.method.as_str(), path) {
                ("GET", "/api/state") => {
                    let body = inner.snapshot.lock().map(|s| s.clone()).unwrap_or_default();
                    let body = if body.is_empty() {
                        "{}".to_string()
                    } else {
                        body
                    };
                    respond(
                        stream,
                        "200 OK",
                        "application/json; charset=utf-8",
                        body.as_bytes(),
                    );
                }
                ("POST", "/api/cmd") => {
                    let v: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
                    let text = v["text"]
                        .as_str()
                        .unwrap_or("")
                        .trim()
                        .chars()
                        .take(200)
                        .collect::<String>();
                    let cmd = match v["cmd"].as_str().unwrap_or("") {
                        "start_live" => Some(RemoteCommand::StartLive),
                        "end_live" => Some(RemoteCommand::EndLive),
                        "tts_toggle" => Some(RemoteCommand::TtsToggle),
                        "tts_stop" => Some(RemoteCommand::TtsStop),
                        "tts_speak" if !text.is_empty() => Some(RemoteCommand::TtsSpeak(text)),
                        "reply" if !text.is_empty() => Some(RemoteCommand::ReplyChat(text)),
                        "play" => v["id"]
                            .as_str()
                            .map(|s| RemoteCommand::PlayClip(s.chars().take(40).collect())),
                        "stop_sounds" => Some(RemoteCommand::StopSounds),
                        "scene" => v["idx"]
                            .as_u64()
                            .filter(|i| *i < 200)
                            .map(|i| RemoteCommand::SwitchScene(i as usize)),
                        "transition" => Some(RemoteCommand::SetTransition {
                            kind: v["kind"].as_str().unwrap_or("").chars().take(24).collect(),
                            ms: v["ms"].as_u64().unwrap_or(300).clamp(50, 5000) as u32,
                        }),
                        "subathon_start" => Some(RemoteCommand::SubathonStart),
                        "subathon_pause" => Some(RemoteCommand::SubathonPause),
                        "subathon_reset" => Some(RemoteCommand::SubathonReset),
                        "subathon_add" => v["secs"]
                            .as_i64()
                            .map(|s| RemoteCommand::SubathonAdd(s.clamp(-3600, 3600))),
                        _ => None,
                    };
                    match cmd {
                        Some(c) => {
                            let sent = inner.tx.lock().map(|t| t.send(c).is_ok()).unwrap_or(false);
                            json_reply(stream, "200 OK", &json!({"ok": sent}));
                        }
                        None => json_reply(
                            stream,
                            "400 Bad Request",
                            &json!({"error":"unknown command"}),
                        ),
                    }
                }
                ("POST", "/api/mic") => {
                    if !inner.mic_allowed.load(Ordering::Relaxed) {
                        json_reply(stream, "403 Forbidden", &json!({"error":"mic disabled"}));
                        return;
                    }
                    let rate = req
                        .query
                        .get("rate")
                        .and_then(|r| r.parse::<u32>().ok())
                        .unwrap_or(16000);
                    let device = inner.mic_device.load(Ordering::Relaxed);
                    let gain = inner.mic_gain.load(Ordering::Relaxed);
                    let res = inner
                        .mic
                        .lock()
                        .map_err(|_| "busy".to_string())
                        .and_then(|mut m| m.write(&req.body, rate, device, gain));
                    match res {
                        Ok(()) => json_reply(stream, "200 OK", &json!({"ok": true})),
                        Err(e) => json_reply(stream, "400 Bad Request", &json!({"error": e})),
                    }
                }
                _ => json_reply(stream, "404 Not Found", &json!({"error":"not found"})),
            }
        }
        _ => respond(stream, "404 Not Found", "text/plain", b"not found"),
    }
    let _ = req.query;
}

impl RemoteServer {
    pub fn start(preferred_port: u16) -> Result<Self, String> {
        let mut listener = None;
        let mut port = preferred_port.max(1024);
        for _ in 0..20 {
            match TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], port))) {
                Ok(l) => {
                    listener = Some(l);
                    break;
                }
                Err(_) => port = port.saturating_add(1),
            }
        }
        let listener = listener.ok_or("No free port for the remote server")?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let (tx, rx) = channel();
        let inner = Arc::new(Inner {
            code: random_code(),
            snapshot: Mutex::new(String::new()),
            tokens: Mutex::new(Vec::new()),
            wrong: Mutex::new((0, None)),
            tx: Mutex::new(tx),
            stop: AtomicBool::new(false),
            active: AtomicUsize::new(0),
            mic: Mutex::new(crate::mic_out::MicOut::default()),
            mic_allowed: AtomicBool::new(false),
            mic_device: AtomicI32::new(-1),
            mic_gain: AtomicU16::new(100),
        });
        let acceptor = Arc::clone(&inner);
        std::thread::Builder::new()
            .name("ttl-remote".into())
            .spawn(move || {
                while !acceptor.stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            if acceptor.active.load(Ordering::Relaxed) >= MAX_CONNECTIONS {
                                respond(
                                    &mut stream,
                                    "503 Service Unavailable",
                                    "text/plain",
                                    b"busy",
                                );
                                continue;
                            }
                            acceptor.active.fetch_add(1, Ordering::Relaxed);
                            let inner = Arc::clone(&acceptor);
                            let _ = std::thread::Builder::new()
                                .name("ttl-remote-conn".into())
                                .spawn(move || {
                                    let _ = stream.set_nonblocking(false);
                                    handle(&inner, &mut stream);
                                    inner.active.fetch_sub(1, Ordering::Relaxed);
                                });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(50));
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(200)),
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            inner,
            rx,
            port,
            ip: lan_ip(),
        })
    }

    pub fn url(&self) -> String {
        format!("http://{}:{}/", self.ip, self.port)
    }

    pub fn qr_url(&self) -> String {
        format!("{}?c={}", self.url(), self.inner.code)
    }

    pub fn code(&self) -> &str {
        &self.inner.code
    }

    pub fn paired_devices(&self) -> usize {
        self.inner.tokens.lock().map_or(0, |t| t.len())
    }

    pub fn publish(&self, snapshot: &Value) {
        if let Ok(mut s) = self.inner.snapshot.lock() {
            *s = snapshot.to_string();
        }
    }

    /// Applies the mic settings and releases the audio device after a quiet period.
    pub fn set_mic(&self, s: &RemoteSettings) {
        self.inner.mic_allowed.store(s.allow_mic, Ordering::Relaxed);
        self.inner.mic_device.store(s.mic_device, Ordering::Relaxed);
        self.inner.mic_gain.store(s.mic_gain, Ordering::Relaxed);
        if let Ok(mut m) = self.inner.mic.lock() {
            m.poll_idle();
        }
    }

    pub fn poll_commands(&self) -> Vec<RemoteCommand> {
        self.rx.try_iter().take(16).collect()
    }

    pub fn stop(&self) {
        self.inner.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for RemoteServer {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn qr_matrix(text: &str) -> Option<Vec<Vec<bool>>> {
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    let w = code.width();
    Some(
        (0..w)
            .map(|y| {
                (0..w)
                    .map(|x| code[(x, y)] == qrcode::Color::Dark)
                    .collect()
            })
            .collect(),
    )
}

/// Settings panel: switch, QR, URL, pairing code, permissions.
pub fn ui_remote_panel(
    ui: &mut egui::Ui,
    s: &mut RemoteSettings,
    server: Option<&RemoteServer>,
    error: Option<&str>,
) -> bool {
    let mut changed = false;
    changed |= ui
        .checkbox(&mut s.enabled, "Enable phone remote (same Wi-Fi network)")
        .changed();
    ui.horizontal(|ui| {
        ui.label("Port");
        changed |= ui
            .add(egui::DragValue::new(&mut s.port).range(1024..=65000))
            .changed();
    });
    changed |= ui
        .checkbox(
            &mut s.allow_reply,
            "Allow replying to comments and speaking text",
        )
        .changed();
    changed |= ui
        .checkbox(
            &mut s.allow_live_control,
            "Allow Start / End LIVE from the phone",
        )
        .changed();
    changed |= ui
        .checkbox(
            &mut s.allow_mic,
            "Allow the phone to be a microphone (plays on the device below)",
        )
        .changed();
    ui.add_enabled_ui(s.allow_mic, |ui| {
        let names = crate::mic_out::list_devices();
        let current = usize::try_from(s.mic_device)
            .ok()
            .and_then(|i| names.get(i).cloned())
            .unwrap_or_else(|| "Windows default output".into());
        let mut picked = false;
        crate::ui_kit::combo(ui, "Mic output", &current, |ui| {
            let c = &mut picked;
            if ui
                .selectable_label(s.mic_device < 0, "Windows default output")
                .clicked()
            {
                s.mic_device = -1;
                *c = true;
            }
            for (i, n) in names.iter().enumerate() {
                if ui.selectable_label(s.mic_device == i as i32, n).clicked() {
                    s.mic_device = i as i32;
                    *c = true;
                }
            }
        });
        changed |= picked;
        changed |= crate::ui_kit::slider(ui, "Mic volume %", &mut s.mic_gain, 20..=300);
        ui.small("Pick a virtual cable (e.g. VB-Cable) as output, then choose its recording side as the microphone in the studio. Android Chrome needs the address allowed in chrome://flags (see the phone page).");
    });
    if let Some(e) = error {
        ui.colored_label(egui::Color32::from_rgb(240, 100, 100), e);
    }
    let Some(srv) = server.filter(|_| s.enabled) else {
        ui.small("Turn it on, then scan the QR code with your phone camera.");
        return changed;
    };
    ui.add_space(6.0);
    ui.horizontal_top(|ui| {
        if let Some(m) = qr_matrix(&srv.qr_url()) {
            let cell = 4.0;
            let quiet = 3.0 * cell;
            let side = m.len() as f32 * cell + quiet * 2.0;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
            ui.painter().rect_filled(rect, 6.0, egui::Color32::WHITE);
            for (y, row) in m.iter().enumerate() {
                for (x, dark) in row.iter().enumerate() {
                    if *dark {
                        let p =
                            rect.min + egui::vec2(quiet + x as f32 * cell, quiet + y as f32 * cell);
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(p, egui::vec2(cell + 0.4, cell + 0.4)),
                            0.0,
                            egui::Color32::from_rgb(12, 14, 18),
                        );
                    }
                }
            }
        }
        ui.vertical(|ui| {
            ui.small("Address");
            ui.label(egui::RichText::new(srv.url()).monospace());
            ui.add_space(4.0);
            ui.small("Pairing code (must match on your phone)");
            ui.label(
                egui::RichText::new(srv.code())
                    .monospace()
                    .size(30.0)
                    .strong()
                    .color(egui::Color32::from_rgb(120, 180, 255)),
            );
            ui.small(format!("Paired phones: {}", srv.paired_devices()));
        });
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(port: u16, raw: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    fn post(port: u16, path: &str, token: Option<&str>, body: &str) -> String {
        let auth = token.map_or(String::new(), |t| format!("Authorization: Bearer {t}\r\n"));
        request(
            port,
            &format!(
                "POST {path} HTTP/1.1\r\nHost: x\r\n{auth}Content-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        )
    }

    fn token_of(resp: &str) -> String {
        let body = resp.split("\r\n\r\n").nth(1).unwrap();
        serde_json::from_str::<Value>(body).unwrap()["token"]
            .as_str()
            .unwrap()
            .to_string()
    }

    #[test]
    fn phone_mic_needs_auth_and_the_setting() {
        let srv = RemoteServer::start(38_740).unwrap();
        let port = srv.port;
        let chunk = "\u{0}".repeat(640);
        assert!(post(port, "/api/mic?rate=16000", None, &chunk).contains("401"));
        let ok = post(
            port,
            "/api/pair",
            None,
            &format!(r#"{{"code":"{}"}}"#, srv.code()),
        );
        let tok = token_of(&ok);
        assert!(post(port, "/api/mic?rate=16000", Some(&tok), &chunk).contains("403"));
        let mut s = RemoteSettings {
            allow_mic: true,
            ..RemoteSettings::default()
        };
        srv.set_mic(&s);
        assert!(post(port, "/api/mic?rate=16000", Some(&tok), &chunk).contains("200 OK"));
        assert!(post(port, "/api/mic?rate=99", Some(&tok), &chunk).contains("400"));
        s.allow_mic = false;
        srv.set_mic(&s);
        assert!(post(port, "/api/mic", Some(&tok), &chunk).contains("403"));
    }

    #[test]
    fn pairing_auth_commands_and_state_round_trip() {
        let srv = RemoteServer::start(38_700).unwrap();
        let port = srv.port;
        assert!(request(port, "GET / HTTP/1.1\r\n\r\n").contains("200 OK"));
        assert!(request(port, "GET /api/state HTTP/1.1\r\n\r\n").contains("401"));
        assert!(post(port, "/api/pair", None, r#"{"code":"000000x"}"#).contains("401"));
        let ok = post(
            port,
            "/api/pair",
            None,
            &format!(r#"{{"code":"{}"}}"#, srv.code()),
        );
        assert!(ok.contains("200 OK"));
        let token = token_of(&ok);
        assert_eq!(srv.paired_devices(), 1);

        srv.publish(&json!({"live": true, "viewers": 9}));
        let st = request(
            port,
            &format!("GET /api/state HTTP/1.1\r\nAuthorization: Bearer {token}\r\n\r\n"),
        );
        assert!(st.contains("\"viewers\":9"));

        let r = post(
            port,
            "/api/cmd",
            Some(&token),
            r#"{"cmd":"play","id":"b_ding"}"#,
        );
        assert!(r.contains("\"ok\":true"));
        post(
            port,
            "/api/cmd",
            Some(&token),
            r#"{"cmd":"reply","text":"halo"}"#,
        );
        assert!(post(port, "/api/cmd", Some(&token), r#"{"cmd":"rm -rf"}"#).contains("400"));
        assert!(
            post(
                port,
                "/api/cmd",
                Some(&token),
                r#"{"cmd":"reply","text":"  "}"#
            )
            .contains("400")
        );
        assert!(
            post(
                port,
                "/api/cmd",
                Some("badtoken"),
                r#"{"cmd":"stop_sounds"}"#
            )
            .contains("401")
        );
        let cmds = srv.poll_commands();
        assert_eq!(
            cmds,
            vec![
                RemoteCommand::PlayClip("b_ding".into()),
                RemoteCommand::ReplyChat("halo".into())
            ]
        );
        srv.stop();
    }

    #[test]
    fn wrong_codes_lock_pairing_even_for_the_right_code() {
        let srv = RemoteServer::start(38_740).unwrap();
        for _ in 0..MAX_WRONG_CODES {
            assert!(post(srv.port, "/api/pair", None, r#"{"code":"1"}"#).contains("401"));
        }
        let locked = post(
            srv.port,
            "/api/pair",
            None,
            &format!(r#"{{"code":"{}"}}"#, srv.code()),
        );
        assert!(locked.contains("429"));
        srv.stop();
    }

    #[test]
    fn malformed_and_oversized_requests_never_panic() {
        let srv = RemoteServer::start(38_780).unwrap();
        assert!(request(srv.port, "garbage\r\n\r\n").len() < 400);
        let big = format!(
            "POST /api/pair HTTP/1.1\r\nContent-Length: 99999\r\n\r\n{}",
            "a".repeat(100)
        );
        assert!(request(srv.port, &big).contains("400"));
        let huge = format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(20_000));
        let _ = request(srv.port, &huge);
        assert!(request(srv.port, "GET / HTTP/1.1\r\n\r\n").contains("200 OK"));
        srv.stop();
    }

    #[test]
    fn code_is_six_digits_and_compare_is_exact() {
        for _ in 0..20 {
            let c = random_code();
            assert_eq!(c.len(), 6);
            assert!(c.chars().all(|ch| ch.is_ascii_digit()));
        }
        assert!(ct_eq("123456", "123456"));
        assert!(!ct_eq("123456", "123457"));
        assert!(!ct_eq("123456", "1234567"));
    }

    #[test]
    fn qr_matrix_is_square() {
        let m = qr_matrix("http://192.168.1.5:8765/?c=123456").unwrap();
        assert!(m.len() > 20 && m.iter().all(|r| r.len() == m.len()));
    }
}
