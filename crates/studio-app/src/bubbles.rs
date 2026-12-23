//! Comment bubble overlay: viewer comments, commands, gifts, follows and shares pop up at
//! random spots inside a resizable transparent window and fade away. Pure placement and
//! lifetime logic lives here (unit tested); drawing is a small egui painter routine.
//! Bubbles are glass: no backdrop, only a faint tint, so they float over the host's screen.
//! Double-click pins, drag moves, a single click pops the bubble into particles.

use crate::obs_model::{AccentBar, LiveFeedItem, LiveFeedKind, LiveFeedStyle};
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
    /// Live Feed style CSS. Empty means the built-in glass look.
    pub css: String,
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
            background_alpha: 0,
            css: String::new(),
        }
    }
}

/// How long the particle burst of a dismissed bubble lasts.
const BURST_SECS: f32 = 0.7;
/// A single click waits this long so a double click can still pin instead of dismiss.
const CLICK_WAIT: Duration = Duration::from_millis(280);

#[derive(Debug, Clone)]
pub struct Bubble {
    pub id: u64,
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
    /// Set once the host dragged the bubble: top-left in pixels relative to the box.
    pub abs: Option<egui::Pos2>,
    pub pinned: bool,
    /// Set when dismissed; the bubble bursts into particles and is then dropped.
    pub dying: Option<Instant>,
    pub click_pending: Option<Instant>,
}

/// Resolved look of a bubble (from the glass default or from Live Feed CSS).
#[derive(Debug, Clone, PartialEq)]
pub struct BubbleStyle {
    pub bg: [u8; 4],
    pub gradient: Option<[[u8; 4]; 2]>,
    pub text: [u8; 4],
    pub username: Option<[u8; 4]>,
    pub radius: f32,
    pub border: Option<([u8; 4], f32)>,
    pub shadow: bool,
    pub accent: Option<[u8; 4]>,
    pub accent_bar: AccentBar,
    pub avatar_round: bool,
    pub avatar: bool,
    pub glass: bool,
}

impl Default for BubbleStyle {
    fn default() -> Self {
        Self {
            bg: [0, 0, 0, 0],
            gradient: None,
            text: [255, 255, 255, 255],
            username: None,
            radius: 16.0,
            border: None,
            shadow: false,
            accent: None,
            accent_bar: AccentBar::None,
            avatar_round: true,
            avatar: true,
            glass: false,
        }
    }
}

impl BubbleStyle {
    /// Compiles Live Feed CSS (same dialect as the feed's Custom CSS editor).
    pub fn from_css(css: &str) -> Result<Self, &'static str> {
        if css.trim().is_empty() {
            return Ok(Self::default());
        }
        let st = LiveFeedStyle::compile(css, false)?;
        let c = &st.card;
        let radius = f32::from(c.corner_radius.iter().copied().max().unwrap_or(0));
        let border = c
            .inner_border
            .filter(|_| c.border_width > 0.0)
            .map(|col| (col, c.border_width.clamp(0.5, 6.0)));
        let accent = c.chat.frame_outer;
        Ok(Self {
            bg: c.card_bg,
            gradient: c.gradient,
            text: c.message_color.unwrap_or(c.card_text),
            username: st.username.or(c.username_color),
            radius: if radius <= 0.0 {
                14.0
            } else {
                radius.min(40.0)
            },
            border,
            shadow: c.shadow != crate::obs_model::FeedShadow::None,
            accent: Some([accent[0], accent[1], accent[2], 255]),
            accent_bar: c.accent_bar,
            avatar_round: !matches!(
                c.avatar_shape,
                crate::obs_model::AvatarShape::Square | crate::obs_model::AvatarShape::Rounded
            ),
            avatar: st.avatar_size > 0.0
                && !matches!(c.avatar_shape, crate::obs_model::AvatarShape::None),
            glass: c.card_bg[3] < 235,
        })
    }
}

#[derive(Debug, Default)]
pub struct BubbleLayer {
    pub bubbles: Vec<Bubble>,
    seed: u32,
    next_id: u64,
    style_css: Option<String>,
    style: BubbleStyle,
    style_err: Option<&'static str>,
}

impl BubbleLayer {
    fn rand(&mut self) -> f32 {
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / 16_777_216.0
    }

    /// Compiled style for the CSS in the settings, recompiled only when the text changed.
    pub fn style(&mut self, css: &str) -> BubbleStyle {
        if self.style_css.as_deref() != Some(css) {
            match BubbleStyle::from_css(css) {
                Ok(s) => {
                    self.style = s;
                    self.style_err = None;
                }
                Err(e) => {
                    self.style = BubbleStyle::default();
                    self.style_err = Some(e);
                }
            }
            self.style_css = Some(css.to_string());
        }
        self.style.clone()
    }

    pub fn style_error(&self) -> Option<&'static str> {
        self.style_err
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
                    && b.dying.is_none()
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
        self.next_id += 1;
        self.bubbles.push(Bubble {
            id: self.next_id,
            kind: item.kind,
            name: item.username.clone(),
            text,
            avatar_url: item.avatar_url.clone(),
            gift_icon_url: item.gift_icon_url.clone(),
            count: item.count,
            born: now,
            pos,
            size_hint: (w, h),
            abs: None,
            pinned: false,
            dying: None,
            click_pending: None,
        });
        // Over the cap the oldest loose bubble goes first; pinned ones stay.
        let cap = usize::from(s.max_visible.clamp(1, 20));
        while self.bubbles.iter().filter(|b| !b.pinned).count() > cap {
            if let Some(i) = self.bubbles.iter().position(|b| !b.pinned) {
                self.bubbles.remove(i);
            } else {
                break;
            }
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
                if age > life && !b.pinned {
                    continue;
                }
                let o = match b.abs {
                    Some(p) => {
                        egui::Rect::from_min_size(p, egui::vec2(b.size_hint.0, b.size_hint.1))
                    }
                    None => egui::Rect::from_min_size(
                        egui::pos2(
                            b.pos.0 * (box_size.x - b.size_hint.0).max(1.0),
                            b.pos.1 * (box_size.y - b.size_hint.1).max(1.0),
                        ),
                        egui::vec2(b.size_hint.0, b.size_hint.1),
                    ),
                };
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

    /// Drops expired bubbles (pinned ones never expire) and finished bursts. Returns true
    /// while anything is still visible.
    pub fn tick(&mut self, now: Instant, s: &BubbleSettings) -> bool {
        let life = Duration::from_secs(u64::from(s.lifetime_secs.max(1)));
        self.bubbles.retain(|b| match b.dying {
            Some(t) => now.duration_since(t).as_secs_f32() < BURST_SECS,
            None => b.pinned || now.duration_since(b.born) < life,
        });
        !self.bubbles.is_empty()
    }

    /// Anything animating fast enough to want ~60 fps.
    pub fn animating(&self, now: Instant) -> bool {
        self.bubbles
            .iter()
            .any(|b| b.dying.is_some() || now.duration_since(b.born).as_secs_f32() < 0.3)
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

/// Measured bubble, ready to hit-test and paint.
pub struct BubbleLayout {
    /// Unscaled rectangle in screen coordinates (use it for clicks and drags).
    pub rect: egui::Rect,
    name_g: std::sync::Arc<egui::Galley>,
    text_g: std::sync::Arc<egui::Galley>,
    avatar_d: f32,
    gift_d: f32,
    pad: f32,
    fs: f32,
}

fn rgba(c: [u8; 4], mul: f32) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], (f32::from(c[3]) * mul) as u8)
}

pub fn layout_bubble(
    ui: &egui::Ui,
    area: egui::Rect,
    b: &Bubble,
    s: &BubbleSettings,
    st: &BubbleStyle,
) -> BubbleLayout {
    let fs = f32::from(s.font_size);
    let max_w = (area.width() * 0.7).max(120.0);
    let avatar_d = if s.avatars && st.avatar {
        fs * 2.1
    } else {
        0.0
    };
    let pad = fs * 0.75;
    let painter = ui.painter_at(area);
    let text_w = max_w - pad * 2.0 - avatar_d - if avatar_d > 0.0 { pad } else { 0.0 };
    let uc = st
        .username
        .map_or_else(|| name_color(&b.name), |c| rgba(c, 1.0));
    let name_g = painter.layout_no_wrap(b.name.clone(), egui::FontId::proportional(fs * 0.82), uc);
    let text_g = painter.layout(
        b.text.clone(),
        egui::FontId::proportional(fs),
        rgba(st.text, 1.0),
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
    let min = match b.abs {
        Some(p) => area.min + p.to_vec2(),
        None => {
            let free = egui::vec2((area.width() - w).max(0.0), (area.height() - h).max(0.0));
            area.min + egui::vec2(b.pos.0 * free.x, b.pos.1 * free.y)
        }
    };
    // Keep it inside the box even after a resize.
    let max_min = egui::pos2(
        (area.right() - w).max(area.left()),
        (area.bottom() - h).max(area.top()),
    );
    let min = min.clamp(area.min, max_min);
    BubbleLayout {
        rect: egui::Rect::from_min_size(min, egui::vec2(w, h)),
        name_g,
        text_g,
        avatar_d,
        gift_d,
        pad,
        fs,
    }
}

/// Deterministic 0..1 value from a bubble id and a salt (no RNG state needed).
fn hash01(id: u64, salt: u32) -> f32 {
    let mut x = id
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(u64::from(salt).wrapping_mul(0xBF58_476D_1CE4_E5B9));
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    ((x >> 11) as f32) / ((1u64 << 53) as f32)
}

fn paint_particles(
    painter: &egui::Painter,
    rect: egui::Rect,
    b: &Bubble,
    t: f32,
    tint: egui::Color32,
) {
    let k = (t / BURST_SECS).clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - k) * (1.0 - k);
    let fade = (1.0 - k).powf(1.4);
    for i in 0..30u32 {
        let ox = rect.left() + rect.width() * hash01(b.id, i * 5);
        let oy = rect.top() + rect.height() * hash01(b.id, i * 5 + 1);
        let ang = hash01(b.id, i * 5 + 2) * std::f32::consts::TAU;
        let speed = 26.0 + 90.0 * hash01(b.id, i * 5 + 3);
        let size = 1.4 + 2.6 * hash01(b.id, i * 5 + 4);
        let pos = egui::pos2(
            ox + ang.cos() * speed * ease,
            oy + ang.sin() * speed * ease + 46.0 * k * k,
        );
        let col = if i % 3 == 0 {
            egui::Color32::WHITE
        } else {
            tint
        };
        painter.circle_filled(pos, size * (1.0 - 0.6 * k), col.gamma_multiply(fade));
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_bubble(
    ui: &egui::Ui,
    area: egui::Rect,
    b: &Bubble,
    lay: &BubbleLayout,
    s: &BubbleSettings,
    st: &BubbleStyle,
    tex: &BubbleTextures<'_>,
    now: Instant,
) {
    let life = f32::from(s.lifetime_secs.max(1));
    let age = now.duration_since(b.born).as_secs_f32();
    let painter = ui.painter_at(area.expand(120.0).intersect(ui.max_rect().expand(120.0)));
    let tint = name_color(&b.name);
    let alpha = if let Some(t) = b.dying {
        let d = now.duration_since(t).as_secs_f32();
        paint_particles(&painter, lay.rect, b, d, tint);
        (1.0 - d / 0.16).clamp(0.0, 1.0)
    } else if b.pinned {
        (age / 0.18).clamp(0.0, 1.0)
    } else {
        bubble_alpha(age, life)
    };
    if alpha <= 0.01 {
        return;
    }
    let pop_t = (age / 0.22).clamp(0.0, 1.0);
    // Overshooting ease-out so new bubbles "pop" in.
    let pop =
        0.86 + 0.14 * (1.0 + 1.7 * (pop_t - 1.0).powi(3) + 0.7 * (pop_t - 1.0).powi(2)).min(1.08);
    let burst = b.dying.map_or(1.0, |t| {
        1.0 + 0.12 * now.duration_since(t).as_secs_f32().min(0.16) / 0.16
    });
    let rect = egui::Rect::from_center_size(lay.rect.center(), lay.rect.size() * pop * burst);
    let fs = lay.fs;
    let pad = lay.pad;
    let cr = st.radius.min(rect.height() / 2.0);
    // Box opacity 0 (or empty/default CSS) = fully transparent box (text/avatar only).
    let box_a = if s.css.trim().is_empty() || s.background_alpha == 0 {
        0.0
    } else {
        alpha * (f32::from(s.background_alpha) / 255.0)
    };

    if st.shadow && box_a > 0.01 {
        for (grow, a) in [(9.0_f32, 10u8), (5.0, 16), (2.0, 24)] {
            painter.rect_filled(
                rect.expand(grow).translate(egui::vec2(0.0, 3.0)),
                cr + grow,
                egui::Color32::from_black_alpha((f32::from(a) * box_a) as u8),
            );
        }
    }
    if box_a > 0.0 {
        painter.rect_filled(rect, cr, rgba(st.bg, box_a));
    }
    if let Some([top, bot]) = st.gradient {
        if box_a > 0.0 {
            // Two-tone: bottom colour as the base, top colour over the upper half.
            painter.rect_filled(rect, cr, rgba(bot, box_a));
            let upper =
                egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.center().y));
            painter.rect_filled(
                upper,
                egui::CornerRadius {
                    nw: cr as u8,
                    ne: cr as u8,
                    sw: 0,
                    se: 0,
                },
                rgba(top, box_a * 0.85),
            );
        }
    }
    if st.glass && box_a > 0.0 {
        // Specular sheen on the upper half, like iOS liquid glass.
        let sheen = egui::Rect::from_min_max(
            rect.min + egui::vec2(1.5, 1.5),
            egui::pos2(rect.right() - 1.5, rect.top() + rect.height() * 0.48),
        );
        painter.rect_filled(
            sheen,
            egui::CornerRadius {
                nw: (cr - 1.0).max(0.0) as u8,
                ne: (cr - 1.0).max(0.0) as u8,
                sw: (cr * 0.6) as u8,
                se: (cr * 0.6) as u8,
            },
            egui::Color32::from_white_alpha((34.0 * box_a) as u8),
        );
        // Bright rim on top, soft one below.
        painter.line_segment(
            [
                egui::pos2(rect.left() + cr * 0.8, rect.top() + 1.0),
                egui::pos2(rect.right() - cr * 0.8, rect.top() + 1.0),
            ],
            egui::Stroke::new(
                1.0_f32,
                egui::Color32::from_white_alpha((110.0 * box_a) as u8),
            ),
        );
    }
    if let Some((col, w)) = st.border.filter(|_| box_a > 0.0) {
        painter.rect_stroke(
            rect,
            cr,
            egui::Stroke::new(w, rgba(col, box_a)),
            egui::StrokeKind::Inside,
        );
    }
    if let (Some(acc), bar) = (st.accent, st.accent_bar) {
        if box_a > 0.0 {
            let t = 3.0;
            let r = match bar {
                AccentBar::Left => Some(egui::Rect::from_min_size(
                    rect.min + egui::vec2(0.0, cr * 0.5),
                    egui::vec2(t, rect.height() - cr),
                )),
                AccentBar::Top => Some(egui::Rect::from_min_size(
                    rect.min + egui::vec2(cr * 0.5, 0.0),
                    egui::vec2(rect.width() - cr, t),
                )),
                AccentBar::Bottom => Some(egui::Rect::from_min_size(
                    egui::pos2(rect.left() + cr * 0.5, rect.bottom() - t),
                    egui::vec2(rect.width() - cr, t),
                )),
                AccentBar::None => None,
            };
            if let Some(r) = r {
                painter.rect_filled(r, 1.5, rgba(acc, box_a));
            }
        }
    }

    let mut x = rect.left() + pad;
    let ad = lay.avatar_d;
    if ad > 0.0 {
        let c = egui::pos2(x + ad / 2.0, rect.center().y);
        if let Some(t) = tex.avatar {
            let r = egui::Rect::from_center_size(c, egui::vec2(ad, ad));
            egui::Image::new((t.id(), r.size()))
                .corner_radius(if st.avatar_round { ad / 2.0 } else { ad * 0.2 })
                .tint(egui::Color32::from_white_alpha((255.0 * alpha) as u8))
                .paint_at(ui, r);
        } else {
            painter.circle_filled(c, ad / 2.0, tint.gamma_multiply(0.55 * alpha));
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
                egui::Color32::from_white_alpha((255.0 * alpha) as u8),
            );
        }
        painter.circle_stroke(
            c,
            ad / 2.0,
            egui::Stroke::new(
                1.0_f32,
                egui::Color32::from_white_alpha((90.0 * alpha) as u8),
            ),
        );
        x += ad + pad;
    }
    let ty = rect.center().y - (lay.name_g.size().y + lay.text_g.size().y) / 2.0;
    for (g, y) in [(&lay.name_g, ty), (&lay.text_g, ty + lay.name_g.size().y)] {
        // Soft dark outline keeps text readable over bright game footage.
        let shadow = egui::Color32::from_black_alpha((150.0 * alpha) as u8);
        painter.add(egui::Shape::galley_with_override_text_color(
            egui::pos2(x + 1.0, y + 1.0),
            g.clone(),
            shadow,
        ));
        painter.galley(
            egui::pos2(x, y),
            g.clone(),
            egui::Color32::WHITE.gamma_multiply(alpha),
        );
    }
    if lay.gift_d > 0.0
        && let Some(t) = tex.gift
    {
        let r = egui::Rect::from_center_size(
            egui::pos2(rect.right() - pad - lay.gift_d / 2.0, rect.center().y),
            egui::vec2(lay.gift_d, lay.gift_d),
        );
        egui::Image::new((t.id(), r.size()))
            .tint(egui::Color32::from_white_alpha((255.0 * alpha) as u8))
            .paint_at(ui, r);
    }
    if b.pinned {
        // Small pin badge on the top-right corner.
        let c = rect.right_top() + egui::vec2(-9.0, 9.0);
        painter.circle_filled(
            c,
            6.0,
            egui::Color32::from_rgba_unmultiplied(255, 190, 40, 235),
        );
        painter.circle_filled(
            c,
            2.2,
            egui::Color32::from_rgba_unmultiplied(120, 70, 0, 240),
        );
    }
}

pub fn ui_bubble_settings(
    ui: &mut egui::Ui,
    s: &mut BubbleSettings,
    css_error: Option<&'static str>,
) -> bool {
    use crate::obs_model::FeedCssPreset;
    let mut ch = false;
    ui.small("Comments float over the screen as glass bubbles. Double-click pins one, drag moves it, a single click pops it.");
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
    ch |= crate::ui_kit::slider(ui, "Max bubbles", &mut s.max_visible, 1..=20);
    ch |= crate::ui_kit::slider(ui, "Seconds on screen", &mut s.lifetime_secs, 2..=30);
    ch |= crate::ui_kit::slider(ui, "Text size", &mut s.font_size, 11..=40);
    ui.add_enabled_ui(!s.css.trim().is_empty(), |ui| {
        ch |= crate::ui_kit::slider(
            ui,
            "Box opacity (custom CSS)",
            &mut s.background_alpha,
            0..=255,
        );
    });
    ui.add_space(6.0);
    ui.strong("Custom CSS");
    ui.small("Same CSS as the Live Feed (.username, .message, --card-bg, --card-radius ...). Empty = transparent box.");
    ui.horizontal_wrapped(|ui| {
        if ui.button("Transparent").clicked() {
            s.css.clear();
            s.background_alpha = 0;
            ch = true;
        }
        for p in FeedCssPreset::FEATURED
            .iter()
            .chain(FeedCssPreset::NATIVE.iter())
            .chain(FeedCssPreset::ALL.iter())
        {
            if ui.button(p.label()).clicked() {
                s.css = p.feed_source().to_string();
                if s.background_alpha == 0 {
                    s.background_alpha = 255;
                }
                ch = true;
            }
        }
    });
    ch |= ui
        .add(
            egui::TextEdit::multiline(&mut s.css)
                .code_editor()
                .desired_rows(8)
                .desired_width(f32::INFINITY),
        )
        .changed();
    if let Some(e) = css_error {
        ui.colored_label(egui::Color32::from_rgb(255, 120, 110), e);
    }
    ch
}

/// Applies one frame of pointer interaction to a bubble. Returns true while it is dragged.
pub fn interact_bubble(
    ui: &egui::Ui,
    area: egui::Rect,
    b: &mut Bubble,
    lay: &BubbleLayout,
    now: Instant,
) -> bool {
    if b.dying.is_some() {
        return false;
    }
    let resp = ui.interact(
        lay.rect,
        egui::Id::new(("rfdevv_bubble", b.id)),
        egui::Sense::click_and_drag(),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let mut dragging = false;
    if resp.dragged() {
        dragging = true;
        let rel = (lay.rect.min - area.min) + resp.drag_delta();
        b.abs = Some(egui::pos2(rel.x.max(0.0), rel.y.max(0.0)));
        b.born = now;
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if resp.double_clicked() {
        b.pinned = !b.pinned;
        b.click_pending = None;
        b.born = now;
    } else if resp.clicked() && !b.pinned {
        b.click_pending = Some(now);
    }
    if let Some(t) = b.click_pending
        && now.duration_since(t) >= CLICK_WAIT
    {
        b.click_pending = None;
        if !b.pinned {
            b.dying = Some(now);
        }
    }
    dragging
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

    #[test]
    fn pinned_bubbles_never_expire_and_dismissed_ones_burst_then_go() {
        let s = BubbleSettings {
            lifetime_secs: 2,
            ..BubbleSettings::default()
        };
        let mut layer = BubbleLayer::default();
        let t0 = Instant::now();
        let bx = egui::vec2(400.0, 300.0);
        layer.push(&item(LiveFeedKind::Chat, "a", "pin me"), &s, bx, t0);
        layer.push(&item(LiveFeedKind::Chat, "b", "pop me"), &s, bx, t0);
        layer.bubbles[0].pinned = true;
        layer.bubbles[1].dying = Some(t0 + Duration::from_secs(1));
        // Burst still running, pinned still alive.
        assert!(layer.tick(t0 + Duration::from_millis(1300), &s));
        assert_eq!(layer.bubbles.len(), 2);
        // Burst finished, pinned bubble survives far past its lifetime.
        assert!(layer.tick(t0 + Duration::from_secs(60), &s));
        assert_eq!(layer.bubbles.len(), 1);
        assert!(layer.bubbles[0].pinned);
    }

    #[test]
    fn pinned_bubbles_do_not_count_against_the_cap() {
        let s = BubbleSettings {
            max_visible: 2,
            ..BubbleSettings::default()
        };
        let mut layer = BubbleLayer::default();
        let now = Instant::now();
        let bx = egui::vec2(400.0, 300.0);
        layer.push(&item(LiveFeedKind::Chat, "a", "one"), &s, bx, now);
        layer.bubbles[0].pinned = true;
        for i in 0..6 {
            layer.push(
                &item(LiveFeedKind::Chat, &format!("u{i}"), "x"),
                &s,
                bx,
                now,
            );
        }
        assert!(layer.bubbles[0].pinned);
        assert_eq!(layer.bubbles.iter().filter(|b| !b.pinned).count(), 2);
    }

    #[test]
    fn css_styles_compile_and_errors_fall_back_to_default() {
        let d = BubbleStyle::from_css("").unwrap();
        assert!(!d.glass);
        assert_eq!(d.bg, [0, 0, 0, 0]);
        let st = BubbleStyle::from_css(
            ":root { --card-bg: rgba(10, 20, 30, 0.5); --card-radius: 20px; --username-color: #ff0000; }",
        )
        .unwrap();
        assert_eq!(st.bg[3], 128);
        assert_eq!(st.radius, 20.0);
        assert_eq!(st.username, Some([255, 0, 0, 255]));
        let mut layer = BubbleLayer::default();
        assert_eq!(layer.style("{{ nope"), BubbleStyle::default());
        assert!(layer.style_error().is_some());
        layer.style(":root { --card-radius: 9px; }");
        assert!(layer.style_error().is_none());
    }
}
