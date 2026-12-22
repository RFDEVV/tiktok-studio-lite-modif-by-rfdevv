#[path = "../windows_version.rs"]
mod windows_version;

fn main() {
    println!("cargo:rerun-if-changed=../windows_version.rs");
    windows_version::embed("TikTok LIVE Studio Lite");
}
