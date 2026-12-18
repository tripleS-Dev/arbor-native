//! Render package logos from the same vector artwork as the executable.
#[path = "../src/icon.rs"]
mod icon;

fn main() -> image::ImageResult<()> {
    let dir = std::path::PathBuf::from(std::env::args_os().nth(1).expect("output folder"));
    std::fs::create_dir_all(&dir)?;
    for (name, size) in [("StoreLogo", 50), ("Square44x44Logo", 44), ("Square150x150Logo", 150)] {
        for scale in [100, 125, 150, 200, 400] {
            let n = (size * scale + 50) / 100;
            let pad = n / 10;
            let width = n - 2 * pad;
            let mark = image::RgbaImage::from_raw(width, width, icon::mark(width)).unwrap();
            let mut tile = image::RgbaImage::new(n, n);
            image::imageops::overlay(&mut tile, &mark, pad.into(), pad.into());
            let suffix = if scale == 100 { String::new() } else { format!(".scale-{scale}") };
            tile.save(dir.join(format!("{name}{suffix}.png")))?;
        }
    }
    // Windows shell surfaces request exact pixel sizes with no background plate.
    for size in [16, 20, 24, 30, 32, 36, 40, 44, 48, 60, 64, 72, 80, 96, 128, 256] {
        let mark = image::RgbaImage::from_raw(size, size, icon::mark(size)).unwrap();
        for suffix in ["", "_altform-unplated", "_altform-lightunplated"] {
            mark.save(dir.join(format!("Square44x44Logo.targetsize-{size}{suffix}.png")))?;
        }
    }
    Ok(())
}
