//! Audio playback for speech and sound clips (Windows MCI) and the offline SAPI voice.
//! On other platforms these are inert so the crate still builds and the logic stays testable.

use super::VoiceParams;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ALIAS: AtomicU64 = AtomicU64::new(1);
static ACTIVE_ALIASES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

#[cfg(windows)]
mod sys {
    #[link(name = "winmm")]
    unsafe extern "system" {
        pub fn mciSendStringW(
            cmd: *const u16,
            ret: *mut u16,
            cch: u32,
            cb: *mut std::ffi::c_void,
        ) -> u32;
    }

    pub fn mci(cmd: &str) -> bool {
        let w = studio_core::win32_util::wide_null_str(cmd);
        // SAFETY: `w` is a NUL-terminated UTF-16 command that outlives the call; the return
        // buffer is null with zero length and the callback window is null, all valid for MCI.
        unsafe { mciSendStringW(w.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) == 0 }
    }
}

fn track(alias: &str, add: bool) {
    if let Ok(mut g) = ACTIVE_ALIASES.lock() {
        if add {
            g.push(alias.to_string());
        } else {
            g.retain(|a| a != alias);
        }
    }
}

/// Plays an audio file (mp3/wav/wma/m4a) and returns when it ends. `volume` is 0..=100.
pub fn play_file_blocking(path: &Path, volume: u8) -> bool {
    #[cfg(windows)]
    {
        let alias = format!("ttl_snd_{}", NEXT_ALIAS.fetch_add(1, Ordering::Relaxed));
        let p = path.to_string_lossy().replace('"', "");
        if !sys::mci(&format!("open \"{p}\" type mpegvideo alias {alias}"))
            && !sys::mci(&format!("open \"{p}\" alias {alias}"))
        {
            return false;
        }
        track(&alias, true);
        let _ = sys::mci(&format!(
            "setaudio {alias} volume to {}",
            u32::from(volume.min(100)) * 10
        ));
        let ok = sys::mci(&format!("play {alias} wait"));
        let _ = sys::mci(&format!("close {alias}"));
        track(&alias, false);
        ok
    }
    #[cfg(not(windows))]
    {
        let _ = (path, volume, &NEXT_ALIAS, Ordering::Relaxed);
        track("", false);
        false
    }
}

/// Plays a file on a detached thread (soundboard clips may overlap).
pub fn play_file_async(path: std::path::PathBuf, volume: u8) {
    let _ = std::thread::Builder::new()
        .name("ttl-sound".into())
        .spawn(move || {
            play_file_blocking(&path, volume);
        });
}

/// Stops everything currently playing through [`play_file_blocking`].
pub fn stop_all() {
    #[cfg(windows)]
    {
        let aliases: Vec<String> = ACTIVE_ALIASES.lock().map(|g| g.clone()).unwrap_or_default();
        for a in aliases {
            let _ = sys::mci(&format!("stop {a}"));
        }
    }
}

/// Speaks `text` with the Windows SAPI voices through a hidden VBScript (no extra downloads).
pub fn speak_sapi(text: &str, v: &VoiceParams, project_root: &Path, cancelled: &dyn Fn() -> bool) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if cancelled() {
            return;
        }
        let dir = project_root.join(".userdata").join("tts_cache");
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let stamp = NEXT_ALIAS.fetch_add(1, Ordering::Relaxed);
        let txt = dir.join(format!("sapi_{stamp}.txt"));
        let vbs = dir.join(format!("sapi_{stamp}.vbs"));
        if std::fs::write(&txt, text.as_bytes()).is_err() {
            return;
        }
        let script = super::sapi_script(&txt.to_string_lossy(), &v.voice, v.rate, v.volume);
        if std::fs::write(&vbs, script.as_bytes()).is_ok() {
            let _ = std::process::Command::new("cscript")
                .arg("//nologo")
                .arg(&vbs)
                .creation_flags(0x0800_0000)
                .status();
        }
        let _ = std::fs::remove_file(&txt);
        let _ = std::fs::remove_file(&vbs);
    }
    #[cfg(not(windows))]
    {
        let _ = (text, v, project_root, cancelled);
    }
}
