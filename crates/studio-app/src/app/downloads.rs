use super::*;

const PACK: &str = "addons/viewer-wishes.json";

#[derive(Default)]
pub(super) struct ExtensionHub {
    pub(super) accounts: accounts::Accounts,
    pub open: bool,
    pub wishes_active: bool,
    pub wishes_pending: bool,
    pub mobile_pending: bool,
    pub camera_active: bool,
    pub camera_pending: bool,
    pub camera_busy: bool,
    pub camera_progress: Option<EngineDownloadProgress>,
    pub camera_status: String,
    pub wishes_busy: bool,
    pub message: String,
    pub restart: bool,
    cancel: Arc<AtomicBool>,
}

impl ExtensionHub {
    pub fn load(userdata: &Path, open: bool) -> Self {
        let mut hub = Self {
            accounts: accounts::Accounts::load(userdata),
            open,
            ..Default::default()
        };
        match wishes::load_package(&userdata.join(PACK)) {
            Ok(active) => hub.wishes_active = active,
            Err(err) => hub.message = err,
        }
        hub
    }
}

// The shared modal is auto-sized from a zero-height window. A maximum
// alone lets egui collapse the list to its minimum scroll viewport.
fn hub_scroll(screen_height: f32) -> egui::ScrollArea {
    let height = (screen_height - 196.).clamp(80., 558.);
    egui::ScrollArea::vertical()
        .id_salt("extension_list")
        .min_scrolled_height(height)
        .max_height(height)
        .auto_shrink([false, false])
}

fn addon_card(
    ui: &mut egui::Ui,
    title: &str,
    summary: &str,
    active: bool,
    pending: bool,
    controls: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::new()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER_CONTROL))
        .corner_radius(7)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.;
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).strong().size(15.0).color(TEXT_PRIMARY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (state, color) = if active {
                        ("Installed", STATE_EMERALD)
                    } else if pending {
                        ("Restart required", STATE_AMBER)
                    } else {
                        ("Not installed", TEXT_SECONDARY)
                    };
                    ui.label(RichText::new(state).color(color).size(12.0));
                });
            });

            ui.label(RichText::new(summary).size(12.0).color(TEXT_SECONDARY));
            if !pending {
                controls(ui);
            }
        });
}

impl StudioLiteApp {
    pub(super) fn source_available(&self, kind: LayerKind) -> bool {
        match kind {
            LayerKind::ViewerWishes => self.hub.wishes_active,
            LayerKind::MobileCast => self.mobile_cast_installed,
            LayerKind::Camera => self.hub.camera_active,
            _ => true,
        }
    }

    pub(in crate::app) fn profile_uses_camera(&self) -> bool {
        profile_has_camera_layer(&self.profile)
    }

    pub(in crate::app) fn start_camera_download(&mut self, ctx: &egui::Context) {
        if self.hub.camera_busy || self.mobile_cast_inflight || self.engine_download_inflight {
            return;
        }
        self.hub.camera_busy = true;
        self.hub.camera_status.clear();
        self.hub.camera_progress = None;
        self.hub.cancel.store(false, Ordering::SeqCst);
        let cancel = self.hub.cancel.clone();
        let project_root = self.project_root.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let ctx_prog = ctx.clone();
            let tx_prog = tx.clone();
            let res = studio_core::engine_updater::install_camera_support(
                &project_root,
                &cancel,
                |prog| {
                    let _ = tx_prog.send(WorkerMsg::CameraProgress(prog));
                    ctx_prog.request_repaint();
                },
            );
            let _ = tx.send(WorkerMsg::CameraInstalled(res));
            ctx.request_repaint();
        });
    }

    // Keep saved scene entries intact even when their optional pack is missing.
    pub(super) fn available_layers(&self, idx: usize) -> Vec<ObsLayer> {
        let mut layers = flatten_scene_layers(&self.profile.scenes, idx);
        layers.retain(|layer| self.source_available(layer.kind));
        layers
    }

    fn start_wishes_download(&mut self, ctx: &egui::Context) {
        self.hub.wishes_busy = true;
        self.hub.message.clear();
        self.hub.cancel.store(false, Ordering::SeqCst);
        let cancel = self.hub.cancel.clone();
        let path = self.userdata_dir().join(PACK);
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = studio_core::engine_updater::download_wishes_catalog(&cancel)
                .and_then(|bytes| wishes::install_package(&path, &bytes, &cancel));
            let _ = tx.send(WorkerMsg::WishesInstalled(result));
            ctx.request_repaint();
        });
    }

    pub(super) fn ui_extension_hub(&mut self, ctx: &egui::Context) {
        if !self.hub.open {
            return;
        }
        let mut open = true;
        let idle = !self.is_live
            && !self.is_recording
            && self.busy_label.is_none()
            && !self.engine_download_inflight;
        show_studio_modal(
            ctx,
            "extension_hub",
            "Extension Hub",
            Some(ObsIcon::CloudDownload),
            (ctx.screen_rect().width() - 32.).clamp(300., 580.),
            &mut open,
            |ui, _| {
                ui.label(RichText::new("Optional features").size(18.0).strong());
                ui.label(
                    RichText::new("Install only what you need. Manage active add-ons under Tools.")
                        .color(TEXT_SECONDARY)
                        .size(12.0),
                );
                ui.add_space(10.0);
                hub_scroll(ctx.screen_rect().height()).show(ui,|ui|{
                addon_card(
                    ui,
                    "Viewer Wishes",
                    "Gift catalog and interactive LIVE overlay. Images load only as needed.",
                    self.hub.wishes_active,
                    self.hub.wishes_pending,
                    |ui| {
                        if self.hub.wishes_busy {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Downloading catalog...");
                                if ui.button("Cancel").clicked() {
                                    self.hub.cancel.store(true, Ordering::SeqCst);
                                }
                            });
                        } else if self.hub.wishes_active {
                            if ui
                                .add_enabled(idle, egui::Button::new("Remove"))
                                .on_hover_text("Keep saved wishes in your scenes.")
                                .clicked()
                            {
                                match std::fs::remove_file(self.userdata_dir().join(PACK)) {
                                    Ok(()) => {
                                        self.hub.wishes_active = false;
                                        self.wish_session = WishSession::default();
                                        self.wish_editor = None;
                                        self.mark_scene_dirty();
                                    }
                                    Err(e) => self.hub.message = e.to_string(),
                                }
                            }
                        } else if ui
                            .add_enabled(
                                idle && !self.hub.camera_busy,
                                egui::Button::new("Download Viewer Wishes").fill(OBS_BLUE_SELECTED),
                            )
                            .clicked()
                        {
                            self.start_wishes_download(ctx);
                        }
                        if !self.hub.message.is_empty() {
                            ui.small(&self.hub.message);
                        }
                    },
                );
                addon_card(
                    ui,
                    "Mobile Casting",
                    "Share an iPhone or Android screen over USB or Wi-Fi.",
                    self.mobile_cast_installed,
                    self.hub.mobile_pending,
                    |ui| {
                        if self.mobile_cast_inflight {
                            if let Some(prog) = &self.mobile_cast_progress {
                                let frac =
                                    prog.downloaded_bytes as f32 / prog.total_bytes.max(1) as f32;
                                ui.add(
                                    egui::ProgressBar::new(frac.clamp(0.0, 1.0)).show_percentage(),
                                );
                            }
                            if ui.button("Cancel").clicked() {
                                self.mobile_cast_cancel.store(true, Ordering::SeqCst);
                            }
                        } else if self.mobile_cast_installed {
                            ui.horizontal(|ui| {
                                if ui
                                    .add_enabled(idle, egui::Button::new("Install USB Driver (1x)"))
                                    .on_hover_text("Requires Windows administrator permission")
                                    .clicked()
                                {
                                    self.mobile_cast_status = "Opening USB driver setup...".into();
                                    let root = self.project_root.clone();
                                    let tx = self.tx.clone();
                                    thread::spawn(move || {
                                        if let Err(err) = run_mobile_cast_usb_driver_once(&root) {
                                            let _ = tx.send(WorkerMsg::Error(err));
                                        }
                                    });
                                }
                                if ui.add_enabled(idle, egui::Button::new("Remove")).clicked() {
                                    match uninstall_mobile_casting(&self.project_root) {
                                        Ok(()) => {
                                            self.mobile_cast_installed = false;
                                            self.mobile_cast_status.clear();
                                            self.mark_scene_dirty();
                                        }
                                        Err(e) => self.mobile_cast_status = e,
                                    }
                                }
                            });
                        } else if !self.engine_standalone {
                            ui.small("Install the standalone engine first in Settings > Stream.");
                        } else if ui
                            .add_enabled(
                                idle && !self.hub.camera_busy,
                                egui::Button::new("Download Mobile Casting")
                                    .fill(OBS_BLUE_SELECTED),
                            )
                            .clicked()
                        {
                            self.start_mobile_cast_download(ctx);
                        }
                        if !self.mobile_cast_status.is_empty() {
                            ui.small(&self.mobile_cast_status);
                        }
                    },
                );
                addon_card(
                    ui,
                    "Camera & Capture Card",
                    "Use USB webcams, HDMI capture cards, and virtual cameras. Keep uninstalled for lighter RAM and faster startup when streaming without a facecam.",
                    self.hub.camera_active,
                    self.hub.camera_pending,
                    |ui| {
                        if self.hub.camera_busy {
                            if let Some(prog) = &self.hub.camera_progress {
                                let frac =
                                    prog.downloaded_bytes as f32 / prog.total_bytes.max(1) as f32;
                                ui.add(
                                    egui::ProgressBar::new(frac.clamp(0.0, 1.0)).show_percentage(),
                                );
                            } else {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label("Downloading Camera Support...");
                                });
                            }
                            if ui.button("Cancel").clicked() {
                                self.hub.cancel.store(true, Ordering::SeqCst);
                            }
                        } else if self.hub.camera_active {
                            if ui
                                .add_enabled(idle, egui::Button::new("Remove"))
                                .on_hover_text("Keep saved cameras in your scenes.")
                                .clicked()
                            {
                                match studio_core::engine_updater::uninstall_camera_support(
                                    &self.project_root,
                                ) {
                                    Ok(()) => {
                                        self.hub.camera_active = false;
                                        self.hub.camera_pending =
                                            studio_core::engine_updater::is_camera_uninstall_pending(
                                                &self.project_root,
                                            );
                                        self.hub.camera_status.clear();
                                        self.catalog.cameras.clear();
                                        self.mark_scene_dirty();
                                    }
                                    Err(e) => self.hub.camera_status = e,
                                }
                            }
                        } else if !self.engine_standalone {
                            ui.small("Install the standalone engine first in Settings > Stream.");
                        } else if ui
                            .add_enabled(
                                idle && !self.mobile_cast_inflight && !self.hub.wishes_busy,
                                egui::Button::new("Download Camera Support")
                                    .fill(OBS_BLUE_SELECTED),
                            )
                            .clicked()
                        {
                            self.start_camera_download(ctx);
                        }
                        if !self.hub.camera_status.is_empty() {
                            ui.small(&self.hub.camera_status);
                        }
                    },
                );
                });
                if !idle {
                    ui.small("Finish streaming, recording or device setup before making changes.");
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if (self.hub.mobile_pending
                        || self.hub.wishes_pending
                        || self.hub.camera_pending)
                        && ui
                            .add_enabled(
                                idle && !self.mobile_cast_inflight
                                    && !self.hub.wishes_busy
                                    && !self.hub.camera_busy,
                                egui::Button::new("Restart Studio Lite").fill(OBS_BLUE_SELECTED),
                            )
                            .clicked()
                    {
                        self.hub.restart = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui.button("Close").clicked() {
                        self.hub.open = false;
                    }
                });
            },
        );
        self.hub.open &= open;
    }
}

fn profile_has_camera_layer(profile: &ObsProfile) -> bool {
    let scenes_have_camera = |scenes: &[ObsScene]| {
        scenes
            .iter()
            .any(|s| s.layers.iter().any(|l| l.kind == LayerKind::Camera))
    };
    scenes_have_camera(&profile.scenes)
        || profile
            .other_layout
            .as_ref()
            .is_some_and(|other| scenes_have_camera(&other.scenes))
}

#[cfg(test)]
mod tests {
    #[test]
    fn extension_list_reserves_space_inside_auto_sized_modal() {
        for height in [480., 720., 1080.] {
            let ctx = egui::Context::default();
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1024., height));
            let mut open = true;
            let mut visible = Rect::NOTHING;
            let mut last_card = 0.;
            let mut footer = 0.;
            for _ in 0..3 {
                let _=ctx.run(egui::RawInput{screen_rect:Some(screen),..Default::default()},|ctx|{
 show_studio_modal(ctx,"extension_hub","Extension Hub",Some(ObsIcon::CloudDownload),580.,&mut open,|ui,_|{
 ui.label(RichText::new("Optional features").size(18.));
 ui.label("Install only what you need. Manage active add-ons under Tools.");
 ui.add_space(10.);
 visible=hub_scroll(height).show(ui,|ui|{
 for name in ["Viewer Wishes","Mobile Casting","Camera Support"]{
 addon_card(ui,name,"Install this optional feature to use it in your stream.",false,false,|ui|{let _=ui.button("Install");});
 }
 last_card=ui.min_rect().bottom();
 }).inner_rect;
 footer=ui.button("Close").rect.bottom();
 });
 });
            }
            assert!(visible.height() >= height.min(754.) - 197.);
            assert!(
                visible.top() > 0. && footer <= height + 1.,
                "{height} {visible:?} {footer}"
            );
            if height >= 720. {
                assert!(
                    last_card <= visible.bottom() + 1.,
                    "{height} {last_card} {visible:?}"
                );
            }
        }
    }

    use super::*;
    use crate::obs_model::SceneLayout;

    #[test]
    fn profile_camera_detection_checks_active_and_alternate_orientation_layouts() {
        let mut prof = ObsProfile::default();
        assert!(!profile_has_camera_layer(&prof));

        prof.scenes[0].layers.push(ObsLayer {
            kind: LayerKind::Monitor,
            ..ObsLayer::default()
        });
        assert!(!profile_has_camera_layer(&prof));

        prof.other_layout = Some(SceneLayout {
            width: 1080,
            height: 1920,
            active_scene_idx: 0,
            scenes: vec![ObsScene {
                id: "p1".into(),
                name: "Portrait".into(),
                layers: vec![ObsLayer {
                    kind: LayerKind::Camera,
                    ..ObsLayer::default()
                }],
            }],
        });
        assert!(
            profile_has_camera_layer(&prof),
            "camera in alternate orientation layout must be detected for lazy boot"
        );

        prof.other_layout = None;
        assert!(!profile_has_camera_layer(&prof));
        prof.scenes[0].layers.push(ObsLayer {
            kind: LayerKind::Camera,
            ..ObsLayer::default()
        });
        assert!(profile_has_camera_layer(&prof));
    }
}
