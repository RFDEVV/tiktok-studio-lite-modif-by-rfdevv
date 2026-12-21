//! Comment reader: speaks Live Feed events with Windows SAPI voices.
//!
//! One worker thread owns the single speech queue so voice changes never
//! overlap two utterances. Voices are whatever the machine has installed, so
//! the picker lists them at runtime instead of hard-coding a language set.

use super::*;

#[derive(Debug, Clone, PartialEq)]
pub(in crate::app) struct TtsVoice {
    pub name: String,
    pub culture: String,
    pub gender: String,
}

impl TtsVoice {
    pub fn label(&self) -> String {
        let culture = self.culture.trim();
        let gender = self.gender.trim();
        match (culture.is_empty(), gender.is_empty()) {
            (false, false) => format!("{} ({culture}, {gender})", self.name),
            (false, true) => format!("{} ({culture})", self.name),
            _ => self.name.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(in crate::app) struct TtsUtterance {
    pub text: String,
    pub voice: String,
    pub rate: i32,
    pub pitch: i32,
    pub volume: u8,
    pub is_host: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(in crate::app) struct TtsOverlayLine {
    pub text: String,
    pub is_host: bool,
    pub at: Instant,
}

const OVERLAY_HOLD: Duration = Duration::from_secs(5);

/// Collapses whitespace, drops control characters and quotes that would break
/// the PowerShell literal, and caps runaway comment lengths.
pub(in crate::app) fn sanitize_tts_text(input: &str, max_chars: u32) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_space = false;
    for c in input.chars() {
        let c = if c.is_control() { ' ' } else { c };
        // Quotes would break the PowerShell single-quoted literal; treat them
        // as whitespace so `"x" 'y'` collapses to `x y`.
        let c = if c == '\'' || c == '"' { ' ' } else { c };
        if c == ' ' {
            if !last_space {
                out.push(' ');
            }
            last_space = true;
            continue;
        }
        last_space = false;
        out.push(c);
    }
    let trimmed = out.trim();
    if max_chars > 0 {
        trimmed.chars().take(max_chars as usize).collect()
    } else {
        trimmed.to_string()
    }
}

/// Parses the picker output: `Name|Culture|Gender` per line.
pub(in crate::app) fn parse_voice_list(raw: &str) -> Vec<TtsVoice> {
    let mut voices = Vec::new();
    for line in raw.lines() {
        let mut parts = line.trim().split('|');
        let Some(name) = parts.next().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        voices.push(TtsVoice {
            name: name.to_string(),
            culture: parts.next().unwrap_or("").trim().to_string(),
            gender: parts.next().unwrap_or("").trim().to_string(),
        });
    }
    voices
}

/// Escapes a value for a single-quoted PowerShell string literal.
fn ps_single_quote(value: &str) -> String {
    value.replace('\'', "''")
}

fn build_speak_script(u: &TtsUtterance) -> String {
    let rate = u.rate.clamp(-10, 10) * 10;
    let pitch = u.pitch.clamp(-10, 10) * 10;
    let volume = u.volume.min(100);
    // SSML lets SAPI apply prosody; plain Speak is the fallback when a voice
    // rejects SSML.
    let ssml = format!(
        "<speak version=\"1.0\" xmlns=\"http://www.w3.org/2001/10/synthesis\" xml:lang=\"en-US\"><prosody rate=\"{rate}%\" pitch=\"{pitch}%\" volume=\"{volume}\">{}</prosody></speak>",
        u.text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    );
    let voice = ps_single_quote(&u.voice);
    let plain = ps_single_quote(&u.text);
    let ssml = ps_single_quote(&ssml);
    format!(
        "Add-Type -AssemblyName System.Speech; \
         $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
         if ('{voice}' -ne '') {{ try {{ $s.SelectVoice('{voice}') }} catch {{}} }}; \
         $s.Volume = {volume}; \
         try {{ $s.SpeakSsml('{ssml}') }} catch {{ $s.Speak('{plain}') }}; \
         $s.Dispose()"
    )
}

fn speak_blocking(u: TtsUtterance) {
    // ponytail: one PowerShell process per utterance (~200 ms startup). Pool a
    // persistent host process if busy comment volume makes the gap noticeable.
    let script = build_speak_script(&u);
    let mut cmd = Command::new(studio_core::engine_updater::windows_powershell_exe());
    studio_core::hide_console_window(&mut cmd);
    let _ = cmd
        .args(["-NoProfile", "-NonInteractive", "-Command", script.as_str()])
        .output();
}

pub(in crate::app) struct TtsService {
    tx: mpsc::Sender<TtsUtterance>,
    pub voices: Vec<TtsVoice>,
    pub overlay: VecDeque<TtsOverlayLine>,
}

impl TtsService {
    pub(in crate::app) fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<TtsUtterance>();
        // One speaker thread: utterances queue instead of overlapping.
        thread::spawn(move || {
            for utterance in rx {
                speak_blocking(utterance);
            }
        });
        Self {
            tx,
            voices: Vec::new(),
            overlay: VecDeque::new(),
        }
    }

    pub(in crate::app) fn speak(&mut self, u: TtsUtterance, max_overlay: usize) {
        let text = sanitize_tts_text(&u.text, 0);
        if text.is_empty() {
            return;
        }
        let u = TtsUtterance {
            text: text.clone(),
            ..u
        };
        let is_host = u.is_host;
        self.overlay.push_back(TtsOverlayLine {
            text,
            is_host,
            at: Instant::now(),
        });
        while self.overlay.len() > max_overlay.max(1) {
            self.overlay.pop_front();
        }
        let _ = self.tx.send(u);
    }

    pub(in crate::app) fn prune_overlay(&mut self) {
        let now = Instant::now();
        self.overlay
            .retain(|l| now.duration_since(l.at) < OVERLAY_HOLD);
    }

    /// Loads the installed voice list off the UI thread; the result comes back
    /// as `WorkerMsg::TtsVoices`.
    pub(in crate::app) fn enumerate_voices(&self, tx: mpsc::Sender<WorkerMsg>) {
        thread::spawn(move || {
            let cmd = "Add-Type -AssemblyName System.Speech; \
                 (New-Object System.Speech.Synthesis.SpeechSynthesizer).GetInstalledVoices() | \
                 ForEach-Object { $_.VoiceInfo.Name + '|' + $_.VoiceInfo.Culture + '|' + $_.VoiceInfo.Gender }";
            let mut proc = Command::new(studio_core::engine_updater::windows_powershell_exe());
            studio_core::hide_console_window(&mut proc);
            if let Ok(out) = proc
                .args(["-NoProfile", "-NonInteractive", "-Command", cmd])
                .output()
            {
                let voices = parse_voice_list(&String::from_utf8_lossy(&out.stdout));
                let _ = tx.send(WorkerMsg::TtsVoices(voices));
            }
        });
    }
}

/// Maps a Live Feed item to the spoken sentence, or `None` when the user
/// muted that event kind.
pub(in crate::app) fn utterance_for_item(
    item: &crate::obs_model::LiveFeedItem,
    settings: &crate::obs_model::LiveFeedSettings,
) -> Option<String> {
    use crate::obs_model::LiveFeedKind as K;
    let speaker = item.username.trim();
    let speaker = if speaker.is_empty() {
        "Viewer"
    } else {
        speaker
    };
    let text = item.text.trim();
    let line = match item.kind {
        K::Chat if settings.tts_read_chat => {
            format!("{speaker} berkata: {text}")
        }
        K::Join if settings.tts_read_join => format!("{speaker} masuk"),
        K::Gift if settings.tts_read_gift => {
            let gift = if item.gift_name.trim().is_empty() {
                text
            } else {
                item.gift_name.trim()
            };
            if item.count > 1 {
                format!("Terima kasih {speaker} atas {gift} kali {}", item.count)
            } else {
                format!("Terima kasih {speaker} atas {gift}")
            }
        }
        K::Follow if settings.tts_read_follow => format!("{speaker} mengikuti"),
        K::Share if settings.tts_read_share => format!("{speaker} membagikan siaran"),
        _ => return None,
    };
    let cleaned = sanitize_tts_text(&line, settings.tts_max_chars);
    (!cleaned.is_empty()).then_some(cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obs_model::{LiveFeedItem, LiveFeedKind};

    #[test]
    fn utterance_maps_feed_events_and_respects_toggles() {
        let item = |kind| LiveFeedItem {
            id: "m1".into(),
            kind,
            user_id: "u1".into(),
            username: "Budi".into(),
            display_id: "budi".into(),
            text: String::new(),
            gift_id: "5655".into(),
            gift_name: "Rose".into(),
            group_id: String::new(),
            count: 3,
            diamonds: 0,
            repeat_end: true,
            avatar_url: String::new(),
            avatar_fallback_urls: Vec::new(),
            is_follower: false,
            badge_level: 0,
            fan_tier: String::new(),
        };
        let mut s = crate::obs_model::LiveFeedSettings::default();
        assert_eq!(
            utterance_for_item(&item(LiveFeedKind::Chat), &s).unwrap(),
            "Budi berkata:"
        );
        assert_eq!(
            utterance_for_item(&item(LiveFeedKind::Gift), &s).unwrap(),
            "Terima kasih Budi atas Rose kali 3"
        );
        s.tts_read_gift = false;
        assert!(utterance_for_item(&item(LiveFeedKind::Gift), &s).is_none());
        s.tts_read_join = true;
        assert_eq!(
            utterance_for_item(&item(LiveFeedKind::Join), &s).unwrap(),
            "Budi masuk"
        );
    }

    #[test]
    fn sanitize_strips_quotes_controls_and_caps_length() {
        assert_eq!(
            sanitize_tts_text("  hi\n\tthere  \"x\" 'y' ", 0),
            "hi there x y"
        );
        assert_eq!(sanitize_tts_text("abcdef", 3), "abc");
        assert_eq!(sanitize_tts_text("\u{0007}bell", 0), "bell");
    }

    #[test]
    fn parse_voice_list_skips_blank_and_malformed_lines() {
        let voices = parse_voice_list(
            "Microsoft Zira Desktop|en-US|Female\n\n  \nMicrosoft Gadis|id-ID|Female\nNoMeta",
        );
        assert_eq!(voices.len(), 3);
        assert_eq!(voices[1].label(), "Microsoft Gadis (id-ID, Female)");
        assert_eq!(voices[2].label(), "NoMeta");
    }

    #[test]
    fn speak_script_escapes_quotes_and_clamps_prosody() {
        let script = build_speak_script(&TtsUtterance {
            text: "it's <b> & done".into(),
            voice: "O'Brien Voice".into(),
            rate: 40,
            pitch: -40,
            volume: 250,
            is_host: false,
        });
        assert!(script.contains("O''Brien Voice"));
        assert!(script.contains("it''s &lt;b&gt; &amp; done"));
        assert!(script.contains("rate=\"100%\""));
        assert!(script.contains("pitch=\"-100%\""));
        assert!(script.contains("$s.Volume = 100"));
    }
}
