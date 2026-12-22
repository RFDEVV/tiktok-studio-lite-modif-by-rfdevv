//! Gift actions: when a viewer sends a matching gift, press a key, play a soundboard clip,
//! open a file (video, image, anything the OS can open) or show the gifter full screen.

use crate::obs_model::{GiftDelta, LiveFeedItem};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionKind {
    /// Taps (or holds for `hold_ms`) a keyboard key, e.g. "W" or "F5" or "Space".
    PressKey {
        key: String,
        hold_ms: u32,
    },
    PlayClip {
        clip_id: String,
    },
    /// Opens a video / image / program with the default Windows handler.
    OpenFile {
        path: String,
    },
    /// Shows the gifter's profile picture and name over the whole screen.
    Spotlight {
        secs: u8,
        clip_id: String,
    },
}

impl ActionKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::PressKey { .. } => "Press key",
            Self::PlayClip { .. } => "Play sound",
            Self::OpenFile { .. } => "Open file / video",
            Self::Spotlight { .. } => "Show gifter full screen",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftAction {
    pub id: String,
    pub enabled: bool,
    /// Gift name ("Rose"); empty or "*" matches any gift.
    pub gift: String,
    /// Minimum count in a combo, and minimum coin value of the whole event.
    pub min_count: u32,
    pub min_diamonds: u64,
    pub kind: ActionKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GiftActionSettings {
    pub enabled: bool,
    pub actions: Vec<GiftAction>,
}

pub fn matches(a: &GiftAction, item: &LiveFeedItem) -> bool {
    if !a.enabled {
        return false;
    }
    let g = a.gift.trim();
    let gift_ok = g.is_empty() || g == "*" || g.eq_ignore_ascii_case(item.gift_name.trim());
    gift_ok && item.count >= u64::from(a.min_count.max(1)) && item.diamonds >= a.min_diamonds
}

/// Virtual-key code for a key name (letters, digits, F1-F12 and a few specials).
pub fn parse_key(name: &str) -> Option<u32> {
    let n = name.trim().to_ascii_uppercase();
    match n.as_str() {
        "SPACE" => return Some(0x20),
        "ENTER" | "RETURN" => return Some(0x0D),
        "ESC" | "ESCAPE" => return Some(0x1B),
        "TAB" => return Some(0x09),
        "LEFT" => return Some(0x25),
        "UP" => return Some(0x26),
        "RIGHT" => return Some(0x27),
        "DOWN" => return Some(0x28),
        _ => {}
    }
    if n.len() == 1 {
        let c = n.as_bytes()[0];
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(u32::from(c));
        }
    }
    let f = n.strip_prefix('F')?.parse::<u32>().ok()?;
    (1..=12).contains(&f).then_some(0x6F + f)
}

#[cfg(windows)]
pub fn send_key(vk: u32, hold_ms: u32) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
    }
    let hold = hold_ms.min(10_000);
    let _ = std::thread::Builder::new()
        .name("ttl-gift-key".into())
        .spawn(move || {
            // SAFETY: plain integer arguments; `keybd_event` only injects a key event.
            unsafe { keybd_event(vk as u8, 0, 0, 0) };
            std::thread::sleep(Duration::from_millis(u64::from(hold.max(40))));
            // SAFETY: same as above (KEYEVENTF_KEYUP = 2).
            unsafe { keybd_event(vk as u8, 0, 2, 0) };
        });
}

#[cfg(not(windows))]
pub fn send_key(_vk: u32, _hold_ms: u32) {}

pub fn open_file(path: &str) {
    let p = path.trim();
    if p.is_empty() {
        return;
    }
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("cmd");
        studio_core::hide_console_window(&mut cmd);
        let _ = cmd.args(["/C", "start", "", p]).spawn();
    }
    #[cfg(not(windows))]
    let _ = p;
}

/// Currently shown full-screen gifter card.
#[derive(Debug, Clone)]
pub struct SpotlightCard {
    pub name: String,
    pub gift: String,
    pub count: u64,
    pub avatar_url: String,
    pub gift_icon_url: String,
    pub started: Instant,
    pub secs: u8,
}

#[derive(Debug, Default)]
pub struct GiftActionRuntime {
    pub queue: std::collections::VecDeque<SpotlightCard>,
    pub current: Option<SpotlightCard>,
}

pub enum Fired {
    Clip(String),
}

impl GiftActionRuntime {
    /// Runs every matching action for one gift step. An action fires once per combo stack,
    /// at the step where the stack first reaches its minimum count. Returns sound clips the
    /// caller must play.
    pub fn handle(&mut self, s: &GiftActionSettings, d: &GiftDelta, now: Instant) -> Vec<Fired> {
        let mut out = Vec::new();
        let item = &d.item;
        if !s.enabled || item.kind != crate::obs_model::LiveFeedKind::Gift {
            return out;
        }
        let prev = item.count.saturating_sub(d.delta_count);
        for a in s.actions.iter().filter(|a| matches(a, item)) {
            if prev >= u64::from(a.min_count.max(1)) {
                continue;
            }
            match &a.kind {
                ActionKind::PressKey { key, hold_ms } => {
                    if let Some(vk) = parse_key(key) {
                        send_key(vk, *hold_ms);
                    }
                }
                ActionKind::PlayClip { clip_id } => out.push(Fired::Clip(clip_id.clone())),
                ActionKind::OpenFile { path } => open_file(path),
                ActionKind::Spotlight { secs, clip_id } => {
                    if self.queue.len() < 8 {
                        self.queue.push_back(SpotlightCard {
                            name: item.username.clone(),
                            gift: item.gift_name.clone(),
                            count: item.count,
                            avatar_url: item.avatar_url.clone(),
                            gift_icon_url: item.gift_icon_url.clone(),
                            started: now,
                            secs: (*secs).clamp(1, 60),
                        });
                    }
                    if !clip_id.is_empty() {
                        out.push(Fired::Clip(clip_id.clone()));
                    }
                }
            }
        }
        out
    }

    /// Advances the spotlight queue; returns true while a card is (or will be) visible.
    pub fn tick(&mut self, now: Instant) -> bool {
        if let Some(c) = &self.current
            && now.duration_since(c.started) >= Duration::from_secs(u64::from(c.secs))
        {
            self.current = None;
        }
        if self.current.is_none()
            && let Some(mut next) = self.queue.pop_front()
        {
            next.started = now;
            self.current = Some(next);
        }
        self.current.is_some()
    }
}

pub fn new_id(n: usize) -> String {
    format!(
        "ga{}_{}",
        n,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    )
}

/// Settings editor. `clips` are (id, name) pairs of the soundboard.
pub fn ui_gift_actions(
    ui: &mut egui::Ui,
    s: &mut GiftActionSettings,
    clips: &[(String, String)],
) -> bool {
    let mut ch = ui.checkbox(&mut s.enabled, "Enable gift actions").changed();
    ui.small("Example: 1 Rose opens a video, 5 coins presses W, a big gift shows the gifter full screen.");
    let mut remove = None;
    for (i, a) in s.actions.iter_mut().enumerate() {
        ui.separator();
        ui.horizontal(|ui| {
            ch |= ui.checkbox(&mut a.enabled, "").changed();
            ui.label("Gift");
            ch |= ui
                .add(
                    egui::TextEdit::singleline(&mut a.gift)
                        .hint_text("Rose  (empty = any)")
                        .desired_width(120.0),
                )
                .changed();
            ui.label("min x");
            ch |= ui
                .add(egui::DragValue::new(&mut a.min_count).range(1..=9999))
                .changed();
            ui.label("min coins");
            ch |= ui
                .add(egui::DragValue::new(&mut a.min_diamonds).range(0..=1_000_000))
                .changed();
            if ui.button("Delete").clicked() {
                remove = Some(i);
            }
        });
        ui.horizontal(|ui| {
            ui.label("Action");
            egui::ComboBox::from_id_salt(("ga_kind", i))
                .selected_text(a.kind.label())
                .show_ui(ui, |ui| {
                    let opts = [
                        ActionKind::PressKey {
                            key: "W".into(),
                            hold_ms: 150,
                        },
                        ActionKind::PlayClip {
                            clip_id: clips.first().map(|c| c.0.clone()).unwrap_or_default(),
                        },
                        ActionKind::OpenFile {
                            path: String::new(),
                        },
                        ActionKind::Spotlight {
                            secs: 5,
                            clip_id: String::new(),
                        },
                    ];
                    for o in opts {
                        let same = std::mem::discriminant(&o) == std::mem::discriminant(&a.kind);
                        if ui.selectable_label(same, o.label()).clicked() && !same {
                            a.kind = o;
                            ch = true;
                        }
                    }
                });
            match &mut a.kind {
                ActionKind::PressKey { key, hold_ms } => {
                    ch |= ui
                        .add(
                            egui::TextEdit::singleline(key)
                                .desired_width(60.0)
                                .hint_text("W"),
                        )
                        .changed();
                    ui.label("hold ms");
                    ch |= ui
                        .add(egui::DragValue::new(hold_ms).range(40..=10_000))
                        .changed();
                    if parse_key(key).is_none() {
                        ui.colored_label(egui::Color32::from_rgb(255, 120, 100), "unknown key");
                    }
                }
                ActionKind::PlayClip { clip_id } => {
                    clip_combo(ui, ("ga_clip", i), clip_id, clips, &mut ch);
                }
                ActionKind::OpenFile { path } => {
                    ch |= ui
                        .add(
                            egui::TextEdit::singleline(path)
                                .desired_width(260.0)
                                .hint_text("C:\\videos\\error.mp4"),
                        )
                        .changed();
                }
                ActionKind::Spotlight { secs, clip_id } => {
                    ui.label("seconds");
                    ch |= ui.add(egui::DragValue::new(secs).range(1..=60)).changed();
                    ui.label("sound");
                    clip_combo(ui, ("ga_sp", i), clip_id, clips, &mut ch);
                }
            }
        });
    }
    if let Some(i) = remove {
        s.actions.remove(i);
        ch = true;
    }
    ui.add_space(6.0);
    if ui.button("Add action").clicked() && s.actions.len() < 50 {
        s.actions.push(GiftAction {
            id: new_id(s.actions.len()),
            enabled: true,
            gift: "Rose".into(),
            min_count: 1,
            min_diamonds: 0,
            kind: ActionKind::Spotlight {
                secs: 5,
                clip_id: String::new(),
            },
        });
        ch = true;
    }
    ch
}

fn clip_combo(
    ui: &mut egui::Ui,
    salt: (&str, usize),
    cur: &mut String,
    clips: &[(String, String)],
    ch: &mut bool,
) {
    let shown = clips
        .iter()
        .find(|c| &c.0 == cur)
        .map_or("(none)", |c| c.1.as_str())
        .to_string();
    egui::ComboBox::from_id_salt(salt)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            if ui.selectable_label(cur.is_empty(), "(none)").clicked() {
                cur.clear();
                *ch = true;
            }
            for (id, name) in clips {
                if ui.selectable_label(cur == id, name).clicked() {
                    *cur = id.clone();
                    *ch = true;
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obs_model::LiveFeedKind;

    fn gift(name: &str, count: u64, diamonds: u64) -> LiveFeedItem {
        LiveFeedItem {
            id: "1".into(),
            kind: LiveFeedKind::Gift,
            user_id: "u".into(),
            username: "budi".into(),
            display_id: String::new(),
            text: String::new(),
            gift_id: String::new(),
            gift_name: name.into(),
            gift_icon_url: String::new(),
            group_id: String::new(),
            count,
            diamonds,
            repeat_end: false,
            avatar_url: String::new(),
            avatar_fallback_urls: Vec::new(),
            is_follower: false,
            badge_level: 0,
            fan_tier: String::new(),
        }
    }

    fn step(name: &str, total: u64, delta: u64) -> GiftDelta {
        GiftDelta {
            item: gift(name, total, total),
            delta_count: delta,
            delta_diamonds: delta,
        }
    }

    fn action(gift: &str, kind: ActionKind) -> GiftAction {
        GiftAction {
            id: "a".into(),
            enabled: true,
            gift: gift.into(),
            min_count: 1,
            min_diamonds: 0,
            kind,
        }
    }

    #[test]
    fn key_names_parse() {
        assert_eq!(parse_key("w"), Some(0x57));
        assert_eq!(parse_key("F5"), Some(0x74));
        assert_eq!(parse_key("space"), Some(0x20));
        assert_eq!(parse_key("nonsense"), None);
    }

    #[test]
    fn matching_respects_name_count_and_coins() {
        let mut a = action(
            "rose",
            ActionKind::OpenFile {
                path: String::new(),
            },
        );
        assert!(matches(&a, &gift("Rose", 1, 1)));
        assert!(!matches(&a, &gift("Lion", 1, 1)));
        a.min_diamonds = 5;
        assert!(!matches(&a, &gift("Rose", 1, 1)));
        assert!(matches(&a, &gift("Rose", 5, 5)));
        a.gift = "*".into();
        assert!(matches(&a, &gift("Lion", 1, 99)));
        a.enabled = false;
        assert!(!matches(&a, &gift("Lion", 1, 99)));
    }

    #[test]
    fn spotlight_queues_plays_in_order_and_expires() {
        let s = GiftActionSettings {
            enabled: true,
            actions: vec![action(
                "*",
                ActionKind::Spotlight {
                    secs: 2,
                    clip_id: "c1".into(),
                },
            )],
        };
        let mut rt = GiftActionRuntime::default();
        let t0 = Instant::now();
        let fired = rt.handle(&s, &step("Rose", 1, 1), t0);
        assert!(matches!(fired.as_slice(), [Fired::Clip(c)] if c == "c1"));
        assert!(rt.tick(t0));
        assert!(rt.tick(t0 + Duration::from_secs(1)));
        assert!(!rt.tick(t0 + Duration::from_secs(3)));
    }

    #[test]
    fn a_combo_stack_fires_once_when_it_reaches_the_minimum() {
        let mut a = action(
            "Rose",
            ActionKind::PlayClip {
                clip_id: "c".into(),
            },
        );
        a.min_count = 5;
        let s = GiftActionSettings {
            enabled: true,
            actions: vec![a],
        };
        let mut rt = GiftActionRuntime::default();
        let t0 = Instant::now();
        let mut fired = 0;
        for total in 1..=8_u64 {
            fired += rt.handle(&s, &step("Rose", total, 1), t0).len();
        }
        assert_eq!(fired, 1);
        // A jump straight past the threshold (3 -> 7) still fires exactly once.
        let mut rt = GiftActionRuntime::default();
        assert_eq!(rt.handle(&s, &step("Rose", 3, 3), t0).len(), 0);
        assert_eq!(rt.handle(&s, &step("Rose", 7, 4), t0).len(), 1);
        assert_eq!(rt.handle(&s, &step("Rose", 9, 2), t0).len(), 0);
    }
}
