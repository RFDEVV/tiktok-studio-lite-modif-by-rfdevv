//! Preview scaling filters (OBS-style: Point, Bilinear, Bicubic, Lanczos, Area).
//!
//! The GPU already hands over a frame that is close to the stage size. `Point` and `Bilinear`
//! are free (they only change the egui texture sampler). `Area`, `Bicubic` and `Lanczos` resample
//! on the CPU, but only when the frame size differs from the stage size, and a cost guard falls
//! back to bilinear for a while if resampling ever gets too slow, so the UI never stutters.

use eframe::egui::{Color32, ColorImage, TextureOptions};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ScaleFilter {
    Point,
    #[default]
    Bilinear,
    Area,
    Bicubic,
    Lanczos,
}

impl ScaleFilter {
    pub const ALL: [Self; 5] = [
        Self::Bilinear,
        Self::Bicubic,
        Self::Lanczos,
        Self::Area,
        Self::Point,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Point => "Point (nearest, sharpest edges)",
            Self::Bilinear => "Bilinear (fastest, soft)",
            Self::Area => "Area (clean downscale)",
            Self::Bicubic => "Bicubic (sharper)",
            Self::Lanczos => "Lanczos (sharpest, best quality)",
        }
    }

    fn cpu_kernel(self) -> Option<image::imageops::FilterType> {
        match self {
            Self::Point | Self::Bilinear => None,
            Self::Area => Some(image::imageops::FilterType::Triangle),
            Self::Bicubic => Some(image::imageops::FilterType::CatmullRom),
            Self::Lanczos => Some(image::imageops::FilterType::Lanczos3),
        }
    }
}

/// A resample slower than this (ms) pauses CPU filtering to keep the UI smooth.
const MAX_COST_MS: f32 = 9.0;
/// Frames to stay on the GPU bilinear path after a slow resample.
const COOLDOWN_FRAMES: u32 = 90;
/// Frames larger than this many pixels are never CPU-resampled.
const MAX_SOURCE_PIXELS: usize = 2_400_000;

#[derive(Debug, Default)]
pub struct PreviewResampler {
    cooldown: u32,
}

impl PreviewResampler {
    /// Returns the frame to upload and the sampler to use for it.
    pub fn prepare(
        &mut self,
        img: Arc<ColorImage>,
        stage: Option<(u32, u32)>,
        filter: ScaleFilter,
    ) -> (Arc<ColorImage>, TextureOptions) {
        let size = (img.width() as u32, img.height() as u32);
        let same = stage == Some(size);
        if filter == ScaleFilter::Point {
            return (img, TextureOptions::NEAREST);
        }
        if same {
            return (img, TextureOptions::NEAREST);
        }
        let Some(kernel) = filter.cpu_kernel() else {
            return (img, TextureOptions::LINEAR);
        };
        let Some((tw, th)) = stage else {
            return (img, TextureOptions::LINEAR);
        };
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return (img, TextureOptions::LINEAR);
        }
        if tw == 0 || th == 0 || img.pixels.len() > MAX_SOURCE_PIXELS {
            return (img, TextureOptions::LINEAR);
        }
        // Only refine the last small step the GPU left over; a huge ratio is left to the GPU.
        let ratio = img.width() as f32 / tw as f32;
        if !(0.5..=2.0).contains(&ratio) {
            return (img, TextureOptions::LINEAR);
        }
        let started = Instant::now();
        let out = resample(&img, tw, th, kernel);
        let cost_ms = started.elapsed().as_secs_f32() * 1000.0;
        if cost_ms > MAX_COST_MS {
            self.cooldown = COOLDOWN_FRAMES;
        }
        (Arc::new(out), TextureOptions::NEAREST)
    }
}

fn resample(img: &ColorImage, tw: u32, th: u32, kernel: image::imageops::FilterType) -> ColorImage {
    let (w, h) = (img.width() as u32, img.height() as u32);
    let mut raw = Vec::with_capacity(img.pixels.len() * 4);
    for p in &img.pixels {
        raw.extend_from_slice(&p.to_array());
    }
    let Some(src) = image::RgbaImage::from_raw(w, h, raw) else {
        return img.clone();
    };
    let dst = image::imageops::resize(&src, tw, th, kernel);
    let pixels = dst
        .pixels()
        .map(|p| Color32::from_rgba_premultiplied(p.0[0], p.0[1], p.0[2], p.0[3]))
        .collect();
    ColorImage {
        size: [tw as usize, th as usize],
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: usize, h: usize) -> Arc<ColorImage> {
        Arc::new(ColorImage::new([w, h], Color32::from_rgb(10, 120, 200)))
    }

    #[test]
    fn same_size_is_untouched() {
        let mut r = PreviewResampler::default();
        let f = frame(100, 60);
        let (out, opt) = r.prepare(f.clone(), Some((100, 60)), ScaleFilter::Lanczos);
        assert!(Arc::ptr_eq(&out, &f));
        assert_eq!(opt, TextureOptions::NEAREST);
    }

    #[test]
    fn bilinear_never_copies() {
        let mut r = PreviewResampler::default();
        let f = frame(100, 60);
        let (out, opt) = r.prepare(f.clone(), Some((90, 54)), ScaleFilter::Bilinear);
        assert!(Arc::ptr_eq(&out, &f));
        assert_eq!(opt, TextureOptions::LINEAR);
    }

    #[test]
    fn lanczos_resamples_to_stage_size_and_keeps_color() {
        let mut r = PreviewResampler::default();
        let (out, _) = r.prepare(frame(110, 62), Some((96, 54)), ScaleFilter::Lanczos);
        assert_eq!(out.size, [96, 54]);
        let c = out.pixels[out.pixels.len() / 2];
        assert!((c.r() as i32 - 10).abs() <= 2 && (c.b() as i32 - 200).abs() <= 2);
    }

    #[test]
    fn extreme_ratio_and_oversized_frames_are_left_to_the_gpu() {
        let mut r = PreviewResampler::default();
        let f = frame(400, 300);
        let (out, opt) = r.prepare(f.clone(), Some((100, 75)), ScaleFilter::Lanczos);
        assert!(Arc::ptr_eq(&out, &f));
        assert_eq!(opt, TextureOptions::LINEAR);
    }

    #[test]
    fn slow_resample_enters_cooldown() {
        let mut r = PreviewResampler { cooldown: 2 };
        let f = frame(100, 60);
        let (out, _) = r.prepare(f.clone(), Some((90, 54)), ScaleFilter::Lanczos);
        assert!(Arc::ptr_eq(&out, &f));
        assert_eq!(r.cooldown, 1);
    }

    #[test]
    fn point_uses_nearest() {
        let mut r = PreviewResampler::default();
        let (_, opt) = r.prepare(frame(100, 60), Some((90, 54)), ScaleFilter::Point);
        assert_eq!(opt, TextureOptions::NEAREST);
    }
}
