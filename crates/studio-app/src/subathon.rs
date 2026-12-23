//! Subathon / live countdown: a timer that can end the LIVE when it reaches zero, and that
//! viewers extend with gifts (e.g. 1 Rose = +60 s), follows and shares.

use crate::obs_model::{GiftDelta, LiveFeedKind};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeRule {
    pub id: String,
    pub enabled: bool,
    /// Gift name; "*" matches any gift.
    pub gift: String,
    /// Seconds added for each single gift of this kind.
    pub secs_each: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubathonSettings {
    pub enabled: bool,
    pub start_minutes: u32,
    pub end_live_at_zero: bool,
    /// Start the clock automatically when the LIVE starts.
    pub auto_start: bool,
    /// The clock never grows past this (0 = no cap).
    pub max_total_minutes: u32,
    pub follow_secs: u32,
    pub share_secs: u32,
    pub rules: Vec<TimeRule>,
    /// Extra seconds per diamond for gifts that match no rule (0 = off).
    pub secs_per_diamond: f32,
    pub window_open: bool,
    pub text_color: [u8; 3],
    pub text_size: u8,
    pub transparent: bool,
    pub show_label: bool,
}

impl Default for SubathonSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            start_minutes: 60,
            end_live_at_zero: true,
            auto_start: true,
            max_total_minutes: 0,
            follow_secs: 0,
            share_secs: 0,
            rules: vec![TimeRule {
                id: "r1".into(),
                enabled: true,
                gift: "Rose".into(),
                secs_each: 60,
            }],
            secs_per_diamond: 0.0,
            window_open: false,
            text_color: [255, 255, 255],
            text_size: 56,
            transparent: true,
            show_label: true,
        }
    }
}

pub fn format_hms(total_secs: u64) -> String {
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[derive(Debug, Default)]
pub struct SubathonRuntime {
    remaining_ms: i64,
    running: bool,
    last_tick: Option<Instant>,
    pub added_secs: u64,
    pub expired: bool,
    /// Latest time-adding events, newest last, for the on-screen "+60s" flashes.
    pub recent: std::collections::VecDeque<(Instant, String)>,
}

impl SubathonRuntime {
    pub fn remaining_secs(&self) -> u64 {
        (self.remaining_ms.max(0) as u64).div_ceil(1000)
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn start(&mut self, s: &SubathonSettings, now: Instant) {
        if self.remaining_ms <= 0 {
            self.remaining_ms = i64::from(s.start_minutes.max(1)) * 60_000;
            self.added_secs = 0;
        }
        self.expired = false;
        self.running = true;
        self.last_tick = Some(now);
    }

    pub fn pause(&mut self, now: Instant) {
        self.tick(now);
        self.running = false;
        self.last_tick = None;
    }

    pub fn reset(&mut self, s: &SubathonSettings) {
        self.remaining_ms = i64::from(s.start_minutes.max(1)) * 60_000;
        self.running = false;
        self.last_tick = None;
        self.added_secs = 0;
        self.expired = false;
        self.recent.clear();
    }

    pub fn add_secs(&mut self, s: &SubathonSettings, secs: i64, label: &str, now: Instant) {
        let cap = if s.max_total_minutes > 0 {
            i64::from(s.max_total_minutes) * 60_000
        } else {
            i64::MAX
        };
        let before = self.remaining_ms;
        self.remaining_ms = (self.remaining_ms + secs * 1000).clamp(0, cap);
        let applied = (self.remaining_ms - before) / 1000;
        if applied > 0 {
            self.added_secs += applied as u64;
            self.recent
                .push_back((now, format!("+{} {label}", format_hms(applied as u64))));
            while self.recent.len() > 4 {
                self.recent.pop_front();
            }
        }
    }

    /// Advances the clock. Returns true exactly once, when the countdown hits zero.
    pub fn tick(&mut self, now: Instant) -> bool {
        self.recent
            .retain(|(t, _)| now.duration_since(*t) < Duration::from_secs(4));
        if !self.running {
            return false;
        }
        let last = self.last_tick.replace(now).unwrap_or(now);
        self.remaining_ms -= now.duration_since(last).as_millis() as i64;
        if self.remaining_ms <= 0 {
            self.remaining_ms = 0;
            self.running = false;
            self.expired = true;
            return true;
        }
        false
    }

    /// Seconds a follow or share is worth.
    pub fn worth_event(s: &SubathonSettings, kind: LiveFeedKind) -> Option<(i64, String)> {
        match kind {
            LiveFeedKind::Follow if s.follow_secs > 0 => {
                Some((i64::from(s.follow_secs), "follow".into()))
            }
            LiveFeedKind::Share if s.share_secs > 0 => {
                Some((i64::from(s.share_secs), "share".into()))
            }
            _ => None,
        }
    }

    /// Seconds one gift step is worth: per-gift rules first, then the per-diamond fallback.
    pub fn worth_gift(s: &SubathonSettings, d: &GiftDelta) -> Option<(i64, String)> {
        let g = d.item.gift_name.trim();
        let rule = s.rules.iter().find(|r| {
            r.enabled
                && r.secs_each > 0
                && (r.gift.trim() == "*" || r.gift.trim().eq_ignore_ascii_case(g))
        });
        if let Some(r) = rule {
            let secs = i64::from(r.secs_each).saturating_mul(d.delta_count as i64);
            return (secs > 0).then(|| (secs, g.to_string()));
        }
        if s.secs_per_diamond > 0.0 && d.delta_diamonds > 0 {
            let secs = (d.delta_diamonds as f32 * s.secs_per_diamond) as i64;
            return (secs > 0).then(|| (secs, g.to_string()));
        }
        None
    }

    /// Feeds one gift step in. Only counts while the clock runs.
    pub fn handle_gift(&mut self, s: &SubathonSettings, d: &GiftDelta, now: Instant) {
        if !s.enabled || !self.running {
            return;
        }
        if let Some((secs, label)) = Self::worth_gift(s, d) {
            self.add_secs(s, secs, &label, now);
        }
    }

    pub fn handle_event(&mut self, s: &SubathonSettings, kind: LiveFeedKind, now: Instant) {
        if !s.enabled || !self.running {
            return;
        }
        if let Some((secs, label)) = Self::worth_event(s, kind) {
            self.add_secs(s, secs, &label, now);
        }
    }
}

pub fn ui_subathon(
    ui: &mut egui::Ui,
    s: &mut SubathonSettings,
    rt: &SubathonRuntime,
) -> SubathonUiOut {
    let mut out = SubathonUiOut::default();
    out.changed |= ui
        .checkbox(&mut s.enabled, "Enable subathon timer")
        .changed();
    ui.group(|ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(format_hms(rt.remaining_secs()))
                    .size(30.0)
                    .strong(),
            );
            ui.add_space(8.0);
            if rt.is_running() {
                if ui.button("Pause").clicked() {
                    out.pause = true;
                }
            } else if ui.button("Start").clicked() {
                out.start = true;
            }
            if ui.button("Reset").clicked() {
                out.reset = true;
            }
            if ui.button("+1 min").clicked() {
                out.add_secs = Some(60);
            }
            if ui.button("-1 min").clicked() {
                out.add_secs = Some(-60);
            }
        });
        ui.small(format!(
            "Added by viewers so far: {}",
            format_hms(rt.added_secs)
        ));
    });

    ui.add_space(6.0);
    ui.group(|ui| {
        ui.strong("Timer");
        egui::Grid::new("subathon_timer_grid")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label("Start (minutes)");
                out.changed |= ui
                    .add(
                        egui::DragValue::new(&mut s.start_minutes)
                            .range(1..=720)
                            .suffix(" min"),
                    )
                    .changed();
                ui.end_row();

                ui.label("Cap (minutes, 0=none)");
                out.changed |= ui
                    .add(
                        egui::DragValue::new(&mut s.max_total_minutes)
                            .range(0..=1440)
                            .suffix(" min"),
                    )
                    .changed();
                ui.end_row();

                ui.label("New follower (s)");
                out.changed |= ui
                    .add(
                        egui::DragValue::new(&mut s.follow_secs)
                            .range(0..=3600)
                            .suffix(" s"),
                    )
                    .changed();
                ui.end_row();

                ui.label("Share (s)");
                out.changed |= ui
                    .add(
                        egui::DragValue::new(&mut s.share_secs)
                            .range(0..=3600)
                            .suffix(" s"),
                    )
                    .changed();
                ui.end_row();
            });
        ui.add_space(4.0);
        out.changed |= ui
            .checkbox(&mut s.auto_start, "Start the timer when the LIVE starts")
            .changed();
        out.changed |= ui
            .checkbox(
                &mut s.end_live_at_zero,
                "End the LIVE when the timer reaches zero",
            )
            .changed();
    });

    ui.add_space(6.0);
    ui.group(|ui| {
        ui.strong("Gifts that add time");
        ui.add_space(4.0);
        let mut remove = None;
        egui::Grid::new("subathon_rules_grid")
            .num_columns(5)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                ui.label("On");
                ui.label("Gift / *");
                ui.label("Seconds");
                ui.label("");
                ui.label("");
                ui.end_row();

                for (i, r) in s.rules.iter_mut().enumerate() {
                    out.changed |= ui.checkbox(&mut r.enabled, "").changed();
                    out.changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut r.gift)
                                .hint_text("Rose or *")
                                .desired_width(140.0),
                        )
                        .changed();
                    out.changed |= ui
                        .add(
                            egui::DragValue::new(&mut r.secs_each)
                                .range(1..=86_400)
                                .suffix(" s"),
                        )
                        .changed();
                    ui.label("each");
                    if ui.button("Delete").clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
        if let Some(i) = remove {
            s.rules.remove(i);
            out.changed = true;
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Add gift rule").clicked() && s.rules.len() < 40 {
                s.rules.push(TimeRule {
                    id: format!("r{}", s.rules.len() + 1),
                    enabled: true,
                    gift: String::new(),
                    secs_each: 30,
                });
                out.changed = true;
            }
            ui.add_space(8.0);
            ui.label("Other gifts:");
            out.changed |= ui
                .add(
                    egui::DragValue::new(&mut s.secs_per_diamond)
                        .range(0.0..=60.0)
                        .speed(0.05)
                        .suffix(" s/diamond")
                        .max_decimals(2),
                )
                .changed();
        });
    });

    ui.add_space(6.0);
    ui.group(|ui| {
        ui.strong("Studio source");
        ui.small("Timer is a normal scene source. Move/resize/style like Text source.");
        ui.add_space(4.0);
        egui::Grid::new("subathon_source_grid")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label("Text color");
                out.changed |= ui.color_edit_button_srgb(&mut s.text_color).changed();
                ui.end_row();
                ui.label("Text size");
                out.changed |= ui
                    .add(
                        egui::DragValue::new(&mut s.text_size)
                            .range(16..=200)
                            .suffix(" px"),
                    )
                    .changed();
                ui.end_row();
            });
        if ui.button("Add timer source to current scene").clicked() {
            out.add_source = true;
        }
    });

    ui.add_space(6.0);
    ui.collapsing("Floating window (optional, appears on your screen)", |ui| {
        out.changed |= ui
            .checkbox(&mut s.transparent, "Transparent background")
            .changed();
        out.changed |= ui
            .checkbox(&mut s.show_label, "Show +time flashes")
            .changed();
        let label = if s.window_open {
            "Close countdown window"
        } else {
            "Open countdown window"
        };
        if ui.button(label).clicked() {
            s.window_open = !s.window_open;
            out.changed = true;
        }
    });
    out
}

#[derive(Debug, Default)]
pub struct SubathonUiOut {
    pub changed: bool,
    pub start: bool,
    pub pause: bool,
    pub reset: bool,
    pub add_source: bool,
    pub add_secs: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obs_model::LiveFeedItem;

    fn gift(name: &str, count: u64, diamonds: u64) -> GiftDelta {
        GiftDelta {
            delta_count: count,
            delta_diamonds: diamonds,
            item: item(name, count, diamonds),
        }
    }

    fn item(name: &str, count: u64, diamonds: u64) -> LiveFeedItem {
        LiveFeedItem {
            id: "1".into(),
            kind: LiveFeedKind::Gift,
            user_id: "u".into(),
            username: "u".into(),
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

    #[test]
    fn formats_time() {
        assert_eq!(format_hms(59), "00:59");
        assert_eq!(format_hms(3725), "01:02:05");
    }

    #[test]
    fn counts_down_and_expires_once() {
        let s = SubathonSettings {
            start_minutes: 1,
            ..SubathonSettings::default()
        };
        let mut rt = SubathonRuntime::default();
        let t0 = Instant::now();
        rt.start(&s, t0);
        assert_eq!(rt.remaining_secs(), 60);
        assert!(!rt.tick(t0 + Duration::from_secs(30)));
        assert_eq!(rt.remaining_secs(), 30);
        assert!(rt.tick(t0 + Duration::from_secs(61)));
        assert!(!rt.tick(t0 + Duration::from_secs(70)));
        assert_eq!(rt.remaining_secs(), 0);
        assert!(rt.expired);
    }

    #[test]
    fn rose_adds_sixty_seconds_each_and_respects_cap() {
        let mut s = SubathonSettings {
            enabled: true,
            start_minutes: 1,
            max_total_minutes: 2,
            ..SubathonSettings::default()
        };
        let mut rt = SubathonRuntime::default();
        let t0 = Instant::now();
        rt.start(&s, t0);
        rt.handle_gift(&s, &gift("rose", 1, 1), t0);
        assert_eq!(rt.remaining_secs(), 120);
        rt.handle_gift(&s, &gift("Rose", 5, 5), t0);
        assert_eq!(rt.remaining_secs(), 120, "capped at 2 minutes");
        s.max_total_minutes = 0;
        rt.handle_gift(&s, &gift("Rose", 2, 2), t0);
        assert_eq!(rt.remaining_secs(), 240);
        rt.handle_gift(&s, &gift("Lion", 1, 100), t0);
        assert_eq!(rt.remaining_secs(), 240, "unlisted gift adds nothing");
        s.secs_per_diamond = 0.5;
        rt.handle_gift(&s, &gift("Lion", 1, 100), t0);
        assert_eq!(rt.remaining_secs(), 290);
    }

    #[test]
    fn paused_clock_ignores_gifts_and_time() {
        let s = SubathonSettings {
            enabled: true,
            ..SubathonSettings::default()
        };
        let mut rt = SubathonRuntime::default();
        let t0 = Instant::now();
        rt.start(&s, t0);
        rt.pause(t0 + Duration::from_secs(10));
        let left = rt.remaining_secs();
        rt.handle_gift(&s, &gift("Rose", 1, 1), t0);
        assert!(!rt.tick(t0 + Duration::from_secs(500)));
        assert_eq!(rt.remaining_secs(), left);
    }
}
