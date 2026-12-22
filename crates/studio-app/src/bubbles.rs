//! Comment bubble overlay: viewer comments, commands, gifts, follows and shares pop up at
//! random spots inside a resizable transparent window and fade away. Pure placement and
//! lifetime logic lives here (unit tested); drawing is a small egui painter routine.

use crate::obs_model::{LiveFeedItem, LiveFeedKind};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BubbleSettings {
    pub show_chat: bool,
    pub commands_only: bool,
    pub show_gifts: bool,
    pub show_follows: bool,
    pub show_shares: bool,
    pub show_joins: bool,
    /// Most bubbles visible at once (older ones fade out early).
    pub max_visible: u8,
    pub lifetime_secs: u8,
    pub font_size: u8,
    pub avatars: bool,
    pub background_alpha: u8,
}

impl Default for BubbleSettings {
    fn default() -> Self {
        Self {
            show_chat: true,
            commands_only: false,
            show_gifts: true,
            show_follows: true,
            show_shares: true,
            show_joins: false,
            max_visible: 6,
            lifetime_secs: 8,
            font_size: 16,
            avatars: true,
            background_alpha: 215,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Bubble {
    pub kind: LiveFeedKind,
    pub name: String,
    pub text: String,
    pub avatar_url: String,
    pub gift_icon_url: String,
    pub count: u64,
    pub born: Instant,
    /// Top-left as a fraction (0..1) of the free space of the box.
    pub pos: (f32, f32),
    pub size_hint: (f32, f32),
}

#[derive(Debug, Default)]
pub struct BubbleLayer {
    pub bubbles: Vec<Bubble>,
    seed: u32,
}

impl BubbleLayer {
    fn rand(&mut self) -> f32 {
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / 16_777_216.0
    }

    pub fn wants(item: &LiveFeedItem, s: &BubbleSettings) -> bool {
        match item.kind {
            LiveFeedKind::Chat => {
                s.show_chat
                    && (!s.commands_only
                        || item.text.trim_start().starts_with('!')
                        || item.text.trim_start().starts_with('/'))
            }
            LiveFeedKind::Gift => s.show_gifts,
            LiveFeedKind::Follow => s.show_follows,
            LiveFeedKind::Share => s.show_shares,
            LiveFeedKind::Join => s.show_joins,
            _ => false,
        }
    }

    pub fn push(
        &mut self,
        item: &LiveFeedItem,
        s: &BubbleSettings,
        box_size: egui::Vec2,
        now: Instant,
    ) {
        if !Self::wants(item, s) {
            return;
        }
        let text = match item.kind {
            LiveFeedKind::Gift => format!("{} x{}", item.gift_name, item.count.max(1)),
            LiveFeedKind::Follow => "followed".to_string(),
            LiveFeedKind::Share => "shared the LIVE".to_string(),
            LiveFeedKind::Join => "joined".to_string(),
            _ => item.text.chars().take(140).collect(),
        };
        // Gift combos update the bubble that is already on screen instead of stacking.
        if item.kind == LiveFeedKind::Gift
            && let Some(b) = self.bubbles.iter_mut().rev().find(|b| {
                b.kind == LiveFeedKind::Gift
                    && b.name == item.username
                    && b.text.starts_with(&item.gift_name)
            })
        {
            b.text = text;
            b.count = item.count;
            b.born = now;
            return;
        }
        let fs = f32::from(s.font_size);
        let max_w = (box_size.x * 0.7).max(120.0);
        let chars = (text.chars().count() + item.username.chars().count()) as f32;
        let w = (chars * fs * 0.52 + fs * 4.5).clamp(fs * 7.0, max_w);
        let lines = ((chars * fs * 0.52) / (max_w - fs * 4.0)).ceil().max(1.0);
        let h = fs * 2.0 + lines * fs * 1.25;
        let pos = self.pick_position((w, h), box_size, now, s);
        self.bubbles.push(Bubble {
            kind: item.kind,
            name: item.username.clone(),
            text,
            avatar_url: item.avatar_url.clone(),
            gift_icon_url: item.gift_icon_url.clone(),
            count: item.count,
            born: now,
            pos,
            size_hint: (w, h),
        });
        let cap = usize::from(s.max_visible.clamp(1, 20));
        while self.bubbles.len() > cap {
            self.bubbles.remove(0);
        }
    }

    /// Of a few random candidates, picks the spot overlapping existing bubbles the least.
    fn pick_position(
        &mut self,
        size: (f32, f32),
        box_size: egui::Vec2,
        now: Instant,
        s: &BubbleSettings,
    ) -> (f32, f32) {
        let free_x = (box_size.x - size.0).max(1.0);
        let free_y = (box_size.y - size.1).max(1.0);
        let life = f32::from(s.lifetime_secs.max(1));
        let mut best = (0.0, 0.0);
        let mut best_score = f32::MAX;
        for _ in 0..10 {
            let cand = (self.rand(), self.rand());
            let r = egui::Rect::from_min_size(
                egui::pos2(cand.0 * free_x, cand.1 * free_y),
                egui::vec2(size.0, size.1),
            );
            let mut score = 0.0;
            for b in &self.bubbles {
                let age = now.duration_since(b.born).as_secs_f32();
                if age > life {
                    continue;
                }
                let o = egui::Rect::from_min_size(
                    egui::pos2(
                        b.pos.0 * (box_size.x - b.size_hint.0).max(1.0),
                        b.pos.1 * (box_size.y - b.size_hint.1).max(1.0),
                    ),
                    egui::vec2(b.size_hint.0, b.size_hint.1),
                );
                let i = r.intersect(o);
                if i.is_positive() {
                    score += i.width() * i.height();
                }
            }
            if score < best_score {
                best_score = score;
                best = cand;
                if score == 0.0 {
                    break;
                }
            }
        }
        best
    }

    /// Drops expired bubbles. Returns true while anything is still visible.
    pub fn tick(&mut self, now: Instant, s: &BubbleSettings) -> bool {
        let life = Duration::from_secs(u64::from(s.lifetime_secs.max(1)));
        self.bubbles.retain(|b| now.duration_since(b.born) < life);
        !self.bubbles.is_empty()
    }
}

/// 0..1 opacity: quick fade in, long hold, gentle fade out.
pub fn bubble_alpha(age: f32, life: f32) -> f32 {
    let fade_in = (age / 0.18).clamp(0.0, 1.0);
    let fade_out = ((life - age) / 0.6).clamp(0.0, 1.0);
    fade_in.min(fade_out)
}

fn name_color(name: &str) -> egui::Color32 {
    let h = name
        .bytes()
        .fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(u32::from(b)));
    let c: egui::Color32 = egui::ecolor::Hsva::new((h % 360) as f32 / 360.0, 0.55, 1.0, 1.0).into();
    c
}

pub struct BubbleTextures<'a> {
    pub avatar: Option<&'a egui::TextureHandle>,
    pub gift: Option<&'a egui::TextureHandle>,
}

pub fn paint_bubble(
    ui: &egui::Ui,
    area: egui::Rect,
    b: &Bubble,
    s: &BubbleSettings,
    tex: &BubbleTextures<'_>,
    now: Instant,
) {
    let life = f32::from(s.lifetime_secs.max(1));
    let age = now.duration_since(b.born).as_secs_f32();
    let alpha = bubble_alpha(age, life);
    if alpha <= 0.01 {
        return;
    }
    let fs = f32::from(s.font_size);
    let max_w = (area.width() * 0.7).max(120.0);
    let pop = 0.92 + 0.08 * (age / 0.18).clamp(0.0, 1.0);
    let a = |v: u8| (f32::from(v) * alpha) as u8;
    let painter = ui.painter_at(area);

    let avatar_d = if s.avatars { fs * 2.1 } else { 0.0 };
    let pad = fs * 0.7;
    let name_font = egui::FontId::proportional(fs * 0.82);
    let text_font = egui::FontId::proportional(fs);
    let text_w = max_w - pad * 2.0 - avatar_d - if avatar_d > 0.0 { pad } else { 0.0 };
    let name_g = painter.layout_no_wrap(
        b.name.clone(),
        name_font,
        name_color(&b.name).gamma_multiply(alpha),
    );
    let text_g = painter.layout(
        b.text.clone(),
        text_font,
        egui::Color32::from_white_alpha(a(255)),
        text_w.max(40.0),
    );
    let gift_d = if b.kind == LiveFeedKind::Gift {
        fs * 2.4
    } else {
        0.0
    };
    let content_w = name_g.size().x.max(text_g.size().x);
    let w = (pad * 2.0
        + avatar_d
        + if avatar_d > 0.0 { pad } else { 0.0 }
        + content_w
        + if gift_d > 0.0 { gift_d + pad } else { 0.0 })
    .min(max_w);
    let h = (pad * 2.0 + name_g.size().y + text_g.size().y).max(avatar_d + pad * 2.0);
    let free = egui::vec2((area.width() - w).max(0.0), (area.height() - h).max(0.0));
    let min = area.min + egui::vec2(b.pos.0 * free.x, b.pos.1 * free.y);
    let rect = egui::Rect::from_center_size(
        egui::Rect::from_min_size(min, egui::vec2(w, h)).center(),
        egui::vec2(w, h) * pop,
    );

    painter.rect_filled(
        rect.translate(egui::vec2(0.0, 2.0)),
        fs * 0.9,
        egui::Color32::from_black_alpha(a(70)),
    );
    painter.rect_filled(
        rect,
        fs * 0.9,
        egui::Color32::from_rgba_unmultiplied(16, 20, 30, a(s.background_alpha)),
    );
    painter.rect_stroke(
        rect,
        fs * 0.9,
        egui::Stroke::new(1.0_f32, egui::Color32::from_white_alpha(a(38))),
        egui::StrokeKind::Inside,
    );

    let mut x = rect.left() + pad;
    if avatar_d > 0.0 {
        let c = egui::pos2(x + avatar_d / 2.0, rect.top() + pad + avatar_d / 2.0);
        if let Some(t) = tex.avatar {
            // Circle avatar: texture drawn into a rounded mesh would need extra work, so
            // the image is clipped by a square with fully rounded corners using a mask ring.
            let r = egui::Rect::from_center_size(c, egui::vec2(avatar_d, avatar_d));
            egui::Image::new((t.id(), r.size()))
                .corner_radius(avatar_d / 2.0)
                .tint(egui::Color32::from_white_alpha(a(255)))
                .paint_at(ui, r);
        } else {
            painter.circle_filled(
                c,
                avatar_d / 2.0,
                name_color(&b.name).gamma_multiply(0.55 * alpha),
            );
            let initial = b
                .name
                .chars()
                .next()
                .unwrap_or('?')
                .to_uppercase()
                .to_string();
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                initial,
                egui::FontId::proportional(fs),
                egui::Color32::from_white_alpha(a(255)),
            );
        }
        x += avatar_d + pad;
    }
    painter.galley(
        egui::pos2(x, rect.top() + pad),
        name_g.clone(),
        egui::Color32::WHITE,
    );
    painter.galley(
        egui::pos2(x, rect.top() + pad + name_g.size().y),
        text_g,
        egui::Color32::WHITE,
    );
    if gift_d > 0.0
        && let Some(t) = tex.gift
    {
        let r = egui::Rect::from_center_size(
            egui::pos2(rect.right() - pad - gift_d / 2.0, rect.center().y),
            egui::vec2(gift_d, gift_d),
        );
        egui::Image::new((t.id(), r.size()))
            .tint(egui::Color32::from_white_alpha(a(255)))
            .paint_at(ui, r);
    }
}

pub fn ui_bubble_settings(ui: &mut egui::Ui, s: &mut BubbleSettings) -> bool {
    let mut ch = false;
    ui.small("Comments pop up as bubbles at random spots inside the overlay window. Resize the window to set the area.");
    ch |= ui.checkbox(&mut s.show_chat, "Comments").changed();
    ui.add_enabled_ui(s.show_chat, |ui| {
        ch |= ui
            .checkbox(&mut s.commands_only, "Only commands (start with ! or /)")
            .changed();
    });
    ch |= ui
        .checkbox(&mut s.show_gifts, "Gifts (with combo count)")
        .changed();
    ch |= ui.checkbox(&mut s.show_follows, "Follows").changed();
    ch |= ui.checkbox(&mut s.show_shares, "Shares").changed();
    ch |= ui.checkbox(&mut s.show_joins, "Joins").changed();
    ch |= ui.checkbox(&mut s.avatars, "Profile pictures").changed();
    ch |= ui
        .add(egui::Slider::new(&mut s.max_visible, 1..=20).text("Max bubbles"))
        .changed();
    ch |= ui
        .add(egui::Slider::new(&mut s.lifetime_secs, 2..=30).text("Seconds on screen"))
        .changed();
    ch |= ui
        .add(egui::Slider::new(&mut s.font_size, 11..=40).text("Text size"))
        .changed();
    ch |= ui
        .add(egui::Slider::new(&mut s.background_alpha, 0..=255).text("Bubble opacity"))
        .changed();
    ch
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: LiveFeedKind, name: &str, text: &str) -> LiveFeedItem {
        LiveFeedItem {
            id: "1".into(),
            kind,
            user_id: name.into(),
            username: name.into(),
            display_id: String::new(),
            text: text.into(),
            gift_id: String::new(),
            gift_name: "Rose".into(),
            gift_icon_url: String::new(),
            group_id: String::new(),
            count: 2,
            diamonds: 1,
            repeat_end: false,
            avatar_url: String::new(),
            avatar_fallback_urls: Vec::new(),
            is_follower: false,
            badge_level: 0,
            fan_tier: String::new(),
        }
    }

    #[test]
    fn filters_by_kind_and_commands() {
        let mut s = BubbleSettings::default();
        assert!(BubbleLayer::wants(&item(LiveFeedKind::Chat, "a", "hi"), &s));
        assert!(!BubbleLayer::wants(&item(LiveFeedKind::Join, "a", ""), &s));
        s.commands_only = true;
        assert!(!BubbleLayer::wants(
            &item(LiveFeedKind::Chat, "a", "hi"),
            &s
        ));
        assert!(BubbleLayer::wants(
            &item(LiveFeedKind::Chat, "a", " !lagu"),
            &s
        ));
        s.show_gifts = false;
        assert!(!BubbleLayer::wants(&item(LiveFeedKind::Gift, "a", ""), &s));
    }

    #[test]
    fn bubbles_stay_inside_box_and_respect_the_cap() {
        let s = BubbleSettings {
            max_visible: 4,
            ..BubbleSettings::default()
        };
        let mut layer = BubbleLayer::default();
        let now = Instant::now();
        for i in 0..30 {
            layer.push(
                &item(
                    LiveFeedKind::Chat,
                    &format!("user{i}"),
                    "halo semuanya apa kabar",
                ),
                &s,
                egui::vec2(400.0, 300.0),
                now,
            );
        }
        assert_eq!(layer.bubbles.len(), 4);
        assert!(
            layer
                .bubbles
                .iter()
                .all(|b| (0.0..=1.0).contains(&b.pos.0) && (0.0..=1.0).contains(&b.pos.1))
        );
    }

    #[test]
    fn gift_combo_updates_existing_bubble() {
        let s = BubbleSettings::default();
        let mut layer = BubbleLayer::default();
        let now = Instant::now();
        let mut g = item(LiveFeedKind::Gift, "budi", "");
        layer.push(&g, &s, egui::vec2(400.0, 300.0), now);
        g.count = 9;
        layer.push(
            &g,
            &s,
            egui::vec2(400.0, 300.0),
            now + Duration::from_secs(1),
        );
        assert_eq!(layer.bubbles.len(), 1);
        assert_eq!(layer.bubbles[0].text, "Rose x9");
    }

    #[test]
    fn expired_bubbles_are_removed_and_alpha_fades() {
        let s = BubbleSettings {
            lifetime_secs: 3,
            ..BubbleSettings::default()
        };
        let mut layer = BubbleLayer::default();
        let t0 = Instant::now();
        layer.push(
            &item(LiveFeedKind::Chat, "a", "x"),
            &s,
            egui::vec2(300.0, 200.0),
            t0,
        );
        assert!(layer.tick(t0 + Duration::from_secs(1), &s));
        assert!(!layer.tick(t0 + Duration::from_secs(4), &s));
        assert_eq!(bubble_alpha(0.0, 3.0), 0.0);
        assert_eq!(bubble_alpha(1.5, 3.0), 1.0);
        assert!(bubble_alpha(2.9, 3.0) < 0.2);
    }

    #[test]
    fn placement_avoids_overlap_when_space_allows() {
        let s = BubbleSettings::default();
        let mut layer = BubbleLayer::default();
        let now = Instant::now();
        layer.push(
            &item(LiveFeedKind::Chat, "a", "halo"),
            &s,
            egui::vec2(900.0, 700.0),
            now,
        );
        layer.push(
            &item(LiveFeedKind::Chat, "b", "halo juga"),
            &s,
            egui::vec2(900.0, 700.0),
            now,
        );
        let (a, b) = (&layer.bubbles[0], &layer.bubbles[1]);
        let r = |x: &Bubble| {
            egui::Rect::from_min_size(
                egui::pos2(
                    x.pos.0 * (900.0 - x.size_hint.0),
                    x.pos.1 * (700.0 - x.size_hint.1),
                ),
                egui::vec2(x.size_hint.0, x.size_hint.1),
            )
        };
        assert!(!r(a).intersects(r(b)));
    }
}
