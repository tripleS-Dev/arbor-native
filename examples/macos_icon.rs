//! Generate the Retina and standard iconset entries used by Apple's iconutil.
#[path = "../src/icon.rs"]
mod icon;

fn main() -> image::ImageResult<()> {
    let dir = std::path::PathBuf::from(std::env::args_os().nth(1).expect("output iconset"));
    std::fs::create_dir_all(&dir)?;
    for size in [16, 32, 128, 256, 512] {
        for (scale, suffix) in [(1, ""), (2, "@2x")] {
            let n = size * scale;
            let icon = image::RgbaImage::from_raw(n, n, icon::mark(n)).unwrap();
            icon.save(dir.join(format!("icon_{size}x{size}{suffix}.png")))?;
        }
    }
    Ok(())
}
