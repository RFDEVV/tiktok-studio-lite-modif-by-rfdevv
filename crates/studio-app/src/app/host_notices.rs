use super::*;

struct Notice {
    id: String,
    title: String,
    body: String,
    appeal_url: String,
    is_violation: bool,
}

const VIOLATION_SUBSTRINGS: &[&str] = &[
    "violation",
    "suspended",
    "suspension",
    "restricted",
    "restriction",
    "terminated",
    "pelanggaran",
    "dibatasi",
    "dihentikan",
    "dibekukan",
];

fn contains_ascii_word_ignore_case(haystack: &str, word: &str) -> bool {
    let bytes = haystack.as_bytes();
    let target = word.as_bytes();
    if target.is_empty() || bytes.len() < target.len() {
        return false;
    }
    bytes
        .windows(target.len())
        .enumerate()
        .any(|(idx, window)| {
            let left_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric();
            let end = idx + target.len();
            let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
            left_ok && right_ok && window.eq_ignore_ascii_case(target)
        })
}

fn detect_violation_notice(data: &Value, id: &str, title: &str, body: &str) -> bool {
    if data["isViolation"] == true || !id.is_empty() {
        return true;
    }
    for text in [title, body] {
        if text.is_empty() {
            continue;
        }
        let lower = text.to_lowercase();
        if VIOLATION_SUBSTRINGS.iter().any(|kw| lower.contains(kw)) {
            return true;
        }
        if contains_ascii_word_ignore_case(text, "ban")
            || contains_ascii_word_ignore_case(text, "banned")
        {
            return true;
        }
    }
    false
}

#[derive(Default)]
pub(super) struct HostNotices {
    // A final ControlMessage may arrive in the same frame as LiveDropped.
    room: String,
    dialogs: VecDeque<Notice>,
    toast: Option<(String, Instant)>,
    pending_appeal: Option<(String, String)>,
}

impl HostNotices {
    pub(super) fn begin_room(&mut self, room: &str) {
        self.room.clear();
        self.room.push_str(room);
        self.dialogs.clear();
        self.toast = None;
        if room.is_empty() {
            self.pending_appeal = None;
        }
    }

    pub(super) fn receive(&mut self, data: &Value) {
        if self.room.is_empty() || data["roomId"].as_str() != Some(&self.room) {
            return;
        }
        let field = |key: &str| data[key].as_str().unwrap_or("").trim();
        let id = field("punishId");
        if data["retract"] == true {
            if !id.is_empty() {
                self.dialogs.retain(|n| n.id != id);
            }
            return;
        }
        let (title, body, toast, appeal_url) = (
            field("title"),
            field("body"),
            field("toast"),
            field("appealUrl"),
        );
        if !title.is_empty() || !body.is_empty() {
            let is_violation = detect_violation_notice(data, id, title, body);
            self.dialogs.push_back(Notice {
                id: id.into(),
                title: title.into(),
                body: body.into(),
                appeal_url: appeal_url.into(),
                is_violation,
            });
        }
        if !toast.is_empty() {
            self.toast = Some((toast.into(), Instant::now()));
        }
    }

    pub(super) fn take_appeal_request(&mut self) -> Option<(String, String)> {
        self.pending_appeal.take()
    }

    pub(super) fn is_open(&self) -> bool {
        !self.dialogs.is_empty()
    }

    pub(super) fn show_message(&mut self, message: &str) {
        self.toast = Some((message.to_owned(), Instant::now()));
    }

    pub(super) fn dismiss(&mut self) -> bool {
        self.dialogs.pop_front().is_some()
    }

    pub(super) fn show(&mut self, ctx: &egui::Context) {
        if let Some((toast, since)) = &self.toast {
            // TikTok LIVE Studio 1.41.2: creator-ui module 489235, ToastV3 default.
            let remaining = Duration::from_secs(3).saturating_sub(since.elapsed());
            if remaining.is_zero() {
                self.toast = None;
            } else {
                ctx.request_repaint_after(remaining);
                egui::Area::new(Id::new("host_notice_toast"))
                    .anchor(egui::Align2::CENTER_TOP, [0.0, 42.0])
                    .order(egui::Order::Foreground)
                    .show(ctx, |ui| {
                        egui::Frame::popup(ui.style())
                            .fill(BG_SURFACE)
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.set_max_width(460.0);
                                ui.label(RichText::new("TikTok LIVE").strong());
                                ui.label(toast);
                            });
                    });
            }
        }
        let Some(notice) = self.dialogs.front() else {
            return;
        };
        let show_appeal = notice.is_violation || !notice.appeal_url.is_empty();
        let notice_id = notice.id.clone();
        let notice_appeal_url = notice.appeal_url.clone();
        let mut open = true;
        let mut dismiss = false;
        let mut appeal = false;
        show_studio_modal(
            ctx,
            "host_notice",
            "TikTok LIVE",
            Some(ObsIcon::AlertBox),
            460.0,
            &mut open,
            |ui, width| {
                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .show(ui, |ui| {
                        if !notice.title.is_empty() {
                            ui.label(
                                RichText::new(&notice.title)
                                    .strong()
                                    .size(16.0)
                                    .color(TEXT_PRIMARY),
                            );
                        }
                        if !notice.body.is_empty() {
                            ui.label(RichText::new(&notice.body).color(TEXT_PRIMARY));
                        }
                    });
                modal_footer_sep(ui, width);
                ui.horizontal(|ui| {
                    dismiss = modal_primary_button(ui, "OK", true).clicked();
                    if show_appeal && modal_secondary_button(ui, "Appeal...").clicked() {
                        appeal = true;
                    }
                });
            },
        );
        if appeal {
            self.pending_appeal = Some((notice_id, notice_appeal_url));
        }
        if !open || dismiss {
            self.dismiss();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_notice_is_room_scoped_and_only_retracts_the_matching_dialog() {
        let mut notices = HostNotices::default();
        let msg =
            json!({"roomId":"42", "punishId":"a", "title":"A", "body":"Body", "toast":"Short"});
        notices.begin_room("43");
        notices.receive(&msg);
        assert!(!notices.is_open() && notices.toast.is_none());
        notices.begin_room("42");
        notices.receive(&msg);
        notices.receive(&json!({"roomId":"42", "punishId":"b", "title":"B"}));
        assert_eq!(notices.dialogs.front().unwrap().title, "A");
        notices.receive(&json!({"roomId":"42", "punishId":"a", "retract":true}));
        assert_eq!(notices.toast.as_ref().unwrap().0, "Short");
        assert_eq!(notices.dialogs.front().unwrap().title, "B");
        assert!(notices.dismiss());
        assert!(!notices.is_open());
        notices.receive(&msg);
        notices.begin_room("44");
        assert!(!notices.is_open() && notices.toast.is_none());
    }

    #[test]
    fn violation_detection_and_appeal_request_cover_punish_id_url_and_en_id_keywords() {
        let mut notices = HostNotices::default();
        notices.begin_room("99");

        // Non-violation notice (including words containing "ban" like "bandwidth") stays plain.
        notices.receive(&json!({
            "roomId": "99",
            "title": "Network tip",
            "body": "Low bandwidth detected on your connection."
        }));
        let plain = notices.dialogs.front().expect("plain dialog");
        assert!(!plain.is_violation);
        assert!(plain.appeal_url.is_empty());
        notices.dismiss();

        // Explicit punishId + appealUrl
        notices.receive(&json!({
            "roomId": "99",
            "punishId": "7399123",
            "title": "Notice",
            "body": "Stream ended.",
            "appealUrl": " https://livecenter.tiktok.com/appeal?id=7399123 "
        }));
        let with_id = notices.dialogs.front().expect("punishId dialog");
        assert!(with_id.is_violation);
        assert_eq!(
            with_id.appeal_url,
            "https://livecenter.tiktok.com/appeal?id=7399123"
        );
        notices.dismiss();

        // English & Indonesian moderation keywords without punishId
        for (title, body) in [
            ("LIVE Suspended", "Community Guidelines violation"),
            ("Access Restricted", "Your LIVE was terminated"),
            ("Account Ban", "Temporary LIVE ban applied"),
            ("Akses LIVE Dibatasi", "Terdeteksi pelanggaran panduan"),
            ("Siaran Dihentikan", "Akun Anda dibatasi sementara"),
        ] {
            notices.receive(&json!({
                "roomId": "99",
                "title": title,
                "body": body,
            }));
            let d = notices.dialogs.back().expect("violation dialog");
            assert!(d.is_violation, "expected violation for {title} / {body}");
        }
        notices.begin_room("99");

        // Explicit boolean flag from bridge
        notices.receive(&json!({
            "roomId": "99",
            "title": "Moderation",
            "body": "Action taken",
            "isViolation": true,
            "punishId": "p_55",
            "appealUrl": "https://livecenter.tiktok.com/"
        }));
        assert_eq!(notices.take_appeal_request(), None);
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            notices.show(ctx);
        });
        assert!(notices.is_open());
        notices.pending_appeal = Some(("p_55".into(), "https://livecenter.tiktok.com/".into()));
        assert_eq!(
            notices.take_appeal_request(),
            Some(("p_55".into(), "https://livecenter.tiktok.com/".into()))
        );
        assert_eq!(notices.take_appeal_request(), None);
    }
}
