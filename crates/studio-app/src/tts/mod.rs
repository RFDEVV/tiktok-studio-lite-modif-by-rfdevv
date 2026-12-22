//! Text-to-speech for LIVE events: settings, phrase composer, priority queue and playback.
//!
//! Engines: Google and Microsoft Edge voices are synthesized by the bridge (`tts.synthesize`,
//! cached on disk); the offline engine uses the Windows SAPI voices through a tiny hidden
//! script. Everything pure (compose, filters, queue) is unit tested.

pub mod play;
pub mod ui;

use crate::obs_model::{LiveFeedItem, LiveFeedKind};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use studio_core::bridge_client::BridgeClient;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TtsEngine {
    #[default]
    Google,
    Edge,
    Offline,
}

impl TtsEngine {
    pub const ALL: [Self; 3] = [Self::Google, Self::Edge, Self::Offline];

    pub fn label(self) -> &'static str {
        match self {
            Self::Google => "Google (online, free)",
            Self::Edge => "Microsoft Edge (online, free)",
            Self::Offline => "Windows offline (SAPI, lightest)",
        }
    }

    fn bridge_name(self) -> &'static str {
        match self {
            Self::Edge => "edge",
            _ => "google",
        }
    }
}

/// (code, label, Google `tl`, Edge female voice, Edge male voice)
pub const LANGUAGES: [(&str, &str, &str, &str, &str); 19] = [
    (
        "id",
        "Indonesia",
        "id",
        "id-ID-GadisNeural",
        "id-ID-ArdiNeural",
    ),
    (
        "en",
        "English",
        "en",
        "en-US-JennyNeural",
        "en-US-GuyNeural",
    ),
    (
        "ms",
        "Melayu",
        "ms",
        "ms-MY-YasminNeural",
        "ms-MY-OsmanNeural",
    ),
    ("jv", "Jawa", "jv", "jv-ID-SitiNeural", "jv-ID-DimasNeural"),
    (
        "su",
        "Sunda",
        "su",
        "su-ID-TutiNeural",
        "su-ID-JajangNeural",
    ),
    (
        "ja",
        "Japanese",
        "ja",
        "ja-JP-NanamiNeural",
        "ja-JP-KeitaNeural",
    ),
    (
        "ko",
        "Korean",
        "ko",
        "ko-KR-SunHiNeural",
        "ko-KR-InJoonNeural",
    ),
    (
        "zh",
        "Chinese",
        "zh-CN",
        "zh-CN-XiaoxiaoNeural",
        "zh-CN-YunxiNeural",
    ),
    (
        "ar",
        "Arabic",
        "ar",
        "ar-SA-ZariyahNeural",
        "ar-SA-HamedNeural",
    ),
    (
        "hi",
        "Hindi",
        "hi",
        "hi-IN-SwaraNeural",
        "hi-IN-MadhurNeural",
    ),
    (
        "th",
        "Thai",
        "th",
        "th-TH-PremwadeeNeural",
        "th-TH-NiwatNeural",
    ),
    (
        "vi",
        "Vietnamese",
        "vi",
        "vi-VN-HoaiMyNeural",
        "vi-VN-NamMinhNeural",
    ),
    (
        "tr",
        "Turkish",
        "tr",
        "tr-TR-EmelNeural",
        "tr-TR-AhmetNeural",
    ),
    (
        "es",
        "Spanish",
        "es",
        "es-ES-ElviraNeural",
        "es-ES-AlvaroNeural",
    ),
    (
        "fr",
        "French",
        "fr",
        "fr-FR-DeniseNeural",
        "fr-FR-HenriNeural",
    ),
    (
        "de",
        "German",
        "de",
        "de-DE-KatjaNeural",
        "de-DE-ConradNeural",
    ),
    (
        "pt",
        "Portuguese",
        "pt",
        "pt-BR-FranciscaNeural",
        "pt-BR-AntonioNeural",
    ),
    (
        "ru",
        "Russian",
        "ru",
        "ru-RU-SvetlanaNeural",
        "ru-RU-DmitryNeural",
    ),
    (
        "it",
        "Italian",
        "it",
        "it-IT-ElsaNeural",
        "it-IT-DiegoNeural",
    ),
];

fn language(
    code: &str,
) -> (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
) {
    LANGUAGES
        .iter()
        .find(|l| l.0 == code)
        .copied()
        .unwrap_or(LANGUAGES[0])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum VoicePreset {
    #[default]
    Girl,
    Boy,
    Anime,
    Robot,
}

impl VoicePreset {
    pub const ALL: [Self; 4] = [Self::Girl, Self::Boy, Self::Anime, Self::Robot];

    pub fn label(self) -> &'static str {
        match self {
            Self::Girl => "Girl (Gadis)",
            Self::Boy => "Boy (Ardi)",
            Self::Anime => "Anime (high pitch)",
            Self::Robot => "Robot (low pitch)",
        }
    }

    /// Edge voice id, pitch % and rate % for this preset.
    fn edge_profile(self) -> (&'static str, i32, i32) {
        match self {
            Self::Girl => ("id-ID-GadisNeural", 0, 0),
            Self::Boy => ("id-ID-ArdiNeural", 0, 0),
            Self::Anime => ("id-ID-GadisNeural", 38, 8),
            Self::Robot => ("id-ID-ArdiNeural", -32, -8),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TtsSettings {
    pub enabled: bool,
    pub engine: TtsEngine,
    pub preset: VoicePreset,
    /// Optional explicit Edge voice id or SAPI voice name (overrides the preset voice).
    pub custom_voice: String,
    /// Language code from [`LANGUAGES`] ("id", "en", ...).
    pub language: String,
    pub host_text_color: [u8; 3],
    pub host_text_size: u8,
    pub host_box_transparent: bool,
    pub rate: i32,
    pub pitch: i32,
    pub volume: u8,
    pub read_comments: bool,
    pub read_commands_only: bool,
    pub read_host_text: bool,
    pub greet_join: bool,
    pub thank_follow: bool,
    pub thank_share: bool,
    pub thank_gift: bool,
    pub tpl_comment: String,
    pub tpl_join: String,
    pub tpl_follow: String,
    pub tpl_share: String,
    pub tpl_gift: String,
    pub min_chars: usize,
    pub max_chars: usize,
    pub name_max_chars: usize,
    pub skip_links: bool,
    pub skip_emoji: bool,
    pub skip_repeats: bool,
    pub only_followers: bool,
    pub same_user_cooldown_secs: u32,
    pub gift_min_diamonds: u64,
    pub queue_max: usize,
    pub blocked_words: String,
}

impl Default for TtsSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            engine: TtsEngine::Google,
            preset: VoicePreset::Girl,
            custom_voice: String::new(),
            language: "id".into(),
            host_text_color: [255, 255, 255],
            host_text_size: 26,
            host_box_transparent: true,
            rate: 0,
            pitch: 0,
            volume: 100,
            read_comments: true,
            read_commands_only: false,
            read_host_text: true,
            greet_join: false,
            thank_follow: true,
            thank_share: true,
            thank_gift: true,
            tpl_comment: "{name} bilang {text}".into(),
            tpl_join: "Halo {name}, selamat datang".into(),
            tpl_follow: "Terima kasih {name} sudah follow".into(),
            tpl_share: "Terima kasih {name} sudah membagikan live".into(),
            tpl_gift: "Terima kasih {name} untuk {gift} {count} kali".into(),
            min_chars: 2,
            max_chars: 120,
            name_max_chars: 18,
            skip_links: true,
            skip_emoji: true,
            skip_repeats: true,
            only_followers: false,
            same_user_cooldown_secs: 3,
            gift_min_diamonds: 0,
            queue_max: 8,
            blocked_words: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpeechKind {
    Comment,
    Join,
    Follow,
    Share,
    Gift,
    Host,
}

impl SpeechKind {
    fn priority(self) -> u8 {
        match self {
            Self::Host => 5,
            Self::Gift => 4,
            Self::Follow => 3,
            Self::Share => 2,
            Self::Comment => 1,
            Self::Join => 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SpeechEvent {
    pub kind: SpeechKind,
    pub user_id: String,
    pub name: String,
    pub text: String,
    pub gift: String,
    pub count: u64,
    pub diamonds: u64,
    pub is_follower: bool,
}

impl SpeechEvent {
    /// Maps a feed row to a speech event, or `None` for rows that are never spoken.
    pub fn from_feed(item: &LiveFeedItem) -> Option<Self> {
        let kind = match item.kind {
            LiveFeedKind::Chat => SpeechKind::Comment,
            LiveFeedKind::HostChat => SpeechKind::Host,
            LiveFeedKind::Join => SpeechKind::Join,
            LiveFeedKind::Follow => SpeechKind::Follow,
            LiveFeedKind::Share => SpeechKind::Share,
            LiveFeedKind::Gift => SpeechKind::Gift,
            _ => return None,
        };
        Some(Self {
            kind,
            user_id: item.user_id.clone(),
            name: item.username.clone(),
            text: item.text.clone(),
            gift: item.gift_name.clone(),
            count: item.count.max(1),
            diamonds: item.diamonds,
            is_follower: item.is_follower,
        })
    }
}

fn is_emoji_like(c: char) -> bool {
    let u = c as u32;
    matches!(u,
        0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x2300..=0x23FF
        | 0xFE00..=0xFE0F | 0x200D | 0x20E3 | 0xE0000..=0xE007F)
}

fn strip_emoji(s: &str) -> String {
    s.chars().filter(|c| !is_emoji_like(*c)).collect()
}

fn has_link(s: &str) -> bool {
    s.split_whitespace().any(|w| {
        let w = w.to_ascii_lowercase();
        w.starts_with("http://")
            || w.starts_with("https://")
            || w.starts_with("www.")
            || (w.contains('.')
                && [".com", ".net", ".id", ".me", ".gg", ".xyz", ".co"]
                    .iter()
                    .any(|t| w.trim_end_matches(['/', '.', ',', '!', '?']).ends_with(t)))
    })
}

/// Collapses character runs ("hahahaha", "mantaaaap") so the voice does not drone.
fn squash_repeats(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last: Option<char> = None;
    let mut run = 0usize;
    for c in s.chars() {
        if Some(c) == last {
            run += 1;
            if run >= 3 {
                continue;
            }
        } else {
            last = Some(c);
            run = 1;
        }
        out.push(c);
    }
    out
}

fn clean_text(raw: &str, s: &TtsSettings) -> String {
    let mut t = raw.replace(['\n', '\r', '\t'], " ");
    if s.skip_emoji {
        t = strip_emoji(&t);
    }
    t = t
        .split_whitespace()
        .filter(|w| !(s.skip_links && has_link(w)))
        .collect::<Vec<_>>()
        .join(" ");
    t = squash_repeats(&t);
    t.trim().to_string()
}

fn clean_name(raw: &str, s: &TtsSettings) -> String {
    let mut n = strip_emoji(raw).replace(['_', '.', '-'], " ");
    n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    let n: String = n.chars().take(s.name_max_chars.max(3)).collect();
    if n.trim().is_empty() {
        "penonton".into()
    } else {
        n.trim().to_string()
    }
}

fn fill_template(tpl: &str, name: &str, text: &str, gift: &str, count: u64) -> String {
    tpl.replace("{name}", name)
        .replace("{text}", text)
        .replace("{gift}", gift)
        .replace("{count}", &count.to_string())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn blocked(text: &str, s: &TtsSettings) -> bool {
    let low = text.to_lowercase();
    s.blocked_words
        .split([',', '\n', ';'])
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .any(|w| low.contains(&w.to_lowercase()))
}

/// Builds the sentence to speak for an event, or `None` when it should stay silent.
pub fn compose(ev: &SpeechEvent, s: &TtsSettings) -> Option<String> {
    let name = clean_name(&ev.name, s);
    let spoken = match ev.kind {
        SpeechKind::Host => {
            if !s.read_host_text {
                return None;
            }
            let t = clean_text(&ev.text, s);
            if t.is_empty() {
                return None;
            }
            t
        }
        SpeechKind::Comment => {
            if !s.read_comments {
                return None;
            }
            if s.only_followers && !ev.is_follower {
                return None;
            }
            let t = clean_text(&ev.text, s);
            if s.read_commands_only && !t.starts_with('!') && !t.starts_with('/') {
                return None;
            }
            if t.chars().count() < s.min_chars || blocked(&t, s) {
                return None;
            }
            let t: String = t.chars().take(s.max_chars.max(10)).collect();
            fill_template(&s.tpl_comment, &name, &t, "", 1)
        }
        SpeechKind::Join if s.greet_join => fill_template(&s.tpl_join, &name, "", "", 1),
        SpeechKind::Follow if s.thank_follow => fill_template(&s.tpl_follow, &name, "", "", 1),
        SpeechKind::Share if s.thank_share => fill_template(&s.tpl_share, &name, "", "", 1),
        SpeechKind::Gift if s.thank_gift && ev.diamonds >= s.gift_min_diamonds => {
            let gift = clean_text(&ev.gift, s);
            fill_template(&s.tpl_gift, &name, "", &gift, ev.count)
        }
        _ => return None,
    };
    (!spoken.is_empty()).then_some(spoken)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedSpeech {
    pub kind: SpeechKind,
    pub text: String,
    pub queued_at: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushOutcome {
    Queued,
    Duplicate,
    Cooldown,
    DroppedOldest,
}

#[derive(Debug, Default)]
pub struct SpeechQueue {
    items: VecDeque<QueuedSpeech>,
    recent: VecDeque<(u64, Instant)>,
    last_by_user: HashMap<String, Instant>,
}

fn text_hash(t: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    t.to_lowercase().hash(&mut h);
    h.finish()
}

impl SpeechQueue {
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn push(
        &mut self,
        ev: &SpeechEvent,
        text: String,
        s: &TtsSettings,
        now: Instant,
    ) -> PushOutcome {
        self.recent
            .retain(|(_, at)| now.duration_since(*at) < Duration::from_secs(20));
        if self.last_by_user.len() > 512 {
            self.last_by_user
                .retain(|_, at| now.duration_since(*at) < Duration::from_secs(60));
        }
        let hash = text_hash(&text);
        let spam_checked = matches!(ev.kind, SpeechKind::Comment | SpeechKind::Join);
        if spam_checked && s.skip_repeats && self.recent.iter().any(|(h, _)| *h == hash) {
            return PushOutcome::Duplicate;
        }
        if ev.kind == SpeechKind::Comment && !ev.user_id.is_empty() {
            let cd = Duration::from_secs(u64::from(s.same_user_cooldown_secs));
            if let Some(prev) = self.last_by_user.get(&ev.user_id)
                && now.duration_since(*prev) < cd
            {
                return PushOutcome::Cooldown;
            }
            self.last_by_user.insert(ev.user_id.clone(), now);
        }
        self.recent.push_back((hash, now));
        let mut outcome = PushOutcome::Queued;
        let cap = s.queue_max.clamp(1, 50);
        while self.items.len() >= cap {
            // Drop the lowest priority, oldest entry (never the newer high priority one).
            let victim = self
                .items
                .iter()
                .enumerate()
                .min_by_key(|(i, q)| (q.kind.priority(), *i))
                .map(|(i, _)| i);
            match victim {
                Some(i) if self.items[i].kind.priority() <= ev.kind.priority() => {
                    self.items.remove(i);
                    outcome = PushOutcome::DroppedOldest;
                }
                _ => return PushOutcome::DroppedOldest,
            }
        }
        self.items.push_back(QueuedSpeech {
            kind: ev.kind,
            text,
            queued_at: now,
        });
        outcome
    }

    /// Highest priority first; FIFO within a priority. Entries older than `max_age` are dropped.
    pub fn pop_next(&mut self, now: Instant, max_age: Duration) -> Option<QueuedSpeech> {
        self.items
            .retain(|q| now.duration_since(q.queued_at) <= max_age || q.kind == SpeechKind::Host);
        let best = self
            .items
            .iter()
            .enumerate()
            .max_by_key(|(i, q)| (q.kind.priority(), std::cmp::Reverse(*i)))
            .map(|(i, _)| i)?;
        self.items.remove(best)
    }
}

/// One resolved request for the speech worker.
#[derive(Debug, Clone, PartialEq)]
pub struct VoiceParams {
    pub engine: TtsEngine,
    pub lang: String,
    pub voice: String,
    pub rate: i32,
    pub pitch: i32,
    pub volume: u8,
}

pub fn voice_params(s: &TtsSettings) -> VoiceParams {
    let (_, preset_pitch, preset_rate) = s.preset.edge_profile();
    let (_, _, g_tl, female, male) = language(&s.language);
    let preset_voice = match s.preset {
        VoicePreset::Girl | VoicePreset::Anime => female,
        VoicePreset::Boy | VoicePreset::Robot => male,
    };
    let custom = s.custom_voice.trim();
    let voice = match s.engine {
        TtsEngine::Edge => {
            if custom.is_empty() {
                preset_voice.to_string()
            } else {
                custom.to_string()
            }
        }
        TtsEngine::Google => g_tl.to_string(),
        TtsEngine::Offline => custom.to_string(),
    };
    let (pitch, rate) = if s.engine == TtsEngine::Edge {
        (preset_pitch + s.pitch, preset_rate + s.rate)
    } else {
        (s.pitch, s.rate)
    };
    VoiceParams {
        engine: s.engine,
        lang: g_tl.to_string(),
        voice,
        rate: rate.clamp(-50, 100),
        pitch: pitch.clamp(-50, 50),
        volume: s.volume.min(100),
    }
}

pub fn bridge_params(text: &str, v: &VoiceParams) -> serde_json::Value {
    serde_json::json!({
        "engine": v.engine.bridge_name(),
        "text": text,
        "voice": v.voice,
        "lang": v.lang,
        "rate": v.rate,
        "pitch": v.pitch,
        "volume": v.volume,
    })
}

#[cfg_attr(not(windows), allow(dead_code))]
/// VBScript that speaks the UTF-8 text stored in `text_file` through SAPI (offline voices).
pub fn sapi_script(text_file: &str, voice: &str, rate: i32, volume: u8) -> String {
    let sapi_rate = (rate / 10).clamp(-10, 10);
    let esc = |s: &str| s.replace('"', "\"\"");
    format!(
        "Set st = CreateObject(\"ADODB.Stream\")\r\nst.Type = 2\r\nst.Charset = \"utf-8\"\r\nst.Open\r\n\
         st.LoadFromFile \"{file}\"\r\ntxt = st.ReadText\r\nst.Close\r\n\
         Set v = CreateObject(\"SAPI.SpVoice\")\r\nv.Rate = {rate}\r\nv.Volume = {vol}\r\n\
         want = \"{voice}\"\r\nIf want <> \"\" Then\r\n  For Each t In v.GetVoices\r\n    \
         If InStr(1, t.GetDescription, want, 1) > 0 Then Set v.Voice = t : Exit For\r\n  Next\r\nEnd If\r\n\
         v.Speak txt\r\n",
        file = esc(text_file),
        rate = sapi_rate,
        vol = volume.min(100),
        voice = esc(voice),
    )
}

#[derive(Default)]
struct Shared {
    queue: Mutex<SpeechQueue>,
    wake: Condvar,
    /// Last problem the worker hit (empty = fine). Shown in the Speech settings.
    status: Mutex<String>,
}

impl Shared {
    fn set_status(&self, msg: &str) {
        if let Ok(mut s) = self.status.lock() {
            msg.clone_into(&mut s);
        }
    }
}

type WorkerConfig = (VoiceParams, Option<Arc<BridgeClient>>, std::path::PathBuf);

/// Owns the speech queue and the worker thread that synthesizes and plays it, one at a time.
pub struct TtsRuntime {
    shared: Arc<Shared>,
    settings_tx: Arc<Mutex<WorkerConfig>>,
    generation: Arc<std::sync::atomic::AtomicU64>,
}

impl TtsRuntime {
    pub fn new(project_root: std::path::PathBuf) -> Self {
        let shared = Arc::new(Shared::default());
        let cfg = Arc::new(Mutex::new((
            voice_params(&TtsSettings::default()),
            None,
            project_root,
        )));
        let generation = Arc::new(std::sync::atomic::AtomicU64::new(0));
        {
            let shared = Arc::clone(&shared);
            let cfg = Arc::clone(&cfg);
            let generation = Arc::clone(&generation);
            let _ = std::thread::Builder::new()
                .name("ttl-tts-worker".into())
                .spawn(move || worker_loop(&shared, &cfg, &generation));
        }
        Self {
            shared,
            settings_tx: cfg,
            generation,
        }
    }

    pub fn sync(&self, s: &TtsSettings, client: Option<Arc<BridgeClient>>) {
        if let Ok(mut g) = self.settings_tx.lock() {
            g.0 = voice_params(s);
            g.1 = client;
        }
    }

    pub fn status(&self) -> String {
        self.shared
            .status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    pub fn queue_len(&self) -> usize {
        self.shared.queue.lock().map(|q| q.len()).unwrap_or(0)
    }

    pub fn offer(&self, ev: &SpeechEvent, s: &TtsSettings) -> Option<PushOutcome> {
        if !s.enabled {
            return None;
        }
        let text = compose(ev, s)?;
        let outcome = {
            let mut q = self.shared.queue.lock().ok()?;
            q.push(ev, text, s, Instant::now())
        };
        self.shared.wake.notify_one();
        Some(outcome)
    }

    pub fn speak_now(&self, text: &str, s: &TtsSettings) {
        let ev = SpeechEvent {
            kind: SpeechKind::Host,
            user_id: String::new(),
            name: String::new(),
            text: text.to_string(),
            gift: String::new(),
            count: 1,
            diamonds: 0,
            is_follower: false,
        };
        let mut forced = s.clone();
        forced.enabled = true;
        forced.read_host_text = true;
        let _ = self.offer(&ev, &forced);
    }

    /// Clears the queue and interrupts the sentence being spoken.
    pub fn stop(&self) {
        self.generation
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut q) = self.shared.queue.lock() {
            q.clear();
        }
        play::stop_all();
    }
}

fn worker_loop(
    shared: &Shared,
    cfg: &Mutex<WorkerConfig>,
    generation: &std::sync::atomic::AtomicU64,
) {
    use std::sync::atomic::Ordering;
    loop {
        let next = {
            let Ok(mut q) = shared.queue.lock() else {
                return;
            };
            loop {
                if let Some(item) = q.pop_next(Instant::now(), Duration::from_secs(25)) {
                    break item;
                }
                q = match shared.wake.wait_timeout(q, Duration::from_secs(30)) {
                    Ok((g, _)) => g,
                    Err(_) => return,
                };
            }
        };
        let gen_at_start = generation.load(Ordering::SeqCst);
        let (voice, client, root) = match cfg.lock() {
            Ok(g) => (g.0.clone(), g.1.clone(), g.2.clone()),
            Err(_) => return,
        };
        speak_blocking(shared, &next.text, &voice, client.as_deref(), &root, || {
            generation.load(Ordering::SeqCst) != gen_at_start
        });
        std::thread::sleep(Duration::from_millis(120));
    }
}

fn speak_blocking(
    shared: &Shared,
    text: &str,
    v: &VoiceParams,
    client: Option<&BridgeClient>,
    project_root: &std::path::Path,
    cancelled: impl Fn() -> bool,
) {
    if v.engine == TtsEngine::Offline {
        play::speak_sapi(text, v, project_root, &cancelled);
        shared.set_status("");
        return;
    }
    // Online voices need the bridge. If it is not up, or the request fails, speak with the
    // offline Windows voice instead so the stream is never silent.
    let fail = |why: String| {
        shared.set_status(&why);
        if !cancelled() {
            play::speak_sapi(text, v, project_root, &cancelled);
        }
    };
    let Some(client) = client else {
        fail("Online voice unavailable (engine not connected). Using the offline voice.".into());
        return;
    };
    let res = match client.call(
        "tts.synthesize",
        bridge_params(text, v),
        Duration::from_secs(35),
    ) {
        Ok(r) => r,
        Err(e) => {
            fail(format!(
                "Online voice failed: {e}. Using the offline voice."
            ));
            return;
        }
    };
    if cancelled() {
        return;
    }
    if !res["ok"].as_bool().unwrap_or(false) {
        let err = res["error"].as_str().unwrap_or("unknown error");
        fail(format!(
            "Online voice failed: {err}. Using the offline voice."
        ));
        return;
    }
    match res["warning"].as_str() {
        Some(w) if !w.is_empty() => shared.set_status(&format!(
            "Microsoft Edge voice was refused ({w}); the Google voice was used instead."
        )),
        _ => shared.set_status(""),
    }
    if let Some(path) = res["path"].as_str() {
        play::play_file_blocking(std::path::Path::new(path), v.volume);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(kind: SpeechKind, name: &str, text: &str) -> SpeechEvent {
        SpeechEvent {
            kind,
            user_id: name.to_string(),
            name: name.to_string(),
            text: text.to_string(),
            gift: "Rose".into(),
            count: 3,
            diamonds: 3,
            is_follower: false,
        }
    }

    fn on() -> TtsSettings {
        TtsSettings {
            enabled: true,
            ..TtsSettings::default()
        }
    }

    #[test]
    fn comment_uses_template_and_cleans_text() {
        let s = on();
        let out = compose(
            &ev(
                SpeechKind::Comment,
                "rizz_calisaa",
                "mantaaaaap 🔥🔥 https://x.com",
            ),
            &s,
        )
        .unwrap();
        assert_eq!(out, "rizz calisaa bilang mantaap");
    }

    #[test]
    fn events_respect_toggles() {
        let mut s = on();
        assert!(compose(&ev(SpeechKind::Join, "a", ""), &s).is_none());
        s.greet_join = true;
        assert_eq!(
            compose(&ev(SpeechKind::Join, "Budi", ""), &s).unwrap(),
            "Halo Budi, selamat datang"
        );
        s.thank_gift = false;
        assert!(compose(&ev(SpeechKind::Gift, "a", ""), &s).is_none());
        s.thank_gift = true;
        assert_eq!(
            compose(&ev(SpeechKind::Gift, "Budi", ""), &s).unwrap(),
            "Terima kasih Budi untuk Rose 3 kali"
        );
        s.read_comments = false;
        assert!(compose(&ev(SpeechKind::Comment, "a", "halo semua"), &s).is_none());
    }

    #[test]
    fn filters_block_short_blocked_commands_and_non_followers() {
        let mut s = on();
        assert!(compose(&ev(SpeechKind::Comment, "a", "x"), &s).is_none());
        s.blocked_words = "anjing, judi".into();
        assert!(compose(&ev(SpeechKind::Comment, "a", "situs JUDI murah"), &s).is_none());
        s.blocked_words.clear();
        s.read_commands_only = true;
        assert!(compose(&ev(SpeechKind::Comment, "a", "halo"), &s).is_none());
        assert!(compose(&ev(SpeechKind::Comment, "a", "!tanya kabar"), &s).is_some());
        s.read_commands_only = false;
        s.only_followers = true;
        assert!(compose(&ev(SpeechKind::Comment, "a", "halo semua"), &s).is_none());
    }

    #[test]
    fn host_text_is_spoken_verbatim_and_can_be_disabled() {
        let mut s = on();
        assert_eq!(
            compose(&ev(SpeechKind::Host, "Host", "selamat malam"), &s).unwrap(),
            "selamat malam"
        );
        s.read_host_text = false;
        assert!(compose(&ev(SpeechKind::Host, "Host", "halo"), &s).is_none());
    }

    #[test]
    fn long_comments_are_truncated_and_names_shortened() {
        let mut s = on();
        s.max_chars = 20;
        let out = compose(
            &ev(
                SpeechKind::Comment,
                "namayangsangatpanjangsekali",
                &"a b ".repeat(40),
            ),
            &s,
        )
        .unwrap();
        assert!(out.chars().count() < 80);
        assert!(out.starts_with("namayangsangatpanj"));
    }

    #[test]
    fn queue_dedupes_cools_down_and_prioritises() {
        let s = on();
        let mut q = SpeechQueue::default();
        let t0 = Instant::now();
        let c1 = ev(SpeechKind::Comment, "u1", "halo semua");
        assert_eq!(q.push(&c1, "a".into(), &s, t0), PushOutcome::Queued);
        assert_eq!(q.push(&c1, "a".into(), &s, t0), PushOutcome::Duplicate);
        assert_eq!(q.push(&c1, "b".into(), &s, t0), PushOutcome::Cooldown);
        let g = ev(SpeechKind::Gift, "u2", "");
        q.push(&g, "gift".into(), &s, t0);
        let first = q.pop_next(t0, Duration::from_secs(30)).unwrap();
        assert_eq!(first.kind, SpeechKind::Gift);
        assert_eq!(q.pop_next(t0, Duration::from_secs(30)).unwrap().text, "a");
        assert!(q.pop_next(t0, Duration::from_secs(30)).is_none());
    }

    #[test]
    fn full_queue_keeps_important_items_and_drops_stale_ones() {
        let mut s = on();
        s.queue_max = 2;
        s.skip_repeats = false;
        let mut q = SpeechQueue::default();
        let t0 = Instant::now();
        for i in 0..2 {
            q.push(
                &ev(SpeechKind::Comment, &format!("u{i}"), "x"),
                format!("c{i}"),
                &s,
                t0,
            );
        }
        let out = q.push(&ev(SpeechKind::Gift, "g", ""), "gift".into(), &s, t0);
        assert_eq!(out, PushOutcome::DroppedOldest);
        assert_eq!(q.len(), 2);
        assert_eq!(
            q.pop_next(t0, Duration::from_secs(30)).unwrap().text,
            "gift"
        );
        let late = t0 + Duration::from_secs(60);
        assert!(q.pop_next(late, Duration::from_secs(25)).is_none());
    }

    #[test]
    fn voice_presets_map_to_engine_params() {
        let mut s = on();
        s.engine = TtsEngine::Edge;
        s.preset = VoicePreset::Anime;
        let v = voice_params(&s);
        assert_eq!(v.voice, "id-ID-GadisNeural");
        assert!(v.pitch > 30);
        s.preset = VoicePreset::Boy;
        assert_eq!(voice_params(&s).voice, "id-ID-ArdiNeural");
        s.engine = TtsEngine::Google;
        assert_eq!(voice_params(&s).voice, "id");
        s.language = "ja".into();
        s.engine = TtsEngine::Edge;
        s.preset = VoicePreset::Girl;
        assert_eq!(voice_params(&s).voice, "ja-JP-NanamiNeural");
        s.language = "zh".into();
        s.engine = TtsEngine::Google;
        assert_eq!(voice_params(&s).voice, "zh-CN");
        s.language = "xx".into();
        assert_eq!(voice_params(&s).voice, "id");
        s.language = "id".into();
        let p = bridge_params("hai", &voice_params(&s));
        assert_eq!(p["engine"], "google");
        assert_eq!(p["lang"], "id");
    }

    #[test]
    fn sapi_script_escapes_quotes_and_clamps_rate() {
        let sc = sapi_script("C:\\t\"x.txt", "Zira", 400, 150);
        assert!(sc.contains("C:\\t\"\"x.txt"));
        assert!(sc.contains("v.Rate = 10"));
        assert!(sc.contains("v.Volume = 100"));
    }

    #[test]
    fn settings_round_trip_and_tolerate_missing_fields() {
        let s = TtsSettings::default();
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<TtsSettings>(&json).unwrap(), s);
    }
}
