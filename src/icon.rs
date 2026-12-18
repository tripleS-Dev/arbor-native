//! Use the native ARBOR mark for the executable, taskbar and title bar.
use resvg::{tiny_skia, usvg};

pub fn mark(size: u32) -> Vec<u8> {
    let svg = include_bytes!("../assets/ui/arbor.svg");
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).expect("ARBOR favicon");
    let mut surface = tiny_skia::Pixmap::new(size, size).unwrap();
    let scale = size as f32 / tree.size().width();
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut surface.as_mut());
    surface
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let c = pixel.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}
