use super::*;
use crate::app::ui_kit as kit;
use crate::obs_model::{
    CHAT_ZOOM_DEFAULT_PCT, CHAT_ZOOM_MAX_PCT, CHAT_ZOOM_MIN_PCT, CHAT_ZOOM_STEP_PCT,
    FeedEventColors, FeedLayoutKey, LiveFeedStyle, canonical_avatar_key, sanitize_unicode_display,
    try_reserve_avatar_pending,
};
use std::borrow::Cow;

const JOIN_H: f32 = 32.;
const CHAT_H: f32 = 30.;
const SEND_W: f32 = 54.;

fn join_banner(ui: &mut egui::Ui, name: &str, alpha: u8) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), JOIN_H), Sense::hover());
    let paint = ui.painter();
    paint.rect_filled(rect, 6, BG_ROW_SELECTED.gamma_multiply(alpha as f32 / 255.));
    let center = rect.left_center() + Vec2::new(16., 0.);
    paint.circle_filled(center, 10., STATE_EMERALD.gamma_multiply(0.16));
    paint.circle_filled(center - Vec2::new(2., 3.), 2.4, STATE_EMERALD);
    paint.rect_filled(
        Rect::from_center_size(center + Vec2::new(-2., 3.), Vec2::new(9., 4.)),
        2,
        STATE_EMERALD,
    );
    let plus = center + Vec2::new(5., -1.);
    paint.hline(
        plus.x - 2.5..=plus.x + 2.5,
        plus.y,
        Stroke::new(1.5, STATE_EMERALD),
    );
    paint.vline(
        plus.x,
        plus.y - 2.5..=plus.y + 2.5,
        Stroke::new(1.5, STATE_EMERALD),
    );
    let suffix = if rect.width() < 220. {
        "joined"
    } else {
        "joined the LIVE"
    };
    let suffix_rect = paint.text(
        rect.right_center() - Vec2::new(kit::SP_3, 0.),
        egui::Align2::RIGHT_CENTER,
        suffix,
        FontId::proportional(kit::TS_LABEL),
        TEXT_SECONDARY,
    );
    let name_rect = Rect::from_min_max(
        rect.min + Vec2::new(32., 0.),
        Pos2::new(suffix_rect.left() - kit::SP_2, rect.bottom()),
    );
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(name_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let name = sanitize_unicode_display(name.trim());
    row.add(
        egui::Label::new(
            RichText::new(if name.is_empty() {
                "Viewer"
            } else {
                name.as_ref()
            })
            .strong()
            .size(kit::TS_SECTION)
            .color(TEXT_PRIMARY),
        )
        .truncate(),
    );
    rect
}

fn host_chat(
    ui: &mut egui::Ui,
    draft: &mut String,
    is_live: bool,
    sending: bool,
    glass_feed: bool,
    bg_alpha: u8,
) -> bool {
    let mut send_now = false;
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), CHAT_H),
        Layout::left_to_right(Align::Center),
        |ui| {
            if glass_feed {
                ui.visuals_mut().extreme_bg_color = Color32::from_rgba_unmultiplied(
                    BG_INPUT.r(),
                    BG_INPUT.g(),
                    BG_INPUT.b(),
                    bg_alpha.max(125),
                );
            }
            let input_w =
                (ui.available_width() - SEND_W - ui.spacing().item_spacing.x - 2. * kit::SP_2)
                    .max(1.);
            let resp = ui.add_enabled(
                is_live && !sending,
                egui::TextEdit::singleline(draft)
                    .desired_width(input_w)
                    .margin(Margin::symmetric(8, 5))
                    .hint_text(if is_live {
                        "Say something..."
                    } else {
                        "Go live to chat"
                    }),
            );
            let can_send = is_live && !sending && !draft.trim().is_empty();
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && can_send {
                send_now = true;
            }
            let send_btn = egui::Button::new(
                RichText::new("Send")
                    .size(kit::TS_LABEL)
                    .strong()
                    .color(if can_send { Color32::WHITE } else { TEXT_MUTED }),
            )
            .fill(if can_send {
                OBS_BLUE_SELECTED
            } else {
                Color32::from_rgba_unmultiplied(
                    BG_SURFACE.r(),
                    BG_SURFACE.g(),
                    BG_SURFACE.b(),
                    if glass_feed { bg_alpha.max(150) } else { 255 },
                )
            })
            .stroke(Stroke::new(
                1.0_f32,
                if can_send {
                    OBS_BLUE_ACCENT
                } else {
                    BORDER_SUBTLE
                },
            ))
            .min_size(Vec2::new(SEND_W, DOCK_BUTTON_H))
            .corner_radius(kit::R_CONTROL);
            if ui.add_enabled(can_send, send_btn).clicked() {
                send_now = true;
            }
        },
    );
    send_now
}

const FEED_VIEWPORT_OVERSCAN_PX: f32 = 240.0;

fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn event_colors<'a>(style: &'a LiveFeedStyle, item: &LiveFeedItem) -> &'a FeedEventColors {
    let card = &style.card;
    match item.kind {
        LiveFeedKind::Follow => &card.follow,
        LiveFeedKind::Like => &card.like,
        LiveFeedKind::Join => &card.join,
        LiveFeedKind::Chat if item.is_follower => &card.chat_follower,
        LiveFeedKind::Gift => &card.gift,
        LiveFeedKind::Share => &card.share,
        LiveFeedKind::Subscribe => &card.subscribe,
        LiveFeedKind::HostChat => &card.host,
        _ => &card.chat,
    }
}

fn feed_message(item: &LiveFeedItem) -> Cow<'_, str> {
    match item.kind {
        LiveFeedKind::Gift if item.diamonds > 0 => format!(
            "Sent {} x{} ({} diamonds)",
            item.gift_name, item.count, item.diamonds
        )
        .into(),
        LiveFeedKind::Gift => format!("Sent {} x{}", item.gift_name, item.count).into(),
        LiveFeedKind::Like if item.count > 1 => {
            format!("Sent {} likes to the LIVE!", item.count).into()
        }
        LiveFeedKind::Like => "Liked the LIVE stream!".into(),
        LiveFeedKind::Join => "Joined the LIVE room!".into(),
        LiveFeedKind::Follow => "New follower! Followed your channel".into(),
        LiveFeedKind::Share => "Shared the LIVE stream!".into(),
        _ => item.text.as_str().into(),
    }
}

pub(in crate::app) fn paint_faceted_gold_diamond(painter: &egui::Painter, center: Pos2, r: f32) {
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x, center.y - r),
            Pos2::new(center.x + r * 0.88, center.y),
            Pos2::new(center.x, center.y + r),
            Pos2::new(center.x - r * 0.88, center.y),
        ],
        Color32::from_rgb(245, 158, 11),
        Stroke::new(0.8_f32, Color32::from_rgb(254, 240, 138)),
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x, center.y - r * 0.92),
            Pos2::new(center.x + r * 0.2, center.y - r * 0.05),
            Pos2::new(center.x - r * 0.78, center.y - r * 0.05),
        ],
        Color32::from_rgb(254, 243, 199),
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x, center.y + r * 0.92),
            Pos2::new(center.x + r * 0.78, center.y + r * 0.05),
            Pos2::new(center.x - r * 0.1, center.y + r * 0.05),
        ],
        Color32::from_rgb(180, 83, 9),
        Stroke::NONE,
    ));
}

pub(in crate::app) fn paint_faceted_gem_diamond(painter: &egui::Painter, center: Pos2, r: f32) {
    // Outer indigo-violet facet matching the RPG diamond icon
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x, center.y - r),
            Pos2::new(center.x + r * 0.88, center.y),
            Pos2::new(center.x, center.y + r),
            Pos2::new(center.x - r * 0.88, center.y),
        ],
        Color32::from_rgb(108, 116, 236),
        Stroke::new(0.7_f32, Color32::from_rgb(206, 212, 255)),
    ));
    // Upper-left bright specular facet
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x, center.y - r * 0.92),
            Pos2::new(center.x + r * 0.2, center.y - r * 0.05),
            Pos2::new(center.x - r * 0.78, center.y - r * 0.05),
        ],
        Color32::from_rgb(186, 196, 255),
        Stroke::NONE,
    ));
    // Lower-right deep sapphire facet
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x, center.y + r * 0.92),
            Pos2::new(center.x + r * 0.78, center.y + r * 0.05),
            Pos2::new(center.x - r * 0.1, center.y + r * 0.05),
        ],
        Color32::from_rgb(72, 78, 198),
        Stroke::NONE,
    ));
}

fn platform_logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let key = Id::new("ttl_platform_logo_tt");
    if let Some(tex) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(key)) {
        return tex;
    }
    let tex = {
        // Real official TikTok LIVE Studio icon extracted from the staged runtime.
        let root_candidates = [
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(PathBuf::from)),
            std::env::current_dir().ok(),
        ];
        let mut loaded = None;
        for root in root_candidates.into_iter().flatten() {
            if let Some(icon) = load_official_tiktok_icon(&root) {
                loaded = Some(icon);
                break;
            }
        }
        loaded.and_then(|icon| {
            let img = image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba)?;
            let resized = if icon.width > 64 || icon.height > 64 {
                image::imageops::resize(&img, 64, 64, image::imageops::FilterType::Lanczos3)
            } else {
                img
            };
            let (rw, rh) = resized.dimensions();
            Some(ctx.load_texture(
                "platform_logo_tiktok",
                ColorImage::from_rgba_unmultiplied([rw as usize, rh as usize], resized.as_raw()),
                TextureOptions::LINEAR,
            ))
        })
    };
    ctx.data_mut(|d| d.insert_temp(key, tex.clone()));
    tex
}

fn paint_platform_logo_badge(painter: &egui::Painter, center: Pos2, size: f32) {
    let w = size;
    let h = size;
    let rect = Rect::from_center_size(center, Vec2::new(w, h));
    if let Some(tex) = platform_logo_texture(painter.ctx()) {
        painter.image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        return;
    }
    painter.rect_filled(
        rect,
        CornerRadius::same((size * 0.26).round().max(2.0) as u8),
        Color32::from_rgb(16, 18, 24),
    );
    let stroke_w = (size * 0.14).max(1.1);
    for (dx, dy, col) in [
        (-size * 0.05, -size * 0.03, Color32::from_rgb(37, 244, 238)),
        (size * 0.05, size * 0.03, Color32::from_rgb(254, 44, 85)),
        (0.0, 0.0, Color32::WHITE),
    ] {
        let cx = center.x + dx;
        let cy = center.y + dy;
        painter.circle_filled(
            Pos2::new(cx - size * 0.10, cy + size * 0.17),
            size * 0.14,
            col,
        );
        painter.line_segment(
            [
                Pos2::new(cx + size * 0.03, cy + size * 0.17),
                Pos2::new(cx + size * 0.03, cy - size * 0.21),
            ],
            Stroke::new(stroke_w, col),
        );
        painter.line_segment(
            [
                Pos2::new(cx + size * 0.03, cy - size * 0.21),
                Pos2::new(cx + size * 0.22, cy - size * 0.12),
            ],
            Stroke::new(stroke_w, col),
        );
    }
}

pub(in crate::app) fn paint_faceted_gem_heart(painter: &egui::Painter, center: Pos2, r: f32) {
    let base = Color32::from_rgb(236, 72, 88);
    let hl = Color32::from_rgb(255, 168, 162);
    painter.circle_filled(
        Pos2::new(center.x - r * 0.42, center.y - r * 0.24),
        r * 0.48,
        base,
    );
    painter.circle_filled(
        Pos2::new(center.x + r * 0.42, center.y - r * 0.24),
        r * 0.48,
        base,
    );
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x - r * 0.86, center.y - r * 0.06),
            Pos2::new(center.x + r * 0.86, center.y - r * 0.06),
            Pos2::new(center.x, center.y + r * 0.92),
        ],
        base,
        Stroke::NONE,
    ));
    painter.circle_filled(
        Pos2::new(center.x - r * 0.38, center.y - r * 0.34),
        r * 0.2,
        hl,
    );
}

fn paint_avatar(
    ui: &egui::Ui,
    av_rect: Rect,
    pal: &FeedEventColors,
    theme: &CompiledFeedTheme,
    username: &str,
    avatar_tex: Option<&TextureHandle>,
    zoom: f32,
) {
    let zoom = zoom.clamp(0.75, 2.25);
    let painter = ui.painter();
    let av_rect = Rect::from_min_size(
        Pos2::new(av_rect.min.x.round(), av_rect.min.y.round()),
        av_rect.size(),
    );
    let brackets = theme.avatar_brackets;
    if brackets {
        // 4 clean L-shaped corner brackets framing the avatar square
        let b = av_rect.expand((3.0 * zoom).clamp(2.0, 6.5));
        let arm = (6.0 * zoom).clamp(4.5, 13.5);
        let bs = Stroke::new((2.0 * zoom).clamp(1.5, 3.8), rgb(pal.frame_outer));
        // Top-left
        painter.line_segment([b.min, Pos2::new(b.min.x + arm, b.min.y)], bs);
        painter.line_segment([b.min, Pos2::new(b.min.x, b.min.y + arm)], bs);
        // Top-right
        let tr = Pos2::new(b.max.x, b.min.y);
        painter.line_segment([tr, Pos2::new(tr.x - arm, tr.y)], bs);
        painter.line_segment([tr, Pos2::new(tr.x, tr.y + arm)], bs);
        // Bottom-left
        let bl = Pos2::new(b.min.x, b.max.y);
        painter.line_segment([bl, Pos2::new(bl.x + arm, bl.y)], bs);
        painter.line_segment([bl, Pos2::new(bl.x, bl.y - arm)], bs);
        // Bottom-right
        painter.line_segment([b.max, Pos2::new(b.max.x - arm, b.max.y)], bs);
        painter.line_segment([b.max, Pos2::new(b.max.x, b.max.y - arm)], bs);
    }
    let inner = if brackets {
        av_rect.shrink((2.0 * zoom).clamp(1.5, 4.0))
    } else {
        av_rect
    };
    let radius = if theme.avatar_shape == AvatarShape::Rounded {
        CornerRadius::same((inner.width() * 0.22).round() as u8)
    } else if theme.avatar_shape == AvatarShape::Square
        || (brackets && theme.avatar_shape == AvatarShape::Auto)
    {
        CornerRadius::ZERO
    } else {
        CornerRadius::same((inner.width() * 0.5).round().clamp(0.0, 127.0) as u8)
    };
    if let Some(tex) = avatar_tex {
        egui::Image::new((tex.id(), inner.size()))
            .corner_radius(radius)
            .paint_at(ui, inner);
    } else {
        painter.rect_filled(
            inner,
            radius,
            if brackets {
                rgb(pal.avatar_bg)
            } else {
                Color32::from_rgb(52, 62, 79)
            },
        );
        let initial = username
            .chars()
            .find(|c| c.is_alphanumeric())
            .unwrap_or('U');
        painter.with_clip_rect(inner).text(
            inner.center(),
            egui::Align2::CENTER_CENTER,
            initial.to_uppercase().to_string(),
            FontId::proportional((inner.height() * 0.48).clamp(9.0, 46.0)),
            if brackets {
                rgb(pal.avatar_fg)
            } else {
                Color32::WHITE
            },
        );
    }
    if brackets {
        painter.rect_stroke(
            av_rect,
            CornerRadius::ZERO,
            Stroke::new(
                (2.0 * zoom).clamp(1.5, 3.8),
                Color32::from_rgb(206, 166, 56),
            ),
            StrokeKind::Inside,
        );
        painter.rect_stroke(
            inner,
            CornerRadius::ZERO,
            Stroke::new((1.0 * zoom).clamp(1.0, 2.0), Color32::from_rgb(12, 15, 22)),
            StrokeKind::Inside,
        );
    }
}

fn scale_alpha(alpha: u8, bg_alpha: u8) -> u8 {
    ((alpha as u32 * bg_alpha as u32 + 127) / 255) as u8
}

fn text_contrast_shadow(fg: Color32, backing_alpha: u8) -> Option<Color32> {
    if backing_alpha >= 210 {
        return None;
    }
    let lum = (fg.r() as u32 * 299 + fg.g() as u32 * 587 + fg.b() as u32 * 114) / 1000;
    let shadow_alpha = 255_u32.saturating_sub(backing_alpha as u32).clamp(150, 235) as u8;
    if lum < 128 {
        Some(Color32::from_rgba_unmultiplied(255, 255, 255, shadow_alpha))
    } else {
        Some(Color32::from_rgba_unmultiplied(0, 0, 0, shadow_alpha))
    }
}

use crate::obs_model::{
    AccentBar, AvatarShape, CompiledFeedTheme, FeedFrame, FeedLayout, FeedShadow,
};

struct RowMetrics {
    show_avatar: bool,
    av_size: f32,
    card_w: f32,
    border: f32,
    inset: f32,
    padding: f32,
    ribbon_h: f32,
    ribbon_above_body: f32,
    pad_y: f32,
    text_top: f32,
    bracket_extra: f32,
}

fn avatar_size(style: &LiveFeedStyle) -> f32 {
    if style.card.avatar_shape == AvatarShape::None {
        0.
    } else {
        style.card.avatar_px.map_or(style.avatar_size, f32::from)
    }
}
fn row_metrics(style: &LiveFeedStyle, row_w: f32, zoom: f32) -> RowMetrics {
    let theme = &style.card;
    let avatar = avatar_size(style);
    let show_avatar = avatar > 0.0;
    let av_size = if show_avatar {
        (avatar * zoom)
            .round()
            .clamp(18.0, 96.0)
            .min((row_w * 0.40).floor().max(18.0))
    } else {
        0.0
    };
    let gap = if show_avatar {
        theme.gap.map_or_else(
            || ((if theme.avatar_brackets { 16.0 } else { 8.0 }) * zoom).round(),
            |g| {
                (g as f32 * zoom)
                    .round()
                    .min(row_w * 0.18)
                    .max(if theme.avatar_brackets { 8. * zoom } else { 0. })
            },
        )
    } else {
        0.0
    };
    let card_w = (row_w - av_size - gap - frame_space(style, zoom).x).max(1.0);
    let border = if theme.solid && theme.border_width > 0.0 {
        (theme.border_width * zoom.sqrt()).clamp(1.0, 10.0)
    } else {
        0.0
    };
    let inset = if theme.solid && theme.inner_border.is_some() {
        border + (2.0 * zoom).round()
    } else {
        0.0
    };
    let padding =
        if theme.gradient.is_some() || border > 0.0 || theme.card_bg[3] != 0 || inset > 0.0 {
            inset.max(border) + (6.0 * zoom).round()
        } else {
            0.0
        };
    let bar = theme.accent_width as f32 * zoom;
    let padding = theme
        .padding
        .map_or(padding, |p| inset.max(border) + p as f32 * zoom);
    let padding = if theme.padding.is_some() || theme.accent_bar != AccentBar::None {
        padding
            .max(if theme.accent_bar == AccentBar::Left {
                bar + zoom
            } else {
                0.
            })
            .min((card_w * 0.5 - 8. * zoom).max(0.))
    } else {
        padding
    };
    let padding = if theme.layout == Some(FeedLayout::Pill) {
        padding.max(12. * zoom).min(card_w * 0.22)
    } else {
        padding
    };
    let ribbon_h = (20.5 * zoom).round();
    let ribbon_above_body = if style.ribbon && theme.frame != FeedFrame::Plain {
        if theme.frame == FeedFrame::Royal {
            14. * zoom
        } else {
            ribbon_h
        }
    } else if style.ribbon {
        (9.0 * zoom).round()
    } else {
        0.0
    };
    let pad_y = (padding * 0.6)
        .max(inset + zoom.round())
        .max(if style.ribbon {
            (10.0 * zoom).round()
        } else {
            (1.5 * zoom).round()
        });
    let pad_y = theme
        .padding
        .map_or(pad_y, |p| inset.max(border) + p as f32 * zoom);
    let pad_y = if matches!(theme.accent_bar, AccentBar::Top | AccentBar::Bottom) {
        pad_y.max(bar + zoom)
    } else {
        pad_y
    };
    let text_top = if style.ribbon {
        (ribbon_h - ribbon_above_body + (2.5 * zoom).round()).max(pad_y)
    } else {
        pad_y
    };

    let bracket_extra = if theme.avatar_brackets {
        (8.0 * zoom).round()
    } else {
        0.0
    };

    RowMetrics {
        show_avatar,
        av_size,
        card_w,
        border,
        inset,
        padding,
        ribbon_h,
        ribbon_above_body,
        pad_y,
        text_top,
        bracket_extra,
    }
}

fn paint_feed_surface(
    painter: &egui::Painter,
    rect: Rect,
    radius: CornerRadius,
    theme: &CompiledFeedTheme,
    alpha: u8,
    zoom: f32,
) {
    let tint =
        |[r, g, b, a]: [u8; 4]| Color32::from_rgba_unmultiplied(r, g, b, scale_alpha(a, alpha));
    if theme.shadow != FeedShadow::None && alpha > 0 {
        let soft = theme.shadow == FeedShadow::Soft;
        let shadow = egui::epaint::Shadow {
            offset: [0, (2. * zoom).round() as i8],
            blur: if soft { 6 } else { 0 },
            spread: 0,
            color: Color32::from_black_alpha(scale_alpha(if soft { 88 } else { 150 }, alpha)),
        };
        painter.add(shadow.as_shape(rect, radius));
    }
    if let Some([top, bottom]) = theme.gradient {
        let mut points = Vec::new();
        egui::epaint::tessellator::path::rounded_rectangle(&mut points, rect, radius.into());
        let mut mesh = egui::Mesh::default();
        let (top, bottom) = (tint(top), tint(bottom));
        for p in points {
            let t = ((p.y - rect.top()) / rect.height().max(1.)).clamp(0., 1.);
            mesh.colored_vertex(p, top.lerp_to_gamma(bottom, t));
        }
        for i in 2..mesh.vertices.len() as u32 {
            mesh.add_triangle(0, i - 1, i);
        }
        painter.add(egui::Shape::mesh(mesh));
    } else if scale_alpha(theme.card_bg[3], alpha) != 0 {
        painter.rect_filled(rect, radius, tint(theme.card_bg));
    }
}

fn frame_color(frame: FeedFrame, item: &LiveFeedItem, pal: &FeedEventColors) -> Color32 {
    match frame {
        FeedFrame::Comic => Color32::from_rgb(16, 16, 21),
        FeedFrame::Royal
            if item.kind == LiveFeedKind::Chat && !item.is_follower && item.fan_tier.is_empty() =>
        {
            rgb(pal.frame_outer)
        }
        FeedFrame::Royal if matches!(item.kind, LiveFeedKind::Gift | LiveFeedKind::Subscribe) => {
            rgb(pal.frame_outer)
        }
        FeedFrame::Royal => Color32::from_rgb(188, 111, 3),
        _ => rgb(pal.frame_outer),
    }
}

// All dimensions are in logical points. Reserve the tail and drop shadow in the
// measured row so the next message never covers them, even at zero spacing.
fn frame_space(style: &LiveFeedStyle, z: f32) -> Vec2 {
    if !style.ribbon {
        return Vec2::ZERO;
    }
    match style.card.frame {
        FeedFrame::Comic => Vec2::new(4., 11.) * z,
        FeedFrame::Royal => Vec2::new(4., 4.) * z,
        _ => Vec2::ZERO,
    }
}

fn frame_avatar(p: &egui::Painter, r: Rect, frame: FeedFrame, c: Color32, z: f32) {
    match frame {
        FeedFrame::Signal => {
            p.circle_stroke(
                r.center(),
                r.width() * 0.5 + 4. * z,
                Stroke::new(3. * z, c.gamma_multiply(0.25)),
            );
            p.circle_stroke(r.center(), r.width() * 0.5 + 6. * z, Stroke::new(z, c));
            p.circle_stroke(r.center(), r.width() * 0.5, Stroke::new(z, c));
        }
        FeedFrame::Comic => {
            p.rect_stroke(r, 0, Stroke::new(2. * z, c), StrokeKind::Inside);
            p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(3. * z, c));
        }
        _ => {}
    }
}

fn frame_details(p: &egui::Painter, r: Rect, frame: FeedFrame, c: Color32, z: f32, bg: Color32) {
    let stroke = Stroke::new(2. * z, c);
    let clipped = p.with_clip_rect(r);
    match frame {
        FeedFrame::Comic => {
            // A single mesh for the whole halftone pattern.
            let mut mesh = egui::Mesh::default();
            let pitch = (6. * z).max((r.area() / 650.).sqrt());
            let mut y = r.top() + pitch * 0.5;
            while y < r.bottom() {
                let mut x = r.left() + pitch * 0.5;
                while x < r.right() {
                    mesh.add_colored_rect(
                        Rect::from_center_size(Pos2::new(x, y), Vec2::splat(z)),
                        c.gamma_multiply(0.12),
                    );
                    x += pitch;
                }
                y += pitch;
            }
            clipped.add(egui::Shape::mesh(mesh));
            p.rect_stroke(r, 0, stroke, StrokeKind::Inside);
            let x = r.left() + r.width().min(140. * z) * 0.25;
            let w = (9. * z).min(r.width() * 0.2);
            let tip = Pos2::new(x - 2. * z, r.bottom() + 9. * z);
            let left = Pos2::new(x - w, r.bottom() - 2. * z);
            let right = Pos2::new(x + w, r.bottom() - 2. * z);
            p.add(egui::Shape::convex_polygon(
                vec![left, tip, right],
                bg,
                Stroke::NONE,
            ));
            p.line_segment([left, tip], stroke);
            p.line_segment([tip, right], stroke);
        }
        FeedFrame::Royal => {
            p.rect_stroke(r, 0, Stroke::new(3. * z, c), StrokeKind::Inside);
            p.rect_stroke(r.shrink(5. * z), 0, Stroke::new(z, c), StrokeKind::Inside);
            for x in [r.left() + 6. * z, r.right() - 6. * z] {
                let mid = Pos2::new(x, r.bottom() - 6. * z);
                let dx = Vec2::new(3.5 * z, 0.);
                let dy = Vec2::new(0., 3.5 * z);
                p.add(egui::Shape::convex_polygon(
                    vec![mid - dx, mid - dy, mid + dx, mid + dy],
                    c,
                    Stroke::NONE,
                ));
            }
        }
        FeedFrame::Signal => {
            let mut x = r.left();
            let mut y = r.top();
            let grid = Stroke::new(z * 0.65, c.gamma_multiply(0.13));
            while x < r.right() {
                clipped.vline(x, r.y_range(), grid);
                x += 13. * z;
            }
            while y < r.bottom() {
                clipped.hline(r.x_range(), y, grid);
                y += 13. * z;
            }
            clipped.hline(r.x_range(), r.top() + z, stroke);
            for (corner, sx, sy) in [
                (r.left_top(), 1., 1.),
                (r.right_top(), -1., 1.),
                (r.left_bottom(), 1., -1.),
                (r.right_bottom(), -1., -1.),
            ] {
                let a = corner + Vec2::new(sx, sy) * 5. * z;
                let line = Stroke::new(z, c);
                clipped.line_segment([a, a + Vec2::new(8. * sx * z, 0.)], line);
                clipped.line_segment([a, a + Vec2::new(0., 8. * sy * z)], line);
            }
        }
        FeedFrame::Plain => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_frame_tab(
    p: &egui::Painter,
    rect: Rect,
    frame: FeedFrame,
    ink: Color32,
    name: &str,
    item: &LiveFeedItem,
    theme: &CompiledFeedTheme,
    z: f32,
) {
    let comic = frame == FeedFrame::Comic;
    let signal = frame == FeedFrame::Signal;
    let fg = if comic {
        if item.is_follower || item.kind == LiveFeedKind::Follow {
            rgb(theme.follow.frame_outer)
        } else {
            ink
        }
    } else if signal {
        ink
    } else {
        Color32::WHITE
    };
    let fg = theme.username_color.map_or(fg, |[r, g, b, a]| {
        Color32::from_rgba_unmultiplied(r, g, b, a)
    });
    let label = if comic {
        name.to_owned()
    } else {
        name.to_uppercase()
    };
    let badge = if !theme.show_badge {
        None
    } else if item.diamonds > 0 {
        Some(item.diamonds.to_string())
    } else if item.badge_level > 0 {
        if !item.fan_tier.is_empty() && rect.width() > 150. * z {
            Some(format!(
                "{}  /  {}",
                item.badge_level,
                item.fan_tier.chars().take(5).collect::<String>()
            ))
        } else {
            Some(item.badge_level.to_string())
        }
    } else if !item.fan_tier.is_empty() {
        Some(item.fan_tier.chars().take(5).collect())
    } else {
        match item.kind {
            LiveFeedKind::HostChat => Some("HOST".into()),
            LiveFeedKind::Subscribe => Some("SUB".into()),
            _ => None,
        }
    };
    let font = if signal {
        FontId::monospace(10.5 * z)
    } else {
        FontId::proportional(11.5 * z)
    };
    let badge = badge
        .map(|v| p.layout_no_wrap(v, FontId::proportional(10. * z), fg))
        .filter(|g| g.size().x + 78. * z < rect.width());
    let badge_w = badge.as_ref().map_or(0., |g| g.size().x + 23. * z);
    let lead = if signal { 17. } else { 9. };
    let lead = lead * z;
    let end = if signal { 16. * z } else { 8. * z };
    let mut job = egui::text::LayoutJob::simple_singleline(label, font, fg);
    job.wrap.max_width = (rect.width() - lead - end - badge_w).max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let text = p.layout_job(job);
    let mut tab = rect;
    tab.max.x = (tab.left() + lead + text.size().x + badge_w + end).min(rect.right());
    let cy = tab.center().y;
    if comic {
        p.rect_filled(tab.translate(Vec2::splat(2. * z)), 0, ink);
        p.rect_filled(tab, 0, Color32::WHITE);
        p.rect_stroke(tab, 0, Stroke::new(2. * z, ink), StrokeKind::Inside);
    } else if signal {
        p.add(egui::Shape::convex_polygon(
            vec![
                tab.left_top(),
                tab.right_top() - Vec2::new(8. * z, 0.),
                tab.right_bottom(),
                tab.left_bottom(),
            ],
            Color32::from_rgb(2, 10, 16),
            Stroke::NONE,
        ));
        p.circle_filled(Pos2::new(tab.left() + 8. * z, cy), 2.6 * z, ink);
    } else {
        p.rect_filled(
            tab.translate(Vec2::splat(2. * z)),
            0,
            Color32::from_black_alpha(94),
        );
        p.rect_filled(tab, 0, ink);
        let mut shine = tab;
        shine.max.y = cy;
        p.rect_filled(shine, 0, Color32::from_white_alpha(36));
    }
    let p = p.with_clip_rect(tab);
    let pos = Pos2::new(tab.left() + lead, cy - text.size().y * 0.5);
    if !signal {
        p.galley_with_override_text_color(pos + Vec2::new(0.55 * z, 0.), Arc::clone(&text), fg);
    }
    p.galley(pos, text, fg);
    if let Some(g) = badge {
        let x = tab.right() - end - badge_w + 4. * z;
        if comic {
            p.rect_stroke(
                Rect::from_min_size(
                    Pos2::new(x, cy - 7. * z),
                    Vec2::new(badge_w - 2. * z, 14. * z),
                ),
                0,
                Stroke::new(z, ink),
                StrokeKind::Inside,
            );
        }
        paint_faceted_gem_diamond(&p, Pos2::new(x + 7. * z, cy), 4. * z);
        p.galley(Pos2::new(x + 13. * z, cy - g.size().y * 0.5), g, fg);
    }
}

fn estimate_live_feed_row_height(
    item: &LiveFeedItem,
    style: &LiveFeedStyle,
    row_w: f32,
    zoom: f32,
) -> f32 {
    let zoom = zoom.clamp(0.75, 2.25);
    let row_w = row_w.max(1.0);
    let theme = &style.card;
    let msg_font_size = (theme.font_size * zoom).clamp(8.5, 42.0);
    let line_h = msg_font_size * 1.32;
    if item.kind == LiveFeedKind::System {
        let chars_per_line = (row_w / (msg_font_size * 0.56)).max(1.0);
        let lines = (item.text.chars().count().max(1) as f32 / chars_per_line)
            .ceil()
            .max(1.0);
        return (lines * line_h).max((14.0 * zoom).round());
    }
    let RowMetrics {
        av_size,
        card_w,
        padding,
        ribbon_above_body,
        pad_y,
        text_top,
        bracket_extra,
        ..
    } = row_metrics(style, row_w, zoom);
    let wrap_w = (card_w - padding * 2.0).max(1.0);
    let msg_chars: usize = match item.kind {
        LiveFeedKind::Gift if item.diamonds > 0 => item.gift_name.chars().count() + 26,
        LiveFeedKind::Gift => item.gift_name.chars().count() + 10,
        LiveFeedKind::Like if item.count > 1 => 29,
        LiveFeedKind::Like => 22,
        LiveFeedKind::Join => 21,
        LiveFeedKind::Follow => 35,
        LiveFeedKind::Share => 23,
        _ => item.text.chars().count(),
    };
    let prefix_chars = if style.ribbon {
        0
    } else {
        item.username.trim().chars().count()
            + match item.kind {
                LiveFeedKind::HostChat => 9,
                _ => 2,
            }
    };
    let total_chars = (prefix_chars + msg_chars).max(1);
    let chars_per_line = (wrap_w / (msg_font_size * 0.56)).max(1.0);
    let count_lines = |n: usize| (n as f32 / chars_per_line).ceil().max(1.);
    let lines = if theme.layout == Some(FeedLayout::Card) {
        count_lines(prefix_chars) + count_lines(msg_chars)
    } else {
        count_lines(total_chars)
    };
    let body_h = lines * line_h + text_top + pad_y;
    (ribbon_above_body + body_h).max(av_size + bracket_extra) + frame_space(style, zoom).y
}

fn paint_live_feed_row(
    ui: &mut egui::Ui,
    item: &LiveFeedItem,
    style: &LiveFeedStyle,
    avatar_tex: Option<&TextureHandle>,
    gift_tex: Option<&TextureHandle>,
    bg_alpha: u8,
    zoom: f32,
) -> f32 {
    let zoom = zoom.clamp(0.75, 2.25);
    let row_w = ui.available_width().max(1.0);
    let theme = &style.card;
    let msg_font_size = (theme.font_size * zoom).clamp(8.5, 42.0);
    let shadow_off = (1.0 * zoom).clamp(1.0, 2.0);
    let message_color = theme.message_color.unwrap_or(theme.card_text);
    let body_fg = Color32::from_rgba_unmultiplied(
        message_color[0],
        message_color[1],
        message_color[2],
        if bg_alpha < 255 {
            255
        } else {
            message_color[3]
        },
    );
    if item.kind == LiveFeedKind::System {
        let mut sys_job = egui::text::LayoutJob::default();
        sys_job.wrap.max_width = row_w;
        sys_job.append(
            &item.text,
            0.0,
            egui::TextFormat::simple(FontId::proportional(msg_font_size), body_fg),
        );
        let sys_galley = ui.painter().layout_job(sys_job);
        let sys_h = sys_galley.size().y.max((14.0 * zoom).round());
        let (sys_rect, _) = ui.allocate_exact_size(Vec2::new(row_w, sys_h), Sense::hover());
        if ui.is_rect_visible(sys_rect) {
            if let Some(shadow_col) = text_contrast_shadow(body_fg, bg_alpha) {
                ui.painter().galley_with_override_text_color(
                    sys_rect.min + Vec2::splat(shadow_off),
                    Arc::clone(&sys_galley),
                    shadow_col,
                );
            }
            ui.painter().galley(sys_rect.min, sys_galley, body_fg);
        }
        return sys_h;
    }
    let pal = event_colors(style, item);
    let username_fg = theme
        .username_color
        .or(style.username)
        .map(|[r, g, b, a]| {
            Color32::from_rgba_unmultiplied(r, g, b, if bg_alpha < 255 { 255 } else { a })
        })
        .unwrap_or(if style.ribbon {
            Color32::WHITE
        } else {
            let [r, g, b, a] = theme.card_text;
            Color32::from_rgba_unmultiplied(r, g, b, if bg_alpha < 255 { 255 } else { a })
        });
    let RowMetrics {
        show_avatar,
        av_size,
        card_w,
        border,
        inset,
        padding,
        ribbon_h,
        ribbon_above_body,
        pad_y,
        text_top,
        bracket_extra,
    } = row_metrics(style, row_w, zoom);
    let body_text = feed_message(item);
    let mut job = egui::text::LayoutJob::default();
    // Gifts reserve a gutter on the right for the real TikTok gift icon (non-ribbon cards).
    let gift_icon_w = if gift_tex.is_some() && !style.ribbon && item.kind == LiveFeedKind::Gift {
        (30.0 * zoom).round().clamp(22.0, 64.0)
    } else {
        0.0
    };
    let gift_gutter = if gift_icon_w > 0.0 {
        gift_icon_w + (6.0 * zoom).round()
    } else {
        0.0
    };
    job.wrap.max_width = (card_w - padding * 2.0 - gift_gutter).max(1.0);
    if theme.center {
        job.halign = Align::Center;
    }
    let frame = if style.ribbon {
        theme.frame
    } else {
        FeedFrame::Plain
    };
    let ink = frame_color(frame, item, pal);
    let font = if frame == FeedFrame::Signal {
        FontId::monospace(msg_font_size)
    } else {
        FontId::proportional(msg_font_size)
    };
    let clean_username = sanitize_unicode_display(item.username.trim());
    let clean_body = sanitize_unicode_display(&body_text);
    if !style.ribbon {
        let name_fmt = egui::TextFormat::simple(font.clone(), username_fg);
        job.append(&clean_username, 0.0, name_fmt.clone());
        let separator = match item.kind {
            LiveFeedKind::HostChat if theme.layout == Some(FeedLayout::Card) => " (Host)\n",
            _ if theme.layout == Some(FeedLayout::Card) => "\n",
            LiveFeedKind::HostChat => " (Host): ",
            LiveFeedKind::Chat => ": ",
            _ => "  ",
        };
        job.append(separator, 0.0, name_fmt);
    }
    let mut fmt = egui::TextFormat::simple(font, body_fg);
    fmt.italics = frame == FeedFrame::Comic;
    job.append(&clean_body, 0., fmt);
    let text = ui.painter().layout_job(job);
    let body_h = text.size().y + text_top + pad_y;
    let extra = frame_space(style, zoom);
    let h = (ribbon_above_body + body_h).max(av_size + bracket_extra) + extra.y;
    let (full_rect, _) = ui.allocate_exact_size(Vec2::new(row_w, h), Sense::hover());
    if !ui.is_rect_visible(full_rect) {
        return h;
    }
    let av_left = if frame == FeedFrame::Signal {
        6. * zoom
    } else if theme.avatar_brackets {
        (4.0 * zoom).round()
    } else {
        0.0
    };
    if show_avatar {
        let av_y = if frame != FeedFrame::Plain {
            (7. * zoom).min((h - av_size) * 0.5)
        } else {
            (h - av_size) * 0.5
        };
        let av_rect = Rect::from_min_size(
            full_rect.min + Vec2::new(av_left, av_y),
            Vec2::splat(av_size),
        );
        paint_avatar(ui, av_rect, pal, theme, &item.username, avatar_tex, zoom);
        frame_avatar(ui.painter(), av_rect, frame, ink, zoom);
    }
    let painter = ui.painter();
    let body_rect = Rect::from_min_size(
        Pos2::new(
            full_rect.right() - card_w - extra.x,
            full_rect.top() + (h - extra.y - body_h + ribbon_above_body) * 0.5,
        ),
        Vec2::new(card_w, body_h),
    );
    let [nw, ne, se, sw] = theme
        .corner_radius
        .map(|r| (r as f32 * zoom).round().clamp(0., 48.) as u8);
    let radius = if theme.layout == Some(FeedLayout::Pill) {
        CornerRadius::same((body_h.min(card_w) * 0.5).round().min(255.) as u8)
    } else {
        CornerRadius { nw, ne, se, sw }
    };
    let card_bg_alpha = scale_alpha(theme.card_bg[3], bg_alpha);
    if extra.x > 0. && bg_alpha > 0 {
        painter.rect_filled(
            body_rect.translate(Vec2::splat(extra.x)),
            radius,
            Color32::from_black_alpha(scale_alpha(
                if frame == FeedFrame::Comic { 255 } else { 96 },
                bg_alpha,
            )),
        );
    }
    paint_feed_surface(painter, body_rect, radius, theme, bg_alpha, zoom);
    if frame != FeedFrame::Plain && bg_alpha > 0 {
        let [r, g, b, _] = theme.card_bg;
        frame_details(
            painter,
            body_rect,
            frame,
            ink.gamma_multiply(bg_alpha as f32 / 255.),
            zoom,
            Color32::from_rgba_unmultiplied(r, g, b, card_bg_alpha),
        );
    }
    if border > 0.0 && bg_alpha > 0 {
        let [fr, fg, fb] = pal.frame_outer;
        painter.rect_stroke(
            body_rect,
            radius,
            Stroke::new(
                border,
                Color32::from_rgba_unmultiplied(fr, fg, fb, bg_alpha),
            ),
            StrokeKind::Inside,
        );
    }
    if theme.solid && theme.corner_bars && bg_alpha > 0 {
        let [cr, cg, cb] = pal.frame_corner_dark;
        let corner_col = Color32::from_rgba_unmultiplied(cr, cg, cb, bg_alpha);
        let width = (card_w * 0.14).min(28.0 * zoom);
        let bar_inset = 2.5 * zoom;
        let bar_h = 2.4 * zoom;
        let bar_y = body_rect.bottom() - (4.8 * zoom);
        for x in [
            body_rect.left() + bar_inset,
            body_rect.right() - width - bar_inset,
        ] {
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(x, bar_y), Vec2::new(width, bar_h)),
                CornerRadius::ZERO,
                corner_col,
            );
        }
    }
    if theme.solid
        && let Some(color) = theme.inner_border
    {
        let inner_alpha = scale_alpha(color[3], bg_alpha);
        if inner_alpha > 0 {
            painter.rect_stroke(
                body_rect.shrink(inset),
                radius - inset as u8,
                Stroke::new(
                    (1.0 * zoom).clamp(1.0, 2.0),
                    Color32::from_rgba_unmultiplied(color[0], color[1], color[2], inner_alpha),
                ),
                StrokeKind::Inside,
            );
        }
    }
    if theme.accent_bar != AccentBar::None && bg_alpha > 0 {
        let w = (theme.accent_width as f32 * zoom)
            .min(card_w * 0.25)
            .min(body_h * 0.4);
        let mut bar = body_rect;
        match theme.accent_bar {
            AccentBar::Left => bar.max.x = bar.min.x + w,
            AccentBar::Top => bar.max.y = bar.min.y + w,
            AccentBar::Bottom => bar.min.y = bar.max.y - w,
            AccentBar::None => {}
        }
        let [r, g, b] = pal.frame_outer;
        painter.with_clip_rect(bar).rect_filled(
            body_rect,
            radius,
            Color32::from_rgba_unmultiplied(r, g, b, bg_alpha),
        );
    }
    let text_pos =
        body_rect.min + Vec2::new(if theme.center { card_w * 0.5 } else { padding }, text_top);
    if theme.bold {
        painter.galley(
            text_pos + Vec2::new(0.65 * zoom, 0.),
            Arc::clone(&text),
            body_fg,
        );
    }
    if let Some(shadow_col) = text_contrast_shadow(body_fg, bg_alpha.max(card_bg_alpha)) {
        painter.galley_with_override_text_color(
            text_pos + Vec2::splat(shadow_off),
            Arc::clone(&text),
            shadow_col,
        );
    }
    painter.galley(text_pos, text, body_fg);
    if let Some(tex) = gift_tex.filter(|_| gift_icon_w > 0.0) {
        let icon_rect = Rect::from_center_size(
            Pos2::new(
                body_rect.right() - padding - gift_icon_w * 0.5,
                body_rect.center().y,
            ),
            Vec2::splat(gift_icon_w),
        );
        egui::Image::new((tex.id(), icon_rect.size())).paint_at(ui, icon_rect);
    }
    if !style.ribbon {
        return h;
    }
    if frame != FeedFrame::Plain {
        let offset = if frame == FeedFrame::Royal {
            8. * zoom
        } else {
            0.
        };
        let rect = Rect::from_min_size(
            body_rect.left_top() + Vec2::new(offset, -ribbon_above_body),
            Vec2::new((card_w - offset).max(1.), ribbon_h),
        );
        paint_frame_tab(
            painter,
            rect,
            frame,
            ink,
            &clean_username,
            item,
            theme,
            zoom,
        );
        return h;
    }
    // 4. Overlapping swallowtail header ribbon (username + faceted diamond + heart/tier badge)
    let display_name: String = clean_username
        .chars()
        .take(18)
        .flat_map(char::to_uppercase)
        .collect();
    let ribbon_name_size = (10.5 * zoom).clamp(8.5, 26.0);
    let ribbon_badge_size = (10.0 * zoom).clamp(8.0, 24.0);
    let ribbon_role_size = (9.0 * zoom).clamp(7.5, 22.0);
    let name_galley = painter.layout_no_wrap(
        display_name,
        FontId::proportional(ribbon_name_size),
        username_fg,
    );

    let gem_val = if !theme.show_badge {
        None
    } else if item.diamonds > 0 {
        Some(item.diamonds)
    } else if item.badge_level > 0 {
        Some(item.badge_level as u64)
    } else {
        None
    };
    let gem_galley = gem_val.map(|v| {
        painter.layout_no_wrap(
            v.to_string(),
            FontId::proportional(ribbon_badge_size),
            Color32::from_rgb(232, 238, 248),
        )
    });

    let heart_label = if !theme.show_badge {
        None
    } else if !item.fan_tier.is_empty() {
        Some(item.fan_tier.clone())
    } else if item.kind == LiveFeedKind::Follow {
        Some("NEW".to_string())
    } else if item.kind == LiveFeedKind::Like {
        Some(format!("x{}", item.count.max(1)))
    } else if item.kind == LiveFeedKind::Subscribe {
        Some(format!("{}M", item.count.max(1)))
    } else {
        None
    };
    let heart_galley = heart_label.map(|t| {
        painter.layout_no_wrap(
            t,
            FontId::proportional(ribbon_badge_size),
            Color32::from_rgb(245, 248, 235),
        )
    });

    let combo_galley = if !theme.show_badge {
        None
    } else if item.kind == LiveFeedKind::Gift {
        Some(painter.layout_no_wrap(
            format!("x{}", item.count),
            FontId::proportional(ribbon_name_size),
            Color32::from_rgb(255, 251, 235),
        ))
    } else {
        let role = match item.kind {
            LiveFeedKind::HostChat => Some("HOST"),
            LiveFeedKind::Join => Some("JOIN"),
            LiveFeedKind::Share => Some("SHARE"),
            _ => None,
        };
        role.map(|tag| {
            painter.layout_no_wrap(
                tag.to_string(),
                FontId::proportional(ribbon_role_size),
                Color32::from_rgb(240, 245, 255),
            )
        })
    };

    let pad_rx = (9.0 * zoom).round();
    let gap_after_name = (8.0 * zoom).round();
    let icon_adv = (13.5 * zoom).round();
    let icon_cx_off = 5.0 * zoom;
    let gem_r = 5.4 * zoom;
    let heart_r = 5.2 * zoom;

    let platform_logo_size = (11.5 * zoom).clamp(9.5, 24.0);
    let platform_logo_adv = platform_logo_size + (5.0 * zoom).round();

    let mut content_w =
        pad_rx + platform_logo_adv + name_galley.size().x + gap_after_name + (3.0 * zoom).round();
    if let Some(ref g) = gem_galley {
        content_w += icon_adv + g.size().x + (7.0 * zoom).round();
    }
    if let Some(ref h) = heart_galley {
        content_w += icon_adv + h.size().x + (6.0 * zoom).round();
    }
    let ribbon_gift_icon = if item.kind == LiveFeedKind::Gift {
        gift_tex.map(|t| (t, (ribbon_h * 0.92).round()))
    } else {
        None
    };
    if let Some((_, sz)) = ribbon_gift_icon {
        content_w += sz + (4.0 * zoom).round();
    }
    if let Some(ref c) = combo_galley {
        content_w += c.size().x + (8.0 * zoom).round();
    }

    let ribbon_inset_x = (7.0 * zoom).round().min((card_w * 0.12).floor());
    let ribbon_x0 = body_rect.min.x + ribbon_inset_x;
    let max_ribbon_w = (card_w - ribbon_inset_x).max(1.0);
    let ribbon_w = content_w.clamp((card_w * 0.52).min(max_ribbon_w), max_ribbon_w);
    let ribbon_rect = Rect::from_min_size(
        Pos2::new(ribbon_x0, body_rect.top() - ribbon_above_body),
        Vec2::new(ribbon_w, ribbon_h),
    );

    // Swallowtail ribbon tail on the left + dark fold crease triangle beneath
    let tail_span = (6.5 * zoom).min((ribbon_rect.min.x - full_rect.min.x).max(0.0));
    let tail_x = ribbon_rect.min.x - tail_span;
    let tail_notch = (3.0 * zoom).min(tail_span * 0.55);
    let tail_top = ribbon_rect.min.y + 1.5 * zoom;
    let tail_bot = (ribbon_rect.max.y + 2.5 * zoom).min(full_rect.bottom());
    let tail_mid = (tail_top + tail_bot) * 0.5;
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(tail_x, tail_top),
            Pos2::new(ribbon_rect.min.x + 1.0, tail_top),
            Pos2::new(ribbon_rect.min.x + 1.0, tail_mid),
            Pos2::new(tail_x + tail_notch, tail_mid),
        ],
        rgb(pal.ribbon_tail),
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(tail_x + tail_notch, tail_mid),
            Pos2::new(ribbon_rect.min.x + 1.0, tail_mid),
            Pos2::new(ribbon_rect.min.x + 1.0, tail_bot),
            Pos2::new(tail_x, tail_bot),
        ],
        rgb(pal.ribbon_tail),
        Stroke::NONE,
    ));
    // Dark fold crease triangle under ribbon left corner
    let crease_alpha = scale_alpha(210, bg_alpha);
    if crease_alpha > 0 {
        let crease_w = (5.5 * zoom).min(ribbon_rect.width());
        let crease_h = (4.5 * zoom).min((full_rect.bottom() - ribbon_rect.max.y).max(0.0));
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(ribbon_rect.min.x, ribbon_rect.max.y),
                Pos2::new(ribbon_rect.min.x + crease_w, ribbon_rect.max.y),
                Pos2::new(ribbon_rect.min.x + crease_w, ribbon_rect.max.y + crease_h),
            ],
            Color32::from_rgba_unmultiplied(8, 10, 14, crease_alpha),
            Stroke::NONE,
        ));
    }

    // Drop shadow beneath ribbon onto card body
    let ribbon_shadow_alpha = scale_alpha(85, bg_alpha);
    if ribbon_shadow_alpha > 0 {
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(ribbon_rect.min.x + 1.0, ribbon_rect.max.y),
                Vec2::new((ribbon_rect.width() - 1.0).max(0.0), 2.2 * zoom),
            ),
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(0, 0, 0, ribbon_shadow_alpha),
        );
    }

    // 2-band shaded ribbon body (upper specular band + lower rich base)
    let split_y = ribbon_rect.min.y + ribbon_h * 0.48;
    painter.rect_filled(
        Rect::from_min_max(ribbon_rect.min, Pos2::new(ribbon_rect.max.x, split_y)),
        CornerRadius::ZERO,
        rgb(pal.ribbon_top),
    );
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(ribbon_rect.min.x, split_y), ribbon_rect.max),
        CornerRadius::ZERO,
        rgb(pal.ribbon_bot),
    );

    // Paint ribbon contents (clipped safely to ribbon_rect)
    let r_painter = painter.with_clip_rect(ribbon_rect);
    let mut cx = ribbon_rect.min.x + pad_rx;
    let cy = ribbon_rect.center().y;
    let logo_w = platform_logo_size;
    paint_platform_logo_badge(
        &r_painter,
        Pos2::new(cx + logo_w * 0.5, cy),
        platform_logo_size,
    );
    cx += platform_logo_adv;
    let name_y = cy - name_galley.size().y * 0.5;
    let name_w = name_galley.size().x;
    if theme.bold {
        r_painter.galley(
            Pos2::new(cx + 0.65 * zoom, name_y),
            Arc::clone(&name_galley),
            username_fg,
        );
    }
    r_painter.galley(Pos2::new(cx, name_y), name_galley, username_fg);
    cx += name_w + gap_after_name;

    if let Some(g) = gem_galley {
        paint_faceted_gem_diamond(&r_painter, Pos2::new(cx + icon_cx_off, cy), gem_r);
        cx += icon_adv;
        let gy = cy - g.size().y * 0.5;
        let gw = g.size().x;
        r_painter.galley(Pos2::new(cx, gy), g, Color32::from_rgb(232, 238, 248));
        cx += gw + (7.0 * zoom).round();
    }

    if let Some(h) = heart_galley {
        paint_faceted_gem_heart(&r_painter, Pos2::new(cx + icon_cx_off, cy), heart_r);
        cx += icon_adv;
        let hy = cy - h.size().y * 0.5;
        let hw = h.size().x;
        r_painter.galley(Pos2::new(cx, hy), h, Color32::from_rgb(245, 248, 235));
        cx += hw + (6.0 * zoom).round();
    }

    if let Some((tex, sz)) = ribbon_gift_icon {
        let icon_rect = Rect::from_center_size(Pos2::new(cx + sz * 0.5, cy), Vec2::splat(sz));
        egui::Image::new((tex.id(), icon_rect.size())).paint_at(ui, icon_rect);
        cx += sz + (4.0 * zoom).round();
    }

    if let Some(c) = combo_galley {
        let cy_txt = cy - c.size().y * 0.5;
        r_painter.galley(Pos2::new(cx, cy_txt), c, Color32::from_rgb(255, 251, 235));
    }
    h
}

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Default, Clone, Copy)]
struct LiveFeedViewportRenderStats {
    matched_count: usize,
    rendered_count: usize,
    total_content_height: f32,
}

#[allow(clippy::too_many_arguments)]
fn render_live_feed_scroll_area(
    ui: &mut egui::Ui,
    live_feed: &mut LiveFeedState,
    feed_settings: &crate::obs_model::LiveFeedSettings,
    feed_style: &LiveFeedStyle,
    avatar_textures: &HashMap<String, TextureHandle>,
    avatar_failed: &HashMap<String, (Instant, u8)>,
    avatar_pending: &HashSet<String>,
    avatars_to_fetch: &mut Vec<(String, String, Vec<String>)>,
    bg_alpha: u8,
    is_live: bool,
) -> LiveFeedViewportRenderStats {
    let pin_joins_out = feed_settings.pin_join_bar
        && feed_settings.filter == LiveFeedFilter::All
        && feed_settings.show_joins;
    let mut matched: Vec<(usize, u64)> = Vec::new();
    for (idx, item) in live_feed.items.iter().enumerate() {
        if pin_joins_out && item.kind == LiveFeedKind::Join {
            continue;
        }
        if feed_settings.matches(item.kind) {
            matched.push((idx, live_feed.item_seq(idx)));
        }
    }
    if matched.is_empty() {
        ui.centered_and_justified(|ui| {
            let empty_txt = if is_live {
                "Waiting for activity..."
            } else {
                "Go live to see comments, follows, gifts, and shares."
            };
            let empty_col = if bg_alpha < 200 {
                TEXT_PRIMARY
            } else {
                TEXT_MUTED
            };
            ui.label(RichText::new(empty_txt).color(empty_col).size(11.5));
        });
        return LiveFeedViewportRenderStats::default();
    }

    let chat_zoom = feed_settings.chat_zoom_factor();
    let row_gap = feed_style.card.item_spacing.map_or_else(
        || (8.0 * chat_zoom).round().clamp(5.0, 20.0),
        |v| (v as f32 * chat_zoom).round(),
    );
    let pixels_per_point = ui.ctx().pixels_per_point();
    let mut stats = LiveFeedViewportRenderStats {
        matched_count: matched.len(),
        rendered_count: 0,
        total_content_height: 0.0,
    };

    egui::ScrollArea::vertical()
        .id_salt("live_feed_scroll")
        .auto_shrink([false, false])
        .stick_to_bottom(feed_settings.auto_scroll)
        .show_viewport(ui, |ui, viewport| {
            ui.spacing_mut().item_spacing.y = row_gap;
            let row_w = ui.available_width().max(1.0);
            let layout_key =
                FeedLayoutKey::from_state(row_w, feed_settings, feed_style, pixels_per_point);
            live_feed.height_cache.prepare(layout_key);

            let vis_top = (viewport.min.y - FEED_VIEWPORT_OVERSCAN_PX).max(0.0);
            let vis_bottom = viewport.max.y + FEED_VIEWPORT_OVERSCAN_PX;

            let mut y = 0.0_f32;
            let mut first_vis = matched.len();
            let mut end_vis = matched.len();
            let mut above_spacer_h = 0.0_f32;
            let mut below_start_y = 0.0_f32;

            for (pos, &(item_idx, seq)) in matched.iter().enumerate() {
                let item = &live_feed.items[item_idx];
                let h = live_feed.height_cache.get(seq).unwrap_or_else(|| {
                    estimate_live_feed_row_height(item, feed_style, row_w, chat_zoom)
                });
                let y_top = y;
                let y_bot = y_top + h;
                if first_vis == matched.len() {
                    if y_bot >= vis_top && y_top <= vis_bottom {
                        first_vis = pos;
                        if pos > 0 {
                            above_spacer_h = (y_top - row_gap).max(0.0);
                        }
                    }
                } else if end_vis == matched.len() && y_top > vis_bottom {
                    end_vis = pos;
                    below_start_y = y_top;
                }
                y = y_bot + row_gap;
            }
            let total_est_h = (y - row_gap).max(0.0);

            if first_vis == matched.len() {
                if total_est_h > 0.0 {
                    let _ = ui.allocate_space(Vec2::new(row_w, total_est_h));
                }
                ui.ctx().request_repaint();
                stats.total_content_height = total_est_h;
                return;
            }

            if first_vis > 0 && above_spacer_h > 0.0 {
                let _ = ui.allocate_space(Vec2::new(row_w, above_spacer_h));
            }

            let mut queued_avatar_keys: HashSet<String> = HashSet::new();
            let mut rendered_delta = 0.0_f32;
            for &(item_idx, seq) in &matched[first_vis..end_vis] {
                let item = &live_feed.items[item_idx];
                let est_h = live_feed.height_cache.get(seq).unwrap_or_else(|| {
                    estimate_live_feed_row_height(item, feed_style, row_w, chat_zoom)
                });
                let avatar_tex = if avatar_size(feed_style) == 0. || item.avatar_url.is_empty() {
                    None
                } else {
                    let canon_key = canonical_avatar_key(&item.avatar_url);
                    let lookup_key = if canon_key.is_empty() {
                        item.avatar_url.as_str()
                    } else {
                        canon_key
                    };
                    let raw_differs = lookup_key != item.avatar_url.as_str();
                    if let Some(tex) = avatar_textures.get(lookup_key).or_else(|| {
                        raw_differs
                            .then(|| avatar_textures.get(&item.avatar_url))
                            .flatten()
                    }) {
                        Some(tex)
                    } else {
                        let retry_blocked = avatar_failed
                            .get(lookup_key)
                            .or_else(|| {
                                raw_differs
                                    .then(|| avatar_failed.get(&item.avatar_url))
                                    .flatten()
                            })
                            .is_some_and(|(at, tries)| {
                                *tries >= 3 || at.elapsed() < Duration::from_secs(12)
                            });
                        let is_pending = avatar_pending.contains(lookup_key)
                            || (raw_differs && avatar_pending.contains(&item.avatar_url));
                        if !is_pending && !retry_blocked && !queued_avatar_keys.contains(lookup_key)
                        {
                            let owned_key = lookup_key.to_string();
                            queued_avatar_keys.insert(owned_key.clone());
                            avatars_to_fetch.push((
                                owned_key,
                                item.avatar_url.clone(),
                                item.avatar_fallback_urls.clone(),
                            ));
                        }
                        None
                    }
                };
                let gift_tex = if item.kind == LiveFeedKind::Gift && !item.gift_icon_url.is_empty()
                {
                    let key = canonical_avatar_key(&item.gift_icon_url);
                    let key = if key.is_empty() {
                        item.gift_icon_url.as_str()
                    } else {
                        key
                    };
                    if let Some(tex) = avatar_textures.get(key) {
                        Some(tex)
                    } else {
                        let blocked = avatar_failed.get(key).is_some_and(|(at, tries)| {
                            *tries >= 3 || at.elapsed() < Duration::from_secs(12)
                        });
                        if !blocked
                            && !avatar_pending.contains(key)
                            && !queued_avatar_keys.contains(key)
                        {
                            queued_avatar_keys.insert(key.to_string());
                            avatars_to_fetch.push((
                                key.to_string(),
                                item.gift_icon_url.clone(),
                                Vec::new(),
                            ));
                        }
                        None
                    }
                } else {
                    None
                };
                let actual_h = paint_live_feed_row(
                    ui, item, feed_style, avatar_tex, gift_tex, bg_alpha, chat_zoom,
                );
                live_feed.height_cache.insert(seq, actual_h);
                rendered_delta += actual_h - est_h;
                stats.rendered_count += 1;
            }

            if end_vis < matched.len() {
                let below_spacer_h = (total_est_h - below_start_y).max(0.0);
                if below_spacer_h > 0.0 {
                    let _ = ui.allocate_space(Vec2::new(row_w, below_spacer_h));
                }
            }
            stats.total_content_height = (total_est_h + rendered_delta).max(0.0);
        });

    stats
}

pub(in crate::app) struct FeedCssEditor {
    css: String,
    preview: Result<LiveFeedStyle, &'static str>,
    example: LiveFeedItem,
}

impl FeedCssEditor {
    fn new(settings: &crate::obs_model::LiveFeedSettings) -> Self {
        let mut sample = LiveFeedState::default();
        sample.ingest_im_events(
            &json!({"events":[{"kind":"chat","username":"RakaPratama","userId":"1","text":"Halo, selamat datang di LIVE!", "badgeLevel":21,"fanTier":"IV","isFollower":true}]}),
            "",
        );
        Self {
            css: settings.feed_css.clone(),
            preview: LiveFeedStyle::compile(&settings.feed_css, settings.light_cards),
            example: sample.items.pop_front().expect("valid join sample"),
        }
    }

    fn body(&mut self, ui: &mut egui::Ui, width: f32, light: bool, zoom: f32) {
        let mut changed = false;
        let bounded_w = width.max(160.0);
        ui.set_max_width(bounded_w);
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("Standard")
                .on_hover_text("Clear CSS and use plain messages")
                .clicked()
            {
                self.css.clear();
                changed = true;
            }
            if ui
                .button("Tactical HUD")
                .on_hover_text("Insert the ribbon and frame example")
                .clicked()
            {
                self.css = LiveFeedStyle::HUD_CSS.to_owned();
                changed = true;
            }
            for preset in FeedCssPreset::FEATURED
                .into_iter()
                .chain(FeedCssPreset::NATIVE)
            {
                if ui
                    .selectable_label(self.css == preset.feed_source(), preset.label())
                    .clicked()
                {
                    self.css = preset.feed_source().to_owned();
                    changed = true;
                }
            }
            ui.label(RichText::new("CSS help").size(11.5).color(OBS_BLUE_ACCENT))
                .on_hover_text(
                    "Use :root or .card with px, hex, rgb() or rgba().
--layout: ribbon | card | pill | compact | minimal
--frame: comic | royal | signal | plain (ribbon)
--card-bg, --card-text, --card-radius (1-4 sizes)
--card-gradient (two colors), --card-shadow (none, soft, hard)
--avatar-shape (circle, rounded, square, none), --avatar-size
--card-padding, --card-gap, --item-spacing
--border-style (solid, none), --border-width, --inner-border
--accent-bar (left, top, bottom, none), --accent-bar-width
--username-color, --message-color, --font-size
--font-weight (normal, bold), --text-align (left, center)
--show-badge, --ribbon, --avatar-brackets, --corner-bars
--join-color, --gift-color, --chat-color, --like-color
--follow-color, --share-color, --host-color, --sub-color
.message: color, font-size   .username: color   .avatar: width",
                );
        });
        ui.label(
            RichText::new("Native CSS for the dock and pop-out. Alert Box is separate.")
                .color(TEXT_MUTED)
                .size(11.0),
        );
        egui::Frame::new()
            .fill(BG_STAGE)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(4))
            .show(ui, |ui| {
                ui.set_max_width((bounded_w - 10.0).max(120.0));
                egui::ScrollArea::vertical()
                    .id_salt("feed_code")
                    .min_scrolled_height(138.0)
                    .max_height(138.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        changed |= ui
                            .add(
                                egui::TextEdit::multiline(&mut self.css)
                                    .code_editor()
                                    .desired_rows(7)
                                    .desired_width((ui.available_width() - 12.0).max(100.0))
                                    .hint_text(
                                        ".username { color: #57c7ff; }\n.message { font-size: 14px; }",
                                    ),
                            )
                            .changed();
                    });
            });
        if changed {
            self.preview = LiveFeedStyle::compile(&self.css, light);
        }
        match &self.preview {
            Ok(style) => {
                ui.label(RichText::new("Preview").color(TEXT_MUTED).size(11.0));
                egui::Frame::new()
                    .fill(feed_background(light))
                    .inner_margin(Margin::same(8))
                    .corner_radius(4)
                    .show(ui, |ui| {
                        ui.set_width((bounded_w - 16.0).max(120.0));
                        paint_live_feed_row(ui, &self.example, style, None, None, 255, zoom);
                    });
            }
            Err(msg) => {
                ui.colored_label(Color32::from_rgb(255, 150, 150), *msg);
            }
        }
    }
}

fn feed_background(light: bool) -> Color32 {
    if light {
        Color32::from_rgb(244, 246, 249)
    } else {
        BG_STAGE
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FeedHeaderGlyph {
    PopOut,
    Pin,
}

fn paint_popout_glyph(painter: &egui::Painter, rect: Rect, color: Color32) {
    let b = rect.shrink(1.2);
    let s = Stroke::new(1.35_f32, color);
    let mid_x = b.min.x + b.width() * 0.52;
    let mid_y = b.min.y + b.height() * 0.48;
    // Box outline with open top-right corner
    painter.line_segment(
        [
            Pos2::new(b.min.x, b.min.y + 2.0),
            Pos2::new(b.min.x, b.max.y),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(b.min.x, b.max.y),
            Pos2::new(b.max.x - 2.0, b.max.y),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(b.min.x, b.min.y + 2.0),
            Pos2::new(mid_x, b.min.y + 2.0),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(b.max.x - 2.0, mid_y),
            Pos2::new(b.max.x - 2.0, b.max.y),
        ],
        s,
    );
    // Diagonal arrow pointing out top-right
    let tip = Pos2::new(b.max.x, b.min.y);
    painter.line_segment([Pos2::new(b.min.x + 3.2, b.max.y - 3.2), tip], s);
    painter.line_segment([Pos2::new(tip.x - 4.2, tip.y), tip], s);
    painter.line_segment([Pos2::new(tip.x, tip.y + 4.2), tip], s);
}

fn paint_pin_glyph(painter: &egui::Painter, rect: Rect, color: Color32, pinned: bool) {
    let b = rect.shrink(1.0);
    let cx = b.center().x;
    let s = Stroke::new(1.35_f32, color);
    // Top cap
    painter.line_segment(
        [
            Pos2::new(cx - 3.2, b.min.y + 1.0),
            Pos2::new(cx + 3.2, b.min.y + 1.0),
        ],
        s,
    );
    // Tapered body + base flange
    let body_top = b.min.y + 1.2;
    let body_bot = b.min.y + b.height() * 0.58;
    let poly = vec![
        Pos2::new(cx - 2.1, body_top),
        Pos2::new(cx + 2.1, body_top),
        Pos2::new(cx + 3.6, body_bot),
        Pos2::new(cx - 3.6, body_bot),
    ];
    painter.add(egui::Shape::convex_polygon(
        poly,
        if pinned { color } else { Color32::TRANSPARENT },
        s,
    ));
    // Lower needle
    painter.line_segment([Pos2::new(cx, body_bot), Pos2::new(cx, b.max.y)], s);
}

fn feed_header_action_pill(
    ui: &mut egui::Ui,
    glyph: Option<FeedHeaderGlyph>,
    label: Option<&str>,
    active: bool,
    emphasize: bool,
    tooltip: &str,
) -> egui::Response {
    let font = FontId::proportional(10.5);
    let base_fg = if active {
        Color32::WHITE
    } else if emphasize {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    };
    let text_galley = label.map(|txt| ui.painter().layout_no_wrap(txt.to_string(), font, base_fg));
    let icon_w = if glyph.is_some() { 11.5 } else { 0.0 };
    let gap = if glyph.is_some() && text_galley.is_some() {
        4.5
    } else {
        0.0
    };
    let text_w = text_galley.as_ref().map_or(0.0, |g| g.size().x);
    let pad_x = if text_galley.is_some() { 7.0 } else { 6.5 };
    let total_w = (pad_x * 2.0 + icon_w + gap + text_w).ceil().max(24.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, 24.0), Sense::click());
    let hovered = resp.hovered() || resp.has_focus();
    let fill = if active {
        OBS_BLUE_SELECTED
    } else if hovered {
        Color32::from_rgb(38, 47, 66)
    } else {
        BG_SURFACE
    };
    let stroke_col = if active {
        OBS_BLUE_ACCENT
    } else if hovered {
        Color32::from_rgb(86, 108, 146)
    } else {
        BORDER_CONTROL
    };
    let fg = if active || hovered {
        Color32::WHITE
    } else {
        base_fg
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(4),
        fill,
        Stroke::new(1.0_f32, stroke_col),
        StrokeKind::Inside,
    );
    let mut x = rect.min.x + pad_x;
    if let Some(g) = glyph {
        let ic_rect = Rect::from_center_size(
            Pos2::new(x + icon_w * 0.5, rect.center().y),
            Vec2::splat(11.5),
        );
        match g {
            FeedHeaderGlyph::PopOut => paint_popout_glyph(ui.painter(), ic_rect, fg),
            FeedHeaderGlyph::Pin => paint_pin_glyph(ui.painter(), ic_rect, fg, active),
        }
        x += icon_w + gap;
    }
    if let Some(txt) = label {
        let galley = if fg == base_fg {
            text_galley.unwrap_or_else(|| {
                ui.painter()
                    .layout_no_wrap(txt.to_string(), FontId::proportional(10.5), fg)
            })
        } else {
            ui.painter()
                .layout_no_wrap(txt.to_string(), FontId::proportional(10.5), fg)
        };
        ui.painter().galley(
            Pos2::new(x, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
    }
    resp.on_hover_text(tooltip)
}

fn feed_zoom_mini_button(
    ui: &mut egui::Ui,
    label: &str,
    size: Vec2,
    enabled: bool,
    highlighted: bool,
    glass_bg_alpha: Option<u8>,
    tooltip: &str,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let hovered = enabled && (resp.hovered() || resp.has_focus());
    let fill_alpha = glass_bg_alpha.map_or(255, |a| a.max(175));
    let fill = if highlighted {
        OBS_BLUE_SELECTED
    } else if hovered {
        Color32::from_rgb(38, 47, 66)
    } else {
        Color32::from_rgba_unmultiplied(BG_SURFACE.r(), BG_SURFACE.g(), BG_SURFACE.b(), fill_alpha)
    };
    let stroke_col = if highlighted {
        OBS_BLUE_ACCENT
    } else if hovered {
        Color32::from_rgb(86, 108, 146)
    } else {
        BORDER_CONTROL
    };
    let fg = if !enabled {
        TEXT_MUTED
    } else if highlighted || hovered {
        Color32::WHITE
    } else {
        TEXT_SECONDARY
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(3),
        fill,
        Stroke::new(1.0_f32, stroke_col),
        StrokeKind::Inside,
    );
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), FontId::proportional(10.0), fg);
    ui.painter().galley(
        Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        fg,
    );
    resp.on_hover_text(tooltip)
}

fn ui_feed_zoom_header_controls(
    ui: &mut egui::Ui,
    settings: &mut crate::obs_model::LiveFeedSettings,
    inner_w: f32,
    glass_bg_alpha: Option<u8>,
) -> bool {
    let mut changed = false;
    let cur_pct = settings.effective_chat_zoom_pct();
    let step_w = if inner_w < 235.0 { 17.0 } else { 19.0 };
    let btn_h = 18.5;

    // Added right-to-left so visual left-to-right order is: [ - ] [ 100% ] [ + ]
    let can_in = cur_pct < CHAT_ZOOM_MAX_PCT;
    if feed_zoom_mini_button(
        ui,
        "+",
        Vec2::new(step_w, btn_h),
        can_in,
        false,
        glass_bg_alpha,
        "Zoom in chat (Ctrl++)",
    )
    .clicked()
    {
        changed |= settings.step_chat_zoom(CHAT_ZOOM_STEP_PCT);
    }

    if inner_w >= 235.0 {
        let pct_txt = format!("{cur_pct}%");
        let is_custom_zoom = cur_pct != CHAT_ZOOM_DEFAULT_PCT;
        if feed_zoom_mini_button(
            ui,
            &pct_txt,
            Vec2::new(36.0, btn_h),
            true,
            is_custom_zoom,
            glass_bg_alpha,
            "Reset chat size (Ctrl+0)",
        )
        .clicked()
        {
            changed |= settings.reset_chat_zoom();
        }
    }

    let can_out = cur_pct > CHAT_ZOOM_MIN_PCT;
    if feed_zoom_mini_button(
        ui,
        "-",
        Vec2::new(step_w, btn_h),
        can_out,
        false,
        glass_bg_alpha,
        "Zoom out chat (Ctrl+-)",
    )
    .clicked()
    {
        changed |= settings.step_chat_zoom(-CHAT_ZOOM_STEP_PCT);
    }

    changed
}

fn handle_live_feed_zoom_input(
    ctx: &egui::Context,
    feed_rect: Rect,
    is_popout: bool,
    block_keys: bool,
    settings: &mut crate::obs_model::LiveFeedSettings,
) -> bool {
    let prev_egui_zoom = ctx.zoom_factor();
    let had_default_kb_zoom = ctx.options(|o| o.zoom_with_keyboard);
    if had_default_kb_zoom {
        ctx.options_mut(|o| {
            o.zoom_with_keyboard = false;
            o.zoom_factor = 1.0;
        });
    }

    let pointer_in_feed = ctx
        .input(|i| i.pointer.hover_pos().or_else(|| i.pointer.latest_pos()))
        .is_some_and(|pos| feed_rect.expand(6.0).contains(pos));
    let popout_focused = is_popout && ctx.input(|i| i.focused);
    let active_for_wheel = is_popout || pointer_in_feed;
    let active_for_keys = !block_keys && (is_popout || pointer_in_feed || popout_focused);
    if !active_for_wheel && !active_for_keys {
        return false;
    }

    let mut step_delta: i16 = 0;
    let mut do_reset = false;

    if had_default_kb_zoom && active_for_keys && (prev_egui_zoom - 1.0).abs() > 0.01 {
        if prev_egui_zoom > 1.0 {
            step_delta = step_delta.saturating_add(CHAT_ZOOM_STEP_PCT);
        } else {
            step_delta = step_delta.saturating_sub(CHAT_ZOOM_STEP_PCT);
        }
    }

    ctx.input_mut(|i| {
        let global_ctrl = i.modifiers.ctrl || i.modifiers.command;
        let mut consumed_wheel = false;
        i.events.retain(|ev| match ev {
            egui::Event::MouseWheel {
                unit,
                delta,
                modifiers,
            } if active_for_wheel
                && (modifiers.ctrl || modifiers.command || global_ctrl)
                && delta.y.abs() > 0.01 =>
            {
                let notches = match unit {
                    egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => {
                        (delta.y.abs().round() as i16).clamp(1, 4)
                    }
                    egui::MouseWheelUnit::Point => 1,
                };
                let signed = if delta.y > 0.0 { notches } else { -notches };
                step_delta = step_delta.saturating_add(signed * CHAT_ZOOM_STEP_PCT);
                consumed_wheel = true;
                false
            }
            egui::Event::Zoom(factor) if active_for_wheel && (*factor - 1.0).abs() > 0.02 => {
                if *factor > 1.0 {
                    step_delta = step_delta.saturating_add(CHAT_ZOOM_STEP_PCT);
                } else {
                    step_delta = step_delta.saturating_sub(CHAT_ZOOM_STEP_PCT);
                }
                consumed_wheel = true;
                false
            }
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if active_for_keys
                && (modifiers.ctrl || modifiers.command || global_ctrl)
                && !modifiers.alt =>
            {
                match key {
                    egui::Key::Plus | egui::Key::Equals => {
                        step_delta = step_delta.saturating_add(CHAT_ZOOM_STEP_PCT);
                        false
                    }
                    egui::Key::Minus => {
                        step_delta = step_delta.saturating_sub(CHAT_ZOOM_STEP_PCT);
                        false
                    }
                    egui::Key::Num0 => {
                        do_reset = true;
                        false
                    }
                    _ => true,
                }
            }
            _ => true,
        });

        if active_for_wheel && global_ctrl && !consumed_wheel {
            let fallback_y = if i.raw_scroll_delta.y.abs() > 0.01 {
                i.raw_scroll_delta.y
            } else {
                i.smooth_scroll_delta.y
            };
            if fallback_y.abs() > 0.01 {
                let dir = if fallback_y > 0.0 { 1 } else { -1 };
                step_delta = step_delta.saturating_add(dir * CHAT_ZOOM_STEP_PCT);
                consumed_wheel = true;
            }
        }
        if consumed_wheel {
            i.raw_scroll_delta.y = 0.0;
            i.smooth_scroll_delta.y = 0.0;
        }
    });

    let mut changed = false;
    if do_reset {
        changed |= settings.reset_chat_zoom();
    }
    if step_delta != 0 {
        changed |= settings.step_chat_zoom(step_delta);
    }
    changed
}

impl StudioLiteApp {
    fn edit_feed_css(&mut self, ctx: &egui::Context) -> bool {
        let Some(editor) = self.feed_css_editor.as_mut() else {
            return false;
        };
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        let screen = ctx.screen_rect();
        let light = self.profile.live_feed_settings.light_cards;
        let preview_zoom = self.profile.live_feed_settings.chat_zoom_factor();
        show_studio_modal(
            ctx,
            "live_feed_css",
            "Live Feed · Custom CSS",
            None,
            (screen.width() - 24.0).min(470.0),
            &mut open,
            |ui, width| {
                let editor_height = (screen.height() - 158.0).clamp(110.0, 420.0);
                egui::ScrollArea::vertical()
                    .id_salt("feed_css_body")
                    .min_scrolled_height(editor_height)
                    .max_height(editor_height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        editor.body(ui, width, light, preview_zoom);
                    });
                modal_footer_sep(ui, width);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    apply = modal_primary_button(ui, "Apply", editor.preview.is_ok()).clicked();
                    cancel = modal_secondary_button(ui, "Cancel").clicked();
                });
            },
        );
        if apply && let Ok(style) = editor.preview {
            self.profile.live_feed_settings.feed_css = std::mem::take(&mut editor.css);
            self.feed_style = style;
        }
        if !open || cancel || apply {
            self.feed_css_editor = None;
        }
        apply
    }

    pub(in crate::app) fn ui_live_feed_dock(&mut self, ctx: &egui::Context) {
        if !self.profile.show_live_feed {
            return;
        }

        if self.live_feed_popped_out {
            const POPOUT_TITLE: &str = "Live Feed - TikTok LIVE Studio Lite";
            let mut builder = egui::ViewportBuilder::default()
                .with_title(POPOUT_TITLE)
                .with_inner_size([360.0, 620.0])
                .with_min_inner_size([280.0, 320.0]);
            if self.live_feed_always_on_top {
                builder = builder.with_always_on_top();
            }
            let vp_id = egui::ViewportId::from_hash_of("tiktok_live_feed_popout_v1");
            ctx.show_viewport_immediate(vp_id, builder, |vp_ctx, _class| {
                if self.live_feed_applied_transparency.is_none() {
                    vp_ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(
                        egui::SystemTheme::Dark,
                    ));
                }
                if vp_ctx.input(|i| i.viewport().close_requested()) {
                    // Closing the detached window cleanly re-docks Live Feed into the main window
                    self.live_feed_popped_out = false;
                    self.feed_css_editor = None;
                    self.live_feed_settings_open = false;
                    self.live_feed_applied_topmost = None;
                    self.live_feed_last_topmost_check = None;
                    self.live_feed_applied_transparency = None;
                    self.live_feed_applied_click_through = None;
                    self.live_feed_popout_icon_applied = false;
                    self.live_feed_popout_detached = false;
                    if self.profile.live_feed_settings.popout_click_through {
                        self.profile.live_feed_settings.popout_click_through = false;
                        self.save_profile();
                    }
                    return;
                }
                let unlock_chord = crate::win_preview::is_global_ctrl_shift_l_down();
                if unlock_chord
                    && !self.live_feed_unlock_chord_down
                    && self.profile.live_feed_settings.popout_click_through
                {
                    self.profile.live_feed_settings.popout_click_through = false;
                    self.live_feed_applied_click_through = None;
                    self.save_profile();
                }
                self.live_feed_unlock_chord_down = unlock_chord;
                if self.profile.live_feed_settings.popout_click_through {
                    vp_ctx.request_repaint_after(Duration::from_millis(120));
                }
                if !self.live_feed_popout_detached {
                    self.live_feed_popout_detached =
                        crate::win_preview::detach_window_owner_titled(POPOUT_TITLE);
                    self.live_feed_applied_topmost = None;
                    self.live_feed_applied_transparency = None;
                    self.live_feed_applied_click_through = None;
                }
                let need_topmost_sync = self.live_feed_applied_topmost
                    != Some(self.live_feed_always_on_top)
                    || (self.live_feed_always_on_top
                        && self
                            .live_feed_last_topmost_check
                            .is_none_or(|at| at.elapsed() >= Duration::from_millis(600)));
                if need_topmost_sync
                    && crate::win_preview::apply_window_topmost_titled(
                        POPOUT_TITLE,
                        self.live_feed_always_on_top,
                    )
                {
                    self.live_feed_applied_topmost = Some(self.live_feed_always_on_top);
                    self.live_feed_last_topmost_check = Some(Instant::now());
                }
                if !self.live_feed_popout_icon_applied
                    && let Some(icons) = &self.win32_window_icons
                {
                    self.live_feed_popout_icon_applied = icons.apply_to_window_titled(POPOUT_TITLE);
                }
                let desired_trans = (
                    self.profile.live_feed_settings.popout_transparent,
                    self.profile.live_feed_settings.popout_opacity_pct.min(100),
                    self.profile.live_feed_settings.popout_clear_bg,
                );
                if self.live_feed_applied_transparency != Some(desired_trans)
                    && apply_window_transparency_titled(
                        POPOUT_TITLE,
                        desired_trans.0,
                        desired_trans.1,
                        desired_trans.2,
                    )
                {
                    self.live_feed_applied_transparency = Some(desired_trans);
                    // Changing layered flags can reset WS_EX_TRANSPARENT; re-sync click-through.
                    self.live_feed_applied_click_through = None;
                }
                let desired_ct = self.profile.live_feed_settings.popout_click_through;
                if self.live_feed_applied_click_through != Some(desired_ct)
                    && crate::win_preview::apply_window_click_through_titled(
                        POPOUT_TITLE,
                        desired_ct,
                    )
                {
                    self.live_feed_applied_click_through = Some(desired_ct);
                }
                let bg_alpha = self
                    .profile
                    .live_feed_settings
                    .effective_popout_bg_alpha(true);
                let panel_bg = if !desired_trans.0 {
                    BG_DOCK
                } else if bg_alpha == 0 {
                    Color32::TRANSPARENT
                } else {
                    let base = if self.profile.live_feed_settings.light_cards {
                        Color32::from_rgb(244, 246, 249)
                    } else {
                        BG_DOCK
                    };
                    Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), bg_alpha)
                };
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(panel_bg)
                            .inner_margin(Margin::symmetric(10, 8)),
                    )
                    .show(vp_ctx, |ui| {
                        self.ui_live_feed_body(vp_ctx, ui, true);
                    });
            });
            return;
        }

        egui::SidePanel::right("obs_live_feed_panel")
            .resizable(true)
            .default_width(326.0)
            .width_range(268.0..=450.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_DOCK)
                    .inner_margin(Margin::symmetric(10, 8))
                    .stroke(Stroke::new(1.0_f32, BORDER_DOCK)),
            )
            .show(ctx, |ui| {
                self.ui_live_feed_body(ctx, ui, false);
            });
    }

    pub(in crate::app) fn ui_live_feed_body(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        is_popout: bool,
    ) {
        let mut send_now = false;
        let mut clear_now = false;
        let mut settings_changed = false;
        let mut toggle_popout = false;
        let mut toggle_pin = false;
        let mut gear_btn_rect = Rect::NOTHING;
        let mut avatars_to_fetch: Vec<(String, String, Vec<String>)> = Vec::new();
        let feed_panel_rect = ui.max_rect();
        if handle_live_feed_zoom_input(
            ctx,
            feed_panel_rect,
            is_popout,
            self.capturing_hotkey.is_some(),
            &mut self.profile.live_feed_settings,
        ) {
            settings_changed = true;
        }
        {
            let inner_w = ui.available_width();

            let mut pin_from_dock = false;

            // Row 1: status dot + title on left, clearly labeled Pop Out / Pin / Gear controls on right
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let dot_col = if self.live_feed.connected {
                    STATE_EMERALD
                } else if self.is_live {
                    STATE_AMBER
                } else {
                    TEXT_MUTED
                };
                let (dot_rect, dot_resp) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 3.5, dot_col);
                let status_tip = if self.live_feed.connected {
                    if self.live_feed.transport == "ws" {
                        "Connected (WebSocket)"
                    } else {
                        "Connected (Polling)"
                    }
                } else if self.is_live {
                    "Connecting to LIVE feed"
                } else {
                    "Offline"
                };
                dot_resp.on_hover_text(status_tip);

                ui.label(
                    RichText::new("Live Feed")
                        .color(TEXT_PRIMARY)
                        .strong()
                        .size(12.5),
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;

                    // Collapsible Gear Settings icon button
                    let gear_fg = if self.live_feed_settings_open {
                        Color32::WHITE
                    } else {
                        ICON_IDLE
                    };
                    let gear_resp = icon_button(
                        ui,
                        ObsIcon::Gear,
                        24.0,
                        gear_fg,
                        BG_SURFACE,
                        "Live Feed Settings",
                    );
                    gear_btn_rect = gear_resp.rect;
                    if self.live_feed_settings_open {
                        ui.painter().rect_stroke(
                            gear_resp.rect,
                            CornerRadius::same(4),
                            Stroke::new(1.0_f32, OBS_BLUE_ACCENT),
                            StrokeKind::Inside,
                        );
                    }
                    if self.profile.live_feed_settings.is_filtered() {
                        ui.painter().circle_filled(
                            Pos2::new(gear_resp.rect.max.x - 3.5, gear_resp.rect.min.y + 3.5),
                            2.4,
                            Color32::from_rgb(56, 189, 248),
                        );
                    }
                    if gear_resp.clicked() {
                        self.live_feed_settings_open = !self.live_feed_settings_open;
                    }

                    // Pop Out / Dock + Pin (Always on Top) + Glass (in pop-out)
                    if is_popout {
                        if feed_header_action_pill(
                            ui,
                            None,
                            Some("Dock"),
                            false,
                            true,
                            "Dock Live Chat back into main window",
                        )
                        .clicked()
                        {
                            toggle_popout = true;
                        }
                        let pin_lbl = (inner_w >= 235.0).then_some("Pin");
                        if feed_header_action_pill(
                            ui,
                            Some(FeedHeaderGlyph::Pin),
                            pin_lbl,
                            self.live_feed_always_on_top,
                            false,
                            "Pin on top of all windows",
                        )
                        .clicked()
                        {
                            toggle_pin = true;
                        }
                        let glass_on = self.profile.live_feed_settings.popout_transparent;
                        if feed_header_action_pill(
                            ui,
                            None,
                            Some("Glass"),
                            glass_on,
                            false,
                            "Transparent background",
                        )
                        .clicked()
                        {
                            self.profile.live_feed_settings.popout_transparent = !glass_on;
                            if self.profile.live_feed_settings.popout_transparent
                                && self.profile.live_feed_settings.popout_opacity_pct >= 100
                                && !self.profile.live_feed_settings.popout_clear_bg
                            {
                                self.profile.live_feed_settings.popout_opacity_pct = 45;
                            }
                            settings_changed = true;
                        }
                        let ct_on = self.profile.live_feed_settings.popout_click_through;
                        if feed_header_action_pill(
                            ui,
                            None,
                            Some(if ct_on { "Locked" } else { "Lock" }),
                            ct_on,
                            false,
                            "Click-through overlay lock (press Ctrl+Shift+L anywhere or click Unlock in Menu Bar)",
                        )
                        .clicked()
                        {
                            self.profile.live_feed_settings.popout_click_through = !ct_on;
                            self.live_feed_applied_click_through = None;
                            settings_changed = true;
                        }
                    } else {
                        let show_pin_label = inner_w >= 236.0;
                        if feed_header_action_pill(
                            ui,
                            Some(FeedHeaderGlyph::Pin),
                            show_pin_label.then_some("Pin"),
                            false,
                            false,
                            "Pin on top of all windows",
                        )
                        .clicked()
                        {
                            pin_from_dock = true;
                        }
                        let show_pop_label = inner_w >= 210.0;
                        if feed_header_action_pill(
                            ui,
                            Some(FeedHeaderGlyph::PopOut),
                            show_pop_label.then_some("Pop Out"),
                            false,
                            true,
                            "Pop out Live Chat (stays above games)",
                        )
                        .clicked()
                        {
                            toggle_popout = true;
                        }
                    }
                });
            });

            if pin_from_dock {
                self.profile.live_feed_settings.popout_always_on_top = true;
                self.live_feed_always_on_top = true;
                settings_changed = true;
                toggle_popout = true;
            }

            ui.add_space(3.0);

            let row2_bg_alpha = self
                .profile
                .live_feed_settings
                .effective_popout_bg_alpha(is_popout);
            let row2_glass = is_popout && self.profile.live_feed_settings.popout_transparent;

            // Row 2: compact Viewers / Likes / Diamonds counters on left + quick Chat Zoom [- 100% +] on right
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = if inner_w < 260.0 { 6.0 } else { 10.0 };

                // Viewers counter
                let view_txt = format_compact_count(self.live_feed.viewer_count);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.5;
                    let (er, eresp) = ui.allocate_exact_size(Vec2::splat(14.5), Sense::hover());
                    paint_icon(ui.painter(), er, ObsIcon::EyeOpen, ICON_IDLE);
                    ui.label(RichText::new(view_txt).color(TEXT_PRIMARY).size(11.0))
                        .on_hover_text("Viewers");
                    eresp.on_hover_text("Viewers");
                });

                // Likes counter
                let like_txt = format_compact_count(self.live_feed.total_likes);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.5;
                    let (hr, hresp) = ui.allocate_exact_size(Vec2::splat(14.5), Sense::hover());
                    paint_faceted_gem_heart(ui.painter(), hr.center(), 5.4);
                    ui.label(
                        RichText::new(like_txt)
                            .color(Color32::from_rgb(253, 164, 175))
                            .size(11.0),
                    )
                    .on_hover_text("Likes");
                    hresp.on_hover_text("Likes");
                });

                // Diamonds counter
                let dia_txt = format_compact_count(self.live_feed.total_diamonds);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.5;
                    let (dr, dresp) = ui.allocate_exact_size(Vec2::splat(14.5), Sense::hover());
                    paint_faceted_gold_diamond(ui.painter(), dr.center(), 5.6);
                    ui.label(
                        RichText::new(dia_txt)
                            .color(Color32::from_rgb(252, 211, 77))
                            .size(11.0),
                    )
                    .on_hover_text("Diamonds");
                    dresp.on_hover_text("Diamonds");
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if ui_feed_zoom_header_controls(
                        ui,
                        &mut self.profile.live_feed_settings,
                        inner_w,
                        row2_glass.then_some(row2_bg_alpha),
                    ) {
                        settings_changed = true;
                    }
                    if self.profile.live_feed_settings.filter != LiveFeedFilter::All
                        && inner_w >= 278.0
                    {
                        ui.add_space(2.0);
                        egui::Frame::new()
                            .fill(Color32::from_rgb(28, 38, 62))
                            .stroke(Stroke::new(1.0_f32, OBS_BLUE_ACCENT))
                            .corner_radius(CornerRadius::same(3))
                            .inner_margin(Margin::symmetric(5, 1))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(self.profile.live_feed_settings.filter.label())
                                        .color(Color32::from_rgb(191, 219, 254))
                                        .size(9.5),
                                );
                            });
                    }
                });
            });

            if is_popout && self.profile.live_feed_settings.popout_transparent {
                let ctrl_alpha = self
                    .profile
                    .live_feed_settings
                    .effective_popout_bg_alpha(true)
                    .max(175);
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(
                        BG_SURFACE.r(),
                        BG_SURFACE.g(),
                        BG_SURFACE.b(),
                        ctrl_alpha,
                    ))
                    .stroke(Stroke::new(1.0_f32, BORDER_CONTROL))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(RichText::new("Background").color(TEXT_SECONDARY).size(10.5));
                            let mut pct = if self.profile.live_feed_settings.popout_clear_bg {
                                0
                            } else {
                                self.profile.live_feed_settings.popout_opacity_pct.min(100)
                            };
                            if ui
                                .add(
                                    egui::Slider::new(&mut pct, 0..=100)
                                        .suffix("%")
                                        .show_value(true),
                                )
                                .changed()
                            {
                                self.profile.live_feed_settings.popout_opacity_pct = pct;
                                self.profile.live_feed_settings.popout_clear_bg = pct == 0;
                                settings_changed = true;
                            }
                            if ui
                                .checkbox(
                                    &mut self.profile.live_feed_settings.popout_clear_bg,
                                    RichText::new("Clear").size(10.5),
                                )
                                .changed()
                            {
                                if !self.profile.live_feed_settings.popout_clear_bg
                                    && self.profile.live_feed_settings.popout_opacity_pct == 0
                                {
                                    self.profile.live_feed_settings.popout_opacity_pct = 45;
                                }
                                settings_changed = true;
                            }
                        });
                    });
            }

            ui.add_space(6.0);

            let feed_settings = &self.profile.live_feed_settings;
            let bg_alpha = feed_settings.effective_popout_bg_alpha(is_popout);
            let glass_feed = is_popout && feed_settings.popout_transparent;
            let feed_fill = if glass_feed {
                Color32::TRANSPARENT
            } else {
                feed_background(feed_settings.light_cards)
            };
            let feed_stroke = if glass_feed {
                if bg_alpha == 0 {
                    Stroke::NONE
                } else {
                    Stroke::new(
                        1.0_f32,
                        Color32::from_rgba_unmultiplied(
                            BORDER_SUBTLE.r(),
                            BORDER_SUBTLE.g(),
                            BORDER_SUBTLE.b(),
                            bg_alpha,
                        ),
                    )
                }
            } else {
                Stroke::new(1.0_f32, BORDER_SUBTLE)
            };

            let latest_join = if feed_settings.pin_join_bar
                && feed_settings.show_joins
                && feed_settings.filter == LiveFeedFilter::All
            {
                self.live_feed
                    .items
                    .iter()
                    .rposition(|item| item.kind == LiveFeedKind::Join)
            } else {
                None
            };
            let gap = ui.spacing().item_spacing.y;
            let reserved = CHAT_H
                + gap
                + if latest_join.is_some() {
                    JOIN_H + gap
                } else {
                    0.
                };
            let height = (ui.available_height() - reserved).max(0.);
            // Constrain the scroll area even when the dock is shorter than its minimum viewport.
            let (slot, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
            let mut body = ui.new_child(egui::UiBuilder::new().max_rect(slot));
            body.shrink_clip_rect(slot);
            egui::Frame::new()
                .fill(feed_fill)
                .stroke(feed_stroke)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(kit::SP_2 as i8))
                .show(&mut body, |ui| {
                    ui.set_min_size(ui.available_size());
                    let _ = render_live_feed_scroll_area(
                        ui,
                        &mut self.live_feed,
                        feed_settings,
                        &self.feed_style,
                        &self.avatar_textures,
                        &self.avatar_failed,
                        &self.avatar_pending,
                        &mut avatars_to_fetch,
                        bg_alpha,
                        self.is_live,
                    );
                });
            if let Some(item) = latest_join.and_then(|i| self.live_feed.items.get(i)) {
                join_banner(
                    ui,
                    &item.username,
                    if glass_feed { bg_alpha.max(150) } else { 255 },
                );
            }
            send_now |= host_chat(
                ui,
                &mut self.live_chat_draft,
                self.is_live,
                self.live_chat_sending,
                glass_feed,
                bg_alpha,
            );
        }

        // Floating Gear Settings Popover anchored directly beneath the Gear button
        if self.live_feed_settings_open && gear_btn_rect != Rect::NOTHING {
            let pop_w = 244.0_f32;
            let pop_pos = Pos2::new(
                (gear_btn_rect.max.x - pop_w).max(8.0),
                gear_btn_rect.max.y + 6.0,
            );
            let mut close_pop = false;
            let has_items = !self.live_feed.items.is_empty();
            let area_resp = egui::Area::new(Id::new("live_feed_settings_popover"))
                .order(egui::Order::Foreground)
                .fixed_pos(pop_pos)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(22, 26, 36))
                        .stroke(Stroke::new(1.0_f32, BORDER_CONTROL))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .shadow(egui::Shadow {
                            offset: [0, 6],
                            blur: 18,
                            spread: 2,
                            color: Color32::from_black_alpha(150),
                        })
                        .show(ui, |ui| {
                            ui.set_width(pop_w - 22.0);
                            ui.spacing_mut().item_spacing.y = 6.0;

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Live Feed Settings")
                                        .color(TEXT_PRIMARY)
                                        .strong()
                                        .size(11.5),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if icon_button(
                                        ui,
                                        ObsIcon::Close,
                                        22.0,
                                        ICON_IDLE,
                                        BG_SURFACE,
                                        "Close",
                                    )
                                    .clicked()
                                    {
                                        close_pop = true;
                                    }
                                });
                            });
                            egui::ScrollArea::vertical()
                                .id_salt("live_feed_preferences")
                                .min_scrolled_height(
                                    (ctx.screen_rect().height() - 138.0).clamp(105.0, 390.0),
                                )
                                .max_height((ctx.screen_rect().height() - 138.0).max(105.0))
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.separator();
                                    ui.label(RichText::new("Filter").color(TEXT_MUTED).size(10.5));
                                    egui::Frame::new()
                                        .fill(BG_STAGE)
                                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                        .corner_radius(CornerRadius::same(5))
                                        .inner_margin(Margin::same(2))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 2.0;
                                                let seg_w =
                                                    ((pop_w - 38.0) / 4.0).floor().max(42.0);
                                                for filter in LiveFeedFilter::ALL {
                                                    let active =
                                                        self.profile.live_feed_settings.filter
                                                            == filter;
                                                    let btn = egui::Button::new(
                                                        RichText::new(filter.label())
                                                            .size(10.5)
                                                            .color(if active {
                                                                Color32::WHITE
                                                            } else {
                                                                TEXT_MUTED
                                                            }),
                                                    )
                                                    .fill(if active {
                                                        OBS_BLUE_SELECTED
                                                    } else {
                                                        Color32::TRANSPARENT
                                                    })
                                                    .stroke(Stroke::NONE)
                                                    .corner_radius(CornerRadius::same(4));
                                                    if ui.add_sized([seg_w, 22.0], btn).clicked() {
                                                        self.profile.live_feed_settings.filter =
                                                            filter;
                                                        settings_changed = true;
                                                    }
                                                }
                                            });
                                        });

                                    ui.label(
                                        RichText::new("Show Events").color(TEXT_MUTED).size(10.5),
                                    );
                                    let s = &mut self.profile.live_feed_settings;
                                    settings_changed |=
                                        ui.checkbox(&mut s.show_chat, "Comments").changed();
                                    settings_changed |=
                                        ui.checkbox(&mut s.show_gifts, "Gifts").changed();
                                    settings_changed |= ui
                                        .checkbox(
                                            &mut s.show_follows_shares,
                                            "Follows, Shares & Subs",
                                        )
                                        .changed();
                                    settings_changed |=
                                        ui.checkbox(&mut s.show_likes, "Likes").changed();
                                    settings_changed |=
                                        ui.checkbox(&mut s.show_joins, "Joins").changed();

                                    ui.separator();
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Chat Size").color(TEXT_MUTED).size(10.5),
                                        );
                                        if s.effective_chat_zoom_pct() != CHAT_ZOOM_DEFAULT_PCT {
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if ui.small_button("Reset").clicked()
                                                        && s.reset_chat_zoom()
                                                    {
                                                        settings_changed = true;
                                                    }
                                                },
                                            );
                                        }
                                    });
                                    let mut zoom_pct = s.effective_chat_zoom_pct();
                                    if ui
                                        .add(
                                            egui::Slider::new(
                                                &mut zoom_pct,
                                                CHAT_ZOOM_MIN_PCT..=CHAT_ZOOM_MAX_PCT,
                                            )
                                            .suffix("%"),
                                        )
                                        .changed()
                                    {
                                        s.chat_zoom_pct = zoom_pct;
                                        settings_changed = true;
                                    }

                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Appearance")
                                                .color(TEXT_MUTED)
                                                .size(10.5),
                                        );
                                        for (label, light) in [("Dark", false), ("Light", true)] {
                                            if ui
                                                .selectable_value(&mut s.light_cards, light, label)
                                                .changed()
                                            {
                                                self.feed_style =
                                                    LiveFeedStyle::compile(&s.feed_css, light)
                                                        .unwrap_or_else(|_| {
                                                            LiveFeedStyle::standard(light)
                                                        });
                                                settings_changed = true;
                                            }
                                        }
                                    });
                                    if ui
                                        .add_sized(
                                            [ui.available_width(), 25.0],
                                            egui::Button::new("Custom CSS..."),
                                        )
                                        .clicked()
                                    {
                                        self.feed_css_editor = Some(FeedCssEditor::new(s));
                                        close_pop = true;
                                    }
                                    settings_changed |= ui
                                        .checkbox(
                                            &mut self.profile.live_feed_settings.auto_scroll,
                                            "Auto-scroll to latest",
                                        )
                                        .changed();

                                    ui.separator();
                                    let clear_btn = egui::Button::new(
                                        RichText::new("Clear Feed").size(11.0).color(
                                            if has_items {
                                                Color32::from_rgb(254, 202, 202)
                                            } else {
                                                TEXT_MUTED
                                            },
                                        ),
                                    )
                                    .fill(if has_items {
                                        Color32::from_rgb(56, 22, 30)
                                    } else {
                                        BG_STAGE
                                    })
                                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                    .corner_radius(CornerRadius::same(5));
                                    if ui
                                        .add_enabled(has_items, clear_btn)
                                        .on_hover_text("Clear messages in this panel")
                                        .clicked()
                                    {
                                        clear_now = true;
                                        close_pop = true;
                                    }
                                });
                        });
                });

            // Close popover cleanly on click outside (ignore clicks on the Gear button itself)
            if ctx.input(|i| i.pointer.any_pressed())
                && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
                && !area_resp.response.rect.contains(pos)
                && !gear_btn_rect.contains(pos)
            {
                close_pop = true;
            }
            if close_pop {
                self.live_feed_settings_open = false;
            }
        }

        settings_changed |= self.edit_feed_css(ctx);

        if !avatars_to_fetch.is_empty()
            && let Some(client) = self.bridge.clone()
        {
            for (pending_key, url, fallbacks) in avatars_to_fetch {
                if try_reserve_avatar_pending(&mut self.avatar_pending, pending_key.clone())
                    && self
                        .avatar_worker_tx
                        .try_send(ImageRequest {
                            client: Some(Arc::clone(&client)),
                            url,
                            fallbacks,
                            gift_cache: None,
                        })
                        .is_err()
                {
                    self.avatar_pending.remove(&pending_key);
                }
            }
        }
        if settings_changed {
            self.save_profile();
        }
        if clear_now {
            self.live_feed.clear_messages();
        }
        if send_now {
            self.send_live_chat_message();
        }
        if toggle_pin {
            self.live_feed_always_on_top = !self.live_feed_always_on_top;
            self.profile.live_feed_settings.popout_always_on_top = self.live_feed_always_on_top;
            self.live_feed_applied_topmost = None;
            self.live_feed_last_topmost_check = None;
            self.save_profile();
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                if self.live_feed_always_on_top {
                    egui::WindowLevel::AlwaysOnTop
                } else {
                    egui::WindowLevel::Normal
                },
            ));
            let _ = crate::win_preview::apply_window_topmost_titled(
                "Live Feed - TikTok LIVE Studio Lite",
                self.live_feed_always_on_top,
            );
        }
        if toggle_popout {
            self.toggle_feed_popout();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn join_and_host_chat_fit_narrow_docks() {
        for width in [180., 210., 248., 340.] {
            let ctx = egui::Context::default();
            let mut draft = String::from("draft");
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.scope(|ui| {
                        ui.set_width(width);
                        let start = ui.cursor().top();
                        let banner = join_banner(
                            ui,
                            "very long viewer name that should never cover the action",
                            150,
                        );
                        assert_eq!(banner.height(), JOIN_H);
                        assert!(!host_chat(ui, &mut draft, true, false, width < 240., 150));
                        assert!(
                            ui.min_rect().width() <= width + 0.5,
                            "{width}: {:?}",
                            ui.min_rect()
                        );
                        assert!(
                            ui.min_rect().bottom()
                                <= start + JOIN_H + ui.spacing().item_spacing.y + CHAT_H + 0.5
                        );
                    });
                });
            });
            assert_eq!(draft, "draft");
        }
    }

    #[test]
    fn legacy_metrics_snapshot() {
        let standard = LiveFeedStyle::standard(false);
        let hud = LiveFeedStyle::compile(LiveFeedStyle::HUD_CSS, false).unwrap();
        let values = |s: &LiveFeedStyle| {
            let r = row_metrics(s, 300., 1.);
            [
                r.av_size,
                r.card_w,
                r.padding,
                r.pad_y,
                r.text_top,
                r.ribbon_above_body,
                r.bracket_extra,
            ]
        };
        assert_eq!(values(&standard), [26., 266., 0., 2., 2., 0., 0.]);
        assert_eq!(values(&hud), [30., 254., 11., 10., 15., 9., 8.]);
    }

    use super::*;

    #[test]
    fn transparent_popout_row_keeps_chat_text_and_avatar_fully_opaque() {
        let ctx = egui::Context::default();
        let avatar_img = ColorImage::from_rgba_unmultiplied([8, 8], &[220u8; 8 * 8 * 4]);
        let tex = ctx.load_texture("test_viewer_avatar", avatar_img, TextureOptions::LINEAR);
        let hud_style = LiveFeedStyle::compile(LiveFeedStyle::HUD_CSS, false).unwrap();
        let item = LiveFeedItem {
            gift_icon_url: String::new(),
            id: "m1".into(),
            kind: LiveFeedKind::Chat,
            user_id: "u1".into(),
            username: "Raka".into(),
            display_id: "raka_id".into(),
            text: "Suara dan gambar jernih banget!".into(),
            gift_id: String::new(),
            gift_name: String::new(),
            group_id: String::new(),
            count: 1,
            diamonds: 0,
            repeat_end: true,
            avatar_url: "https://p16-sign-va.tiktokcdn.com/avatar.jpeg".into(),
            avatar_fallback_urls: Vec::new(),
            is_follower: true,
            badge_level: 12,
            fan_tier: "II".into(),
        };

        let out_clear = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(Color32::TRANSPARENT))
                .show(ctx, |ui| {
                    paint_live_feed_row(ui, &item, &hud_style, Some(&tex), None, 0, 1.0);
                });
        });

        let mut saw_opaque_avatar = false;
        let mut saw_opaque_foreground_text = false;
        let mut saw_shadow_text = false;
        let mut saw_card_body_bg = false;

        fn inspect_shape(
            shape: &egui::Shape,
            tex_id: egui::TextureId,
            saw_opaque_avatar: &mut bool,
            saw_opaque_foreground_text: &mut bool,
            saw_shadow_text: &mut bool,
            saw_card_body_bg: &mut bool,
        ) {
            match shape {
                egui::Shape::Vec(list) => {
                    for s in list {
                        inspect_shape(
                            s,
                            tex_id,
                            saw_opaque_avatar,
                            saw_opaque_foreground_text,
                            saw_shadow_text,
                            saw_card_body_bg,
                        );
                    }
                }
                egui::Shape::Mesh(mesh) if mesh.texture_id == tex_id => {
                    assert!(
                        mesh.vertices.iter().all(|v| v.color == Color32::WHITE),
                        "avatar texture vertices must stay 100% opaque Color32::WHITE"
                    );
                    *saw_opaque_avatar = true;
                }
                egui::Shape::Rect(r) if r.fill_texture_id() == tex_id => {
                    assert_eq!(
                        r.fill,
                        Color32::WHITE,
                        "avatar textured rect must stay 100% opaque Color32::WHITE"
                    );
                    *saw_opaque_avatar = true;
                }
                egui::Shape::Text(t) => {
                    if let Some(ov) = t.override_text_color {
                        assert!(ov.a() >= 150, "contrast shadow must be clearly visible");
                        *saw_shadow_text = true;
                    } else {
                        assert!(
                            t.galley
                                .job
                                .sections
                                .iter()
                                .all(|s| s.format.color.a() == 255),
                            "chat and username text sections must stay at alpha=255"
                        );
                        *saw_opaque_foreground_text = true;
                    }
                }
                egui::Shape::Rect(r) => {
                    if r.rect.width() > 150.0 && r.rect.height() > 24.0 && r.fill.a() > 0 {
                        *saw_card_body_bg = true;
                    }
                }
                _ => {}
            }
        }

        for clipped in &out_clear.shapes {
            inspect_shape(
                &clipped.shape,
                tex.id(),
                &mut saw_opaque_avatar,
                &mut saw_opaque_foreground_text,
                &mut saw_shadow_text,
                &mut saw_card_body_bg,
            );
        }
        assert!(saw_opaque_avatar);
        assert!(saw_opaque_foreground_text);
        assert!(saw_shadow_text);
        assert!(
            !saw_card_body_bg,
            "card body background must be completely transparent at bg_alpha=0"
        );

        assert_eq!(scale_alpha(255, 0), 0);
        assert_eq!(scale_alpha(255, 128), 128);
        assert_eq!(scale_alpha(255, 255), 255);
        assert!(text_contrast_shadow(Color32::WHITE, 255).is_none());
        assert!(text_contrast_shadow(Color32::WHITE, 80).is_some());
    }

    #[test]
    fn live_feed_header_action_pills_fit_narrow_dock_without_overlapping() {
        let ctx = egui::Context::default();
        let mut pop_rect = Rect::NOTHING;
        let mut pin_rect = Rect::NOTHING;
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.set_width(248.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Live Feed").strong().size(12.5));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let _ = icon_button(
                            ui,
                            ObsIcon::Gear,
                            24.0,
                            ICON_IDLE,
                            BG_SURFACE,
                            "Live Feed Settings",
                        );
                        pin_rect = feed_header_action_pill(
                            ui,
                            Some(FeedHeaderGlyph::Pin),
                            Some("Pin"),
                            true,
                            false,
                            "Pin on top of all windows",
                        )
                        .rect;
                        pop_rect = feed_header_action_pill(
                            ui,
                            Some(FeedHeaderGlyph::PopOut),
                            Some("Pop Out"),
                            false,
                            true,
                            "Pop out Live Chat (stays above games)",
                        )
                        .rect;
                    });
                });
            });
        });
        assert!(pop_rect.width() >= 50.0 && pin_rect.width() >= 36.0);
        assert!(
            pop_rect.max.x <= pin_rect.min.x,
            "Pop Out and Pin buttons must not overlap at min dock width"
        );
        assert!(!out.shapes.is_empty());
    }

    #[test]
    fn live_feed_zoom_scales_chat_gift_follow_and_badge_cards_without_overflow_in_narrow_and_popout_widths()
     {
        let ctx = egui::Context::default();
        let avatar_img = ColorImage::from_rgba_unmultiplied([16, 16], &[240u8; 16 * 16 * 4]);
        let tex = ctx.load_texture("zoom_test_avatar", avatar_img, TextureOptions::LINEAR);
        let plain_style = LiveFeedStyle::standard(false);
        let hud_style = LiveFeedStyle::compile(LiveFeedStyle::HUD_CSS, false).unwrap();

        let mut feed = LiveFeedState::default();
        feed.populate_demo_preview();
        // Also test an extra-long chat line with high badge + fan tier to exercise wrapping at 200%+ zoom.
        feed.ingest_im_events(
            &serde_json::json!({
                "events": [
                    {
                        "kind": "chat",
                        "msgId": "long_1",
                        "userId": "99",
                        "username": "SuperLongViewerNickname99",
                        "text": "Mantap banget bang streamnya jernih lancar jaya tanpa patah-patah sedikitpun!",
                        "badgeLevel": 45,
                        "fanTier": "X",
                        "isFollower": true
                    }
                ]
            }),
            "",
        );
        let items: Vec<LiveFeedItem> = feed.items.into_iter().collect();
        assert!(items.iter().any(|i| i.kind == LiveFeedKind::Chat));
        assert!(items.iter().any(|i| i.kind == LiveFeedKind::Gift));
        assert!(items.iter().any(|i| i.kind == LiveFeedKind::Follow));
        assert!(items.iter().any(|i| i.badge_level >= 20));

        fn collect_shape_bounds(shape: &egui::Shape, max_x: &mut f32, text_rects: &mut Vec<Rect>) {
            match shape {
                egui::Shape::Vec(list) => {
                    for s in list {
                        collect_shape_bounds(s, max_x, text_rects);
                    }
                }
                egui::Shape::Text(t) => {
                    if t.override_text_color.is_none() {
                        let rect = t.galley.rect.translate(t.pos.to_vec2());
                        *max_x = max_x.max(rect.max.x);
                        text_rects.push(rect);
                    }
                }
                egui::Shape::Rect(r) if r.fill.a() > 0 || r.stroke.width > 0.0 => {
                    *max_x = max_x.max(r.rect.max.x);
                }
                _ => {}
            }
        }

        let featured = FeedCssPreset::FEATURED
            .map(|p| LiveFeedStyle::compile(p.feed_source(), false).unwrap());
        let presets =
            FeedCssPreset::NATIVE.map(|p| LiveFeedStyle::compile(p.css_source(), false).unwrap());
        // Verify both narrow Docked width (268px outer -> ~232px inner) and Pop-Out width (360px)
        // across Plain & Tactical HUD styles and Solid + Glass Pop-Out modes at 100%, 150%, and 200% zoom.
        for panel_w in [268.0_f32, 360.0_f32] {
            let layouts = ["card", "compact", "pill", "minimal", "ribbon"].map(|layout| {
                let css = format!(
                    ":root{{--layout:{layout}; --avatar-shape:rounded;
                  --card-gradient:#123,#456; --accent-bar:left;
                  --card-radius:8 0 4 2; --show-badge:false; --text-align:center;}}"
                );
                LiveFeedStyle::compile(&css, false).unwrap()
            });
            for (style_idx, style) in [&plain_style, &hud_style]
                .into_iter()
                .chain(layouts.iter())
                .chain(presets.iter())
                .chain(featured.iter())
                .enumerate()
            {
                let mut total_heights_by_zoom = Vec::new();
                for (zoom_pct, bg_alpha) in [(100u16, 255u8), (150u16, 120u8), (200u16, 0u8)] {
                    let s = crate::obs_model::LiveFeedSettings {
                        chat_zoom_pct: zoom_pct,
                        ..Default::default()
                    };
                    let zoom = s.chat_zoom_factor();
                    let mut total_stack_h = 0.0_f32;
                    let mut panel_right = 0.0_f32;
                    let raw = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            Pos2::ZERO,
                            Vec2::new(panel_w, 1800.0),
                        )),
                        ..Default::default()
                    };
                    let out = ctx.run(raw, |ctx| {
                        egui::CentralPanel::default()
                            .frame(
                                egui::Frame::new()
                                    .fill(Color32::TRANSPARENT)
                                    .inner_margin(Margin::symmetric(18, 8)),
                            )
                            .show(ctx, |ui| {
                                ui.set_width((panel_w - 36.0).max(160.0));
                                panel_right = ui.max_rect().max.x;
                                ui.spacing_mut().item_spacing.y =
                                    (8.0 * zoom).round().clamp(5.0, 20.0);
                                let start_y = ui.cursor().min.y;
                                for item in &items {
                                    let prev_bottom = ui.cursor().min.y;
                                    paint_live_feed_row(
                                        ui,
                                        item,
                                        style,
                                        Some(&tex),
                                        None,
                                        bg_alpha,
                                        zoom,
                                    );
                                    assert!(
                                        ui.cursor().min.y > prev_bottom,
                                        "each card row must advance vertical cursor cleanly without overlap"
                                    );
                                }
                                total_stack_h = ui.cursor().min.y - start_y;
                            });
                    });

                    let mut max_painted_x = 0.0_f32;
                    let mut text_rects = Vec::new();
                    for clipped in &out.shapes {
                        let eff_right = clipped.clip_rect.max.x;
                        let mut shape_max_x = 0.0_f32;
                        let mut local_texts = Vec::new();
                        collect_shape_bounds(&clipped.shape, &mut shape_max_x, &mut local_texts);
                        max_painted_x = max_painted_x.max(shape_max_x.min(eff_right));
                        for tr in local_texts {
                            text_rects.push(tr.intersect(clipped.clip_rect));
                        }
                    }
                    assert!(
                        max_painted_x <= panel_right + 1.5,
                        "card elements overflowed available width (max_x={max_painted_x}, panel_right={panel_right}, w={panel_w}, zoom={zoom_pct}%, style={style_idx})"
                    );
                    assert!(!text_rects.is_empty());
                    for idx_a in 0..text_rects.len() {
                        for idx_b in (idx_a + 1)..text_rects.len() {
                            let inter = text_rects[idx_a].intersect(text_rects[idx_b]);
                            assert!(
                                inter.width() <= 1.0 || inter.height() <= 1.0,
                                "text collision detected between {:?} and {:?} at w={panel_w}, zoom={zoom_pct}%",
                                text_rects[idx_a],
                                text_rects[idx_b]
                            );
                        }
                    }
                    total_heights_by_zoom.push(total_stack_h);
                }
                assert!(
                    total_heights_by_zoom[1] > total_heights_by_zoom[0] * 1.25
                        && total_heights_by_zoom[2] > total_heights_by_zoom[1] * 1.18,
                    "150% and 200% zoom must proportionally enlarge card stack height: {total_heights_by_zoom:?}",
                );
            }
        }
    }

    #[test]
    fn row2_zoom_controls_and_shortcuts_fit_narrow_widths_and_handle_ctrl_wheel_and_keys() {
        let ctx = egui::Context::default();
        let mut settings = crate::obs_model::LiveFeedSettings::default();

        // Check non-collision between Row 2 counters and Zoom controls across ultra-narrow (<235px),
        // docked min (248px), and pop-out (340px) inner widths.
        for inner_w in [210.0_f32, 248.0_f32, 340.0_f32] {
            let mut counters_right = 0.0_f32;
            let mut zoom_left = f32::MAX;
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(inner_w + 20.0, 120.0),
                )),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(inner_w);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = if inner_w < 260.0 { 6.0 } else { 10.0 };
                        for txt in ["1.2K", "24.5K", "950"] {
                            let r = ui.label(RichText::new(txt).size(11.0)).rect;
                            counters_right = counters_right.max(r.max.x);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            let _ = ui_feed_zoom_header_controls(ui, &mut settings, inner_w, None);
                            zoom_left = ui.cursor().max.x;
                        });
                    });
                });
            });
            assert!(
                counters_right <= zoom_left + 1.0,
                "Row 2 counters ({counters_right}) collided with zoom controls ({zoom_left}) at inner_w={inner_w}"
            );
        }

        // Test Ctrl+MouseWheel and Ctrl+Plus / Ctrl+Minus / Ctrl+0 inside vs outside Live Feed rect.
        let feed_rect = Rect::from_min_size(Pos2::new(600.0, 40.0), Vec2::new(300.0, 500.0));

        // 1. Prime context options, then verify Ctrl+Wheel outside Docked feed_rect is ignored.
        let mut outside_wheel = egui::RawInput::default();
        outside_wheel
            .events
            .push(egui::Event::PointerMoved(Pos2::new(100.0, 100.0)));
        outside_wheel.modifiers = egui::Modifiers::CTRL;
        outside_wheel.events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: Vec2::new(0.0, 1.0),
            modifiers: egui::Modifiers::CTRL,
        });
        let _ = ctx.run(outside_wheel, |ctx| {
            assert!(!handle_live_feed_zoom_input(
                ctx,
                feed_rect,
                false,
                false,
                &mut settings
            ));
        });
        assert_eq!(settings.effective_chat_zoom_pct(), 100);

        // 2. Hovering inside Live Feed + Ctrl+Wheel Up steps zoom +10% (100% -> 110%).
        let mut inside_wheel = egui::RawInput::default();
        inside_wheel
            .events
            .push(egui::Event::PointerMoved(Pos2::new(720.0, 200.0)));
        inside_wheel.modifiers = egui::Modifiers::CTRL;
        inside_wheel.events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: Vec2::new(0.0, 2.0),
            modifiers: egui::Modifiers::CTRL,
        });
        let _ = ctx.run(inside_wheel, |ctx| {
            assert!(handle_live_feed_zoom_input(
                ctx,
                feed_rect,
                false,
                false,
                &mut settings
            ));
        });
        assert_eq!(settings.effective_chat_zoom_pct(), 120);

        // 3. Ctrl+Equals / Ctrl+Minus / Ctrl+0 in Pop-Out mode step and reset cleanly.
        let pop_plus = egui::RawInput {
            modifiers: egui::Modifiers::CTRL,
            events: vec![egui::Event::Key {
                key: egui::Key::Equals,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL,
            }],
            ..Default::default()
        };
        let _ = ctx.run(pop_plus, |ctx| {
            assert!(handle_live_feed_zoom_input(
                ctx,
                feed_rect,
                true,
                false,
                &mut settings
            ));
        });
        assert_eq!(settings.effective_chat_zoom_pct(), 130);

        let pop_minus = egui::RawInput {
            modifiers: egui::Modifiers::CTRL,
            events: vec![egui::Event::Key {
                key: egui::Key::Minus,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL,
            }],
            ..Default::default()
        };
        let _ = ctx.run(pop_minus, |ctx| {
            assert!(handle_live_feed_zoom_input(
                ctx,
                feed_rect,
                true,
                false,
                &mut settings
            ));
        });
        assert_eq!(settings.effective_chat_zoom_pct(), 120);

        let pop_reset = egui::RawInput {
            modifiers: egui::Modifiers::CTRL,
            events: vec![egui::Event::Key {
                key: egui::Key::Num0,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL,
            }],
            ..Default::default()
        };
        let _ = ctx.run(pop_reset, |ctx| {
            assert!(handle_live_feed_zoom_input(
                ctx,
                feed_rect,
                true,
                false,
                &mut settings
            ));
        });
        assert_eq!(settings.effective_chat_zoom_pct(), 100);
    }

    fn build_realistic_300_item_feed() -> LiveFeedState {
        let mut feed = LiveFeedState::default();
        feed.connected = true;
        feed.transport = "ws".into();
        let long_chats = [
            "Bang ini setup OBS sama TikTok Studio Lite-nya gokil banget sih, gameplay 1080p60 mulus tapi CPU tetap adem. Boleh spill setting bitrate sama encoder-nya dong!",
            "Halo semua! Baru join live malam ini, suaranya jernih banget terus chat HUD-nya keliatan jelas walaupun di monitor kedua. Gas terus sampai subuh!",
            "Mantap banget bang tadi clutch 1v4 bersih banget tanpa patah-patah sedikitpun, lanjut ranked match berikutnya yuk sekalian mabar bareng viewer!",
            "Testing wrapped multi-line message with English and Bahasa Indonesia mixed together to force realistic line wrapping inside the 326px right dock panel.",
        ];
        let gifts = [
            ("5655", "Rose", 15, 15),
            ("5827", "Doughnut", 3, 90),
            ("7934", "Heart Me", 10, 10),
            ("6064", "GG", 25, 25),
            ("7123", "Galaxy", 1, 1000),
        ];
        let tiers = ["", "I", "II", "III", "V", "X"];
        let mut events = Vec::with_capacity(crate::obs_model::MAX_LIVE_FEED_ITEMS);
        for i in 0..crate::obs_model::MAX_LIVE_FEED_ITEMS {
            let uid = format!("user_{i}");
            let avatar = format!(
                "https://p16-sign-va.tiktokcdn.com/tos-maliva-avt-0068/avatar_{}.jpeg?x-expires=179999{:04}&x-signature=sig{:04}",
                i % 120,
                i,
                i
            );
            let ev = match i % 10 {
                0..=4 => serde_json::json!({
                    "kind": "chat",
                    "msgId": format!("bench_chat_{i}"),
                    "userId": uid,
                    "username": format!("ViewerLongName_{i:03}"),
                    "text": long_chats[i % long_chats.len()],
                    "avatarUrl": avatar,
                    "isFollower": i % 2 == 0,
                    "badgeLevel": ((i * 7) % 48) as u32,
                    "fanTier": tiers[i % tiers.len()],
                }),
                5 | 6 => {
                    let (gid, gname, cnt, dia) = gifts[i % gifts.len()];
                    serde_json::json!({
                        "kind": "gift",
                        "msgId": format!("bench_gift_{i}"),
                        "userId": uid,
                        "username": format!("TopGifter_{i:03}"),
                        "giftId": gid,
                        "giftName": gname,
                        "groupId": format!("grp_{i}"),
                        "count": cnt,
                        "diamonds": dia,
                        "isCombo": false,
                        "repeatEnd": true,
                        "avatarUrl": avatar,
                        "badgeLevel": ((i * 11) % 50) as u32,
                        "fanTier": tiers[(i + 2) % tiers.len()],
                    })
                }
                7 | 8 => serde_json::json!({
                    "kind": "join",
                    "msgId": format!("bench_join_{i}"),
                    "userId": uid,
                    "username": format!("NewJoiner_{i:03}"),
                    "avatarUrl": avatar,
                    "badgeLevel": (i % 15) as u32,
                }),
                _ => serde_json::json!({
                    "kind": "like",
                    "msgId": format!("bench_like_{i}"),
                    "userId": uid,
                    "username": format!("Liker_{i:03}"),
                    "count": 20 + (i % 50),
                    "avatarUrl": avatar,
                }),
            };
            events.push(ev);
        }
        let added = feed.ingest_im_events(&serde_json::json!({ "events": events }), "");
        assert_eq!(added, crate::obs_model::MAX_LIVE_FEED_ITEMS);
        assert_eq!(feed.items.len(), crate::obs_model::MAX_LIVE_FEED_ITEMS);
        feed
    }

    #[allow(clippy::too_many_arguments)]
    fn run_unvirtualized_scroll_frame(
        ctx: &egui::Context,
        feed: &LiveFeedState,
        feed_settings: &crate::obs_model::LiveFeedSettings,
        feed_style: &LiveFeedStyle,
        avatar_textures: &HashMap<String, TextureHandle>,
        avatar_failed: &HashMap<String, (Instant, u8)>,
        avatar_pending: &HashSet<String>,
        dock_w: f32,
        dock_h: f32,
    ) -> (usize, usize) {
        let mut avatars_to_fetch: Vec<(String, Vec<String>)> = Vec::new();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(dock_w, dock_h))),
            ..Default::default()
        };
        let out = ctx.run(raw, |ctx| {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(BG_DOCK)
                        .inner_margin(Margin::symmetric(10, 8)),
                )
                .show(ctx, |ui| {
                    let inner_w = ui.available_width();
                    let feed_h = (ui.available_height() - 96.0).max(90.0);
                    egui::Frame::new()
                        .fill(feed_background(feed_settings.light_cards))
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(8, 8))
                        .show(ui, |ui| {
                            ui.set_min_size(Vec2::new((inner_w - 18.0).max(160.0), feed_h - 18.0));
                            ui.set_max_height(feed_h - 18.0);
                            let chat_zoom = feed_settings.chat_zoom_factor();
                            egui::ScrollArea::vertical()
                                .id_salt("live_feed_scroll_unvirt")
                                .auto_shrink([false, false])
                                .stick_to_bottom(feed_settings.auto_scroll)
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y =
                                        (8.0 * chat_zoom).round().clamp(5.0, 20.0);
                                    for item in &feed.items {
                                        if !feed_settings.matches(item.kind) {
                                            continue;
                                        }
                                        let canon_key = canonical_avatar_key(&item.avatar_url);
                                        let avatar_tex = if item.avatar_url.is_empty() {
                                            None
                                        } else if let Some(tex) = avatar_textures
                                            .get(&item.avatar_url)
                                            .or_else(|| avatar_textures.get(canon_key))
                                        {
                                            Some(tex)
                                        } else {
                                            let retry_blocked = avatar_failed
                                                .get(&item.avatar_url)
                                                .or_else(|| avatar_failed.get(canon_key))
                                                .is_some_and(|(at, tries)| {
                                                    *tries >= 3
                                                        || at.elapsed() < Duration::from_secs(12)
                                                });
                                            if !avatar_pending.contains(&item.avatar_url)
                                                && !avatar_pending.contains(canon_key)
                                                && !retry_blocked
                                                && !avatars_to_fetch.iter().any(|(u, _)| {
                                                    u == &item.avatar_url
                                                        || canonical_avatar_key(u) == canon_key
                                                })
                                            {
                                                avatars_to_fetch.push((
                                                    item.avatar_url.clone(),
                                                    item.avatar_fallback_urls.clone(),
                                                ));
                                            }
                                            None
                                        };
                                        paint_live_feed_row(
                                            ui, item, feed_style, avatar_tex, None, 255, chat_zoom,
                                        );
                                    }
                                });
                        });
                });
        });
        (out.shapes.len(), avatars_to_fetch.len())
    }

    struct VirtualizedFrameOutput {
        stats: LiveFeedViewportRenderStats,
        shapes: usize,
        avatars_to_fetch: Vec<(String, String, Vec<String>)>,
    }

    #[allow(clippy::too_many_arguments)]
    fn run_virtualized_scroll_frame(
        ctx: &egui::Context,
        feed: &mut LiveFeedState,
        feed_settings: &crate::obs_model::LiveFeedSettings,
        feed_style: &LiveFeedStyle,
        avatar_textures: &HashMap<String, TextureHandle>,
        avatar_failed: &HashMap<String, (Instant, u8)>,
        avatar_pending: &HashSet<String>,
        bg_alpha: u8,
        is_live: bool,
        dock_w: f32,
        dock_h: f32,
        extra_events: Vec<egui::Event>,
    ) -> VirtualizedFrameOutput {
        let mut avatars_to_fetch: Vec<(String, String, Vec<String>)> = Vec::new();
        let mut stats = LiveFeedViewportRenderStats::default();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(dock_w, dock_h))),
            events: extra_events,
            ..Default::default()
        };
        let out = ctx.run(raw, |ctx| {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(if bg_alpha == 0 {
                            Color32::TRANSPARENT
                        } else {
                            BG_DOCK
                        })
                        .inner_margin(Margin::symmetric(10, 8)),
                )
                .show(ctx, |ui| {
                    let inner_w = ui.available_width();
                    let feed_h = (ui.available_height() - 96.0).max(90.0);
                    egui::Frame::new()
                        .fill(if bg_alpha == 0 {
                            Color32::TRANSPARENT
                        } else {
                            feed_background(feed_settings.light_cards)
                        })
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(8, 8))
                        .show(ui, |ui| {
                            ui.set_min_size(Vec2::new((inner_w - 18.0).max(160.0), feed_h - 18.0));
                            ui.set_max_height(feed_h - 18.0);
                            stats = render_live_feed_scroll_area(
                                ui,
                                feed,
                                feed_settings,
                                feed_style,
                                avatar_textures,
                                avatar_failed,
                                avatar_pending,
                                &mut avatars_to_fetch,
                                bg_alpha,
                                is_live,
                            );
                        });
                });
        });
        let shapes = out.shapes.len();
        VirtualizedFrameOutput {
            stats,
            shapes,
            avatars_to_fetch,
        }
    }

    #[test]
    fn benchmark_live_feed_300_items_before_and_after() {
        let base_feed = build_realistic_300_item_feed();
        let hud_style = LiveFeedStyle::compile(LiveFeedStyle::HUD_CSS, false).unwrap();
        let dock_w = 326.0_f32;
        let dock_h = 680.0_f32;

        for zoom_pct in [100u16, 130u16] {
            let avatar_img = ColorImage::from_rgba_unmultiplied([16, 16], &[200u8; 16 * 16 * 4]);
            let avatar_failed: HashMap<String, (Instant, u8)> = HashMap::new();
            let avatar_pending: HashSet<String> = HashSet::new();
            let settings = crate::obs_model::LiveFeedSettings {
                chat_zoom_pct: zoom_pct,
                pin_join_bar: false,
                ..Default::default()
            };

            // BEFORE: unvirtualized ScrollArea::show (lays out all 300 rows every frame).
            let ctx_before = egui::Context::default();
            let mut tex_before = HashMap::new();
            for i in (0..120).filter(|i| i % 5 != 0) {
                let canon = format!(
                    "https://p16-sign-va.tiktokcdn.com/tos-maliva-avt-0068/avatar_{i}.jpeg"
                );
                let tex = ctx_before.load_texture(
                    format!("bench_av_b_{i}"),
                    avatar_img.clone(),
                    TextureOptions::LINEAR,
                );
                tex_before.insert(canon, tex);
            }
            for _ in 0..5 {
                let _ = run_unvirtualized_scroll_frame(
                    &ctx_before,
                    &base_feed,
                    &settings,
                    &hud_style,
                    &tex_before,
                    &avatar_failed,
                    &avatar_pending,
                    dock_w,
                    dock_h,
                );
            }
            let frames = 40usize;
            let start_before = Instant::now();
            let mut before_shapes = 0;
            let mut before_fetches = 0;
            for _ in 0..frames {
                let (s, f) = run_unvirtualized_scroll_frame(
                    &ctx_before,
                    &base_feed,
                    &settings,
                    &hud_style,
                    &tex_before,
                    &avatar_failed,
                    &avatar_pending,
                    dock_w,
                    dock_h,
                );
                before_shapes = s;
                before_fetches = f;
            }
            let before_ms = start_before.elapsed().as_secs_f64() * 1000.0 / frames as f64;

            // AFTER: virtualized ScrollArea::show_viewport + FeedHeightCache.
            let mut virt_feed = base_feed.clone();
            let ctx_after = egui::Context::default();
            let mut tex_after = HashMap::new();
            for i in (0..120).filter(|i| i % 5 != 0) {
                let canon = format!(
                    "https://p16-sign-va.tiktokcdn.com/tos-maliva-avt-0068/avatar_{i}.jpeg"
                );
                let tex = ctx_after.load_texture(
                    format!("bench_av_a_{i}"),
                    avatar_img.clone(),
                    TextureOptions::LINEAR,
                );
                tex_after.insert(canon, tex);
            }
            for _ in 0..5 {
                let _ = run_virtualized_scroll_frame(
                    &ctx_after,
                    &mut virt_feed,
                    &settings,
                    &hud_style,
                    &tex_after,
                    &avatar_failed,
                    &avatar_pending,
                    255,
                    true,
                    dock_w,
                    dock_h,
                    Vec::new(),
                );
            }
            let start_after = Instant::now();
            let mut after_stats = LiveFeedViewportRenderStats::default();
            let mut after_shapes = 0;
            let mut after_fetches = 0;
            for _ in 0..frames {
                let frame = run_virtualized_scroll_frame(
                    &ctx_after,
                    &mut virt_feed,
                    &settings,
                    &hud_style,
                    &tex_after,
                    &avatar_failed,
                    &avatar_pending,
                    255,
                    true,
                    dock_w,
                    dock_h,
                    Vec::new(),
                );
                after_stats = frame.stats;
                after_shapes = frame.shapes;
                after_fetches = frame.avatars_to_fetch.len();
            }
            let after_ms = start_after.elapsed().as_secs_f64() * 1000.0 / frames as f64;
            let speedup = before_ms / after_ms.max(1e-6);

            eprintln!(
                "[LIVE FEED 300-ITEM BENCH zoom={zoom_pct}% width={dock_w}px] BEFORE={before_ms:.3} ms/frame (rows=300, shapes={before_shapes}, avatars_req={before_fetches}) -> AFTER={after_ms:.3} ms/frame (rows={}, shapes={after_shapes}, avatars_req={after_fetches}) | speedup={speedup:.1}x",
                after_stats.rendered_count,
            );

            assert_eq!(after_stats.matched_count, 300);
            assert!(
                after_stats.rendered_count > 0 && after_stats.rendered_count <= 32,
                "virtualized viewport must render only visible + overscan rows, got {}",
                after_stats.rendered_count
            );
            assert!(
                after_fetches < before_fetches,
                "lazy avatar fetch must only request rendered rows ({after_fetches} vs {before_fetches})"
            );
            assert!(
                after_ms < before_ms,
                "virtualized feed ({after_ms:.3} ms) must be faster than unvirtualized ({before_ms:.3} ms)"
            );
        }
    }

    #[test]
    fn sanitize_unicode_display_preserves_scripts_and_strips_invisible_tofu_marks() {
        let raw = "꧁\u{FE0F} Huszzke\u{200B} ꧂ こんにちは 한국어 ꦲꦤꦕꦫꦏ";
        let clean = sanitize_unicode_display(raw);
        assert_eq!(clean, "꧁ Huszzke ꧂ こんにちは 한국어 ꦲꦤꦕꦫꦏ");
        assert!(matches!(
            sanitize_unicode_display("Plain ASCII"),
            Cow::Borrowed("Plain ASCII")
        ));
    }

    #[test]
    fn virtualized_live_feed_preserves_stick_to_bottom_filters_empty_state_lazy_avatars_and_cache()
    {
        let mut feed = build_realistic_300_item_feed();
        let hud_style = LiveFeedStyle::compile(LiveFeedStyle::HUD_CSS, false).unwrap();
        let light_style = LiveFeedStyle::compile(LiveFeedStyle::HUD_CSS, true).unwrap();
        let ctx = egui::Context::default();
        let avatar_textures = HashMap::new();
        let avatar_failed = HashMap::new();
        let avatar_pending = HashSet::new();
        let mut settings = crate::obs_model::LiveFeedSettings {
            chat_zoom_pct: 130,
            auto_scroll: true,
            pin_join_bar: false,
            ..Default::default()
        };

        // 1. Settle stick_to_bottom on 300 items and verify only bottom rows + overscan render.
        let mut last_stats = LiveFeedViewportRenderStats::default();
        let mut last_fetches = Vec::new();
        for _ in 0..5 {
            let frame = run_virtualized_scroll_frame(
                &ctx,
                &mut feed,
                &settings,
                &hud_style,
                &avatar_textures,
                &avatar_failed,
                &avatar_pending,
                255,
                true,
                326.0,
                680.0,
                Vec::new(),
            );
            last_stats = frame.stats;
            last_fetches = frame.avatars_to_fetch;
        }
        assert_eq!(last_stats.matched_count, 300);
        assert!(last_stats.rendered_count >= 5 && last_stats.rendered_count <= 24);
        assert!(
            last_fetches.len() <= last_stats.rendered_count,
            "lazy avatar fetches ({}) must never exceed rendered rows ({})",
            last_fetches.len(),
            last_stats.rendered_count
        );
        // The very last item (index 299) must have been measured & cached at the bottom.
        let last_seq = feed.item_seq(299);
        assert!(
            feed.height_cache.get(last_seq).is_some(),
            "stick_to_bottom must measure and render the newest item at the bottom"
        );
        // An offscreen item at the top (index 50) must NOT be fetched or cached while at bottom.
        let far_top_seq = feed.item_seq(50);
        assert!(feed.height_cache.get(far_top_seq).is_none());

        // 2. Push a new item while stuck to bottom -> newest item renders & caches cleanly.
        feed.push_host_chat("Host", "", "Live check newest message at bottom!");
        for _ in 0..3 {
            let _ = run_virtualized_scroll_frame(
                &ctx,
                &mut feed,
                &settings,
                &hud_style,
                &avatar_textures,
                &avatar_failed,
                &avatar_pending,
                255,
                true,
                326.0,
                680.0,
                Vec::new(),
            );
        }
        let newest_seq = feed.item_seq(feed.items.len() - 1);
        assert!(
            feed.height_cache.get(newest_seq).is_some(),
            "newly appended host chat must stay visible under stick_to_bottom"
        );

        // 3. Filter change invalidates height cache and narrows matched items cleanly.
        settings.filter = LiveFeedFilter::Gifts;
        let gift_frame = run_virtualized_scroll_frame(
            &ctx,
            &mut feed,
            &settings,
            &hud_style,
            &avatar_textures,
            &avatar_failed,
            &avatar_pending,
            255,
            true,
            326.0,
            680.0,
            Vec::new(),
        );
        assert!(gift_frame.stats.matched_count > 0 && gift_frame.stats.matched_count < 300);
        // After narrowing from 300 to ~60 gifts, a second frame settles cleanly into the gift rows.
        let gift_frame2 = run_virtualized_scroll_frame(
            &ctx,
            &mut feed,
            &settings,
            &hud_style,
            &avatar_textures,
            &avatar_failed,
            &avatar_pending,
            255,
            true,
            326.0,
            680.0,
            Vec::new(),
        );
        assert!(gift_frame2.stats.rendered_count > 0);

        // 4. Changing zoom, width, or light/dark style invalidates cached heights.
        let prev_key = feed.height_cache.layout_key();
        settings.light_cards = true;
        settings.chat_zoom_pct = 150;
        let _ = run_virtualized_scroll_frame(
            &ctx,
            &mut feed,
            &settings,
            &light_style,
            &avatar_textures,
            &avatar_failed,
            &avatar_pending,
            0, // Pop-Out Glass clear background
            true,
            360.0,
            620.0,
            Vec::new(),
        );
        assert_ne!(feed.height_cache.layout_key(), prev_key);

        // 5. Empty-state text when filter excludes all items.
        settings.show_gifts = false;
        let empty_frame = run_virtualized_scroll_frame(
            &ctx,
            &mut feed,
            &settings,
            &light_style,
            &avatar_textures,
            &avatar_failed,
            &avatar_pending,
            255,
            false,
            326.0,
            680.0,
            Vec::new(),
        );
        assert_eq!(empty_frame.stats.matched_count, 0);
        assert_eq!(empty_frame.stats.rendered_count, 0);
        assert!(empty_frame.avatars_to_fetch.is_empty());
        assert!(
            empty_frame.shapes > 0,
            "empty-state prompt must still render"
        );
    }

    #[test]
    fn virtualized_live_feed_matches_unvirtualized_height_and_handles_scroll_and_eviction() {
        let mut feed = build_realistic_300_item_feed();
        let hud_style = LiveFeedStyle::compile(LiveFeedStyle::HUD_CSS, false).unwrap();
        let dock_w = 326.0_f32;
        let dock_h = 680.0_f32;
        let settings = crate::obs_model::LiveFeedSettings {
            chat_zoom_pct: 100,
            auto_scroll: false,
            ..Default::default()
        };
        let avatar_textures = HashMap::new();
        let avatar_failed = HashMap::new();
        let avatar_pending = HashSet::new();

        // Measure exact unvirtualized height on a 25-item subset to verify spacer math parity.
        let mut small_feed = LiveFeedState::default();
        for item in feed.items.iter().take(25).cloned() {
            let _ = small_feed.ingest_im_events(
                &serde_json::json!({
                    "events": [{
                        "kind": "chat",
                        "msgId": item.id,
                        "userId": item.user_id,
                        "username": item.username,
                        "text": if item.text.is_empty() { "Halo guys!" } else { item.text.as_str() },
                        "badgeLevel": item.badge_level,
                    }]
                }),
                "",
            );
        }
        let ctx_unvirt = egui::Context::default();
        let mut unvirt_h = 0.0_f32;
        let raw_tall = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(dock_w, 4000.0))),
            ..Default::default()
        };
        let _ = ctx_unvirt.run(raw_tall.clone(), |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().inner_margin(Margin::symmetric(10, 8)))
                .show(ctx, |ui| {
                    let inner_w = ui.available_width();
                    egui::Frame::new()
                        .inner_margin(Margin::symmetric(8, 8))
                        .show(ui, |ui| {
                            ui.set_min_size(Vec2::new((inner_w - 18.0).max(160.0), 3800.0));
                            egui::ScrollArea::vertical()
                                .id_salt("live_feed_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 8.0;
                                    let start_y = ui.cursor().min.y;
                                    for item in &small_feed.items {
                                        let _ = paint_live_feed_row(
                                            ui, item, &hud_style, None, None, 255, 1.0,
                                        );
                                    }
                                    unvirt_h = (ui.cursor().min.y - start_y - 8.0).max(0.0);
                                });
                        });
                });
        });

        // Warm all 25 rows in the tall viewport, then verify virtualized total height matches
        // unvirtualized height when rendering inside a short 420px docked viewport.
        let ctx_virt = egui::Context::default();
        let _ = run_virtualized_scroll_frame(
            &ctx_virt,
            &mut small_feed,
            &settings,
            &hud_style,
            &avatar_textures,
            &avatar_failed,
            &avatar_pending,
            255,
            true,
            dock_w,
            4000.0,
            Vec::new(),
        );
        let short_frame = run_virtualized_scroll_frame(
            &ctx_virt,
            &mut small_feed,
            &settings,
            &hud_style,
            &avatar_textures,
            &avatar_failed,
            &avatar_pending,
            255,
            true,
            dock_w,
            420.0,
            Vec::new(),
        );
        assert!(
            (short_frame.stats.total_content_height - unvirt_h).abs() <= 1.5,
            "virtualized total height ({}) must match unvirtualized height ({unvirt_h})",
            short_frame.stats.total_content_height
        );
        assert!(
            short_frame.stats.rendered_count < 25,
            "short 420px viewport must skip offscreen rows (rendered {})",
            short_frame.stats.rendered_count
        );

        // Verify scrolling down in a 300-item feed with auto_scroll=false renders mid-list rows
        // and evicting oldest items shrinks/keeps height_cache strictly <= MAX_LIVE_FEED_ITEMS.
        let ctx_scroll = egui::Context::default();
        let _ = run_virtualized_scroll_frame(
            &ctx_scroll,
            &mut feed,
            &settings,
            &hud_style,
            &avatar_textures,
            &avatar_failed,
            &avatar_pending,
            255,
            true,
            dock_w,
            dock_h,
            Vec::new(),
        );
        let top_seq = feed.item_seq(0);
        assert!(feed.height_cache.get(top_seq).is_some());

        // Scroll downward with mouse wheel inside the feed area.
        let scroll_events = vec![
            egui::Event::PointerMoved(Pos2::new(dock_w * 0.5, dock_h * 0.5)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, -900.0),
                modifiers: egui::Modifiers::NONE,
            },
        ];
        for _ in 0..3 {
            let _ = run_virtualized_scroll_frame(
                &ctx_scroll,
                &mut feed,
                &settings,
                &hud_style,
                &avatar_textures,
                &avatar_failed,
                &avatar_pending,
                255,
                true,
                dock_w,
                dock_h,
                scroll_events.clone(),
            );
        }
        assert!(
            feed.height_cache.len() <= crate::obs_model::MAX_LIVE_FEED_ITEMS,
            "height_cache must remain bounded"
        );

        // Evict all original 300 items by pushing 300 new host chats -> old seq evicted cleanly.
        for i in 0..crate::obs_model::MAX_LIVE_FEED_ITEMS {
            feed.push_host_chat("Host", "", &format!("evict_check_{i}"));
        }
        assert!(feed.height_cache.get(top_seq).is_none());
        assert!(feed.height_cache.len() <= crate::obs_model::MAX_LIVE_FEED_ITEMS);
    }
}
