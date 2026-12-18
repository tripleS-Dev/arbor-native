//! Local vector paths for the same Lucide icons and ARBOR wordmark as the web editor.
use super::egui::{
    Color32, ColorImage, Context, Id, Painter, Pos2, Rect, TextureHandle, TextureOptions, pos2, vec2,
};
use include_dir::{Dir, include_dir};
use resvg::{tiny_skia, usvg};

static ICONS: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/assets/ui/icons");
fn svg_texture(ctx: &Context, key: &str, bytes: &[u8], width: u32) -> TextureHandle {
    let id = Id::unique(("svg-ui", key, width));
    if let Some(tex) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
        return tex;
    }
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default()).expect("bundled UI artwork");
    let scale = width as f32 / tree.size().width();
    let height = (tree.size().height() * scale).round().max(1.) as u32;
    let mut surface = tiny_skia::Pixmap::new(width, height).unwrap();
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut surface.as_mut());
    let img = ColorImage::from_rgba_premultiplied([width as usize, height as usize], surface.data());
    let texture = ctx.load_texture(key, img, TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    texture
}
pub fn draw(p: &Painter, center: Pos2, key: &str, size: f32, color: Color32) {
    if key.is_empty() {
        return;
    }
    let Some(svg) = ICONS.get_file(format!("{key}.svg")) else {
        return;
    };
    let px = (p.pixels_per_point() * size).round().clamp(12., 88.) as u32;
    let tex = svg_texture(p.ctx(), key, svg.contents(), px);
    p.image(
        tex.id(),
        Rect::from_center_size(center, vec2(size, size)),
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        color,
    );
}
pub fn wordmark(p: &Painter, r: Rect, dark: bool) {
    let (name, data) = if dark {
        ("ARBOR-white", include_bytes!("../../assets/ui/ARBOR_white.svg").as_slice())
    } else {
        ("ARBOR-green", include_bytes!("../../assets/ui/ARBOR_green.svg").as_slice())
    };
    let tex = svg_texture(p.ctx(), name, data, 392);
    p.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), Color32::WHITE);
}
pub const ARCHIVE: &str = "Archive";
pub const ARROW_BEND_UP_LEFT: &str = "Undo2";
pub const ARROW_BEND_UP_RIGHT: &str = "Redo2";
pub const ARROW_CLOCKWISE: &str = "RefreshCw";
pub const ARROW_COUNTER_CLOCKWISE: &str = "RotateCcw";
pub const ARROW_DOWN: &str = "ArrowDown";
pub const ARROW_RIGHT: &str = "ArrowRight";
pub const ARROW_LEFT: &str = "ArrowLeft";
pub const ARROW_SQUARE_OUT: &str = "ExternalLink";
pub const ARROW_U_UP_LEFT: &str = "Undo2";
pub const ARROW_UP: &str = "ArrowUp";
pub const ARROWS_COUNTER_CLOCKWISE: &str = "RotateCcw";
pub const ARROWS_HORIZONTAL: &str = "BetweenVerticalStart";
pub const BOOK_OPEN: &str = "CircleHelp";
pub const CARET_DOWN: &str = "ChevronDown";
pub const CARET_LEFT: &str = "ChevronLeft";
pub const CARET_RIGHT: &str = "ChevronRight";
pub const CHECK: &str = "Check";
pub const CHECK_CIRCLE: &str = "CircleCheck";
pub const CHECKS: &str = "CheckCheck";
pub const CLOCK: &str = "Clock";
pub const CLOCK_COUNTER_CLOCKWISE: &str = "History";
pub const COLUMNS: &str = "Columns2";
pub const COPY: &str = "Copy";
pub const CROP: &str = "Crop";
pub const DOTS_THREE: &str = "Ellipsis";
pub const DOWNLOAD_SIMPLE: &str = "Download";
pub const EYE: &str = "Eye";
pub const EYE_SLASH: &str = "EyeOff";
pub const FILE_ARROW_DOWN: &str = "FileDown";
pub const FILE_PLUS: &str = "FilePlus2";
pub const FILE_TEXT: &str = "FileText";
pub const FLOPPY_DISK: &str = "Save";
pub const FOLDER_OPEN: &str = "FolderOpen";
pub const FOLDERS: &str = "FolderClosed";
pub const FUNCTION: &str = "Sigma";
pub const GIT_BRANCH: &str = "GitBranch";
pub const IMAGE: &str = "Image";
pub const MAGNIFYING_GLASS: &str = "Search";
pub const MATH_OPERATIONS: &str = "Sigma";
pub const MINUS: &str = "Minus";
pub const PENCIL: &str = "Pencil";
pub const PENCIL_RULER: &str = "PencilRuler";
pub const PENCIL_SIMPLE: &str = "Pencil";
pub const PLUGS_CONNECTED: &str = "Cable";
pub const PLUS: &str = "Plus";
pub const PRINTER: &str = "Printer";
pub const RECTANGLE: &str = "Square";
pub const RECTANGLE_DASHED: &str = "BoxSelect";
pub const ROWS: &str = "ArrowDownUp";
pub const SIDEBAR: &str = "PanelLeft";
pub const SLIDERS_HORIZONTAL: &str = "SlidersHorizontal";
pub const SQUARE_SPLIT_HORIZONTAL: &str = "ScanText";
pub const STACK: &str = "Layers3";
pub const STACK_SIMPLE: &str = "PanelsTopLeft";
pub const TEXT_ALIGN_CENTER: &str = "AlignCenter";
pub const TEXT_ALIGN_JUSTIFY: &str = "AlignJustify";
pub const TEXT_ALIGN_LEFT: &str = "AlignLeft";
pub const TEXT_ALIGN_RIGHT: &str = "AlignRight";
pub const TEXT_B: &str = "Bold";
pub const TEXT_ITALIC: &str = "Italic";
pub const TEXT_UNDERLINE: &str = "Underline";
pub const TRASH: &str = "Trash2";
pub const WARNING: &str = "TriangleAlert";
pub const WARNING_CIRCLE: &str = "CircleAlert";
pub const X: &str = "X";
pub const MOON: &str = "Moon";
pub const SUN: &str = "Sun";
pub const PANEL_RIGHT: &str = "PanelRight";
pub const MAXIMIZE: &str = "Maximize2";
pub const SAVE_ALERT: &str = "CloudAlert";
pub const FILES: &str = "Files";
pub const UPLOAD: &str = "Upload";
pub const CHEVRON_UP: &str = "ChevronUp";
