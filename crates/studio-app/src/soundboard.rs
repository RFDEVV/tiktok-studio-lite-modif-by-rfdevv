//! Soundboard: procedurally synthesized effects (no copyrighted audio), imported clips,
//! global keyboard shortcuts and gift-triggered playback.

use eframe::egui;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

const RATE: u32 = 22_050;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipSource {
    Builtin(String),
    File(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip {
    pub id: String,
    pub name: String,
    pub source: ClipSource,
    pub volume: u8,
    /// e.g. "Ctrl+Alt+1"; empty when unassigned.
    pub hotkey: String,
    /// Comma separated gift names that trigger this clip ("rose, tiktok"); empty = never.
    pub gift_names: String,
    pub gift_min_count: u32,
    /// Palette index 0..=5 for the button color.
    pub color: u8,
}

impl Default for Clip {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            source: ClipSource::Builtin("ding".into()),
            volume: 100,
            hotkey: String::new(),
            gift_names: String::new(),
            gift_min_count: 1,
            color: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundboardSettings {
    pub clips: Vec<Clip>,
    pub master_volume: u8,
    pub hotkeys_enabled: bool,
    pub stop_previous: bool,
}

impl Default for SoundboardSettings {
    fn default() -> Self {
        let clips = BUILTINS
            .iter()
            .filter(|(k, _)| DEFAULT_KEYS.contains(k))
            .enumerate()
            .map(|(i, (key, label))| Clip {
                id: format!("b_{key}"),
                name: (*label).to_string(),
                source: ClipSource::Builtin((*key).to_string()),
                color: (i % 6) as u8,
                ..Clip::default()
            })
            .collect();
        Self {
            clips,
            master_volume: 90,
            hotkeys_enabled: true,
            stop_previous: false,
        }
    }
}

pub const DEFAULT_KEYS: [&str; 6] = [
    "airhorn", "rimshot", "laugh", "applause", "trombone", "ding",
];

pub const BUILTINS: [(&str, &str); 18] = [
    ("airhorn", "Airhorn"),
    ("rimshot", "Ba dum tss"),
    ("trombone", "Sad trombone"),
    ("laugh", "Ketawa"),
    ("applause", "Tepuk tangan"),
    ("cheer", "Sorak"),
    ("boing", "Boing"),
    ("ding", "Ding"),
    ("buzzer", "Salah"),
    ("drumroll", "Drum roll"),
    ("whoosh", "Whoosh"),
    ("coin", "Koin"),
    ("crickets", "Jangkrik"),
    ("wow", "Wow"),
    ("siren", "Sirine"),
    ("fail", "Gagal"),
    ("heartbeat", "Detak jantung"),
    ("glass", "Kaca pecah"),
];

pub const PALETTE: [[u8; 3]; 6] = [
    [41, 121, 255],
    [0, 196, 140],
    [255, 160, 20],
    [255, 70, 95],
    [170, 85, 255],
    [255, 70, 175],
];

// ---------------------------------------------------------------- synthesis

struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((self.0 >> 8) as f32 / 8_388_608.0) - 1.0
    }
}

fn env(t: f32, attack: f32, total: f32) -> f32 {
    let a = (t / attack.max(1e-4)).min(1.0);
    let r = ((total - t) / (total * 0.35).max(1e-4)).clamp(0.0, 1.0);
    a * r
}

fn render(secs: f32, mut f: impl FnMut(f32) -> f32) -> Vec<i16> {
    let n = (secs * RATE as f32) as usize;
    (0..n)
        .map(|i| (f(i as f32 / RATE as f32).clamp(-1.0, 1.0) * 26_000.0) as i16)
        .collect()
}

fn tone(freq: f32, t: f32) -> f32 {
    (TAU * freq * t).sin()
}

fn saw(freq: f32, t: f32) -> f32 {
    2.0 * ((freq * t) % 1.0) - 1.0
}

fn glide_phase(f0: f32, f1: f32, dur: f32, t: f32) -> f32 {
    let k = (f1 - f0) / dur;
    TAU * (f0 * t + 0.5 * k * t * t)
}

pub fn synth(key: &str) -> Option<Vec<i16>> {
    let mut rng = Rng(0x1234_5678);
    Some(match key {
        "airhorn" => render(1.1, |t| {
            let e = env(t, 0.02, 1.1);
            e * 0.5 * (saw(466.0, t) + saw(587.0, t) * 0.8 + saw(698.0, t) * 0.6) / 2.0
        }),
        "rimshot" => render(0.9, |t| {
            let hit = |s: f32| {
                let d = (t - s).max(0.0);
                if t < s {
                    0.0
                } else {
                    (-d * 30.0).exp() * (tone(180.0, d) * 0.6)
                }
            };
            let tss = if t > 0.32 {
                (-(t - 0.32) * 6.0).exp() * 0.5
            } else {
                0.0
            };
            hit(0.0) + hit(0.16) + tss * rng.next()
        }),
        "trombone" => {
            let notes = [(311.0, 0.0), (293.0, 0.45), (277.0, 0.9), (261.0, 1.35)];
            render(2.3, |t| {
                let idx = notes.iter().rposition(|(_, s)| t >= *s).unwrap_or(0);
                let (f, s) = notes[idx];
                let local = t - s;
                let f = if idx == 3 { f - local * 18.0 } else { f };
                let vib = 1.0 + 0.015 * tone(6.0, t);
                let e = if idx == 3 {
                    env(local, 0.03, 0.95)
                } else {
                    env(local, 0.03, 0.5).max(0.0)
                };
                e * 0.5 * saw(f * vib, t)
            })
        }
        "laugh" => render(1.5, |t| {
            let burst = (t * 5.5) % 1.0;
            let idx = (t * 5.5).floor();
            let f = 420.0 - idx * 18.0;
            let e = if burst < 0.6 {
                (1.0 - burst / 0.6).powf(0.6)
            } else {
                0.0
            };
            e * (0.5 * saw(f, t) + 0.25 * tone(f * 2.0, t)) * if t < 1.4 { 1.0 } else { 0.0 }
        }),
        "applause" => render(2.6, |t| {
            let clap = (rng.next().abs() > 0.992) as u8 as f32;
            let bed = rng.next() * 0.25;
            (bed + clap * 0.8) * env(t, 0.2, 2.6)
        }),
        "cheer" => render(1.8, |t| {
            let f = 700.0 + 300.0 * tone(3.0, t) + t * 150.0;
            let n = rng.next() * 0.3;
            (n + 0.3 * saw(f, t)) * env(t, 0.15, 1.8)
        }),
        "boing" => render(0.8, |t| {
            let f = 220.0 + 260.0 * tone(9.0, t).abs() * (-t * 3.0).exp();
            (-t * 4.0).exp() * (TAU * f * t).sin() * 0.8
        }),
        "ding" => render(1.4, |t| {
            (-t * 3.2).exp()
                * (0.6 * tone(1318.5, t) + 0.25 * tone(2637.0, t) + 0.1 * tone(3951.0, t))
        }),
        "buzzer" => render(0.8, |t| {
            let sq = if tone(150.0, t) > 0.0 { 1.0 } else { -1.0 };
            0.5 * sq * env(t, 0.01, 0.8)
        }),
        "drumroll" => render(2.2, |t| {
            let rate = 12.0 + t * 8.0;
            let ph = (t * rate) % 1.0;
            ((1.0 - ph).powi(3)) * rng.next() * 0.7 * env(t, 0.05, 2.2)
        }),
        "whoosh" => render(1.0, |t| {
            let e = (TAU * t * 0.5).sin().abs().powf(1.5);
            rng.next() * e * 0.6
        }),
        "coin" => render(0.6, |t| {
            let f = if t < 0.09 { 988.0 } else { 1319.0 };
            let l = if t < 0.09 { t } else { t - 0.09 };
            (-l * 7.0).exp() * 0.6 * (tone(f, t) + 0.3 * tone(f * 2.0, t))
        }),
        "crickets" => render(2.4, |t| {
            let gate = if (t * 6.0) % 1.0 < 0.55 && (t * 40.0) % 1.0 < 0.6 {
                1.0
            } else {
                0.0
            };
            gate * 0.35 * tone(4300.0, t) * env(t, 0.1, 2.4)
        }),
        "wow" => render(0.9, |t| {
            let ph = glide_phase(250.0, 640.0, 0.9, t);
            env(t, 0.05, 0.9) * 0.5 * (ph.sin() + 0.4 * (ph * 2.0).sin())
        }),
        "siren" => render(2.0, |t| {
            let f = 700.0 + 250.0 * tone(1.0, t);
            0.45 * tone(f, t) * env(t, 0.05, 2.0)
        }),
        "fail" => render(1.2, |t| {
            let ph = glide_phase(520.0, 130.0, 1.2, t);
            env(t, 0.02, 1.2) * 0.5 * ph.sin().signum() * 0.7
        }),
        "heartbeat" => render(1.6, |t| {
            let beat = |s: f32| {
                if t < s {
                    0.0
                } else {
                    (-(t - s) * 14.0).exp() * tone(60.0, t - s)
                }
            };
            0.9 * (beat(0.0) + 0.7 * beat(0.22) + beat(0.8) + 0.7 * beat(1.02))
        }),
        "glass" => render(1.2, |t| {
            let ping = (-t * 5.0).exp()
                * (tone(3200.0, t) + 0.6 * tone(4700.0, t) + 0.4 * tone(5900.0, t));
            let shards = if rng.next().abs() > 0.97 {
                rng.next()
            } else {
                0.0
            } * (-t * 3.0).exp();
            0.3 * ping + 0.6 * shards
        }),
        _ => return None,
    })
}

pub fn wav_bytes(samples: &[i16]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + samples.len() * 2);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&RATE.to_le_bytes());
    w.extend_from_slice(&(RATE * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        w.extend_from_slice(&s.to_le_bytes());
    }
    w
}

/// File to play for a clip; built-in effects are rendered to disk once and reused.
pub fn resolve_clip_path(clip: &Clip, cache_dir: &Path) -> Option<PathBuf> {
    match &clip.source {
        ClipSource::File(p) => {
            let p = PathBuf::from(p);
            p.is_file().then_some(p)
        }
        ClipSource::Builtin(key) => {
            let path = cache_dir.join(format!("{key}.wav"));
            if !path.is_file() {
                std::fs::create_dir_all(cache_dir).ok()?;
                std::fs::write(&path, wav_bytes(&synth(key)?)).ok()?;
            }
            Some(path)
        }
    }
}

// ----------------------------------------------------------------- hotkeys

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub vk: u32,
}

fn vk_for_name(name: &str) -> Option<u32> {
    let n = name.to_ascii_uppercase();
    if n.len() == 1 {
        let c = n.as_bytes()[0];
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(u32::from(c));
        }
    }
    let f = n.strip_prefix('F')?.parse::<u32>().ok()?;
    (1..=12).contains(&f).then_some(0x6F + f)
}

pub fn parse_binding(text: &str) -> Option<Binding> {
    let mut b = Binding {
        ctrl: false,
        alt: false,
        shift: false,
        vk: 0,
    };
    for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => b.ctrl = true,
            "alt" => b.alt = true,
            "shift" => b.shift = true,
            _ => {
                if b.vk != 0 {
                    return None;
                }
                b.vk = vk_for_name(part)?;
            }
        }
    }
    // A bare letter would hijack normal typing; require a modifier unless it is an F-key.
    let is_fkey = (0x70..=0x7B).contains(&b.vk);
    (b.vk != 0 && (b.ctrl || b.alt || b.shift || is_fkey)).then_some(b)
}

pub fn key_to_name(key: egui::Key) -> Option<String> {
    let n = key.name();
    (vk_for_name(n).is_some()).then(|| n.to_string())
}

pub fn format_binding(ctrl: bool, alt: bool, shift: bool, key: &str) -> String {
    let mut s = String::new();
    if ctrl {
        s.push_str("Ctrl+");
    }
    if alt {
        s.push_str("Alt+");
    }
    if shift {
        s.push_str("Shift+");
    }
    s.push_str(key);
    s
}

// ----------------------------------------------------------------- runtime

pub struct SoundboardRuntime {
    bindings: Arc<Mutex<Vec<(String, Binding)>>>,
    rx: Receiver<String>,
    cache_dir: PathBuf,
    pub capturing: Option<String>,
    pub selected: Option<usize>,
    pub pick_target: Option<String>,
    synced: std::sync::atomic::AtomicBool,
}

impl SoundboardRuntime {
    pub fn new(userdata: &Path) -> Self {
        let bindings: Arc<Mutex<Vec<(String, Binding)>>> = Arc::default();
        let (tx, rx) = channel();
        spawn_poller(Arc::clone(&bindings), tx);
        Self {
            bindings,
            rx,
            cache_dir: userdata.join("sounds"),
            capturing: None,
            selected: None,
            pick_target: None,
            synced: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Registers the shortcuts once after startup (the settings tab may never be opened).
    pub fn ensure_synced(&self, s: &SoundboardSettings) {
        if !self.synced.load(std::sync::atomic::Ordering::Relaxed) {
            self.sync(s);
        }
    }

    pub fn sync(&self, s: &SoundboardSettings) {
        self.synced
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let list: Vec<_> = if s.hotkeys_enabled {
            s.clips
                .iter()
                .filter_map(|c| parse_binding(&c.hotkey).map(|b| (c.id.clone(), b)))
                .collect()
        } else {
            Vec::new()
        };
        if let Ok(mut g) = self.bindings.lock() {
            *g = list;
        }
    }

    pub fn drain_hotkeys(&self) -> Vec<String> {
        self.rx.try_iter().collect()
    }

    pub fn play(&self, s: &SoundboardSettings, clip_id: &str) {
        let Some(clip) = s.clips.iter().find(|c| c.id == clip_id) else {
            return;
        };
        let Some(path) = resolve_clip_path(clip, &self.cache_dir) else {
            return;
        };
        if s.stop_previous {
            crate::tts::play::stop_all();
        }
        let vol =
            (u32::from(clip.volume.min(100)) * u32::from(s.master_volume.min(100)) / 100) as u8;
        crate::tts::play::play_file_async(path, vol);
    }

    /// Plays clips whose gift condition became true at this step of a combo stack.
    pub fn play_for_gift_step(&self, s: &SoundboardSettings, gift: &str, prev: u64, now: u64) {
        let before = match_gift(&s.clips, gift, prev);
        for id in match_gift(&s.clips, gift, now) {
            if prev == 0 || !before.contains(&id) {
                self.play(s, &id);
            }
        }
    }

    #[allow(dead_code)]
    pub fn play_for_gift(&self, s: &SoundboardSettings, gift: &str, count: u64) {
        for id in match_gift(&s.clips, gift, count) {
            self.play(s, &id);
        }
    }
}

pub fn match_gift(clips: &[Clip], gift: &str, count: u64) -> Vec<String> {
    let g = gift.trim().to_lowercase();
    if g.is_empty() {
        return Vec::new();
    }
    clips
        .iter()
        .filter(|c| {
            count >= u64::from(c.gift_min_count.max(1))
                && c.gift_names
                    .split([',', ';'])
                    .map(|n| n.trim().to_lowercase())
                    .any(|n| !n.is_empty() && (n == "*" || n == g))
        })
        .map(|c| c.id.clone())
        .collect()
}

#[cfg(windows)]
fn spawn_poller(bindings: Arc<Mutex<Vec<(String, Binding)>>>, tx: Sender<String>) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }
    let down = |vk: i32| -> bool {
        // SAFETY: `GetAsyncKeyState` is a pure read-only query taking a plain integer.
        (unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000) != 0
    };
    let _ = std::thread::Builder::new()
        .name("ttl-soundboard-keys".into())
        .spawn(move || {
            let mut held: std::collections::HashSet<String> = std::collections::HashSet::new();
            loop {
                std::thread::sleep(std::time::Duration::from_millis(40));
                let list = match bindings.lock() {
                    Ok(g) if !g.is_empty() => g.clone(),
                    _ => {
                        held.clear();
                        std::thread::sleep(std::time::Duration::from_millis(200));
                        continue;
                    }
                };
                let (ctrl, alt, shift) = (down(0x11), down(0x12), down(0x10));
                for (id, b) in &list {
                    let pressed =
                        down(b.vk as i32) && b.ctrl == ctrl && b.alt == alt && b.shift == shift;
                    if pressed {
                        if held.insert(id.clone()) && tx.send(id.clone()).is_err() {
                            return;
                        }
                    } else {
                        held.remove(id);
                    }
                }
            }
        });
}

#[cfg(not(windows))]
fn spawn_poller(_bindings: Arc<Mutex<Vec<(String, Binding)>>>, _tx: Sender<String>) {}

// ---------------------------------------------------------------------- UI

fn hsv_to_color(h: f32, s: f32, v: f32, a: u8) -> egui::Color32 {
    let c: egui::Color32 = egui::ecolor::Hsva::new(h.fract(), s, v, 1.0).into();
    egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Rounded sound buttons with an animated RGB edge. Returns the clip id that was clicked.
/// The animation only repaints at ~25 fps while this grid is visible.
pub fn sound_grid(
    ui: &mut egui::Ui,
    clips: &[Clip],
    selected: &mut Option<usize>,
    rgb: bool,
) -> Option<String> {
    let mut played = None;
    let t = ui.input(|i| i.time) as f32;
    let w = ui.available_width();
    let cols = ((w / 118.0).floor() as usize).clamp(2, 6);
    let gap = 8.0;
    let btn_w = ((w - (cols as f32 - 1.0) * gap) / cols as f32).floor();
    egui::Grid::new("sb_grid")
        .spacing([gap, gap])
        .show(ui, |ui| {
            for (i, c) in clips.iter().enumerate() {
                let [r, g, b] = PALETTE[usize::from(c.color) % PALETTE.len()];
                let label = if c.hotkey.is_empty() {
                    c.name.clone()
                } else {
                    format!("{}\n{}", c.name, c.hotkey)
                };
                let resp = ui.add_sized(
                    [btn_w, 52.0],
                    egui::Button::new(
                        egui::RichText::new(label)
                            .size(13.0)
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(egui::Color32::from_rgb(
                        (u16::from(r) * 85 / 100) as u8,
                        (u16::from(g) * 85 / 100) as u8,
                        (u16::from(b) * 85 / 100) as u8,
                    ))
                    .stroke(egui::Stroke::NONE)
                    .corner_radius(12),
                );
                let rect = resp.rect;
                // Glossy highlight on the upper half so the keys look lit, not flat.
                let gloss = egui::Rect::from_min_max(
                    rect.min + egui::vec2(3.0, 3.0),
                    egui::pos2(rect.max.x - 3.0, rect.center().y),
                );
                ui.painter().rect_filled(
                    gloss,
                    egui::CornerRadius {
                        nw: 10,
                        ne: 10,
                        sw: 4,
                        se: 4,
                    },
                    egui::Color32::from_white_alpha(34),
                );
                if resp.hovered() {
                    ui.painter()
                        .rect_filled(rect, 12.0, egui::Color32::from_white_alpha(32));
                }
                let hot = resp.hovered() || *selected == Some(i);
                if rgb {
                    // Sweep a hue around the border: four edge segments with offset hues.
                    let base = t * 0.22 + i as f32 * 0.09;
                    let stroke_w = if hot { 2.4_f32 } else { 1.6_f32 };
                    let n = 10;
                    let pts = rounded_outline(rect, 12.0, n);
                    for k in 0..pts.len() - 1 {
                        let hue = base + k as f32 / pts.len() as f32;
                        ui.painter().line_segment(
                            [pts[k], pts[k + 1]],
                            egui::Stroke::new(stroke_w, hsv_to_color(hue, 0.75, 1.0, 255)),
                        );
                    }
                    if hot {
                        ui.painter().rect_stroke(
                            rect.expand(2.0),
                            14.0,
                            egui::Stroke::new(3.0_f32, hsv_to_color(base, 0.7, 1.0, 55)),
                            egui::StrokeKind::Outside,
                        );
                    }
                } else {
                    ui.painter().rect_stroke(
                        rect,
                        12.0,
                        egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(r, g, b)),
                        egui::StrokeKind::Inside,
                    );
                }
                if resp.clicked() {
                    *selected = Some(i);
                    played = Some(c.id.clone());
                }
                if resp.secondary_clicked() {
                    *selected = Some(i);
                }
                if (i + 1) % cols == 0 {
                    ui.end_row();
                }
            }
        });
    if rgb {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(66));
    }
    played
}

/// Points around a rounded rectangle (clockwise from the top-left corner start).
fn rounded_outline(rect: egui::Rect, radius: f32, arc_steps: usize) -> Vec<egui::Pos2> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (egui::pos2(rect.right() - r, rect.top() + r), -90.0f32),
        (egui::pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (egui::pos2(rect.left() + r, rect.bottom() - r), 90.0),
        (egui::pos2(rect.left() + r, rect.top() + r), 180.0),
    ];
    let mut pts = Vec::with_capacity(corners.len() * (arc_steps + 1) + 1);
    for (center, start) in corners {
        for k in 0..=arc_steps {
            let a = (start + 90.0 * k as f32 / arc_steps as f32).to_radians();
            pts.push(center + egui::vec2(a.cos(), a.sin()) * r);
        }
    }
    pts.push(pts[0]);
    pts
}

#[derive(Debug, Default)]
pub struct SoundboardUiOutput {
    pub changed: bool,
    pub play: Option<String>,
    pub stop_all: bool,
    pub import_for: Option<String>,
    pub open_window: bool,
}

fn new_id(clips: &[Clip]) -> String {
    let mut n = clips.len() + 1;
    loop {
        let id = format!("c_{n}");
        if clips.iter().all(|c| c.id != id) {
            return id;
        }
        n += 1;
    }
}

pub fn ui_soundboard_settings(
    ui: &mut egui::Ui,
    s: &mut SoundboardSettings,
    rt: &mut SoundboardRuntime,
) -> SoundboardUiOutput {
    let mut out = SoundboardUiOutput::default();

    // Capture the next key press as a shortcut for the clip being edited.
    if let Some(id) = rt.capturing.clone() {
        let events = ui.input(|i| i.events.clone());
        for ev in events {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = ev
            {
                if key == egui::Key::Escape {
                    rt.capturing = None;
                } else if let Some(name) = key_to_name(key) {
                    let text = format_binding(
                        modifiers.ctrl || modifiers.command,
                        modifiers.alt,
                        modifiers.shift,
                        &name,
                    );
                    if parse_binding(&text).is_some() {
                        if let Some(c) = s.clips.iter_mut().find(|c| c.id == id) {
                            c.hotkey = text;
                            out.changed = true;
                        }
                        rt.capturing = None;
                    }
                }
            }
        }
        ui.ctx().request_repaint();
    }

    ui.horizontal(|ui| {
        out.changed |= ui
            .checkbox(&mut s.hotkeys_enabled, "Keyboard shortcuts")
            .changed();
        out.changed |= ui
            .checkbox(&mut s.stop_previous, "New sound cuts the old one")
            .changed();
        if ui.button("Stop all").clicked() {
            out.stop_all = true;
        }
        if ui.button("Pin / unpin floating window").clicked() {
            out.open_window = true;
        }
    });
    out.changed |= crate::ui_kit::slider(ui, "Master volume", &mut s.master_volume, 0..=100);
    ui.add_space(4.0);

    egui::ScrollArea::vertical()
        .id_salt("soundboard_grid")
        .max_height(190.0)
        .show(ui, |ui| {
            if let Some(id) = sound_grid(ui, &s.clips, &mut rt.selected, true) {
                out.play = Some(id);
            }
        });

    ui.horizontal(|ui| {
        if ui.button("Add sound file").clicked() {
            let id = new_id(&s.clips);
            s.clips.push(Clip {
                id: id.clone(),
                name: "New sound".into(),
                source: ClipSource::File(String::new()),
                color: (s.clips.len() % 6) as u8,
                ..Clip::default()
            });
            rt.selected = Some(s.clips.len() - 1);
            out.import_for = Some(id);
            out.changed = true;
        }
        egui::ComboBox::from_id_salt("sb_add_builtin")
            .selected_text("Add built-in sound")
            .show_ui(ui, |ui| {
                for (key, label) in BUILTINS {
                    if ui.selectable_label(false, label).clicked() {
                        let id = new_id(&s.clips);
                        s.clips.push(Clip {
                            id,
                            name: label.to_string(),
                            source: ClipSource::Builtin(key.to_string()),
                            color: (s.clips.len() % 6) as u8,
                            ..Clip::default()
                        });
                        out.changed = true;
                    }
                }
            });
        if ui.button("Reset to defaults").clicked() {
            *s = SoundboardSettings::default();
            rt.selected = None;
            out.changed = true;
        }
    });
    ui.separator();

    if let Some(i) = rt.selected.filter(|i| *i < s.clips.len()) {
        let mut remove = false;
        {
            let c = &mut s.clips[i];
            ui.label(egui::RichText::new("Selected sound").strong());
            ui.horizontal(|ui| {
                ui.label("Name");
                out.changed |= ui.text_edit_singleline(&mut c.name).changed();
            });
            out.changed |= crate::ui_kit::slider(ui, "Volume", &mut c.volume, 0..=100);
            ui.horizontal(|ui| {
                ui.label("Shortcut");
                let capturing = rt.capturing.as_deref() == Some(c.id.as_str());
                let label = if capturing {
                    "Press keys... (Esc cancels)".to_string()
                } else if c.hotkey.is_empty() {
                    "Not set".into()
                } else {
                    c.hotkey.clone()
                };
                if ui.button(label).clicked() {
                    rt.capturing = if capturing { None } else { Some(c.id.clone()) };
                }
                if ui.button("Clear").clicked() {
                    c.hotkey.clear();
                    out.changed = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label("Play on gift");
                out.changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut c.gift_names)
                            .hint_text("Rose, Finger Heart  (* = any gift)")
                            .desired_width(230.0),
                    )
                    .changed();
                out.changed |= ui
                    .add(
                        egui::DragValue::new(&mut c.gift_min_count)
                            .range(1..=9999)
                            .prefix("min x"),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Color");
                for (ci, [r, g, b]) in PALETTE.iter().enumerate() {
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
                    ui.painter()
                        .rect_filled(rect, 4.0, egui::Color32::from_rgb(*r, *g, *b));
                    if usize::from(c.color) == ci {
                        ui.painter().rect_stroke(
                            rect.expand(2.0),
                            5.0,
                            egui::Stroke::new(1.5_f32, egui::Color32::WHITE),
                            egui::StrokeKind::Outside,
                        );
                    }
                    if resp.clicked() {
                        c.color = ci as u8;
                        out.changed = true;
                    }
                }
            });
            if let ClipSource::File(p) = &c.source {
                ui.horizontal(|ui| {
                    ui.small(if p.is_empty() {
                        "No file chosen"
                    } else {
                        p.as_str()
                    });
                    if ui.button("Choose file").clicked() {
                        out.import_for = Some(c.id.clone());
                    }
                });
            }
            if ui.button("Delete this sound").clicked() {
                remove = true;
            }
        }
        if remove {
            s.clips.remove(i);
            rt.selected = None;
            out.changed = true;
        }
    } else {
        ui.small("Click a button to play it. Right click selects it for editing.");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_sound_renders_valid_wav() {
        for (key, _) in BUILTINS {
            let s = synth(key).unwrap_or_else(|| panic!("missing synth {key}"));
            assert!(s.len() > 4000, "{key} too short");
            assert!(s.iter().any(|v| v.abs() > 500), "{key} is silent");
            let w = wav_bytes(&s);
            assert_eq!(&w[0..4], b"RIFF");
            assert_eq!(&w[8..12], b"WAVE");
            assert_eq!(w.len(), 44 + s.len() * 2);
        }
        assert!(synth("nope").is_none());
    }

    #[test]
    fn synthesis_is_deterministic() {
        assert_eq!(synth("applause"), synth("applause"));
    }

    #[test]
    fn bindings_parse_and_require_modifiers_for_plain_keys() {
        let b = parse_binding("Ctrl+Alt+1").unwrap();
        assert!(b.ctrl && b.alt && !b.shift);
        assert_eq!(b.vk, u32::from(b'1'));
        assert_eq!(parse_binding("F5").unwrap().vk, 0x74);
        assert!(parse_binding("A").is_none());
        assert!(parse_binding("Ctrl+").is_none());
        assert!(parse_binding("Ctrl+A+B").is_none());
        assert!(parse_binding("").is_none());
        assert_eq!(format_binding(true, false, true, "K"), "Ctrl+Shift+K");
        assert!(parse_binding(&format_binding(true, true, false, "F12")).is_some());
    }

    #[test]
    fn gift_matching_is_case_insensitive_and_honours_min_count() {
        let mut clips = SoundboardSettings::default().clips;
        clips[0].gift_names = "Rose, Finger Heart".into();
        clips[1].gift_names = "*".into();
        clips[1].gift_min_count = 5;
        assert_eq!(match_gift(&clips, "rose", 1), vec![clips[0].id.clone()]);
        assert_eq!(match_gift(&clips, "Finger heart", 1).len(), 1);
        assert_eq!(match_gift(&clips, "Galaxy", 5), vec![clips[1].id.clone()]);
        assert!(match_gift(&clips, "Galaxy", 1).is_empty());
        assert!(match_gift(&clips, "", 9).is_empty());
    }

    #[test]
    fn builtin_clip_is_written_once_and_reused() {
        let dir = std::env::temp_dir().join(format!("ttl_sb_{}", std::process::id()));
        let clip = SoundboardSettings::default().clips[5].clone();
        let p = resolve_clip_path(&clip, &dir).unwrap();
        assert!(p.is_file());
        let first = std::fs::metadata(&p).unwrap().modified().unwrap();
        assert_eq!(resolve_clip_path(&clip, &dir).unwrap(), p);
        assert_eq!(std::fs::metadata(&p).unwrap().modified().unwrap(), first);
        let missing = Clip {
            source: ClipSource::File("/nonexistent.mp3".into()),
            ..Clip::default()
        };
        assert!(resolve_clip_path(&missing, &dir).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_round_trip_with_missing_fields() {
        let s = SoundboardSettings::default();
        let j = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<SoundboardSettings>(&j).unwrap(), s);
        let partial: SoundboardSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(partial.clips.len(), DEFAULT_KEYS.len());
    }
}
