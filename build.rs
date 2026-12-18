#[path = "src/icon.rs"]
mod icon;
fn main() {
    println!("cargo:rerun-if-changed=src/icon.rs");
    println!("cargo:rerun-if-changed=assets/ui/arbor.svg");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = vec![];
    for n in sizes {
        let data = icon::mark(n);
        let bytes = n * n * 4;
        let mask = n * n.div_ceil(32) * 4;
        let offset = 6 + 16 * sizes.len() as u32 + images.len() as u32;
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((bytes + mask + 40).to_le_bytes());
        ico.extend(offset.to_le_bytes());
        for val in [40, n, n * 2, 0x0020_0001, 0, bytes, 0, 0, 0, 0] {
            images.extend(val.to_le_bytes());
        }
        for row in data.chunks_exact(4 * n as usize).rev() {
            for p in row.as_chunks::<4>().0 {
                images.extend([p[2], p[1], p[0], p[3]]);
            }
        }
        images.resize(images.len() + mask as usize, 0);
    }
    ico.extend(images);
    let path = dir.join("arbor.ico");
    std::fs::write(&path, &ico).unwrap();
    winresource::WindowsResource::new()
        .set_icon(path.to_str().unwrap())
        .set("ProductName", "ARBOR Native")
        .set("FileDescription", "ARBOR Native Editor")
        .compile()
        .expect("Windows 11 SDK required");
}
