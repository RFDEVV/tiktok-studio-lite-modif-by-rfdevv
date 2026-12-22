//! Small layout helpers so settings read "label, then control" in tidy columns.

use eframe::egui;

pub const LABEL_W: f32 = 128.0;

/// `Label  [=====o----] 42` on one row; returns true when the value changed.
pub fn slider<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
) -> bool {
    ui.horizontal(|ui| {
        ui.add_sized(
            [LABEL_W, 20.0],
            egui::Label::new(egui::RichText::new(label).color(egui::Color32::from_gray(200))),
        );
        ui.spacing_mut().slider_width = 170.0;
        ui.add(egui::Slider::new(value, range)).changed()
    })
    .inner
}

/// `Label  [ choice  v ]` on one row.
pub fn combo<R>(
    ui: &mut egui::Ui,
    label: &str,
    selected: &str,
    add: impl FnOnce(&mut egui::Ui) -> R,
) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [LABEL_W, 20.0],
            egui::Label::new(egui::RichText::new(label).color(egui::Color32::from_gray(200))),
        );
        egui::ComboBox::from_id_salt(("kit_combo", label))
            .selected_text(selected)
            .width(220.0)
            .show_ui(ui, |ui| {
                add(ui);
            });
    });
}
