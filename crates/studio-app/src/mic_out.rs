//! Plays the phone microphone (16-bit mono PCM chunks from the remote page) on a chosen
//! Windows output device, e.g. a virtual audio cable that OBS-style capture can use as a mic.
//! On other platforms chunks are counted and dropped so the rest of the app keeps building.

use std::time::{Duration, Instant};

/// Longest backlog kept before new audio is dropped, which bounds the latency.
const MAX_BACKLOG: Duration = Duration::from_millis(1200);
/// Closes the output device when nothing arrived for this long.
const IDLE_CLOSE: Duration = Duration::from_secs(3);

/// Applies `gain_pct` (100 = unchanged) to little-endian 16-bit samples, clamping.
pub fn apply_gain(pcm: &[u8], gain_pct: u16) -> Vec<u8> {
    let g = i32::from(gain_pct.clamp(10, 400));
    pcm.chunks_exact(2)
        .flat_map(|c| {
            let s = i32::from(i16::from_le_bytes([c[0], c[1]]));
            ((s * g / 100).clamp(-32768, 32767) as i16).to_le_bytes()
        })
        .collect()
}

#[derive(Default)]
pub struct MicOut {
    out: imp::Out,
    last_write: Option<Instant>,
}

impl MicOut {
    /// Queues one chunk. `device` is an index from [`list_devices`], or -1 for the default.
    pub fn write(
        &mut self,
        pcm: &[u8],
        rate: u32,
        device: i32,
        gain_pct: u16,
    ) -> Result<(), String> {
        if pcm.len() < 2 || !(8000..=48000).contains(&rate) {
            return Err("bad audio chunk".into());
        }
        let data = if gain_pct == 100 {
            pcm.to_vec()
        } else {
            apply_gain(pcm, gain_pct)
        };
        self.last_write = Some(Instant::now());
        self.out.write(&data, rate, device, MAX_BACKLOG)
    }

    /// Releases the device after a quiet period. Call it every now and then.
    pub fn poll_idle(&mut self) {
        if self.last_write.is_some_and(|t| t.elapsed() > IDLE_CLOSE) {
            self.out.close();
            self.last_write = None;
        }
    }

    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.last_write.is_some()
    }
}

/// Names of the output devices; the position in the list is the device index.
pub fn list_devices() -> Vec<String> {
    imp::list_devices()
}

#[cfg(windows)]
mod imp {
    use std::time::Duration;

    #[repr(C)]
    struct WaveFormatEx {
        tag: u16,
        channels: u16,
        samples_per_sec: u32,
        avg_bytes_per_sec: u32,
        block_align: u16,
        bits: u16,
        cb_size: u16,
    }
    #[repr(C)]
    struct WaveHdr {
        data: *mut u8,
        len: u32,
        recorded: u32,
        user: usize,
        flags: u32,
        loops: u32,
        next: *mut WaveHdr,
        reserved: usize,
    }
    #[repr(C)]
    struct WaveOutCaps {
        mid: u16,
        pid: u16,
        driver: u32,
        name: [u16; 32],
        formats: u32,
        channels: u16,
        reserved: u16,
        support: u32,
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn waveOutGetNumDevs() -> u32;
        fn waveOutGetDevCapsW(id: usize, caps: *mut WaveOutCaps, size: u32) -> u32;
        fn waveOutOpen(
            h: *mut isize,
            dev: u32,
            fmt: *const WaveFormatEx,
            cb: usize,
            inst: usize,
            flags: u32,
        ) -> u32;
        fn waveOutPrepareHeader(h: isize, hdr: *mut WaveHdr, size: u32) -> u32;
        fn waveOutUnprepareHeader(h: isize, hdr: *mut WaveHdr, size: u32) -> u32;
        fn waveOutWrite(h: isize, hdr: *mut WaveHdr, size: u32) -> u32;
        fn waveOutReset(h: isize) -> u32;
        fn waveOutClose(h: isize) -> u32;
    }

    const WAVE_MAPPER: u32 = 0xFFFF_FFFF;
    const WHDR_DONE: u32 = 1;
    const HDR_SIZE: u32 = std::mem::size_of::<WaveHdr>() as u32;

    /// A header and its samples; boxed so the driver always sees a stable address.
    struct Block {
        hdr: WaveHdr,
        data: Vec<u8>,
    }

    pub struct Out {
        handle: isize,
        rate: u32,
        device: i32,
        // Box keeps each block at a stable address while the audio driver reads it.
        #[allow(clippy::vec_box)]
        pending: Vec<Box<Block>>,
        null_sink: bool,
    }

    // SAFETY: the raw pointers only point into the boxed blocks owned by this struct, and the
    // struct is always used behind a Mutex, so it is never touched from two threads at once.
    unsafe impl Send for Out {}

    impl Default for Out {
        fn default() -> Self {
            Self {
                handle: 0,
                rate: 0,
                device: -2,
                pending: Vec::new(),
                null_sink: false,
            }
        }
    }

    impl Out {
        fn reap(&mut self) {
            let h = self.handle;
            self.pending.retain_mut(|b| {
                // SAFETY: the flags field is written by the driver; read it without caching.
                let flags = unsafe { std::ptr::read_volatile(&raw const b.hdr.flags) };
                if flags & WHDR_DONE != 0 {
                    // SAFETY: the header was prepared on this handle and has finished playing.
                    unsafe { waveOutUnprepareHeader(h, &raw mut b.hdr, HDR_SIZE) };
                    false
                } else {
                    true
                }
            });
        }

        pub fn close(&mut self) {
            if self.handle != 0 {
                // SAFETY: the handle came from waveOutOpen; Reset returns all queued blocks.
                unsafe {
                    waveOutReset(self.handle);
                    for b in &mut self.pending {
                        waveOutUnprepareHeader(self.handle, &raw mut b.hdr, HDR_SIZE);
                    }
                    waveOutClose(self.handle);
                }
                self.handle = 0;
            }
            self.pending.clear();
            self.null_sink = false;
        }

        fn open(&mut self, rate: u32, device: i32) -> Result<(), String> {
            self.close();
            // No audio endpoint (headless CI) -> accept chunks, play nothing.
            // SAFETY: plain query call.
            if unsafe { waveOutGetNumDevs() } == 0 {
                self.null_sink = true;
                self.rate = rate;
                self.device = device;
                return Ok(());
            }
            let fmt = WaveFormatEx {
                tag: 1,
                channels: 1,
                samples_per_sec: rate,
                avg_bytes_per_sec: rate * 2,
                block_align: 2,
                bits: 16,
                cb_size: 0,
            };
            let dev = if device < 0 {
                WAVE_MAPPER
            } else {
                device as u32
            };
            let mut h: isize = 0;
            // SAFETY: valid out-pointer and format struct; CALLBACK_NULL (0) needs no callback.
            let r = unsafe { waveOutOpen(&raw mut h, dev, &raw const fmt, 0, 0, 0) };
            if r != 0 || h == 0 {
                return Err(format!("Could not open the audio output (error {r})"));
            }
            self.handle = h;
            self.rate = rate;
            self.device = device;
            Ok(())
        }

        fn queue(&mut self, data: Vec<u8>) -> Result<(), String> {
            let mut b = Box::new(Block {
                hdr: WaveHdr {
                    data: std::ptr::null_mut(),
                    len: 0,
                    recorded: 0,
                    user: 0,
                    flags: 0,
                    loops: 0,
                    next: std::ptr::null_mut(),
                    reserved: 0,
                },
                data,
            });
            b.hdr.data = b.data.as_mut_ptr();
            b.hdr.len = b.data.len() as u32;
            // SAFETY: the block is boxed and kept in `pending` until the driver reports it done.
            unsafe {
                if waveOutPrepareHeader(self.handle, &raw mut b.hdr, HDR_SIZE) != 0 {
                    return Err("audio prepare failed".into());
                }
                if waveOutWrite(self.handle, &raw mut b.hdr, HDR_SIZE) != 0 {
                    waveOutUnprepareHeader(self.handle, &raw mut b.hdr, HDR_SIZE);
                    return Err("audio write failed".into());
                }
            }
            self.pending.push(b);
            Ok(())
        }

        pub fn write(
            &mut self,
            data: &[u8],
            rate: u32,
            device: i32,
            max_backlog: Duration,
        ) -> Result<(), String> {
            if (self.handle == 0 && !self.null_sink) || self.rate != rate || self.device != device {
                self.open(rate, device)?;
            }
            if self.null_sink {
                return Ok(());
            }
            self.reap();
            let queued: usize = self.pending.iter().map(|b| b.data.len()).sum();
            let backlog = Duration::from_secs_f64(queued as f64 / f64::from(rate * 2));
            if backlog > max_backlog {
                return Ok(()); // too far behind: drop to keep the voice live
            }
            if self.pending.is_empty() {
                // After an underrun, add a short cushion so network jitter does not crackle.
                let silence = vec![0u8; (rate as usize / 8) * 2];
                self.queue(silence)?;
            }
            self.queue(data.to_vec())
        }
    }

    impl Drop for Out {
        fn drop(&mut self) {
            self.close();
        }
    }

    pub fn list_devices() -> Vec<String> {
        // SAFETY: plain query calls with a valid out-struct per device.
        unsafe {
            (0..waveOutGetNumDevs() as usize)
                .map(|i| {
                    let mut caps = WaveOutCaps {
                        mid: 0,
                        pid: 0,
                        driver: 0,
                        name: [0; 32],
                        formats: 0,
                        channels: 0,
                        reserved: 0,
                        support: 0,
                    };
                    if waveOutGetDevCapsW(
                        i,
                        &raw mut caps,
                        std::mem::size_of::<WaveOutCaps>() as u32,
                    ) == 0
                    {
                        let end = caps.name.iter().position(|c| *c == 0).unwrap_or(32);
                        String::from_utf16_lossy(&caps.name[..end])
                    } else {
                        format!("Output {i}")
                    }
                })
                .collect()
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::time::Duration;

    #[derive(Default)]
    pub struct Out {
        bytes: usize,
    }

    impl Out {
        pub fn close(&mut self) {
            self.bytes = 0;
        }
        pub fn write(
            &mut self,
            data: &[u8],
            _rate: u32,
            _dev: i32,
            _max: Duration,
        ) -> Result<(), String> {
            self.bytes += data.len();
            Ok(())
        }
    }

    pub fn list_devices() -> Vec<String> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_scales_and_clamps_samples() {
        let pcm: Vec<u8> = [1000i16, -1000, 30000, -30000]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let out = apply_gain(&pcm, 200);
        let s: Vec<i16> = out
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(s, vec![2000, -2000, 32767, -32768]);
        assert_eq!(apply_gain(&pcm, 100), pcm);
    }

    #[test]
    fn rejects_bad_chunks_and_idle_closes() {
        let mut m = MicOut::default();
        assert!(m.write(&[1], 16000, -1, 100).is_err());
        assert!(m.write(&[0, 0, 0, 0], 100, -1, 100).is_err());
        assert!(m.write(&[0, 0, 0, 0], 16000, -1, 100).is_ok());
        assert!(m.is_open());
        m.poll_idle();
        assert!(m.is_open());
    }
}
