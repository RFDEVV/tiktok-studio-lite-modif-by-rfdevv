use crate::brand_raster::render_live_studio_logo_rgba;
use eframe::egui::{Color32, ColorImage, IconData};

pub fn make_window_icon() -> IconData {
    let size = 64u32;
    IconData {
        rgba: render_live_studio_logo_rgba(size),
        width: size,
        height: size,
    }
}

pub fn make_header_logo_image(size: u32) -> ColorImage {
    let rgba = render_live_studio_logo_rgba(size);
    let pixels = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| Color32::from_rgba_unmultiplied(px[0], px[1], px[2], px[3]))
        .collect();
    ColorImage {
        size: [size as usize, size as usize],
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use crate::brand_raster::{LIVE_STUDIO_ROSE, render_live_studio_logo_rgba};

    fn px(rgba: &[u8], size: usize, x: usize, y: usize) -> [u8; 4] {
        let i = (y * size + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    }

    #[test]
    fn live_studio_logo_matches_rose_square_white_note_layout() {
        let size = 256;
        let rgba = render_live_studio_logo_rgba(size as u32);
        assert_eq!(rgba.len(), size * size * 4);
        // Rounded corners are transparent, the edge midpoint is opaque rose.
        assert_eq!(px(&rgba, size, 0, 0)[3], 0);
        let rose = [
            LIVE_STUDIO_ROSE[0],
            LIVE_STUDIO_ROSE[1],
            LIVE_STUDIO_ROSE[2],
            255,
        ];
        assert_eq!(px(&rgba, size, 20, 128), rose);
        // Stem, loop and flag are white; the loop hole and the stem/flag gap stay rose.
        for (x, y) in [(150, 60), (60, 160), (106, 210), (195, 95)] {
            assert_eq!(px(&rgba, size, x, y), [255, 255, 255, 255], "({x},{y})");
        }
        for (x, y) in [(106, 162), (124, 125), (170, 102), (230, 40)] {
            assert_eq!(px(&rgba, size, x, y), rose, "({x},{y})");
        }
    }
}
