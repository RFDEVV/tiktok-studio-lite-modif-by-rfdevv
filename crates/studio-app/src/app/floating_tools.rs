//! Detached always-on-top tools that can live outside the main window while streaming:
//! the host speaking box (type, Enter, spoken, cleared) and the floating soundboard.

use super::*;
use crate::obs_model::{canonical_avatar_key, try_reserve_avatar_pending};
use std::time::Instant;

const HOST_BOX_ID: &str = "rfdevv_host_say_v1";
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
            .with_transparent(true);
        let id = egui::ViewportId::from_hash_of(BUBBLES_ID);
        ctx.show_viewport_immediate(id, builder, |vp, _| {
            if vp.input(|i| i.viewport().close_requested()) {
                self.bubbles_window_open = false;
                return;
            }
            let edit = self.bubbles_edit;
            vp.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(!edit));
            let now = Instant::now();
            let alive = self.bubble_layer.tick(now, &self.profile.bubbles);
            let settings = self.profile.bubbles.clone();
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
                .frame(egui::Frame::NONE)
                .show(vp, |ui| {
                    let area = ui.max_rect();
                    self.bubble_box = area.size();
                    if edit {
                        ui.painter().rect_filled(
                            area,
                            10.0,
                            egui::Color32::from_rgba_unmultiplied(20, 30, 48, 70),
                        );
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
                    }
                    for b in &self.bubble_layer.bubbles {
                        let get = |u: &str| {
                            (!u.is_empty())
                                .then(|| self.avatar_textures.get(canonical_avatar_key(u)))
                                .flatten()
                        };
                        let tex = crate::bubbles::BubbleTextures {
                            avatar: get(&b.avatar_url),
                            gift: get(&b.gift_icon_url),
                        };
                        crate::bubbles::paint_bubble(ui, area, b, &settings, &tex, now);
                    }
                });
            if alive {
                vp.request_repaint_after(Duration::from_millis(33));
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
