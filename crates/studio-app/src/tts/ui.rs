//! Settings panel for text-to-speech (egui, no emoji: plain text and vector widgets only).

use super::{TtsEngine, TtsSettings, VoicePreset};
use eframe::egui;

#[derive(Debug, Default)]
pub struct TtsUiOutput {
    pub changed: bool,
    pub test_text: Option<String>,
    pub stop: bool,
    pub toggle_host_box: bool,
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(8.0);
    ui.label(
        egui::RichText::new(title)
            .strong()
            .size(12.0)
            .color(egui::Color32::from_rgb(150, 190, 255)),
    );
    ui.separator();
}

fn template_row(ui: &mut egui::Ui, label: &str, value: &mut String, out: &mut TtsUiOutput) {
    ui.horizontal(|ui| {
        ui.add_sized([84.0, 18.0], egui::Label::new(label));
        if ui
            .add(egui::TextEdit::singleline(value).desired_width(f32::INFINITY))
            .changed()
        {
            out.changed = true;
        }
    });
}

pub fn ui_tts_settings(
    ui: &mut egui::Ui,
    s: &mut TtsSettings,
    queue_len: usize,
    status: &str,
    test_buf: &mut String,
) -> TtsUiOutput {
    let mut out = TtsUiOutput::default();
    egui::ScrollArea::vertical()
        .id_salt("tts_settings_scroll")
        .max_height(380.0)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            out.changed |= ui
                .checkbox(&mut s.enabled, "Read LIVE activity aloud (TTS)")
                .changed();
            ui.small(format!("Waiting in queue: {queue_len}"));
            if !status.is_empty() {
                ui.colored_label(egui::Color32::from_rgb(255, 170, 90), status);
            }

            section(ui, "Voice");
            crate::ui_kit::combo(ui, "Engine", s.engine.label(), |ui| {
                for e in TtsEngine::ALL {
                    out.changed |= ui.selectable_value(&mut s.engine, e, e.label()).changed();
                }
            });
            if s.engine != TtsEngine::Offline {
                let label = super::LANGUAGES
                    .iter()
                    .find(|l| l.0 == s.language)
                    .map_or("Indonesia", |l| l.1);
                crate::ui_kit::combo(ui, "Language", label, |ui| {
                    for l in super::LANGUAGES {
                        out.changed |= ui
                            .selectable_value(&mut s.language, l.0.to_string(), l.1)
                            .changed();
                    }
                });
            }
            if s.engine == TtsEngine::Google {
                ui.small("Google has one (female) voice per language. For a male voice choose Microsoft Edge.");
            } else {
                crate::ui_kit::combo(ui, "Voice", s.preset.label(), |ui| {
                    for p in VoicePreset::ALL {
                        out.changed |= ui.selectable_value(&mut s.preset, p, p.label()).changed();
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label("Voice id");
                out.changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut s.custom_voice)
                            .hint_text(match s.engine {
                                TtsEngine::Edge => "e.g. ja-JP-NanamiNeural (optional)",
                                TtsEngine::Offline => "SAPI voice name (optional)",
                                TtsEngine::Google => "not used",
                            })
                            .desired_width(f32::INFINITY),
                    )
                    .changed();
            });
            out.changed |= crate::ui_kit::slider(ui, "Speed %", &mut s.rate, -50..=100);
            out.changed |= crate::ui_kit::slider(ui, "Pitch %", &mut s.pitch, -50..=50);
            out.changed |= crate::ui_kit::slider(ui, "Volume", &mut s.volume, 0..=100);

            section(ui, "What to read");
            out.changed |= ui.checkbox(&mut s.read_comments, "Viewer comments").changed();
            ui.add_enabled_ui(s.read_comments, |ui| {
                out.changed |= ui
                    .checkbox(&mut s.read_commands_only, "Only commands (start with ! or /)")
                    .changed();
                out.changed |= ui
                    .checkbox(&mut s.only_followers, "Only followers")
                    .changed();
            });
            out.changed |= ui.checkbox(&mut s.read_host_text, "Host typed text").changed();
            out.changed |= ui.checkbox(&mut s.greet_join, "Greet viewers who join").changed();
            out.changed |= ui.checkbox(&mut s.thank_follow, "Thank new followers").changed();
            out.changed |= ui.checkbox(&mut s.thank_share, "Thank shares").changed();
            out.changed |= ui.checkbox(&mut s.thank_gift, "Thank gifts").changed();
            if s.thank_gift {
                out.changed |= ui
                    .add(
                        egui::DragValue::new(&mut s.gift_min_diamonds)
                            .range(0..=100_000)
                            .prefix("Minimum diamonds: "),
                    )
                    .changed();
            }

            section(ui, "Sentences ({name} {text} {gift} {count})");
            template_row(ui, "Comment", &mut s.tpl_comment, &mut out);
            template_row(ui, "Join", &mut s.tpl_join, &mut out);
            template_row(ui, "Follow", &mut s.tpl_follow, &mut out);
            template_row(ui, "Share", &mut s.tpl_share, &mut out);
            template_row(ui, "Gift", &mut s.tpl_gift, &mut out);

            section(ui, "Filters");
            out.changed |= ui.checkbox(&mut s.skip_links, "Skip links").changed();
            out.changed |= ui.checkbox(&mut s.skip_emoji, "Skip emoji and symbols").changed();
            out.changed |= ui
                .checkbox(&mut s.skip_repeats, "Skip repeated comments (20 s)")
                .changed();
            out.changed |= crate::ui_kit::slider(ui, "Max characters", &mut s.max_chars, 20..=300);
            out.changed |= crate::ui_kit::slider(ui, "Min characters", &mut s.min_chars, 1..=20);
            out.changed |= crate::ui_kit::slider(ui, "Max name length", &mut s.name_max_chars, 6..=40);
            out.changed |= crate::ui_kit::slider(ui, "Same viewer wait (s)", &mut s.same_user_cooldown_secs, 0..=60);
            out.changed |= crate::ui_kit::slider(ui, "Queue size", &mut s.queue_max, 1..=30);
            ui.label("Blocked words (comma separated)");
            out.changed |= ui
                .add(egui::TextEdit::multiline(&mut s.blocked_words).desired_rows(2).desired_width(f32::INFINITY))
                .changed();

            section(ui, "Host speaking box");
            ui.small("A floating text box: type, press Enter, it is spoken and clears itself.");
            out.changed |= ui
                .checkbox(&mut s.host_box_transparent, "Transparent background")
                .changed();
            ui.horizontal(|ui| {
                ui.label("Text color");
                out.changed |= ui.color_edit_button_srgb(&mut s.host_text_color).changed();
            });
            out.changed |= crate::ui_kit::slider(ui, "Text size", &mut s.host_text_size, 12..=72);
            if ui.button("Open / close host box").clicked() {
                out.toggle_host_box = true;
            }

            section(ui, "Test");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(test_buf)
                        .hint_text("Type something to speak")
                        .desired_width(220.0),
                );
                if ui.button("Speak").clicked() && !test_buf.trim().is_empty() {
                    out.test_text = Some(test_buf.trim().to_string());
                }
                if ui.button("Stop").clicked() {
                    out.stop = true;
                }
            });
        });
    out
}
