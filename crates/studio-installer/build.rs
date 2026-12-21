use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "../windows_version.rs"]
#[allow(dead_code)]
mod windows_version;

#[path = "src/brand_raster.rs"]
#[allow(dead_code)]
mod brand_raster;

/// Writes a PNG-entry `.ico` (Windows Vista+) of the TikTok LIVE Studio mark for the setup exe.
fn write_setup_icon(path: &Path) {
    const SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
    let images: Vec<Vec<u8>> = SIZES
        .iter()
        .map(|&size| {
            let rgba = brand_raster::render_live_studio_logo_rgba(size);
            let mut png_bytes = Vec::new();
            let mut encoder = png::Encoder::new(&mut png_bytes, size, size);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().expect("png header");
            writer.write_image_data(&rgba).expect("png data");
            writer.finish().expect("png finish");
            png_bytes
        })
        .collect();

    let mut ico = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&(SIZES.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * SIZES.len() as u32;
    for (&size, data) in SIZES.iter().zip(&images) {
        let dim = if size >= 256 { 0 } else { size as u8 };
        ico.extend_from_slice(&[dim, dim, 0, 0]);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for data in &images {
        ico.extend_from_slice(data);
    }
    fs::write(path, ico).expect("write setup icon");
}

fn main() {
    println!("cargo:rerun-if-changed=../windows_version.rs");
    println!("cargo:rerun-if-changed=src/brand_raster.rs");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let icon = out_dir.join("setup_icon.ico");
    write_setup_icon(&icon);
    windows_version::embed_with_icon("TIKTOK STUDIO BY RFDEVV Setup", Some(&icon));
    println!("cargo:rerun-if-env-changed=TTL_INSTALLER_PAYLOAD");
    let fallback = out_dir.join("empty_payload.bin");

    let resolved = env::var("TTL_INSTALLER_PAYLOAD")
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_file());

    let payload_path = if let Some(p) = resolved {
        println!("cargo:rerun-if-changed={}", p.display());
        p
    } else {
        // Minimal valid raw-deflate empty TTLB payload (magic "TTLB" + 0 files) for dev/test builds
        let empty_raw = b"TTLB\x00\x00\x00\x00";
        // Stored deflate block: BFINAL=1, BTYPE=00 (0x01), LEN=8, NLEN=~8, then 8 raw bytes
        let mut stored = vec![0x01, 0x08, 0x00, 0xF7, 0xFF];
        stored.extend_from_slice(empty_raw);
        fs::write(&fallback, &stored).expect("write fallback payload");
        fallback
    };

    println!(
        "cargo:rustc-env=TTL_EMBEDDED_PAYLOAD={}",
        payload_path.display()
    );
}
