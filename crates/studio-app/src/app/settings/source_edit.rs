use super::*;

impl StudioLiteApp {
    pub(in crate::app) fn ui_modal_edit_source(&mut self, ctx: &egui::Context) {
        let Some(edit_id) = self.edit_source_layer_id.clone() else {
            self.properties_before = None;
            self.decoder_draft = None;
            return;
        };
        if self
            .properties_before
            .as_ref()
            .is_none_or(|(layer, _)| layer.id != edit_id)
        {
            self.properties_before = self
                .active_scene()
                .layers
                .iter()
                .find(|l| l.id == edit_id)
                .map(|l| (l.clone(), self.profile.live_feed_settings.clone()));
        }
        let canvas = (self.profile.width as f32, self.profile.height as f32);
        let mut cancel = false;
        let mut open = true;
        let mut trigger_full_sync = false;
        let mut reset_frame = false;
        let mut group_changed = false;
        let mut trigger_transform_only = None;
        let mut trigger_regen_asset = false;
        let mut browse_for_layer = None;
        let mut browse_media_for_layer = None;
        let mut browse_slideshow_for_layer = None;
        let mut refresh_browser_for_layer: Option<String> = None;
        let mut test_alert_kind_props: Option<LiveFeedKind> = None;
        let mut pick_alert_sound_props: Option<LiveFeedKind> = None;
        let mut pick_alert_bg_img_props = false;
        let mut clear_alert_bg_img_props = false;
        let mut alert_feed_modified = false;
        let mut alert_css_typed = false;
        let mut clicked_done_props = false;
        let mut live_visual_audio_update: Option<(String, f32, bool, u8)> = None;
        let mut monitor_device_update: Option<String> = None;
        let mut check_mobile_firewall_props = false;
        let mut repair_mobile_firewall_props = false;
        let mut reconnect_mobile_cast_props: Option<String> = None;
        let mut refresh_cameras_props = false;
        let mut alert_feed_settings = self.profile.live_feed_settings.clone();
        // Avoid rebuilding a live decoder for every keystroke or slider step.
        let mut draft = self.decoder_draft.take().filter(|d| d.id == edit_id);
        let is_alert_layer = self
            .active_scene()
            .layers
            .iter()
            .any(|l| l.id == edit_id && l.kind == LayerKind::AlertBox);

        // The properties window can cover the entire canvas. Show the actual generated card here too,
        // keyed by (path, assetRev, mtime, byte_len) so every CSS edit or Test click reloads immediately.
        let preview_cache_key = is_alert_layer
            .then(|| {
                let layer = self
                    .active_scene()
                    .layers
                    .iter()
                    .find(|l| l.id == edit_id)?;
                if !self.is_alert_layer_displaying_card(layer) || layer.image_path.is_empty() {
                    return None;
                }
                let meta = std::fs::metadata(&layer.image_path).ok()?;
                if meta.len() == 0 {
                    return None;
                }
                let mtime_ns = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_nanos());
                let asset_rev = layer
                    .payload
                    .get("assetRev")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                Some(AlertPreviewCacheKey {
                    path: layer.image_path.clone(),
                    asset_rev,
                    mtime_ns,
                    byte_len: meta.len(),
                })
            })
            .flatten();
        if let Some(cache_key) = preview_cache_key {
            if self
                .alert_preview_texture
                .as_ref()
                .is_none_or(|(key, _)| key != &cache_key)
                && let Some(image) =
                    load_image_file_to_color_image(Path::new(&cache_key.path), None)
            {
                let tex = ctx.load_texture(
                    format!("alert_test_preview_{}", cache_key.asset_rev),
                    image,
                    TextureOptions::LINEAR,
                );
                self.alert_preview_texture = Some((cache_key, tex));
            }
        } else {
            self.alert_preview_texture = None;
        }
        let preview_texture = self.alert_preview_texture.as_ref().map(|(_, tex)| tex.id());
        let alert_css_pending = self.alert_pending_web_jobs.contains_key(&edit_id);
        let catalog_snapshot = self.catalog.clone();
        let all_scenes_snap: Vec<(String, String)> = self
            .profile
            .scenes
            .iter()
            .map(|s| (s.id.clone(), s.name.clone()))
            .collect();
        let cur_scene_id = self.active_scene().id.clone();
        let monitor_device_snap = self.profile.monitor_device_id.clone();
        let mobile_cast_state_snap = self.mobile_cast_states.get(&edit_id).cloned();
        let mobile_firewall_snap = self.mobile_cast_firewall.clone();
        let mobile_firewall_busy = self.mobile_cast_firewall_inflight;
        let mobile_firewall_msg = self.mobile_cast_firewall_msg.clone();
        let groups_snap: Vec<(String, String)> = self
            .active_scene()
            .layers
            .iter()
            .filter(|l| l.kind == LayerKind::Group && l.id != edit_id)
            .map(|l| (l.id.clone(), l.name.clone()))
            .collect();
        if is_alert_layer {
            if let Some(layer) = self
                .active_scene_mut()
                .layers
                .iter_mut()
                .find(|l| l.id == edit_id)
            {
                let (c, footer) = alert_properties::Dialog {
                    layer,
                    feed: &mut alert_feed_settings,
                    texture: preview_texture,
                    pending: alert_css_pending,
                    groups: &groups_snap,
                }
                .show(ctx, &mut open);
                trigger_regen_asset = c.regen;
                alert_feed_modified = c.modified;
                alert_css_typed = c.typed;
                pick_alert_sound_props = c.pick_sound;
                test_alert_kind_props = c.test;
                pick_alert_bg_img_props = c.pick_bg;
                clear_alert_bg_img_props = c.clear_bg;
                group_changed = c.group;
                trigger_full_sync = c.group;
                if c.transform {
                    trigger_transform_only = Some(layer.clone());
                }
                clicked_done_props = footer.done;
                cancel = footer.cancel;
                if footer.reset {
                    restore_source_defaults(layer, canvas);
                    trigger_regen_asset = true;
                    trigger_full_sync = true;
                }
            }
        } else {
            show_studio_modal(
                ctx,
                "obs_edit_source_modal",
                "Source Properties",
                Some(ObsIcon::Gear),
                440.,
                &mut open,
                |ui, inner_w| {
                    let Some(layer) = self
                        .active_scene_mut()
                        .layers
                        .iter_mut()
                        .find(|l| l.id == edit_id)
                    else {
                        return;
                    };

                    ui.label(RichText::new("Name").color(TEXT_SECONDARY).size(11.5));
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut layer.name)
                                .desired_width(inner_w)
                                .margin(Margin::symmetric(8, 6)),
                        )
                        .changed()
                    {
                        trigger_transform_only = Some(layer.clone());
                    }
                    ui.add_space(4.0);
                    ui.separator();

                    match layer.kind {
                        LayerKind::ViewerWishes => unreachable!("Viewer Wishes has its own editor"),
                        LayerKind::Monitor => {
                            let cur_lbl = catalog_snapshot
                                .monitors
                                .iter()
                                .find(|m| m.key == layer.source_key)
                                .map_or(layer.source_key.as_str(), |m| m.label.as_str());
                            ui.label(RichText::new("Display").color(TEXT_SECONDARY).size(12.0));
                            egui::ComboBox::from_id_salt("edit_mon_combo")
                                .selected_text(cur_lbl)
                                .width(360.0)
                                .show_ui(ui, |ui| {
                                    for m in &catalog_snapshot.monitors {
                                        if ui
                                            .selectable_label(layer.source_key == m.key, &m.label)
                                            .clicked()
                                        {
                                            layer.source_key = m.key.clone();
                                            layer.payload = m.payload.clone();
                                            layer.source_width = m.source_width;
                                            layer.source_height = m.source_height;
                                            trigger_full_sync = true;
                                        }
                                    }
                                });
                            if ui.checkbox(&mut layer.show_cursor, "Show Cursor").changed() {
                                trigger_full_sync = true;
                            }
                        }
                        LayerKind::Game => {
                            let cur_lbl = catalog_snapshot
                                .games
                                .iter()
                                .find(|g| g.key == layer.source_key)
                                .map_or(layer.name.as_str(), |g| g.label.as_str());
                            ui.label(RichText::new("Game").color(TEXT_SECONDARY).size(12.0));
                            egui::ComboBox::from_id_salt("edit_game_combo")
                                .selected_text(cur_lbl)
                                .width(360.0)
                                .show_ui(ui, |ui| {
                                    for g in &catalog_snapshot.games {
                                        if ui
                                            .selectable_label(layer.source_key == g.key, &g.label)
                                            .clicked()
                                        {
                                            layer.source_key = g.key.clone();
                                            layer.payload = g.payload.clone();
                                            layer.source_width = g.source_width;
                                            layer.source_height = g.source_height;
                                            trigger_full_sync = true;
                                        }
                                    }
                                });
                            if ui
                                .checkbox(&mut layer.forbid_game_inject, "Anti-Cheat Safe")
                                .changed()
                            {
                                trigger_full_sync = true;
                            }
                        }
                        LayerKind::Window => {
                            let cur_lbl = catalog_snapshot
                                .windows
                                .iter()
                                .find(|w| w.key == layer.source_key)
                                .map_or(layer.name.as_str(), |w| w.label.as_str());
                            ui.label(RichText::new("Window").color(TEXT_SECONDARY).size(12.0));
                            egui::ComboBox::from_id_salt("edit_win_combo")
                                .selected_text(cur_lbl)
                                .width(360.0)
                                .show_ui(ui, |ui| {
                                    for w in &catalog_snapshot.windows {
                                        if ui
                                            .selectable_label(layer.source_key == w.key, &w.label)
                                            .clicked()
                                        {
                                            layer.source_key = w.key.clone();
                                            layer.payload = w.payload.clone();
                                            layer.source_width = w.source_width;
                                            layer.source_height = w.source_height;
                                            trigger_full_sync = true;
                                        }
                                    }
                                });
                            if crate::obs_model::is_scrcpy_window(&layer.payload) {
                                ui.small("Phone screen uses Windows Graphics Capture. Keep scrcpy open and not minimized.");
                            } else {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new("Capture Method")
                                        .color(TEXT_SECONDARY)
                                        .size(12.0),
                                );
                                let cap_lbl = if layer.force_winrt {
                                    "Windows Graphics Capture (WGC · Default)"
                                } else {
                                    "BitBlt (No Yellow Border)"
                                };
                                egui::ComboBox::from_id_salt("edit_win_capture_method")
                                    .selected_text(cap_lbl)
                                    .width(360.0)
                                    .show_ui(ui, |ui| {
                                        if ui
                                            .selectable_label(
                                                layer.force_winrt,
                                                "Windows Graphics Capture (WGC · Default)",
                                            )
                                            .clicked()
                                            && !layer.force_winrt
                                        {
                                            layer.force_winrt = true;
                                            trigger_full_sync = true;
                                        }
                                        if ui
                                            .selectable_label(
                                                !layer.force_winrt,
                                                "BitBlt (No Yellow Border)",
                                            )
                                            .clicked()
                                            && layer.force_winrt
                                        {
                                            layer.force_winrt = false;
                                            trigger_full_sync = true;
                                        }
                                    });
                                ui.small("Use BitBlt to remove the Windows yellow border. If a browser/GPU window appears black in BitBlt, switch back to WGC.");
                            }
                            if ui.checkbox(&mut layer.show_cursor, "Show Cursor").changed() {
                                trigger_full_sync = true;
                            }
                        }
                        LayerKind::Camera => {
                            let cur_lbl = catalog_snapshot
                                .cameras
                                .iter()
                                .find(|c| c.key == layer.source_key)
                                .map_or(layer.name.as_str(), |c| c.label.as_str());
                            ui.label(RichText::new("Camera").color(TEXT_SECONDARY).size(12.0));
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt("edit_cam_combo")
                                    .selected_text(cur_lbl)
                                    .width(326.0)
                                    .show_ui(ui, |ui| {
                                        for c in &catalog_snapshot.cameras {
                                            if ui
                                                .selectable_label(
                                                    layer.source_key == c.key,
                                                    &c.label,
                                                )
                                                .clicked()
                                            {
                                                layer.source_key = c.key.clone();
                                                layer.payload = c.payload.clone();
                                                trigger_full_sync = true;
                                            }
                                        }
                                    });
                                if icon_button(
                                    ui,
                                    ObsIcon::Refresh,
                                    26.0,
                                    ICON_IDLE,
                                    BG_ROW_HOVER,
                                    "Refresh cameras",
                                )
                                .clicked()
                                {
                                    refresh_cameras_props = true;
                                }
                            });
                            ui.small("The closest mode supported by your camera will be used.");
                            camera_privacy_hint(ui);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Resolution").color(TEXT_SECONDARY).size(12.0),
                                );
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut layer.source_width)
                                            .range(320.0..=3840.0)
                                            .fixed_decimals(0),
                                    )
                                    .changed()
                                {
                                    trigger_full_sync = true;
                                }
                                ui.label("x");
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut layer.source_height)
                                            .range(240.0..=2160.0)
                                            .fixed_decimals(0),
                                    )
                                    .changed()
                                {
                                    trigger_full_sync = true;
                                }
                                ui.label(RichText::new("FPS").color(TEXT_SECONDARY).size(12.0));
                                if ui
                                    .add(egui::DragValue::new(&mut layer.camera_fps).range(15..=60))
                                    .changed()
                                {
                                    trigger_full_sync = true;
                                }
                            });
                        }
                        LayerKind::Browser => {
                            let d = draft.get_or_insert_with(|| Box::new(layer.clone()));
                            let mut url = d.payload["url"]
                                .as_str()
                                .unwrap_or(&d.source_key)
                                .to_owned();
                            ui.label("URL");
                            if ui
                                .add(egui::TextEdit::singleline(&mut url).desired_width(inner_w))
                                .changed()
                            {
                                d.payload["url"] = json!(url);
                                d.source_key = url;
                            }
                            ui.horizontal(|ui| {
                                ui.label("Width");
                                ui.add(
                                    egui::DragValue::new(&mut d.source_width)
                                        .range(16.0..=1920.0)
                                        .fixed_decimals(0)
                                        .suffix(" px"),
                                );
                                ui.label("Height");
                                ui.add(
                                    egui::DragValue::new(&mut d.source_height)
                                        .range(16.0..=1920.0)
                                        .fixed_decimals(0)
                                        .suffix(" px"),
                                );
                                ui.label("FPS");
                                ui.add(egui::DragValue::new(&mut d.camera_fps).range(5..=60));
                            });
                            ui.horizontal(|ui| {
                                let mut muted = d.payload["muted"].as_bool().unwrap_or(false);
                                if ui.checkbox(&mut muted, "Mute browser audio").changed() {
                                    d.payload["muted"] = json!(muted);
                                }
                                let mut auto = browser_auto_fit_enabled(layer);
                                if ui
                                    .checkbox(&mut auto, "Auto-fit border to content")
                                    .changed()
                                {
                                    reset_layer_crop_preserving_visual_position(layer);
                                    layer.payload["autoFitBounds"] = json!(auto);
                                    layer.payload["autoFitExplicit"] = json!(true);
                                    trigger_transform_only = Some(layer.clone());
                                }
                            });
                            if ui.button("Reset frame").clicked() {
                                reset_frame = true;
                            }
                            ui.label("Custom CSS (optional)");
                            let mut css = d.payload["customCss"]
                                .as_str()
                                .unwrap_or_default()
                                .to_owned();
                            let mut css_changed = false;
                            egui::Frame::new()
                                .fill(BG_STAGE)
                                .stroke(Stroke::new(1.0_f32, BORDER_CONTROL))
                                .corner_radius(CornerRadius::same(5))
                                .inner_margin(Margin::same(6))
                                .show(ui, |ui| {
                                    egui::ScrollArea::vertical()
                                        .id_salt("browser_custom_css_scroll")
                                        .max_height(150.0)
                                        .auto_shrink([false, true])
                                        .show(ui, |ui| {
                                            css_changed = ui
                                                .add(
                                                    egui::TextEdit::multiline(&mut css)
                                                        .code_editor()
                                                        .desired_rows(4)
                                                        .desired_width((inner_w - 22.0).max(160.0))
                                                        .frame(false),
                                                )
                                                .changed();
                                        });
                                });
                            if css_changed {
                                d.payload["customCss"] = json!(css);
                            }
                            ui.small(
                                "Done applies page settings. Hidden browsers close automatically.",
                            );
                            ui.horizontal(|ui| {
                                if ui.button("Refresh Cache").clicked() {
                                    refresh_browser_for_layer = Some(layer.id.clone());
                                }
                                if ui.button("Reset Border").clicked() {
                                    reset_layer_crop_preserving_visual_position(layer);
                                    layer.payload["autoFitBounds"] = json!(false);
                                    layer.payload["autoFitExplicit"] = json!(true);
                                    trigger_transform_only = Some(layer.clone());
                                }
                            });
                        }
                        LayerKind::AlertBox => unreachable!("Alert Box has its own editor"),
                        LayerKind::MobileCast => {
                            let mut cur_proto = layer
                                .payload
                                .get("protocol")
                                .and_then(Value::as_u64)
                                .unwrap_or(1) as u8;
                            let mut cur_name = layer
                                .payload
                                .get("castName")
                                .and_then(Value::as_str)
                                .unwrap_or("TikTok LIVE Studio Lite")
                                .to_string();
                            if matches!(cur_proto, 0 | 1)
                                && mobile_firewall_snap.is_none()
                                && !mobile_firewall_busy
                            {
                                check_mobile_firewall_props = true;
                            }
                            ui.label(
                                RichText::new("Connection Mode")
                                    .color(TEXT_SECONDARY)
                                    .size(12.0),
                            );
                            let old_proto = cur_proto;
                            let mut changed = mobile_connection_mode(
                                ui,
                                &mut cur_proto,
                                360.0,
                                catalog_snapshot.bonjour_installed,
                            );
                            if changed && cur_name == receiver_name(old_proto) {
                                cur_name = receiver_name(cur_proto).to_owned();
                            }
                            ui.label(
                                RichText::new("Cast Receiver Name")
                                    .color(TEXT_SECONDARY)
                                    .size(12.0),
                            );
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut cur_name)
                                        .hint_text(receiver_name(cur_proto)),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                            if changed {
                                layer.source_key = format!("mobile_cast:{cur_proto}:{cur_name}");
                                layer.payload["protocol"] = json!(cur_proto);
                                layer.payload["castName"] = json!(cur_name);
                                trigger_full_sync = true;
                            }
                            let (status_txt, status_col) = match mobile_cast_state_snap.as_ref() {
                                Some(st) if st.state == "streaming" => {
                                    let label = if st.device_model.is_empty() {
                                        "Status: Streaming".to_string()
                                    } else {
                                        format!("Status: Streaming ({})", st.device_model)
                                    };
                                    (label, Color32::from_rgb(94, 214, 140))
                                }
                                Some(st) if st.state == "connected" => {
                                    let label = if st.device_model.is_empty() {
                                        "Status: Connected, waiting for video...".to_string()
                                    } else {
                                        format!("Status: Connected ({})", st.device_model)
                                    };
                                    (label, Color32::from_rgb(130, 195, 255))
                                }
                                Some(st) if st.state == "waiting_video" => {
                                    let msg = if st.message.trim().is_empty() {
                                        "Unlock phone to start video"
                                    } else {
                                        st.message.trim()
                                    };
                                    (msg.to_string(), Color32::from_rgb(245, 195, 105))
                                }
                                Some(st) if st.state == "error" => {
                                    let msg = if st.message.trim().is_empty() {
                                        "Reconnect phone to retry"
                                    } else {
                                        st.message.trim()
                                    };
                                    (msg.to_string(), STATE_RED)
                                }
                                _ => {
                                    let disp_name = if cur_name.trim().is_empty() {
                                        receiver_name(cur_proto)
                                    } else {
                                        cur_name.trim()
                                    };
                                    let label = match cur_proto {
                                        1 => format!("Waiting for iPhone ('{disp_name}')..."),
                                        3 => "Waiting for iPhone USB...".into(),
                                        0 => format!("Waiting for Android ('{disp_name}')..."),
                                        _ => "Waiting for Android USB...".into(),
                                    };
                                    (label, TEXT_SECONDARY)
                                }
                            };
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(status_txt).color(status_col).size(11.5));
                                if ui.small_button("Reconnect").clicked() {
                                    reconnect_mobile_cast_props = Some(layer.id.clone());
                                }
                            });

                            if matches!(cur_proto, 0 | 1)
                                && let Some(fw) = mobile_firewall_snap.as_ref()
                                && fw.needs_repair()
                            {
                                ui.add_space(4.0);
                                let fw_warn = if fw.has_block_rule {
                                    "Blocked by Windows Firewall"
                                } else {
                                    "Firewall access required"
                                };
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(fw_warn)
                                            .color(Color32::from_rgb(245, 195, 105))
                                            .size(11.5),
                                    );
                                    let btn_lbl = if mobile_firewall_busy {
                                        "Allowing..."
                                    } else {
                                        "Allow Firewall"
                                    };
                                    if ui
                                        .add_enabled(
                                            !mobile_firewall_busy,
                                            egui::Button::new(btn_lbl),
                                        )
                                        .clicked()
                                    {
                                        repair_mobile_firewall_props = true;
                                    }
                                });
                            }
                            if !mobile_firewall_msg.is_empty() && matches!(cur_proto, 0 | 1) {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&mobile_firewall_msg)
                                            .color(TEXT_SECONDARY)
                                            .size(11.0),
                                    )
                                    .wrap(),
                                );
                            }

                            let mut cur_mon = layer
                                .payload
                                .get("monitorType")
                                .and_then(Value::as_u64)
                                .map(|v| v.clamp(1, 3) as u8)
                                .unwrap_or(3);
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Audio Monitoring")
                                    .color(TEXT_SECONDARY)
                                    .size(12.0),
                            );
                            let mon_txt = match cur_mon {
                                1 => "Stream Only",
                                2 => "PC Only",
                                _ => "Stream + PC",
                            };
                            let mut mon_changed = false;
                            egui::ComboBox::from_id_salt("edit_mobile_cast_monitor")
                                .selected_text(mon_txt)
                                .width(360.0)
                                .show_ui(ui, |ui| {
                                    for (val, lbl) in [
                                        (3_u8, "Stream + PC"),
                                        (2_u8, "PC Only"),
                                        (1_u8, "Stream Only"),
                                    ] {
                                        mon_changed |=
                                            ui.selectable_value(&mut cur_mon, val, lbl).changed();
                                    }
                                });
                            if mon_changed {
                                layer.payload["monitorType"] = json!(cur_mon);
                                let vol = layer
                                    .payload
                                    .get("volume")
                                    .and_then(Value::as_f64)
                                    .unwrap_or(1.0)
                                    as f32;
                                let muted = layer
                                    .payload
                                    .get("muted")
                                    .and_then(Value::as_bool)
                                    .unwrap_or(false);
                                live_visual_audio_update =
                                    Some((layer.id.clone(), vol, muted, cur_mon));
                            }

                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Monitoring Output Device")
                                    .color(TEXT_SECONDARY)
                                    .size(12.0),
                            );
                            let active_mon_dev = monitor_device_update
                                .clone()
                                .unwrap_or_else(|| monitor_device_snap.clone());
                            let mon_dev_lbl =
                                resolve_monitor_device_label(&active_mon_dev, &catalog_snapshot);
                            let cur_is_default = active_mon_dev.trim().is_empty()
                                || active_mon_dev.trim() == DEFAULT_AUDIO_DEVICE_ID;
                            egui::ComboBox::from_id_salt("edit_mobile_cast_monitor_device")
                                .selected_text(&mon_dev_lbl)
                                .width(360.0)
                                .show_ui(ui, |ui| {
                                    let def_lbl =
                                        resolve_monitor_device_label("", &catalog_snapshot);
                                    if ui.selectable_label(cur_is_default, def_lbl).clicked()
                                        && !cur_is_default
                                    {
                                        monitor_device_update = Some(String::new());
                                    }
                                    for spk in &catalog_snapshot.speakers {
                                        if spk.id == DEFAULT_AUDIO_DEVICE_ID {
                                            continue;
                                        }
                                        let sel = active_mon_dev == spk.id;
                                        if ui.selectable_label(sel, &spk.label).clicked() && !sel {
                                            monitor_device_update = Some(spk.id.clone());
                                        }
                                    }
                                });
                            if cur_mon != 1
                                && monitor_device_looks_virtual(&active_mon_dev, &catalog_snapshot)
                            {
                                ui.add(
                                egui::Label::new(
                                    RichText::new(
                                        "Virtual output (Voicemeeter) detected: pick your physical Headphones/Speakers above to avoid stutter and Desktop Audio echo, or use PC Only.",
                                    )
                                    .color(Color32::from_rgb(245, 195, 105))
                                    .size(11.0),
                                )
                                .wrap(),
                            );
                            }
                        }
                        LayerKind::Image => {
                            ui.label(RichText::new("Image File").color(TEXT_SECONDARY).size(12.0));
                            ui.horizontal(|ui| {
                                if ui.text_edit_singleline(&mut layer.image_path).changed() {
                                    trigger_full_sync = true;
                                }
                                if ui.button("Browse").clicked() {
                                    browse_for_layer = Some(layer.id.clone());
                                }
                            });
                        }
                        LayerKind::Media => {
                            let d = draft.get_or_insert_with(|| Box::new(layer.clone()));
                            ui.label("Local File");
                            ui.horizontal(|ui| {
                                ui.text_edit_singleline(&mut d.media_path);
                                if ui.button("Browse").clicked() {
                                    browse_media_for_layer = Some(layer.id.clone());
                                }
                            });
                            ui.checkbox(&mut d.media_loop, "Loop");
                            ui.checkbox(&mut d.media_hard_decode, "Hardware Decoding");
                            ui.checkbox(
                                &mut d.media_restart_on_active,
                                "Restart playback when source becomes active",
                            );
                            ui.horizontal(|ui| {
                                ui.label("Volume");
                                ui.add(egui::Slider::new(&mut d.media_volume, 0.0..=2.0));
                                ui.checkbox(&mut d.media_muted, "Mute");
                            });
                            let mut media_mon = d
                                .payload
                                .get("monitorType")
                                .and_then(Value::as_u64)
                                .map(|v| v.clamp(1, 3) as u8)
                                .unwrap_or(1);
                            let media_mon_txt = match media_mon {
                                1 => "Stream Only (Recommended)",
                                2 => "PC Only",
                                _ => "Stream + PC",
                            };
                            ui.horizontal(|ui| {
                                ui.label("Audio Monitoring");
                                let mut changed_mon = false;
                                egui::ComboBox::from_id_salt("edit_media_monitor")
                                    .selected_text(media_mon_txt)
                                    .show_ui(ui, |ui| {
                                        for (val, lbl) in [
                                            (1_u8, "Stream Only (Recommended)"),
                                            (2_u8, "PC Only"),
                                            (3_u8, "Stream + PC"),
                                        ] {
                                            changed_mon |= ui
                                                .selectable_value(&mut media_mon, val, lbl)
                                                .changed();
                                        }
                                    });
                                if changed_mon {
                                    if !d.payload.is_object() {
                                        d.payload = json!({});
                                    }
                                    d.payload["monitorType"] = json!(media_mon);
                                }
                            });
                            ui.small(
                            "Done applies playback settings. Hidden media closes automatically.",
                        );
                        }
                        LayerKind::Color => {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Color").color(TEXT_SECONDARY).size(12.0));
                                if ui
                                    .color_edit_button_srgba_unmultiplied(&mut layer.color_rgba)
                                    .changed()
                                {
                                    trigger_regen_asset = true;
                                }
                            });
                        }
                        LayerKind::Text => {
                            ui.label(RichText::new("Text").color(TEXT_SECONDARY).size(12.0));
                            egui::Frame::new()
                                .fill(BG_STAGE)
                                .stroke(Stroke::new(1.0_f32, BORDER_CONTROL))
                                .corner_radius(CornerRadius::same(5))
                                .inner_margin(Margin::same(6))
                                .show(ui, |ui| {
                                    egui::ScrollArea::vertical()
                                        .id_salt("edit_text_content_scroll")
                                        .max_height(100.0)
                                        .auto_shrink([false, true])
                                        .show(ui, |ui| {
                                            if ui
                                                .add(
                                                    egui::TextEdit::multiline(
                                                        &mut layer.text_content,
                                                    )
                                                    .desired_rows(3)
                                                    .desired_width(f32::INFINITY)
                                                    .frame(false),
                                                )
                                                .changed()
                                            {
                                                trigger_regen_asset = true;
                                            }
                                        });
                                });
                            ui.horizontal(|ui| {
                                ui.label("Font");
                                let fonts = [
                                    "Segoe UI", "Arial", "Impact", "Consolas", "Calibri",
                                    "Georgia", "Verdana",
                                ];
                                egui::ComboBox::from_id_salt("edit_text_font_combo")
                                    .selected_text(&layer.text_font_family)
                                    .width(150.0)
                                    .show_ui(ui, |ui| {
                                        for f in fonts {
                                            if ui
                                                .selectable_value(
                                                    &mut layer.text_font_family,
                                                    f.to_string(),
                                                    f,
                                                )
                                                .changed()
                                            {
                                                trigger_regen_asset = true;
                                            }
                                        }
                                    });
                                ui.label("Size");
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut layer.text_font_size)
                                            .range(12..=200)
                                            .suffix(" px"),
                                    )
                                    .changed()
                                {
                                    trigger_regen_asset = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.checkbox(&mut layer.text_bold, "Bold").changed() {
                                    trigger_regen_asset = true;
                                }
                                if ui.checkbox(&mut layer.text_italic, "Italic").changed() {
                                    trigger_regen_asset = true;
                                }
                                if ui.checkbox(&mut layer.text_outline, "Outline").changed() {
                                    trigger_regen_asset = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Color");
                                if ui
                                    .color_edit_button_srgba_unmultiplied(&mut layer.text_color)
                                    .changed()
                                {
                                    trigger_regen_asset = true;
                                }
                                ui.label("Outline");
                                if ui
                                    .color_edit_button_srgba_unmultiplied(
                                        &mut layer.text_outline_color,
                                    )
                                    .changed()
                                {
                                    trigger_regen_asset = true;
                                }
                                ui.label("Background");
                                if ui
                                    .color_edit_button_srgba_unmultiplied(&mut layer.text_bg_color)
                                    .changed()
                                {
                                    trigger_regen_asset = true;
                                }
                            });
                        }
                        LayerKind::ImageSlideshow => {
                            ui.horizontal(|ui| {
                                ui.label("Interval");
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut layer.slideshow_interval_sec)
                                            .range(1.0..=120.0)
                                            .speed(0.5)
                                            .suffix(" s"),
                                    )
                                    .changed()
                                {
                                    trigger_full_sync = true;
                                }
                                if ui.checkbox(&mut layer.slideshow_loop, "Loop").changed() {
                                    trigger_full_sync = true;
                                }
                                if ui.button("Add Files").clicked() {
                                    browse_slideshow_for_layer = Some(layer.id.clone());
                                }
                            });
                            let mut remove_slide = None;
                            egui::ScrollArea::vertical()
                                .id_salt("edit_slideshow_list")
                                .max_height(100.0)
                                .show(ui, |ui| {
                                    for (i, p) in layer.slideshow_paths.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            let short = Path::new(p)
                                                .file_name()
                                                .and_then(|s| s.to_str())
                                                .unwrap_or(p);
                                            ui.label(RichText::new(short).size(11.5));
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if ui.small_button("X").clicked() {
                                                        remove_slide = Some(i);
                                                    }
                                                },
                                            );
                                        });
                                    }
                                });
                            if let Some(i) = remove_slide {
                                layer.slideshow_paths.remove(i);
                                if layer.slideshow_index >= layer.slideshow_paths.len() {
                                    layer.slideshow_index = 0;
                                }
                                layer.image_path = layer
                                    .slideshow_paths
                                    .get(layer.slideshow_index)
                                    .cloned()
                                    .unwrap_or_default();
                                trigger_full_sync = true;
                            }
                        }
                        LayerKind::NestedScene => {
                            let cur_name = all_scenes_snap
                                .iter()
                                .find(|(id, _)| *id == layer.nested_scene_id)
                                .map_or("Select scene", |(_, n)| n.as_str());
                            egui::ComboBox::from_label("Scene")
                                .selected_text(cur_name)
                                .width(260.0)
                                .show_ui(ui, |ui| {
                                    for (sid, sname) in &all_scenes_snap {
                                        if *sid == cur_scene_id {
                                            continue;
                                        }
                                        if ui
                                            .selectable_label(layer.nested_scene_id == *sid, sname)
                                            .clicked()
                                        {
                                            layer.nested_scene_id = sid.clone();
                                            trigger_full_sync = true;
                                        }
                                    }
                                });
                        }
                        LayerKind::Group => {
                            ui.label(
                                RichText::new(
                                    "Assign sources to this group from their Properties.",
                                )
                                .color(TEXT_MUTED)
                                .size(11.5),
                            );
                        }
                    }

                    if layer.kind != LayerKind::Group && !groups_snap.is_empty() {
                        ui.add_space(4.0);
                        let cur_grp = layer
                            .group_id
                            .as_deref()
                            .and_then(|gid| {
                                groups_snap
                                    .iter()
                                    .find(|(id, _)| id == gid)
                                    .map(|(_, n)| n.as_str())
                            })
                            .unwrap_or("None");
                        egui::ComboBox::from_label("Group")
                            .selected_text(cur_grp)
                            .width(240.0)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(layer.group_id.is_none(), "None")
                                    .clicked()
                                {
                                    layer.group_id = None;
                                    group_changed = true;
                                    trigger_full_sync = true;
                                }
                                for (gid, gname) in &groups_snap {
                                    if ui
                                        .selectable_label(
                                            layer.group_id.as_deref() == Some(gid.as_str()),
                                            gname,
                                        )
                                        .clicked()
                                    {
                                        layer.group_id = Some(gid.clone());
                                        group_changed = true;
                                        trigger_full_sync = true;
                                    }
                                }
                            });
                    }

                    ui.separator();
                    ui.label(RichText::new("Transform & Crop").strong().size(12.5));
                    let mut t_mod = false;
                    let mut crop_mod = false;
                    let mut edges = layer.crop_edges();
                    let croppable = layer.kind.supports_crop();
                    ui.horizontal(|ui| {
                        t_mod |= ui.checkbox(&mut layer.locked, "Lock position").changed();
                        t_mod |= ui
                            .checkbox(&mut layer.ratio_locked, "Lock aspect ratio")
                            .on_hover_text(
                                "Hold Ctrl while resizing on the canvas for a temporary lock.",
                            )
                            .changed();
                        if croppable
                            && ui
                                .add_enabled(
                                    !layer.locked && layer.has_crop(),
                                    egui::Button::new("Reset Crop"),
                                )
                                .clicked()
                        {
                            edges = [0.0; 4];
                            crop_mod = true;
                        }
                    });
                    egui::Grid::new("crop_transform_grid")
                        .num_columns(4)
                        .spacing([10.0, 6.0])
                        .show(ui, |ui| {
                            t_mod |= transform_fields(ui, layer, 2);
                            for (idx, label) in
                                [(0, "Left"), (2, "Right"), (1, "Top"), (3, "Bottom")]
                            {
                                ui.label(format!("Crop {label}"));
                                let max = if !croppable {
                                    3000.0
                                } else if idx % 2 == 0 {
                                    layer.source_width.max(1.0)
                                } else {
                                    layer.source_height.max(1.0)
                                };
                                crop_mod |= ui
                                    .add_enabled(
                                        croppable && !layer.locked,
                                        egui::DragValue::new(&mut edges[idx])
                                            .range(0.0..=max)
                                            .fixed_decimals(0),
                                    )
                                    .changed();
                                if idx >= 2 {
                                    ui.end_row();
                                }
                            }
                        });
                    if croppable {
                        ui.small("Ctrl + drag to keep proportions. Alt + drag a handle to crop.");
                        if crop_mod {
                            crop_mod = layer.set_media_crop(edges);
                        }
                    } else if crop_mod {
                        [
                            layer.crop_left,
                            layer.crop_top,
                            layer.crop_right,
                            layer.crop_bottom,
                        ] = edges;
                    }

                    if crop_mod {
                        t_mod = true;
                    }

                    if t_mod {
                        trigger_transform_only = Some(layer.clone());
                    }

                    ui.add_space(6.0);
                    ui.separator();
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let done_btn = egui::Button::new(
                            RichText::new("Done")
                                .color(Color32::WHITE)
                                .strong()
                                .size(12.0),
                        )
                        .fill(OBS_BLUE_SELECTED)
                        .stroke(Stroke::new(1.0_f32, OBS_BLUE_ACCENT))
                        .corner_radius(CornerRadius::same(4))
                        .min_size(Vec2::new(84.0, 28.0));
                        if ui.add(done_btn).clicked() {
                            clicked_done_props = true;
                        }
                        cancel = modal_secondary_button(ui, "Cancel").clicked();
                        if ui
                        .button("Defaults")
                        .on_hover_text(
                            "Reset transform and source options. Keep the selected file or device.",
                        )
                        .clicked()
                    {
                        if let Some(d) = draft.as_deref_mut() {
                            restore_source_defaults(d, canvas);
                            layer.reset_crop_and_transform(canvas.0, canvas.1);
                            if layer.kind == LayerKind::Browser {
                                layer.payload["autoFitBounds"] = json!(false);
                                layer.payload["autoFitExplicit"] = json!(true);
                            }
                            trigger_transform_only = Some(layer.clone());
                            return;
                        }
                        restore_source_defaults(layer, canvas);
                        trigger_regen_asset = matches!(
                            layer.kind,
                            LayerKind::Color | LayerKind::Text | LayerKind::AlertBox
                        );
                        trigger_full_sync = true;
                    }
                    });
                },
            );
        }
        if reset_frame {
            self.browser_frame_memo.remove(&edit_id);
        }
        // Like OBSBasicProperties, restore the opening snapshot on Cancel.
        if cancel || (!open && !clicked_done_props) {
            if let Some((before, feed)) = self.properties_before.take()
                && let Some(current) = self
                    .active_scene_mut()
                    .layers
                    .iter_mut()
                    .find(|l| l.id == edit_id)
            {
                let changed = *current != before;
                *current = before;
                if is_alert_layer {
                    self.profile.live_feed_settings = feed;
                    self.alert_last_rendered_key.clear();
                    self.alert_pending_web_jobs.clear();
                    self.alert_web_debounce_until = None;
                    self.next_alert_render_seq(&edit_id);
                }
                if changed {
                    normalize_group_layer_positions(&mut self.active_scene_mut().layers);
                }
                if changed || is_alert_layer {
                    self.regenerate_generated_layer_asset(&edit_id);
                    self.mark_scene_dirty();
                }
            }
            self.edit_source_layer_id = None;
            self.decoder_draft = None;
            self.alert_preview_texture = None;
            return;
        }
        if let Some(lid) = browse_for_layer {
            self.spawn_native_image_picker(Some(lid));
        }
        if let Some(lid) = browse_media_for_layer {
            self.spawn_native_media_picker(Some(lid));
        }
        if let Some(lid) = browse_slideshow_for_layer {
            self.spawn_native_slideshow_picker(lid);
        }
        if refresh_cameras_props {
            self.refresh_sources_with_cameras();
        }
        if let Some(lid) = refresh_browser_for_layer
            && let Some(client) = self.bridge.clone()
        {
            self.browser_loading_layers
                .insert(lid.clone(), Instant::now());
            let tx = self.tx.clone();
            thread::spawn(move || {
                let res = client.call(
                    "mediasdk.refreshBrowserSource",
                    json!({ "clientId": lid }),
                    Duration::from_secs(10),
                );
                if let Err(err) = res {
                    let _ = tx.send(WorkerMsg::Error(format!("Browser refresh failed: {err}")));
                }
            });
        }
        if clear_alert_bg_img_props {
            self.alert_bg_cached_image = None;
        }
        if alert_feed_modified {
            self.profile.live_feed_settings = alert_feed_settings;
            self.alert_last_rendered_key.clear();
            self.alert_preview_texture = None;
            self.alert_web_debounce_until = if alert_css_typed {
                Some(Instant::now() + Duration::from_millis(250))
            } else {
                None
            };
            self.save_profile();
        }
        if let Some(kind) = pick_alert_sound_props {
            self.spawn_native_sound_picker(kind);
        }
        if pick_alert_bg_img_props {
            self.spawn_native_alert_bg_picker();
        }
        if let Some(kind) = test_alert_kind_props {
            self.alert_web_debounce_until = None;
            self.alert_last_rendered_key.remove(&edit_id);
            self.alert_preview_texture = None;
            self.trigger_test_alert(&edit_id, kind);
            ctx.request_repaint();
            play_live_alert_sound(kind, &self.project_root, &self.profile.live_feed_settings);
        } else if is_alert_layer && (alert_feed_modified || trigger_regen_asset) {
            if let Some((ref id, _, ref mut end)) = self.test_alert
                && id == &edit_id
            {
                *end = Instant::now() + Duration::from_secs(6);
            } else if !self.is_live {
                let preview_pinned = self
                    .active_scene()
                    .layers
                    .iter()
                    .any(|l| l.id == edit_id && l.alert_preview_always);
                if !preview_pinned {
                    self.trigger_test_alert(&edit_id, LiveFeedKind::Follow);
                }
            }
            ctx.request_repaint();
        }
        if check_mobile_firewall_props {
            self.spawn_mobile_cast_firewall_check(false);
        }
        if repair_mobile_firewall_props {
            self.spawn_mobile_cast_firewall_repair();
        }
        if let Some(lid) = reconnect_mobile_cast_props {
            self.reconnect_mobile_cast_layer(&lid);
        }
        if let Some(dev_id) = monitor_device_update {
            self.profile.monitor_device_id = dev_id;
            self.push_monitor_device();
            self.save_profile();
        }
        if let Some((lid, vol, muted, mon)) = live_visual_audio_update {
            if let Some(client) = self.bridge.clone() {
                thread::spawn(move || {
                    let _ = client.call(
                        "mediasdk.setVisualAudio",
                        json!({
                            "clientId": lid,
                            "volume": vol,
                            "muted": muted,
                            "monitorType": mon,
                        }),
                        Duration::from_secs(4),
                    );
                });
            }
            self.save_profile();
        }
        if clicked_done_props
            && let Some(d) = draft.as_deref()
            && let Some(layer) = self
                .active_scene_mut()
                .layers
                .iter_mut()
                .find(|l| l.id == edit_id)
        {
            let url_changed = layer.kind == LayerKind::Browser
                && layer.source_key != d.payload["url"].as_str().unwrap_or(&d.source_key).trim();
            trigger_full_sync |= apply_decoder_settings(layer, d);
            if url_changed {
                self.browser_frame_memo.remove(&edit_id);
            }
        }
        if group_changed {
            normalize_group_layer_positions(&mut self.active_scene_mut().layers);
        }
        if trigger_regen_asset {
            self.alert_last_rendered_key.remove(&edit_id);
            if !is_alert_layer {
                self.regenerate_generated_layer_asset(&edit_id);
            }
            self.mark_scene_dirty();
        } else if trigger_full_sync {
            let is_browser = self
                .active_scene()
                .layers
                .iter()
                .any(|l| l.id == edit_id && l.kind == LayerKind::Browser);
            if is_browser {
                self.browser_loading_layers
                    .insert(edit_id.clone(), Instant::now());
            }
            self.mark_scene_dirty();
            if is_browser && !self.studio_mode {
                self.trigger_scene_sync();
            }
        } else if let Some(l) = trigger_transform_only {
            self.pending_auto_frame_layers.remove(&l.id);
            self.push_single_layer_transform(&l);
            self.save_profile();
        }
        if clicked_done_props {
            self.save_profile();
            open = false;
        }
        if !open {
            self.properties_before = None;
            self.alert_preview_texture = None;
            self.edit_source_layer_id = None;
            self.decoder_draft = None;
        } else {
            self.decoder_draft = draft;
        }
    }
}

// Merge only decoder settings. Auto-fit, transforms and visibility may have
// changed independently since the dialog opened.
fn apply_decoder_settings(layer: &mut ObsLayer, draft: &ObsLayer) -> bool {
    if layer.kind != draft.kind || layer.id != draft.id {
        return false;
    }
    let before = layer.clone();
    match layer.kind {
        LayerKind::Browser => {
            let url = draft.payload["url"]
                .as_str()
                .unwrap_or(&draft.source_key)
                .trim();
            if browser_auto_fit_enabled(layer)
                && (layer.source_key != url
                    || layer.source_width != draft.source_width
                    || layer.source_height != draft.source_height)
            {
                reset_layer_crop_preserving_visual_position(layer);
            }
            let (old_sw, old_sh) = (layer.source_width, layer.source_height);
            layer.source_key = url.to_owned();
            layer.source_width = draft.source_width;
            layer.source_height = draft.source_height;
            if !layer.has_crop() {
                if (layer.width - old_sw).abs() < 1.0 {
                    layer.width = draft.source_width;
                }
                if (layer.height - old_sh).abs() < 1.0 {
                    layer.height = draft.source_height;
                }
            }
            layer.camera_fps = draft.camera_fps;
            layer.payload["url"] = json!(url);
            for key in ["muted", "customCss"] {
                if let Some(value) = draft.payload.get(key) {
                    layer.payload[key] = value.clone();
                }
            }
        }
        LayerKind::Media => {
            let path = draft.media_path.trim().trim_matches('"');
            if path != layer.media_path {
                layer.source_key = path.to_owned();
                layer.media_path = path.to_owned();
                layer.payload["path"] = json!(path);
            }
            layer.media_loop = draft.media_loop;
            layer.media_hard_decode = draft.media_hard_decode;
            layer.media_restart_on_active = draft.media_restart_on_active;
            layer.media_muted = draft.media_muted;
            layer.media_volume = draft.media_volume;
            if let Some(mon) = draft.payload.get("monitorType") {
                if !layer.payload.is_object() {
                    layer.payload = json!({});
                }
                layer.payload["monitorType"] = mon.clone();
            }
        }
        _ => return false,
    }
    before != *layer
}

fn restore_source_defaults(layer: &mut ObsLayer, canvas: (f32, f32)) {
    let d = ObsLayer::default();
    layer.reset_crop_and_transform(canvas.0, canvas.1);
    match layer.kind {
        LayerKind::Monitor | LayerKind::Window | LayerKind::Game => {
            layer.show_cursor = d.show_cursor;
            layer.force_winrt = d.force_winrt;
            layer.forbid_game_inject = d.forbid_game_inject;
        }
        LayerKind::Camera => layer.camera_fps = d.camera_fps,
        LayerKind::Media => {
            layer.media_loop = d.media_loop;
            layer.media_hard_decode = d.media_hard_decode;
            layer.media_muted = d.media_muted;
            layer.media_volume = d.media_volume;
            layer.media_restart_on_active = d.media_restart_on_active;
        }
        LayerKind::Browser => {
            layer.camera_fps = d.camera_fps;
            if let Some(obj) = layer.payload.as_object_mut() {
                obj.insert("customCss".into(), json!(""));
                obj.insert("muted".into(), json!(false));
                obj.insert("autoFitBounds".into(), json!(false));
                obj.insert("autoFitExplicit".into(), json!(true));
            }
        }
        LayerKind::Color => layer.color_rgba = d.color_rgba,
        LayerKind::Text => {
            layer.text_color = d.text_color;
            layer.text_bg_color = d.text_bg_color;
            layer.text_font_family = d.text_font_family;
            layer.text_font_size = d.text_font_size;
            layer.text_outline = d.text_outline;
            layer.text_outline_color = d.text_outline_color;
            layer.text_bold = false;
            layer.text_italic = false;
        }
        LayerKind::ImageSlideshow => {
            layer.slideshow_interval_sec = d.slideshow_interval_sec;
            layer.slideshow_loop = d.slideshow_loop;
        }
        LayerKind::AlertBox => {
            layer.alert_show_follow = true;
            layer.alert_show_gift = true;
            layer.alert_show_share = true;
            layer.alert_duration_sec = d.alert_duration_sec;
            layer.alert_light_card = d.alert_light_card;
        }
        _ => {}
    }
}

#[test]
fn defaults_keep_media_identity_and_file() {
    let mut l = ObsLayer {
        id: "a".into(),
        kind: LayerKind::Media,
        media_path: "file.mp4".into(),
        media_loop: false,
        media_volume: 0.1,
        ..Default::default()
    };
    restore_source_defaults(&mut l, (1920., 1080.));
    assert_eq!(l.media_path, "file.mp4");
    assert_eq!(l.id, "a");
    assert!(l.media_loop);
    assert_eq!(l.media_volume, 1.);
}

#[test]
fn media_edits_commit_once_without_overwriting_layout() {
    let mut layer = ObsLayer {
        kind: LayerKind::Media,
        media_path: "old.mp4".into(),
        ..Default::default()
    };
    let mut draft = layer.clone();
    draft.media_volume = 0.45;
    draft.media_path = r#" "new clip.mp4" "#.into();
    layer.crop_left = 22.;
    layer.visible = false;
    assert!(apply_decoder_settings(&mut layer, &draft));
    assert_eq!(layer.payload["path"], "new clip.mp4");
    assert_eq!(layer.media_volume, 0.45);
    assert!(!layer.visible);
    assert_eq!(layer.crop_left, 22.);
    assert!(!apply_decoder_settings(&mut layer, &draft));
}

#[test]
fn browser_draft_preserves_runtime_options_and_ignores_unrelated_layers() {
    let mut layer = ObsLayer {
        kind: LayerKind::Browser,
        id: "web".into(),
        source_key: "https://example.org".into(),
        payload: json!({"url":"https://example.org","autoFitBounds":false}),
        ..Default::default()
    };
    let mut draft = layer.clone();
    draft.payload["customCss"] = json!("body {color:red}");
    draft.camera_fps = 45;
    layer.payload["autoFitBounds"] = json!(true);
    layer.crop_top = 40.;
    assert!(apply_decoder_settings(&mut layer, &draft));
    assert_eq!(layer.camera_fps, 45);
    assert_eq!(layer.payload["customCss"], "body {color:red}");
    assert!(browser_auto_fit_enabled(&layer));
    assert_eq!(layer.crop_top, 40.);
    assert!(!apply_decoder_settings(&mut layer, &draft));
    draft.id = "other".into();
    draft.camera_fps = 30;
    assert!(!apply_decoder_settings(&mut layer, &draft));
    assert_eq!(layer.camera_fps, 45);
}

#[test]
fn browser_decoder_settings_sync_uncropped_one_to_one_display_box_to_thin_hud_height() {
    let mut layer = ObsLayer {
        kind: LayerKind::Browser,
        id: "hud".into(),
        source_key: "https://example.org/hud".into(),
        source_width: 1920.0,
        source_height: 1080.0,
        width: 1920.0,
        height: 1080.0,
        payload: json!({"url":"https://example.org/hud","autoFitBounds":false}),
        ..Default::default()
    };
    let mut draft = layer.clone();
    draft.source_width = 980.0;
    draft.source_height = 54.0;
    assert!(apply_decoder_settings(&mut layer, &draft));
    assert_eq!(layer.source_width, 980.0);
    assert_eq!(layer.source_height, 54.0);
    assert_eq!(layer.width, 980.0);
    assert_eq!(layer.height, 54.0);
}
