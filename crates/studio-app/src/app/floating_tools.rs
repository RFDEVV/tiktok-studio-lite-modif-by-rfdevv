//! Detached always-on-top tools that can live outside the main window while streaming:
//! the host speaking box (type, Enter, spoken, cleared) and the floating soundboard.

use super::*;
use crate::obs_model::{canonical_avatar_key, try_reserve_avatar_pending};
use std::time::Instant;

const HOST_BOX_ID: &str = "rfdevv_host_say_v1";
const SUBATHON_ID: &str = "rfdevv_subathon_v1";
const SPOTLIGHT_ID: &str = "rfdevv_spotlight_v1";
const BUBBLES_ID: &str = "rfdevv_bubbles_v1";
const SOUNDBOARD_ID: &str = "rfdevv_soundboard_v1";

impl StudioLiteApp {
    pub(in crate::app) fn ui_floating_tools(&mut self, ctx: &egui::Context) {
        if self.host_say_open {
            self.ui_host_say_window(ctx);
        }
        if self.soundboard_window_open {
            self.ui_soundboard_window(ctx);
        }
        if self.bubbles_window_open {
            self.ui_bubbles_window(ctx);
        }
        if self.profile.subathon.window_open {
            self.ui_subathon_window(ctx);
        }
        if self.gift_runtime.tick(Instant::now()) {
            self.ui_spotlight_window(ctx);
        }
    }

    fn ui_subathon_window(&mut self, ctx: &egui::Context) {
        let s = self.profile.subathon.clone();
        let size = f32::from(s.text_size);
        let builder = egui::ViewportBuilder::default()
            .with_title("Subathon timer")
            .with_inner_size([size * 5.2 + 40.0, size * 1.9 + 30.0])
            .with_min_inner_size([140.0, 60.0])
            .with_always_on_top()
            .with_decorations(false)
            .with_transparent(s.transparent);
        let id = egui::ViewportId::from_hash_of(SUBATHON_ID);
        ctx.show_viewport_immediate(id, builder, |vp, _| {
            if vp.input(|i| i.viewport().close_requested()) {
                self.profile.subathon.window_open = false;
                return;
            }
            let now = Instant::now();
            let [r, g, b] = s.text_color;
            let color = egui::Color32::from_rgb(r, g, b);
            let left = self.subathon.remaining_secs();
            let low = left <= 60 && self.subathon.is_running();
            let frame = if s.transparent {
                egui::Frame::NONE
            } else {
                egui::Frame::NONE.fill(egui::Color32::from_rgb(14, 18, 27))
            };
            egui::CentralPanel::default().frame(frame).show(vp, |ui| {
                let area = ui.max_rect();
                let drag = ui.interact(
                    area,
                    ui.id().with("sub_drag"),
                    egui::Sense::click_and_drag(),
                );
                if drag.drag_started() {
                    vp.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                drag.context_menu(|ui| {
                    if ui.button("Close timer window").clicked() {
                        self.profile.subathon.window_open = false;
                        ui.close_menu();
                    }
                });
                ui.painter().text(
                    area.center() - egui::vec2(0.0, if s.show_label { size * 0.18 } else { 0.0 }),
                    egui::Align2::CENTER_CENTER,
                    crate::subathon::format_hms(left),
                    egui::FontId::monospace(size),
                    if low {
                        egui::Color32::from_rgb(255, 90, 90)
                    } else {
                        color
                    },
                );
                if s.show_label {
                    let mut y = area.center().y + size * 0.55;
                    for (t, text) in self.subathon.recent.iter().rev() {
                        let age = now.duration_since(*t).as_secs_f32();
                        let a = ((4.0 - age) / 1.0).clamp(0.0, 1.0);
                        ui.painter().text(
                            egui::pos2(area.center().x, y),
                            egui::Align2::CENTER_CENTER,
                            text,
                            egui::FontId::proportional(size * 0.32),
                            egui::Color32::from_rgba_unmultiplied(120, 255, 170, (a * 255.0) as u8),
                        );
                        y += size * 0.34;
                        if y > area.bottom() {
                            break;
                        }
                    }
                }
            });
            vp.request_repaint_after(Duration::from_millis(250));
        });
    }

    fn ui_spotlight_window(&mut self, ctx: &egui::Context) {
        let Some(card) = self.gift_runtime.current.clone() else {
            return;
        };
        self.request_overlay_image(&card.avatar_url);
        self.request_overlay_image(&card.gift_icon_url);
        let builder = egui::ViewportBuilder::default()
            .with_title("Gift spotlight")
            .with_maximized(true)
            .with_always_on_top()
            .with_decorations(false)
            .with_transparent(true)
            .with_mouse_passthrough(true);
        let id = egui::ViewportId::from_hash_of(SPOTLIGHT_ID);
        ctx.show_viewport_immediate(id, builder, |vp, _| {
            let age = card.started.elapsed().as_secs_f32();
            let life = f32::from(card.secs);
            let alpha = crate::bubbles::bubble_alpha(age, life);
            let a = |v: u8| (f32::from(v) * alpha) as u8;
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(vp, |ui| {
                    let r = ui.max_rect();
                    let p = ui.painter();
                    p.rect_filled(r, 0.0, egui::Color32::from_black_alpha(a(190)));
                    let side = (r.height() * 0.42).min(r.width() * 0.6);
                    let c = egui::pos2(r.center().x, r.center().y - side * 0.18);
                    let box_r = egui::Rect::from_center_size(c, egui::vec2(side, side));
                    match self
                        .avatar_textures
                        .get(canonical_avatar_key(&card.avatar_url))
                    {
                        Some(t) if !card.avatar_url.is_empty() => {
                            egui::Image::new((t.id(), box_r.size()))
                                .corner_radius(side / 2.0)
                                .tint(egui::Color32::from_white_alpha(a(255)))
                                .paint_at(ui, box_r);
                        }
                        _ => {
                            p.circle_filled(
                                c,
                                side / 2.0,
                                egui::Color32::from_rgba_unmultiplied(70, 140, 255, a(200)),
                            );
                        }
                    }
                    p.circle_stroke(
                        c,
                        side / 2.0,
                        egui::Stroke::new(
                            side * 0.02,
                            egui::Color32::from_rgba_unmultiplied(255, 255, 255, a(230)),
                        ),
                    );
                    let name_y = c.y + side / 2.0 + side * 0.08;
                    p.text(
                        egui::pos2(c.x, name_y),
                        egui::Align2::CENTER_TOP,
                        &card.name,
                        egui::FontId::proportional(side * 0.14),
                        egui::Color32::from_white_alpha(a(255)),
                    );
                    p.text(
                        egui::pos2(c.x, name_y + side * 0.18),
                        egui::Align2::CENTER_TOP,
                        format!("{} x{}", card.gift, card.count.max(1)),
                        egui::FontId::proportional(side * 0.09),
                        egui::Color32::from_rgba_unmultiplied(255, 214, 90, a(255)),
                    );
                    if let Some(t) = self
                        .avatar_textures
                        .get(canonical_avatar_key(&card.gift_icon_url))
                        && !card.gift_icon_url.is_empty()
                    {
                        let g = side * 0.2;
                        let gr = egui::Rect::from_center_size(
                            egui::pos2(c.x, name_y + side * 0.42),
                            egui::vec2(g, g),
                        );
                        egui::Image::new((t.id(), gr.size()))
                            .tint(egui::Color32::from_white_alpha(a(255)))
                            .paint_at(ui, gr);
                    }
                });
            vp.request_repaint_after(Duration::from_millis(33));
        });
    }

    fn request_overlay_image(&mut self, url: &str) {
        let key = canonical_avatar_key(url).to_string();
        if url.is_empty() || self.avatar_textures.contains_key(&key) {
            return;
        }
        let blocked = self
            .avatar_failed
            .get(&key)
            .is_some_and(|(at, tries)| *tries >= 3 || at.elapsed() < Duration::from_secs(12));
        if blocked {
            return;
        }
        if let Some(client) = self.bridge.clone()
            && try_reserve_avatar_pending(&mut self.avatar_pending, key.clone())
            && self
                .avatar_worker_tx
                .try_send(ImageRequest {
                    client: Some(client),
                    url: url.to_string(),
                    fallbacks: Vec::new(),
                    gift_cache: None,
                })
                .is_err()
        {
            self.avatar_pending.remove(&key);
        }
    }

    fn ui_bubbles_window(&mut self, ctx: &egui::Context) {
        let builder = egui::ViewportBuilder::default()
            .with_title("Comment bubbles")
            .with_inner_size([self.bubble_box.x, self.bubble_box.y])
            .with_min_inner_size([200.0, 140.0])
            .with_always_on_top()
            .with_decorations(false)
            .with_active(false)
            .with_transparent(true);
        let id = egui::ViewportId::from_hash_of(BUBBLES_ID);
        ctx.show_viewport_immediate(id, builder, |vp, _| {
            if vp.input(|i| i.viewport().close_requested()) {
                self.bubbles_window_open = false;
                return;
            }
            let mut st = (*vp.style()).clone();
            st.visuals.panel_fill = egui::Color32::TRANSPARENT;
            st.visuals.extreme_bg_color = egui::Color32::TRANSPARENT;
            st.visuals.faint_bg_color = egui::Color32::TRANSPARENT;
            st.visuals.code_bg_color = egui::Color32::TRANSPARENT;
            st.visuals.window_fill = egui::Color32::TRANSPARENT;
            st.visuals.window_stroke = egui::Stroke::NONE;
            st.visuals.widgets.noninteractive.bg_fill = egui::Color32::TRANSPARENT;
            st.visuals.widgets.noninteractive.weak_bg_fill = egui::Color32::TRANSPARENT;
            st.visuals.widgets.inactive.bg_fill = egui::Color32::TRANSPARENT;
            vp.set_style(st);
            let edit = self.bubbles_edit;
            let now = Instant::now();
            let alive = self.bubble_layer.tick(now, &self.profile.bubbles);
            let settings = self.profile.bubbles.clone();
            let style = self.bubble_layer.style(&settings.css);
            // Click-through everywhere except right above a bubble, so the host's game or
            // editor keeps working and bubbles stay clickable. While dragging, keep the
            // window interactive even when the cursor outruns the bubble.
            let pointer_down = vp.input(|i| i.pointer.any_down());
            if !pointer_down {
                self.bubble_dragging = false;
            }
            let cursor_over = {
                let ppp = vp.pixels_per_point();
                let inner = vp.input(|i| i.viewport().inner_rect);
                match (crate::win_client::cursor_pos(), inner) {
                    (Some((cx, cy)), Some(inner)) => {
                        let local = egui::pos2(
                            cx as f32 / ppp - inner.min.x,
                            cy as f32 / ppp - inner.min.y,
                        );
                        self.bubble_rects
                            .iter()
                            .any(|r| r.expand(6.0).contains(local))
                    }
                    _ => false,
                }
            };
            let passthrough = !edit && !self.bubble_dragging && !cursor_over;
            vp.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(passthrough));
            // Gather the textures first so the painter only borrows immutable state.
            let wanted: Vec<(String, String)> = self
                .bubble_layer
                .bubbles
                .iter()
                .map(|b| (b.avatar_url.clone(), b.gift_icon_url.clone()))
                .collect();
            for (a, g) in &wanted {
                if settings.avatars {
                    self.request_overlay_image(a);
                }
                self.request_overlay_image(g);
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(egui::Color32::TRANSPARENT))
                .show(vp, |ui| {
                    let area = ui.max_rect();
                    self.bubble_box = area.size();
                    if edit {
                        ui.painter().rect_stroke(
                            area.shrink(1.0),
                            10.0,
                            egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(70, 140, 255)),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            area.center_top() + egui::vec2(0.0, 10.0),
                            egui::Align2::CENTER_TOP,
                            "Bubble area - drag to move, pull edges to resize",
                            egui::FontId::proportional(12.0),
                            egui::Color32::from_white_alpha(160),
                        );
                        let drag =
                            ui.interact(area, ui.id().with("bubble_drag"), egui::Sense::drag());
                        if drag.drag_started() {
                            vp.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                        let close = egui::Rect::from_min_size(
                            area.right_top() + egui::vec2(-34.0, 6.0),
                            egui::vec2(28.0, 22.0),
                        );
                        let resp =
                            ui.interact(close, ui.id().with("bubble_close"), egui::Sense::click());
                        ui.painter().rect_filled(
                            close,
                            6.0,
                            if resp.hovered() {
                                egui::Color32::from_rgb(200, 60, 60)
                            } else {
                                egui::Color32::from_white_alpha(28)
                            },
                        );
                        ui.painter().text(
                            close.center(),
                            egui::Align2::CENTER_CENTER,
                            "x",
                            egui::FontId::proportional(14.0),
                            egui::Color32::WHITE,
                        );
                        if resp.clicked() {
                            self.bubbles_window_open = false;
                        }
                        let grip = egui::Rect::from_min_size(
                            area.right_bottom() - egui::vec2(22.0, 22.0),
                            egui::vec2(22.0, 22.0),
                        );
                        let g = ui.interact(grip, ui.id().with("bubble_grip"), egui::Sense::drag());
                        for k in 1..=3 {
                            let o = k as f32 * 5.0;
                            ui.painter().line_segment(
                                [
                                    grip.right_bottom() - egui::vec2(o + 2.0, 3.0),
                                    grip.right_bottom() - egui::vec2(3.0, o + 2.0),
                                ],
                                egui::Stroke::new(1.5_f32, egui::Color32::from_white_alpha(140)),
                            );
                        }
                        if g.drag_started() {
                            vp.send_viewport_cmd(egui::ViewportCommand::BeginResize(
                                egui::ResizeDirection::SouthEast,
                            ));
                        }
                    }
                    let mut bubbles = std::mem::take(&mut self.bubble_layer.bubbles);
                    let mut rects = Vec::with_capacity(bubbles.len());
                    let mut dragging = false;
                    for b in &mut bubbles {
                        let lay = crate::bubbles::layout_bubble(ui, area, b, &settings, &style);
                        dragging |= crate::bubbles::interact_bubble(ui, area, b, &lay, now);
                        if b.dying.is_none() {
                            rects.push(lay.rect.translate(-area.min.to_vec2()));
                        }
                        let get = |u: &str| {
                            (!u.is_empty())
                                .then(|| self.avatar_textures.get(canonical_avatar_key(u)))
                                .flatten()
                        };
                        let tex = crate::bubbles::BubbleTextures {
                            avatar: get(&b.avatar_url),
                            gift: get(&b.gift_icon_url),
                        };
                        crate::bubbles::paint_bubble(
                            ui, area, b, &lay, &settings, &style, &tex, now,
                        );
                    }
                    self.bubble_layer.bubbles = bubbles;
                    self.bubble_rects = rects;
                    if dragging {
                        self.bubble_dragging = true;
                    }
                });
            if alive {
                let fast = self.bubble_dragging || self.bubble_layer.animating(now);
                vp.request_repaint_after(Duration::from_millis(if fast { 16 } else { 33 }));
            } else if edit {
                vp.request_repaint_after(Duration::from_millis(500));
            }
        });
    }

    fn ui_host_say_window(&mut self, ctx: &egui::Context) {
        let transparent = self.profile.tts.host_box_transparent;
        let builder = egui::ViewportBuilder::default()
            .with_title("Host speaking box")
            .with_inner_size([520.0, 96.0])
            .with_min_inner_size([260.0, 64.0])
            .with_always_on_top()
            .with_decorations(!transparent)
            .with_transparent(transparent);
        let id = egui::ViewportId::from_hash_of(HOST_BOX_ID);
        ctx.show_viewport_immediate(id, builder, |vp, _| {
            if vp.input(|i| i.viewport().close_requested()) {
                self.host_say_open = false;
                return;
            }
            let [r, g, b] = self.profile.tts.host_text_color;
            let color = egui::Color32::from_rgb(r, g, b);
            let size = f32::from(self.profile.tts.host_text_size);
            let frame = if transparent {
                egui::Frame::NONE
            } else {
                egui::Frame::NONE.fill(egui::Color32::from_rgb(14, 18, 27))
            };
            egui::CentralPanel::default().frame(frame).show(vp, |ui| {
                let drag = ui.interact(
                    egui::Rect::from_min_size(
                        ui.max_rect().min,
                        egui::vec2(ui.max_rect().width(), 14.0),
                    ),
                    ui.id().with("host_drag"),
                    egui::Sense::drag(),
                );
                if drag.drag_started() {
                    vp.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                ui.painter().rect_filled(
                    egui::Rect::from_center_size(
                        egui::pos2(ui.max_rect().center().x, ui.max_rect().top() + 6.0),
                        egui::vec2(46.0, 4.0),
                    ),
                    2.0,
                    egui::Color32::from_white_alpha(70),
                );
                ui.add_space(14.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.host_say_text)
                        .frame(false)
                        .font(egui::FontId::proportional(size))
                        .text_color(color)
                        .hint_text(
                            egui::RichText::new("Type here, press Enter to speak")
                                .color(color.gamma_multiply(0.45)),
                        )
                        .desired_width(f32::INFINITY),
                );
                if resp.lost_focus() && vp.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let text = self.host_say_text.trim().to_string();
                    self.host_say_text.clear();
                    if !text.is_empty() {
                        self.tts.sync(&self.profile.tts, self.bridge.clone());
                        self.tts.speak_now(&text, &self.profile.tts);
                    }
                    resp.request_focus();
                } else if !resp.has_focus() && !self.host_say_focused_once {
                    resp.request_focus();
                    self.host_say_focused_once = true;
                }
            });
        });
    }

    fn ui_soundboard_window(&mut self, ctx: &egui::Context) {
        let builder = egui::ViewportBuilder::default()
            .with_title("Soundboard")
            .with_inner_size([420.0, 260.0])
            .with_min_inner_size([240.0, 120.0])
            .with_always_on_top();
        let id = egui::ViewportId::from_hash_of(SOUNDBOARD_ID);
        ctx.show_viewport_immediate(id, builder, |vp, _| {
            if vp.input(|i| i.viewport().close_requested()) {
                self.soundboard_window_open = false;
                return;
            }
            let mut played = None;
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(egui::Color32::from_rgb(11, 15, 23))
                        .inner_margin(10.0),
                )
                .show(vp, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        played = crate::soundboard::sound_grid(
                            ui,
                            &self.profile.soundboard.clips,
                            &mut self.soundboard.selected,
                            true,
                        );
                    });
                });
            if let Some(clip) = played {
                self.soundboard.play(&self.profile.soundboard, &clip);
            }
        });
    }
}
