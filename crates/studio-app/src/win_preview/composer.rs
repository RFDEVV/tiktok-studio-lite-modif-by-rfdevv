use super::*;
use crate::obs_model::{ScaleFilter, VisualFilterConfig, VisualFilterKind};
use std::time::{Duration, Instant, SystemTime};

pub fn rects_overlap_meaningfully(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    let left = a.0.max(b.0);
    let top = a.1.max(b.1);
    let right = a.2.min(b.2);
    let bottom = a.3.min(b.3);
    (right - left) >= 8 && (bottom - top) >= 8
}

pub fn map_source_rect_for_dc_dpi(
    src_rect: (i32, i32, i32, i32),
    dc_res: (i32, i32),
    desktop_res: (i32, i32),
) -> (i32, i32, i32, i32) {
    let (src_x, src_y, src_w, src_h) = src_rect;
    let (horz_res, vert_res) = dc_res;
    let (desktop_horz_res, desktop_vert_res) = desktop_res;
    if horz_res > 0
        && vert_res > 0
        && desktop_horz_res > 0
        && desktop_vert_res > 0
        && (horz_res != desktop_horz_res || vert_res != desktop_vert_res)
    {
        let sx = (horz_res as f64) / (desktop_horz_res as f64);
        let sy = (vert_res as f64) / (desktop_vert_res as f64);
        let mapped_x = ((src_x as f64) * sx).round() as i32;
        let mapped_y = ((src_y as f64) * sy).round() as i32;
        let mapped_w = (((src_w as f64) * sx).round() as i32).max(1);
        let mapped_h = (((src_h as f64) * sy).round() as i32).max(1);
        (mapped_x, mapped_y, mapped_w, mapped_h)
    } else {
        (src_x, src_y, src_w, src_h)
    }
}

#[cfg(target_os = "windows")]
fn monitor_region(
    layer: &ObsLayer,
    displays: &[win32_gdi::DesktopDisplay],
) -> Option<(i32, i32, i32, i32)> {
    // SDK rect.left/top can be zero on *every* output. Never guess the primary monitor.
    let did = layer.payload["did"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(&layer.source_key);
    let (left, top, width, height) = displays
        .iter()
        .find(|d| d.id.eq_ignore_ascii_case(did))?
        .bounds;
    let (x, y, w, h) = compute_cropped_source_rect(
        width,
        height,
        layer.source_width,
        layer.source_height,
        (
            layer.crop_left,
            layer.crop_top,
            layer.crop_right,
            layer.crop_bottom,
        ),
    );
    Some((left + x, top + y, w, h))
}

#[cfg(all(test, target_os = "windows"))]
#[test]
fn display_two_stays_bound_while_dragging_another_source() {
    let displays = [
        win32_gdi::DesktopDisplay {
            id: "primary".into(),
            name: "Display 1".into(),
            bounds: (0, 0, 1920, 1080),
        },
        win32_gdi::DesktopDisplay {
            id: "secondary".into(),
            name: "Display 2".into(),
            bounds: (-1920, 72, 1920, 1080),
        },
    ];
    let mut display = ObsLayer {
        kind: LayerKind::Monitor,
        payload: json!({"did":"SECONDARY","index":0,"rect":{"left":0,"top":0}}),
        source_width: 1920.0,
        source_height: 1080.0,
        crop_left: 20.0,
        crop_top: 8.0,
        ..Default::default()
    };
    for x in [0.0, 620.0, -25.0] {
        display.x = x;
        assert_eq!(
            monitor_region(&display, &displays),
            Some((-1900, 80, 1900, 1072))
        );
    }
    assert_eq!(monitor_region(&display, &displays[..1]), None);
    display.payload["did"] = json!("primary");
    assert_eq!(
        monitor_region(&display, &displays),
        Some((20, 8, 1900, 1072))
    );
}

pub fn compute_cropped_source_rect(
    buf_w: i32,
    buf_h: i32,
    layer_src_w: f32,
    layer_src_h: f32,
    crop: (f32, f32, f32, f32),
) -> (i32, i32, i32, i32) {
    let bw = buf_w.max(1);
    let bh = buf_h.max(1);
    let sx = if layer_src_w.is_finite() && layer_src_w > 1.0 {
        (bw as f32) / layer_src_w
    } else {
        1.0
    };
    let sy = if layer_src_h.is_finite() && layer_src_h > 1.0 {
        (bh as f32) / layer_src_h
    } else {
        1.0
    };
    let cl = (crop.0.max(0.0) * sx).round() as i32;
    let ct = (crop.1.max(0.0) * sy).round() as i32;
    let cr = (crop.2.max(0.0) * sx).round() as i32;
    let cb = (crop.3.max(0.0) * sy).round() as i32;
    let x = cl.clamp(0, bw - 1);
    let y = ct.clamp(0, bh - 1);
    let w = (bw - x - cr.max(0)).max(1).min(bw - x);
    let h = (bh - y - cb.max(0)).max(1).min(bh - y);
    (x, y, w, h)
}

pub fn is_valid_print_window_bgra(bgra: &[u8], width: usize, height: usize) -> bool {
    let Some(expected_len) = width.checked_mul(height).and_then(|px| px.checked_mul(4)) else {
        return false;
    };
    if width == 0 || height == 0 || bgra.len() < expected_len {
        return false;
    }

    let x_start = (width * 15 / 100).min(width.saturating_sub(1));
    let x_end = (width * 85 / 100).max(x_start + 1).min(width);
    let y_start = (height * 15 / 100).min(height.saturating_sub(1));
    let y_end = (height * 85 / 100).max(y_start + 1).min(height);

    let step_x = ((x_end - x_start) / 48).max(1);
    let step_y = ((y_end - y_start) / 48).max(1);

    let mut total_sampled = 0usize;
    let mut white_sampled = 0usize;
    let mut has_color = false;
    let mut y = y_start;
    while y < y_end {
        let row_offset = y * width;
        let mut x = x_start;
        while x < x_end {
            let idx = (row_offset + x) * 4;
            let b = bgra[idx];
            let g = bgra[idx + 1];
            let r = bgra[idx + 2];
            total_sampled += 1;
            has_color |= r != 0 || g != 0 || b != 0;
            if r >= 252 && g >= 252 && b >= 252 {
                white_sampled += 1;
            }
            x += step_x;
        }
        y += step_y;
    }

    has_color && white_sampled * 100 <= total_sampled * 97
}

pub struct LocalPreviewResult {
    pub image: ColorImage,
    pub needs_mediasdk_fallback: bool,
}

type ResizedImageKey = (u64, u32, u32, (i32, i32, i32, i32), bool, ScaleFilter);
type FileSignature = (Option<SystemTime>, u64);
pub type CachedAlphaBounds = (u32, u32, u32, u32, u32, u32);

const MAX_PREVIEW_SIDE: u32 = 3840;
const MAX_ORIGINAL_BYTES: usize = 24 * 1024 * 1024;
const MAX_RESIZED_BYTES: usize = 12 * 1024 * 1024;
// Allow DCI 8K including 16-bit RGBA, but not arbitrary dimensions or file sizes.
const MAX_DECODE_SIDE: u32 = 8192;
const MAX_DECODE_BYTES: u64 = 288 * 1024 * 1024;

struct OriginalInfo {
    id: u64,
    signature: Option<FileSignature>,
    native_size: (u32, u32),
    bounds: Option<Option<CachedAlphaBounds>>,
}

struct CachedImage<T = ()> {
    pixels: RgbaImage,
    info: T,
    // Access order breaks ties when several layers are touched in one clock tick.
    order: u64,
    last_used: Instant,
}

// Both caches are tiny. Scan only on insertion, so invalidation and pressure
// trimming never need to maintain a second index or a separate byte total.
fn make_room<K: Eq + std::hash::Hash, T>(
    images: &mut HashMap<K, CachedImage<T>>,
    max_entries: usize,
    max_bytes: usize,
    incoming: usize,
    mut on_evict: impl FnMut(&T),
) -> Option<()> {
    let available = max_bytes.checked_sub(incoming)?;
    let mut held: usize = images.values().map(|v| v.pixels.as_raw().capacity()).sum();
    while images.len() >= max_entries || held > available {
        let oldest = images.values().map(|v| v.order).min()?;
        images.retain(|_, entry| {
            if entry.order != oldest {
                return true;
            }
            held -= entry.pixels.as_raw().capacity();
            on_evict(&entry.info);
            false
        });
    }
    Some(())
}

fn bounded_original(mut image: image::DynamicImage) -> RgbaImage {
    if image.width().max(image.height()) > MAX_PREVIEW_SIDE {
        // Area sampling avoids a source-width floating-point resize buffer.
        // Shrink in the decoder's pixel format before expanding to RGBA8.
        image = image.thumbnail(MAX_PREVIEW_SIDE, MAX_PREVIEW_SIDE);
    }
    image.into_rgba8()
}

#[derive(Default)]
pub struct PreviewImageCache {
    originals: HashMap<String, CachedImage<OriginalInfo>>,
    resized: HashMap<ResizedImageKey, CachedImage>,
    access_order: u64,
    /// Downscale filter for image layers. Drag/low-power frames keep Triangle.
    pub scale_filter: ScaleFilter,
    #[cfg(target_os = "windows")]
    gdi_primary: win32_gdi::GdiScratchDib,
    #[cfg(target_os = "windows")]
    gdi_primary_used: Option<Instant>,
    #[cfg(target_os = "windows")]
    gdi_window_full: win32_gdi::GdiScratchDib,
    #[cfg(target_os = "windows")]
    gdi_window_used: Option<Instant>,
    #[cfg(target_os = "windows")]
    displays: Option<(Instant, Vec<win32_gdi::DesktopDisplay>)>,
}

/// Computes the tight non-transparent bounding box `(min_x, min_y, max_x_excl, max_y_excl)` of an
/// RGBA image, ignoring pixels whose alpha is below `min_alpha`.
pub fn compute_image_alpha_bounds(img: &RgbaImage, min_alpha: u8) -> Option<(u32, u32, u32, u32)> {
    let w = img.width();
    let h = img.height();
    if w < 32 || h < 32 {
        return None;
    }
    let raw = img.as_raw();
    let stride = (w as usize) * 4;
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;

    for (y, row) in raw.chunks_exact(stride).enumerate() {
        let mut row_min_x = w;
        let mut row_max_x = 0u32;
        for (x, px) in row.as_chunks::<4>().0.iter().enumerate() {
            if px[3] >= min_alpha {
                let xu = x as u32;
                if xu < row_min_x {
                    row_min_x = xu;
                }
                row_max_x = xu + 1;
            }
        }
        if row_max_x > row_min_x {
            let yu = y as u32;
            if yu < min_y {
                min_y = yu;
            }
            max_y = yu + 1;
            if row_min_x < min_x {
                min_x = row_min_x;
            }
            if row_max_x > max_x {
                max_x = row_max_x;
            }
        }
    }

    if max_x > min_x && max_y > min_y {
        Some((min_x, min_y, max_x, max_y))
    } else {
        None
    }
}

fn open_preview_image_file(path: &str) -> std::io::Result<std::fs::File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ (1) | FILE_SHARE_WRITE (2) | FILE_SHARE_DELETE (4):
        // allow Electron's atomic renameSync over browser_frames/*_latest.png without EPERM.
        opts.share_mode(1 | 2 | 4);
    }
    opts.open(path)
}

impl PreviewImageCache {
    #[cfg(test)]
    pub fn put_original(&mut self, key: String, image: RgbaImage) {
        self.invalidate_path(&key);
        self.insert_original(key, image.into(), None).unwrap();
    }

    pub fn invalidate_path(&mut self, path: &str) {
        if let Some(old) = self.originals.remove(path) {
            self.resized.retain(|key, _| key.0 != old.info.id);
        }
    }

    /// Release only inactive assets; retain the current scene even under pressure.
    /// When `aggressive` is true (`Pressure::High` or `Pressure::Critical`), clears pooled
    /// preview frame buffers, tightens the idle window to 5 seconds, and shrinks cache maps.
    pub fn trim_inactive(&mut self, aggressive: bool) {
        self.trim_inactive_at(Instant::now(), aggressive);
    }

    fn trim_inactive_at(&mut self, now: Instant, aggressive: bool) {
        if aggressive {
            super::clear_frame_buffers();
        }
        let idle = Duration::from_secs(if aggressive { 5 } else { 30 });
        let recent = |used| now.saturating_duration_since(used) < idle;
        self.originals.retain(|_, entry| recent(entry.last_used));
        if aggressive || self.originals.is_empty() {
            self.originals.shrink_to_fit();
        }
        self.resized.retain(|_, entry| recent(entry.last_used));
        if aggressive || self.resized.is_empty() {
            self.resized.shrink_to_fit();
        }
        #[cfg(target_os = "windows")]
        {
            if self.gdi_primary_used.is_some_and(|used| !recent(used)) {
                self.gdi_primary.release();
                self.gdi_primary_used = None;
            }
            if self.gdi_window_used.is_some_and(|used| !recent(used)) {
                self.gdi_window_full.release();
                self.gdi_window_used = None;
            }
            if aggressive
                && self
                    .displays
                    .as_ref()
                    .is_some_and(|(time, _)| now.saturating_duration_since(*time) >= idle)
            {
                self.displays = None;
            }
        }
    }

    /// Drops cached decoded images and reusable GDI scratch surfaces to reclaim RAM immediately.
    pub fn trim_memory(&mut self) {
        super::clear_frame_buffers();
        self.originals.clear();
        self.originals.shrink_to_fit();
        self.resized.clear();
        self.resized.shrink_to_fit();
        #[cfg(target_os = "windows")]
        {
            self.gdi_primary.release();
            self.gdi_window_full.release();
            self.gdi_primary_used = None;
            self.gdi_window_used = None;
            self.displays = None;
        }
    }

    fn insert_original(
        &mut self,
        path: String,
        decoded: image::DynamicImage,
        signature: Option<FileSignature>,
    ) -> Option<()> {
        let native_size = (decoded.width(), decoded.height());
        let pixels = bounded_original(decoded);
        make_room(
            &mut self.originals,
            12,
            MAX_ORIGINAL_BYTES,
            pixels.as_raw().capacity(),
            |old| self.resized.retain(|key, _| key.0 != old.id),
        )?;
        self.access_order += 1;
        self.originals.insert(
            path,
            CachedImage {
                pixels,
                info: OriginalInfo {
                    id: self.access_order,
                    signature,
                    native_size,
                    bounds: None,
                },
                order: self.access_order,
                last_used: Instant::now(),
            },
        );
        Some(())
    }

    fn ensure_original_loaded(&mut self, path: &str) -> Option<()> {
        if path.is_empty() {
            return None;
        }
        let signature = match std::fs::metadata(path) {
            Ok(meta) => Some((meta.modified().ok(), meta.len())),
            Err(err) => {
                // Browser frames disappear on teardown. Don't replay a deleted alert.
                if err.kind() == std::io::ErrorKind::NotFound
                    && self.originals.get(path)?.info.signature.is_some()
                {
                    self.invalidate_path(path);
                    return None;
                }
                None
            }
        };
        if let Some(entry) = self.originals.get_mut(path)
            && (signature.is_none() || entry.info.signature == signature)
        {
            self.access_order += 1;
            entry.order = self.access_order;
            entry.last_used = Instant::now();
            return Some(());
        }

        let (_, size) = signature?;
        self.invalidate_path(path);
        if size > MAX_DECODE_BYTES {
            return None;
        }
        let file = open_preview_image_file(path).ok()?;
        let mut reader = image::ImageReader::new(std::io::BufReader::new(file))
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_DECODE_SIDE);
        limits.max_image_height = Some(MAX_DECODE_SIDE);
        limits.max_alloc = Some(MAX_DECODE_BYTES);
        reader.limits(limits);
        self.insert_original(path.to_owned(), reader.decode().ok()?, signature)
    }

    /// Returns `(img_w, img_h, min_x, min_y, max_x, max_y)` in the same pixel
    /// space as the cached preview. Browser auto-fit scales it back to the source.
    pub fn visible_content_bounds(&mut self, path: &str) -> Option<CachedAlphaBounds> {
        self.ensure_original_loaded(path)?;
        let entry = self.originals.get_mut(path)?;
        let img = &entry.pixels;
        *entry.info.bounds.get_or_insert_with(|| {
            compute_image_alpha_bounds(img, 12)
                .map(|(x0, y0, x1, y1)| (img.width(), img.height(), x0, y0, x1, y1))
        })
    }

    pub fn get_or_resize_filtered(
        &mut self,
        path: &str,
        dst_w: u32,
        dst_h: u32,
        layer_src: (f32, f32),
        crop: (f32, f32, f32, f32),
        fast_scale: bool,
    ) -> Option<&RgbaImage> {
        if dst_w == 0 || dst_h == 0 || dst_w.max(dst_h) > MAX_PREVIEW_SIDE {
            return None;
        }
        self.ensure_original_loaded(path)?;
        let entry = self.originals.get(path)?;
        let orig = &entry.pixels;
        // Unset source dimensions mean crop distances are in native file pixels.
        let source_axis = |axis: f32, native: u32| {
            if axis.is_finite() && axis > 1.0 {
                axis
            } else {
                native as f32
            }
        };
        let src_rect = compute_cropped_source_rect(
            orig.width() as i32,
            orig.height() as i32,
            source_axis(layer_src.0, entry.info.native_size.0),
            source_axis(layer_src.1, entry.info.native_size.1),
            crop,
        );
        let (cx, cy, cw, ch) = src_rect;
        let is_full = cx == 0 && cy == 0 && cw == orig.width() as i32 && ch == orig.height() as i32;
        if is_full && orig.dimensions() == (dst_w, dst_h) {
            return Some(orig);
        }
        let scale_filter = if fast_scale {
            ScaleFilter::Bilinear
        } else {
            self.scale_filter
        };
        let cache_key = (
            entry.info.id,
            dst_w,
            dst_h,
            src_rect,
            fast_scale,
            scale_filter,
        );
        if !self.resized.contains_key(&cache_key) {
            let bytes = dst_w as usize * dst_h as usize * 4;
            make_room(&mut self.resized, 16, MAX_RESIZED_BYTES, bytes, |_| {})?;
        }
        let resized = self.resized.entry(cache_key).or_insert_with(|| {
            let filter = scale_filter.image_filter();
            let pixels = if is_full {
                image::imageops::resize(orig, dst_w, dst_h, filter)
            } else {
                let cropped =
                    image::imageops::crop_imm(orig, cx as u32, cy as u32, cw as u32, ch as u32);
                image::imageops::resize(&*cropped, dst_w, dst_h, filter)
            };
            CachedImage {
                pixels,
                info: (),
                order: entry.order,
                last_used: entry.last_used,
            }
        });
        resized.order = entry.order;
        resized.last_used = entry.last_used;
        Some(&resized.pixels)
    }

    #[cfg(test)]
    pub fn resized_entry_count(&self) -> usize {
        self.resized.len()
    }
}

#[test]
fn preview_lru_keeps_recent_images_and_resize_variants() {
    let mut cache = PreviewImageCache::default();
    for index in 0..12 {
        cache.put_original(format!("mem://{index}"), RgbaImage::new(2, 2));
    }
    for width in (1..=16).chain([1, 17]) {
        cache
            .get_or_resize_filtered("mem://0", width, 1, (2.0, 2.0), Default::default(), false)
            .unwrap();
    }
    cache.put_original("mem://12".into(), RgbaImage::new(2, 2));
    assert_eq!(cache.originals.len(), 12);
    assert!(cache.originals.contains_key("mem://0"));
    assert!(!cache.originals.contains_key("mem://1"));
    assert_eq!(cache.resized.len(), 16);
    assert!(cache.resized.keys().any(|key| key.1 == 1));
    assert!(!cache.resized.keys().any(|key| key.1 == 2));
    cache.invalidate_path("mem://0");
    assert!(cache.resized.is_empty());
}

#[test]
fn scale_filter_choice_changes_cached_variant_and_fast_path_stays_bilinear() {
    let mut cache = PreviewImageCache::default();
    cache.put_original(
        "mem://sharp".into(),
        RgbaImage::from_fn(8, 8, |x, _| {
            if x % 2 == 0 {
                image::Rgba([255, 255, 255, 255])
            } else {
                image::Rgba([0, 0, 0, 255])
            }
        }),
    );
    cache.scale_filter = ScaleFilter::Lanczos3;
    let lanczos = cache
        .get_or_resize_filtered("mem://sharp", 3, 3, (8.0, 8.0), Default::default(), false)
        .unwrap()
        .clone();
    cache.scale_filter = ScaleFilter::Bilinear;
    let bilinear = cache
        .get_or_resize_filtered("mem://sharp", 3, 3, (8.0, 8.0), Default::default(), false)
        .unwrap()
        .clone();
    // Same request, different kernel: the cache keys on the filter, so both variants exist.
    assert_eq!(cache.resized_entry_count(), 2);
    assert_ne!(lanczos.as_raw(), bilinear.as_raw());
}

#[test]
fn preview_byte_budget_evicts_only_as_many_old_images_as_needed() {
    let mut cache = PreviewImageCache::default();
    for path in ["mem://a", "mem://b", "mem://c"] {
        cache.put_original(path.into(), RgbaImage::new(2, 1));
    }
    cache
        .get_or_resize_filtered("mem://a", 2, 1, (2.0, 1.0), Default::default(), false)
        .unwrap();
    // With three 8-byte images, a 12-byte newcomer needs two evictions.
    assert!(make_room(&mut cache.originals, 12, 24, 25, |_| {}).is_none());
    assert_eq!(cache.originals.len(), 3);
    make_room(&mut cache.originals, 12, 24, 12, |_| {}).unwrap();
    assert_eq!(cache.originals.len(), 1);
    assert!(cache.originals.contains_key("mem://a"));
}

#[test]
fn preview_pressure_trims_idle_variants_without_dropping_active_sources() {
    let mut cache = PreviewImageCache::default();
    cache.put_original("mem://layer".into(), RgbaImage::new(2, 2));
    cache
        .get_or_resize_filtered("mem://layer", 1, 1, (2.0, 2.0), Default::default(), false)
        .unwrap();
    let last_resize = cache.resized.values().next().unwrap().last_used;
    let now = last_resize + Duration::from_secs(10);
    cache.originals.get_mut("mem://layer").unwrap().last_used = now;
    cache.trim_inactive_at(now, false);
    assert_eq!(cache.resized.len(), 1);
    cache.trim_inactive_at(now, true);
    assert!(cache.resized.is_empty());
    assert!(cache.originals.contains_key("mem://layer"));
    cache.trim_inactive_at(now + Duration::from_secs(31), false);
    assert!(cache.originals.is_empty());
}

#[test]
fn oversized_preview_preserves_aspect_alpha_and_native_crop_units() {
    let mut cache = PreviewImageCache::default();
    let image = RgbaImage::from_fn(7680, 64, |x, _| {
        let alpha = match x {
            0..3840 => 0,
            3840..5760 => 128,
            _ => 255,
        };
        image::Rgba([10, 20, 30, alpha])
    });
    let path = "mem://wide";
    cache.put_original(path.into(), image);
    // Keep the pre-existing CatmullRom expectation: the user-facing default is
    // now Lanczos, which rings across the alpha step.
    cache.scale_filter = ScaleFilter::Bicubic;
    assert_eq!(
        cache.visible_content_bounds(path),
        Some((3840, 32, 1920, 0, 3840, 32))
    );
    let crop = (3840.0, 0.0, 0.0, 0.0);
    let right = cache
        .get_or_resize_filtered(path, 1920, 32, (0.0, 0.0), crop, false)
        .unwrap();
    assert_eq!(right.get_pixel(0, 0)[3], 128);
    assert_eq!(right.get_pixel(1919, 0)[3], 255);
    assert!(
        cache
            .get_or_resize_filtered(path, u32::MAX, u32::MAX, (0.0, 0.0), crop, false)
            .is_none()
    );
    cache.put_original(path.into(), RgbaImage::new(64, 64));
    assert_eq!(cache.visible_content_bounds(path), None);
    assert!(cache.resized.is_empty());
}

// Studio Mode's off-air scene and edits awaiting sync cannot read the program
// canvas. Approximate the key in chroma space before blending each local layer.
fn chroma([r, g, b, _]: [u8; 4]) -> (f32, f32) {
    let (r, g, b) = (r as f32, g as f32, b as f32);
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    ((b - y) / (1.8556 * 255.0), (r - y) / (1.5748 * 255.0))
}

fn apply_chroma_key(pixel: &mut [u8; 4], key: &VisualFilterConfig) {
    let (u, v) = chroma(*pixel);
    let (ku, kv) = chroma(key.color);
    let distance = ((u - ku).powi(2) + (v - kv).powi(2)).sqrt();
    let edge = distance - key.similarity * 0.01;
    if edge <= 0.0 {
        pixel[3] = 0;
        return;
    }
    let coverage = (edge / (key.smoothness * 0.01).max(f32::EPSILON)).min(1.0);
    pixel[3] = (pixel[3] as f32 * coverage * key.opacity * 0.01).round() as u8;
    let saturation = (edge / (key.spill * 0.01).max(f32::EPSILON)).min(1.0);
    let gray = 0.2126 * pixel[0] as f32 + 0.7152 * pixel[1] as f32 + 0.0722 * pixel[2] as f32;
    for channel in &mut pixel[..3] {
        let c = gray + (*channel as f32 - gray) * saturation;
        *channel = ((c - 127.5) * (1.0 + key.contrast * 0.01) + 127.5 + key.brightness * 2.55)
            .round() as u8;
    }
}

fn active_key(filter: &VisualFilterConfig) -> bool {
    filter.enabled && filter.kind == VisualFilterKind::ChromaKey
}

struct BlitLayer<'a> {
    dst_x: i32,
    dst_y: i32,
    src_w: usize,
    src_h: usize,
    src_rgba: &'a [u8],
    filters: &'a [VisualFilterConfig],
    flip_h: bool,
    flip_v: bool,
}

fn blit_bgra_onto_canvas(
    canvas_pixels: &mut [Color32],
    out_w: usize,
    out_h: usize,
    b: &BlitLayer<'_>,
) {
    if b.filters.iter().any(active_key) {
        return blend_layer::<true>(canvas_pixels, out_w, out_h, b);
    }
    let y_start = 0.max(-b.dst_y) as usize;
    let y_end = (b.src_h as i32).min(out_h as i32 - b.dst_y).max(0) as usize;
    let x_start = 0.max(-b.dst_x) as usize;
    let x_end = (b.src_w as i32).min(out_w as i32 - b.dst_x).max(0) as usize;
    if y_start >= y_end || x_start >= x_end {
        return;
    }

    let copy_w = x_end - x_start;
    for sy in y_start..y_end {
        let cy = (b.dst_y + sy as i32) as usize;
        let sample_y = if b.flip_v { b.src_h - 1 - sy } else { sy };
        let dst_x0 = (b.dst_x + x_start as i32) as usize;
        let dst_slice = &mut canvas_pixels[cy * out_w + dst_x0..cy * out_w + dst_x0 + copy_w];
        let src_row_off = sample_y * b.src_w;
        if !b.flip_h {
            let src_start = (src_row_off + x_start) * 4;
            let src_slice = &b.src_rgba[src_start..src_start + copy_w * 4];
            for (dst_px, src_px) in dst_slice
                .iter_mut()
                .zip(src_slice.as_chunks::<4>().0.iter())
            {
                *dst_px = Color32::from_rgb(src_px[2], src_px[1], src_px[0]);
            }
        } else {
            for (i, dst_px) in dst_slice.iter_mut().enumerate() {
                let sample_x = b.src_w - 1 - (x_start + i);
                let idx = (src_row_off + sample_x) * 4;
                *dst_px =
                    Color32::from_rgb(b.src_rgba[idx + 2], b.src_rgba[idx + 1], b.src_rgba[idx]);
            }
        }
    }
}

fn blend_layer<const GDI_BGRA: bool>(
    canvas_pixels: &mut [Color32],
    out_w: usize,
    out_h: usize,
    b: &BlitLayer<'_>,
) {
    let y_start = 0.max(-b.dst_y) as usize;
    let y_end = (b.src_h as i32).min(out_h as i32 - b.dst_y).max(0) as usize;
    let x_start = 0.max(-b.dst_x) as usize;
    let x_end = (b.src_w as i32).min(out_w as i32 - b.dst_x).max(0) as usize;
    if y_start >= y_end || x_start >= x_end {
        return;
    }

    for sy in y_start..y_end {
        let cy = (b.dst_y + sy as i32) as usize;
        let sample_y = if b.flip_v { b.src_h - 1 - sy } else { sy };
        let dst_row = cy * out_w;
        let src_row = sample_y * b.src_w;
        for sx in x_start..x_end {
            let cx = (b.dst_x + sx as i32) as usize;
            let sample_x = if b.flip_h { b.src_w - 1 - sx } else { sx };
            let idx = (src_row + sample_x) * 4;
            let src = &b.src_rgba[idx..idx + 4];
            let mut pixel = if GDI_BGRA {
                [src[2], src[1], src[0], 255]
            } else {
                [src[0], src[1], src[2], src[3]]
            };
            for filter in b.filters {
                if active_key(filter) {
                    apply_chroma_key(&mut pixel, filter);
                }
            }
            let [r, g, blue, a] = pixel;
            if a == 0 {
                continue;
            }
            let dst = &mut canvas_pixels[dst_row + cx];
            if a == 255 {
                *dst = Color32::from_rgb(r, g, blue);
            } else {
                let af = a as u32;
                let mix = |fg: u8, bg: u8| ((fg as u32 * af + bg as u32 * (255 - af)) / 255) as u8;
                *dst = Color32::from_rgb(mix(r, dst.r()), mix(g, dst.g()), mix(blue, dst.b()));
            }
        }
    }
}

#[used]
pub static FRAME_DIGEST_IV: [u64; 4] = [
    0xa34b_f4dc_c003_b326,
    0x320f_e56c_5c00_eefe,
    0x102b_e17a_cb4e_f9e6,
    0xbffa_73e7_c9b5_2a87,
];

pub fn mix_frame_digest(width: usize, height: usize, crc: u32) -> u64 {
    let iv = std::hint::black_box(&FRAME_DIGEST_IV);
    let k0 = iv[0].wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(17) ^ iv[1];
    let k1 = iv[2].wrapping_mul(0xbf58_476d_1ce4_e5b9).rotate_left(31) ^ iv[3];
    let seed = k0.wrapping_add(k1.rotate_left(23));
    let raw = ((width as u64 & 0xffff) << 48) | ((height as u64 & 0xffff) << 32) | u64::from(crc);
    let mut z = raw.wrapping_add(seed);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A single changed row must refresh the preview, including thin overlay lines.
pub fn preview_frame_fingerprint(img: &ColorImage) -> u64 {
    mix_frame_digest(img.size[0], img.size[1], crc32fast::hash(img.as_raw()))
}

// Retain the former sampler only as a benchmark comparison.
#[cfg(test)]
fn legacy_sparse_fingerprint(img: &ColorImage) -> u64 {
    const FULL_HASH_MAX_PIXELS: usize = 65_536;
    let [w, h] = img.size;
    let raw = img.as_raw();
    let crc = if w == 0 || h == 0 || img.pixels.len() <= FULL_HASH_MAX_PIXELS {
        crc32fast::hash(raw)
    } else {
        let row_bytes = w * 4;
        let row_step = (h / 96).clamp(1, 12);
        let mut hasher = crc32fast::Hasher::new();
        let mut y = 0usize;
        while y < h {
            let start = y * row_bytes;
            hasher.update(&raw[start..start + row_bytes]);
            y += row_step;
        }
        // Always include the bottom row so status/ticker bars at the lower edge are sampled.
        if (h - 1) % row_step != 0 {
            let start = (h - 1) * row_bytes;
            hasher.update(&raw[start..start + row_bytes]);
        }
        hasher.finalize()
    };
    mix_frame_digest(w, h, crc)
}

pub fn compute_preview_dimensions(
    canvas_w: i32,
    canvas_h: i32,
    target_phys_size: Option<(u32, u32)>,
) -> Option<(usize, usize)> {
    if canvas_w <= 0 || canvas_h <= 0 {
        return None;
    }
    let max_scale =
        (crate::obs_model::MAX_PREVIEW_DIM as f32 / (canvas_w.max(canvas_h) as f32)).min(1.0);
    let max_w = ((canvas_w as f32 * max_scale).round() as usize).max(64);
    let max_h = ((canvas_h as f32 * max_scale).round() as usize).max(64);

    if let Some((phys_w, phys_h)) = target_phys_size
        && phys_w > 0
        && phys_h > 0
    {
        let pw = (phys_w as usize).max(64);
        let ph = (phys_h as usize).max(64);
        if pw <= max_w && ph <= max_h {
            return Some((pw, ph));
        }
    }

    Some((max_w, max_h))
}

#[test]
fn solid_color_without_file_fills_only_display_bounds() {
    let layer = ObsLayer {
        kind: LayerKind::Color,
        x: 8.,
        y: 4.,
        width: 40.,
        height: 24.,
        source_width: 640.,
        source_height: 360.,
        color_rgba: [255, 0, 0, 255],
        ..Default::default()
    };
    let frame = compose_local_obs_preview(
        64,
        64,
        &[layer],
        &mut PreviewImageCache::default(),
        None,
        false,
        None,
    )
    .unwrap();
    assert_eq!(frame.image.size, [64, 64]);
    for (i, pixel) in frame.image.pixels.iter().enumerate() {
        assert_eq!(
            *pixel == Color32::RED,
            (8..48).contains(&(i % 64)) && (4..28).contains(&(i / 64))
        );
    }
}
#[test]
fn keyed_color_reveals_background_without_altering_cached_pixels() {
    let mut cache = PreviewImageCache::default();
    let mut layers = Vec::new();
    for (path, rgba) in [
        ("mem://back", [11, 80, 210, 255]),
        ("mem://front", [0, 255, 0, 255]),
    ] {
        cache.put_original(
            path.into(),
            RgbaImage::from_pixel(64, 64, image::Rgba(rgba)),
        );
        layers.push(ObsLayer {
            kind: LayerKind::Color,
            width: 64.0,
            height: 64.0,
            image_path: path.into(),
            color_rgba: rgba,
            ..Default::default()
        });
    }
    let mut key = VisualFilterConfig::new("key".into(), VisualFilterKind::ChromaKey);
    for (enabled, color, expected) in [
        (true, [0, 255, 0, 255], layers[0].color_rgba),
        (false, [0, 255, 0, 255], layers[1].color_rgba),
        (true, [0, 0, 255, 255], layers[1].color_rgba),
    ] {
        key.enabled = enabled;
        key.color = color;
        layers[1].filters = vec![key.clone()];
        let frame =
            compose_local_obs_preview(64, 64, &layers, &mut cache, None, false, None).unwrap();
        assert_eq!(frame.image.pixels[0].to_array(), expected);
    }
}

#[test]
fn keyed_gdi_frame_uses_bgra_and_ignores_unused_alpha_byte() {
    let mut pixels = [Color32::BLUE; 2];
    let key = VisualFilterConfig::new("key".into(), VisualFilterKind::ChromaKey);
    blit_bgra_onto_canvas(
        &mut pixels,
        2,
        1,
        &BlitLayer {
            dst_x: 0,
            dst_y: 0,
            src_w: 2,
            src_h: 1,
            src_rgba: &[0, 255, 0, 0, 0, 0, 255, 0],
            filters: &[key],
            flip_h: true,
            flip_v: false,
        },
    );
    assert_eq!(pixels, [Color32::RED, Color32::BLUE]);
}

#[cfg(windows)]
#[test]
fn browser_frame_open_allows_atomic_rename_while_handle_is_open() {
    let dir = std::env::temp_dir().join(format!(
        "ttl_share_delete_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let latest = dir.join("browser_alert_latest.png");
    let tmp = dir.join("browser_alert_tmp.png");
    let png_bytes = |rgba: [u8; 4]| {
        let mut cursor = std::io::Cursor::new(Vec::new());
        RgbaImage::from_pixel(4, 4, image::Rgba(rgba))
            .write_to(&mut cursor, image::ImageFormat::Png)
            .unwrap();
        cursor.into_inner()
    };
    std::fs::write(&latest, png_bytes([10, 20, 30, 255])).unwrap();
    std::fs::write(&tmp, png_bytes([200, 40, 80, 255])).unwrap();

    // Hold the reader handle open via FILE_SHARE_DELETE and atomically replace it via rename.
    let held = open_preview_image_file(latest.to_str().unwrap()).unwrap();
    std::fs::rename(&tmp, &latest).expect("rename over open FILE_SHARE_DELETE handle must succeed");
    drop(held);

    let mut cache = PreviewImageCache::default();
    let resized = cache
        .get_or_resize_filtered(
            latest.to_str().unwrap(),
            4,
            4,
            (4.0, 4.0),
            Default::default(),
            true,
        )
        .expect("decode replaced browser frame");
    assert_eq!(resized.get_pixel(0, 0).0, [200, 40, 80, 255]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn preview_fingerprint_is_deterministic_and_detects_large_frame_changes() {
    for [w, h] in [[1920usize, 1080usize], [1080, 1920], [960, 540]] {
        let mut a = ColorImage::new([w, h], Color32::from_rgb(18, 28, 42));
        let b = a.clone();
        assert_eq!(preview_frame_fingerprint(&a), preview_frame_fingerprint(&b));
        a.pixels[w..2 * w].fill(Color32::WHITE);
        assert_eq!(legacy_sparse_fingerprint(&a), legacy_sparse_fingerprint(&b));
        assert_ne!(preview_frame_fingerprint(&a), preview_frame_fingerprint(&b));
        a.pixels[w..2 * w].copy_from_slice(&b.pixels[w..2 * w]);
        // A 16x16 cursor/overlay patch anywhere on screen must change the digest.
        for dy in 0..16 {
            for dx in 0..16 {
                let idx = (h / 2 + dy) * w + (w / 2 + dx);
                a.pixels[idx] = Color32::from_rgb(240, 80, 60);
            }
        }
        assert_ne!(preview_frame_fingerprint(&a), preview_frame_fingerprint(&b));
    }
}

#[test]
#[ignore = "fingerprint throughput benchmark"]
fn bench_preview_frame_fingerprint_full_vs_sparse() {
    for [w, h] in [[1920usize, 1080usize], [960, 540]] {
        let img = ColorImage::new([w, h], Color32::from_rgb(33, 66, 99));
        let iters = 200usize;
        let t_full = Instant::now();
        let mut acc = 0u64;
        for _ in 0..iters {
            acc ^= preview_frame_fingerprint(std::hint::black_box(&img));
        }
        let full_us = t_full.elapsed().as_micros() as f64 / iters as f64;

        let t_sparse = Instant::now();
        for _ in 0..iters {
            acc ^= legacy_sparse_fingerprint(std::hint::black_box(&img));
        }
        let sparse_us = t_sparse.elapsed().as_micros() as f64 / iters as f64;
        std::hint::black_box(acc);
        println!(
            "[fingerprint {w}x{h}] full_crc32={full_us:.1}us sparse_grid={sparse_us:.1}us speedup={:.2}x",
            full_us / sparse_us.max(0.1)
        );
    }
}

pub fn compose_local_obs_preview(
    canvas_w: i32,
    canvas_h: i32,
    layers: &[ObsLayer],
    image_cache: &mut PreviewImageCache,
    target_phys_size: Option<(u32, u32)>,
    fast_scale: bool,
    userdata_dir: Option<&Path>,
) -> Option<LocalPreviewResult> {
    let (out_w, out_h) = compute_preview_dimensions(canvas_w, canvas_h, target_phys_size)?;
    let scale_x = (out_w as f32) / (canvas_w as f32);
    let scale_y = (out_h as f32) / (canvas_h as f32);
    let mut pixels = take_frame_buffer(out_w * out_h);
    pixels.resize(out_w * out_h, Color32::from_rgb(11, 13, 17));
    let mut needs_mediasdk_fallback = false;

    // Skip layers completely occluded beneath a full-canvas opaque layer (e.g. Display Capture
    // stacked above a Game Capture) so hidden sources never waste GDI captures or trigger slow
    // MediaSDK fallback snapshots.
    let mut start_idx = 0usize;
    for (idx, layer) in layers.iter().enumerate().rev() {
        if !layer.visible {
            continue;
        }
        let is_opaque_full = match layer.kind {
            LayerKind::Monitor => true,
            LayerKind::Color => layer.color_rgba[3] == 255,
            _ => false,
        };
        if !is_opaque_full || layer.filters.iter().any(active_key) {
            continue;
        }
        let lx0 = (layer.x * scale_x).round() as i32;
        let ly0 = (layer.y * scale_y).round() as i32;
        let lx1 = ((layer.x + layer.width) * scale_x).round() as i32;
        let ly1 = ((layer.y + layer.height) * scale_y).round() as i32;
        if lx0 <= 0 && ly0 <= 0 && lx1 >= out_w as i32 && ly1 >= out_h as i32 {
            start_idx = idx;
            break;
        }
    }

    for layer in &layers[start_idx..] {
        if !layer.visible {
            continue;
        }
        let dst_x = (layer.x * scale_x).round() as i32;
        let dst_y = (layer.y * scale_y).round() as i32;
        let dst_right = ((layer.x + layer.width) * scale_x).round() as i32;
        let dst_bottom = ((layer.y + layer.height) * scale_y).round() as i32;
        let dst_w = ((dst_right - dst_x).max(4) as usize).clamp(4, out_w * 2);
        let dst_h = ((dst_bottom - dst_y).max(4) as usize).clamp(4, out_h * 2);

        match layer.kind {
            LayerKind::Monitor => {
                #[cfg(target_os = "windows")]
                {
                    if image_cache
                        .displays
                        .as_ref()
                        .is_none_or(|(time, _)| time.elapsed() >= Duration::from_secs(2))
                    {
                        image_cache.displays =
                            Some((Instant::now(), win32_gdi::desktop_displays()));
                    }
                    let Some(region) = image_cache
                        .displays
                        .as_ref()
                        .and_then(|(_, displays)| monitor_region(layer, displays))
                    else {
                        needs_mediasdk_fallback = true;
                        continue;
                    };
                    image_cache.gdi_primary_used = Some(Instant::now());
                    let ok = win32_gdi::capture_desktop_region_into(
                        &mut image_cache.gdi_primary,
                        region,
                        dst_w as u32,
                        dst_h as u32,
                        fast_scale,
                        layer.show_cursor,
                        |bgra| {
                            blit_bgra_onto_canvas(
                                &mut pixels,
                                out_w,
                                out_h,
                                &BlitLayer {
                                    dst_x,
                                    dst_y,
                                    src_w: dst_w,
                                    src_h: dst_h,
                                    src_rgba: bgra,
                                    filters: &layer.filters,
                                    flip_h: layer.flip_h,
                                    flip_v: layer.flip_v,
                                },
                            );
                        },
                    );
                    if !ok {
                        needs_mediasdk_fallback = true;
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    needs_mediasdk_fallback = true;
                }
            }
            LayerKind::Window | LayerKind::Game => {
                #[cfg(target_os = "windows")]
                {
                    let hwnd = layer.payload["hwnd"]
                        .as_str()
                        .and_then(|s| s.parse::<u64>().ok())
                        .or_else(|| layer.payload["hwnd"].as_u64())
                        .unwrap_or(0);
                    // Never preview an unrelated app that inherited the saved HWND,
                    // including frames captured before the bridge has synchronized.
                    let pid = crate::obs_model::parse_json_u64(&layer.payload["pid"]);
                    if pid != 0 && pid != u64::from(win32_gdi::window_owner(hwnd)) {
                        continue;
                    }
                    image_cache.gdi_primary_used = Some(Instant::now());
                    image_cache.gdi_window_used = image_cache.gdi_primary_used;
                    let ok = win32_gdi::capture_hwnd_into(
                        &mut image_cache.gdi_window_full,
                        &mut image_cache.gdi_primary,
                        hwnd,
                        (dst_w as u32, dst_h as u32),
                        (layer.source_width, layer.source_height),
                        (
                            layer.crop_left,
                            layer.crop_top,
                            layer.crop_right,
                            layer.crop_bottom,
                        ),
                        fast_scale,
                        layer.show_cursor,
                        |bgra| {
                            blit_bgra_onto_canvas(
                                &mut pixels,
                                out_w,
                                out_h,
                                &BlitLayer {
                                    dst_x,
                                    dst_y,
                                    src_w: dst_w,
                                    src_h: dst_h,
                                    src_rgba: bgra,
                                    filters: &layer.filters,
                                    flip_h: layer.flip_h,
                                    flip_v: layer.flip_v,
                                },
                            );
                        },
                    );
                    // A destroyed window has no frame to recover. Keep the layers beneath
                    // it moving instead of blocking every frame on a full-canvas JPEG.
                    // Unknown targets and live windows that GDI cannot read still need the SDK.
                    if !ok && (hwnd == 0 || win32_gdi::window_exists(hwnd)) {
                        needs_mediasdk_fallback = true;
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    needs_mediasdk_fallback = true;
                }
            }
            LayerKind::Color => {
                // A solid layer needs neither a decoded image nor a resized cache entry.
                let mut rgba = layer.color_rgba;
                for filter in &layer.filters {
                    if active_key(filter) {
                        apply_chroma_key(&mut rgba, filter);
                    }
                }
                let [r, g, b, a] = rgba;
                let left = dst_x.clamp(0, out_w as i32) as usize;
                let right = dst_right.clamp(0, out_w as i32) as usize;
                if a == 0 || left >= right {
                    continue;
                }
                let color = Color32::from_rgb(r, g, b);
                for y in dst_y.max(0)..dst_bottom.min(out_h as i32) {
                    let offset = y as usize * out_w;
                    let row = &mut pixels[offset + left..offset + right];
                    if a == 255 {
                        row.fill(color);
                    } else {
                        let alpha = u32::from(a);
                        let mix = |fg: u8, bg: u8| {
                            ((fg as u32 * alpha + bg as u32 * (255 - alpha)) / 255) as u8
                        };
                        for dst in row {
                            *dst = Color32::from_rgb(
                                mix(r, dst.r()),
                                mix(g, dst.g()),
                                mix(b, dst.b()),
                            );
                        }
                    }
                }
            }
            LayerKind::Image
            | LayerKind::Text
            | LayerKind::ImageSlideshow
            | LayerKind::Browser
            | LayerKind::AlertBox
            | LayerKind::ViewerWishes => {
                let runtime_browser_path = if layer.kind == LayerKind::Browser {
                    userdata_dir.map(|dir| {
                        browser_frame_latest_path(dir, &layer.id)
                            .to_string_lossy()
                            .into_owned()
                    })
                } else {
                    None
                };
                let effective_path = if layer.kind == LayerKind::Browser {
                    runtime_browser_path.as_deref().unwrap_or("")
                } else {
                    layer.image_path.as_str()
                };
                if !effective_path.is_empty()
                    && let Some(resized) = image_cache.get_or_resize_filtered(
                        effective_path,
                        dst_w as u32,
                        dst_h as u32,
                        (layer.source_width, layer.source_height),
                        (
                            layer.crop_left,
                            layer.crop_top,
                            layer.crop_right,
                            layer.crop_bottom,
                        ),
                        fast_scale,
                    )
                {
                    blend_layer::<false>(
                        &mut pixels,
                        out_w,
                        out_h,
                        &BlitLayer {
                            dst_x,
                            dst_y,
                            src_w: dst_w,
                            src_h: dst_h,
                            src_rgba: resized.as_raw(),
                            filters: &layer.filters,
                            flip_h: layer.flip_h,
                            flip_v: layer.flip_v,
                        },
                    );
                } else if layer.kind == LayerKind::Browser {
                    needs_mediasdk_fallback = true;
                }
            }
            LayerKind::Camera | LayerKind::Media | LayerKind::MobileCast => {
                // Never cover working layers with a synthetic video rectangle
                // when this is the off-air scene or an SDK capture failed.
                needs_mediasdk_fallback = true;
            }
            LayerKind::Group | LayerKind::NestedScene => {}
        }
    }

    Some(LocalPreviewResult {
        image: ColorImage {
            size: [out_w, out_h],
            pixels,
        },
        needs_mediasdk_fallback,
    })
}
