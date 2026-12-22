//! Dependency-free raster of the TikTok LIVE Studio app mark: a rose rounded square with a
//! white TikTok note. Shared by the setup window (`brand.rs`) and `build.rs` (setup exe icon).
//!
//! Geometry is expressed in a 256-unit design grid measured from the official 1.41.2 app icon
//! (square 0..256 with 28-unit corners, note bounds x 46..211, y 33..222).

pub const LIVE_STUDIO_ROSE: [u8; 3] = [254, 44, 85];

const GRID: f32 = 256.0;
const CORNER: f32 = 28.0;
const STEM: (f32, f32, f32, f32) = (134.0, 33.0, 166.0, 162.0);
const LOOP_CENTER: (f32, f32) = (106.0, 162.0);
const LOOP_RADII: (f32, f32) = (28.0, 60.0);
// Open wedge of the note loop where it meets the stem (screen angles, -90 deg points up).
const LOOP_GAP_DEG: (f32, f32) = (-74.0, 0.0);
const FLAG_CENTER: (f32, f32) = (211.0, 17.5);
const FLAG_RADII: (f32, f32) = (60.5, 91.5);
const FLAG_X: (f32, f32) = (150.0, 211.0);

fn inside_rounded_square(x: f32, y: f32) -> bool {
    if !(0.0..=GRID).contains(&x) || !(0.0..=GRID).contains(&y) {
        return false;
    }
    let cx = x.clamp(CORNER, GRID - CORNER);
    let cy = y.clamp(CORNER, GRID - CORNER);
    (x - cx).powi(2) + (y - cy).powi(2) <= CORNER * CORNER
}

fn inside_note(x: f32, y: f32) -> bool {
    let stem = (STEM.0..=STEM.2).contains(&x) && (STEM.1..=STEM.3).contains(&y);

    let (lx, ly) = (x - LOOP_CENTER.0, y - LOOP_CENTER.1);
    let lr = (lx * lx + ly * ly).sqrt();
    let angle = ly.atan2(lx).to_degrees();
    let in_gap = angle > LOOP_GAP_DEG.0 && angle < LOOP_GAP_DEG.1;
    let ring = (LOOP_RADII.0..=LOOP_RADII.1).contains(&lr) && !in_gap;

    let (fx, fy) = (x - FLAG_CENTER.0, y - FLAG_CENTER.1);
    let fr = (fx * fx + fy * fy).sqrt();
    let flag = y >= STEM.1
        && (FLAG_X.0..=FLAG_X.1).contains(&x)
        && (FLAG_RADII.0..=FLAG_RADII.1).contains(&fr);

    stem || ring || flag
}

/// Renders the app mark as straight (non-premultiplied) RGBA with 4x4 supersampling.
pub fn render_live_studio_logo_rgba(size: u32) -> Vec<u8> {
    let s = size.max(16) as usize;
    let mut out = vec![0u8; s * s * 4];
    let scale = GRID / s as f32;
    let offsets = [0.125_f32, 0.375, 0.625, 0.875];
    for py in 0..s {
        for px in 0..s {
            let mut covered = 0u32;
            let mut white = 0u32;
            for oy in offsets {
                let y = (py as f32 + oy) * scale;
                for ox in offsets {
                    let x = (px as f32 + ox) * scale;
                    if inside_rounded_square(x, y) {
                        covered += 1;
                        if inside_note(x, y) {
                            white += 1;
                        }
                    }
                }
            }
            if covered == 0 {
                continue;
            }
            let t = white as f32 / covered as f32;
            let mix = |c: u8| (c as f32 + (255.0 - c as f32) * t).round() as u8;
            let idx = (py * s + px) * 4;
            out[idx] = mix(LIVE_STUDIO_ROSE[0]);
            out[idx + 1] = mix(LIVE_STUDIO_ROSE[1]);
            out[idx + 2] = mix(LIVE_STUDIO_ROSE[2]);
            out[idx + 3] = ((covered as f32 / 16.0) * 255.0).round() as u8;
        }
    }
    out
}
