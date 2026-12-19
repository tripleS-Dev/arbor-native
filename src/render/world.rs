//! Only app-generated source, built-in math definitions and in-memory images are visible.
use crate::templates;
use anyhow::{Result, bail};
use std::{collections::HashMap, sync::LazyLock};
use typst::{
    Library, LibraryExt, World,
    diag::{FileError, FileResult},
    foundations::{Bytes, Datetime, Duration},
    syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot},
    text::{Font, FontBook},
    utils::LazyHash,
};
use typst_layout::PagedDocument;

// Keep the immutable module in the virtual project so Typst can reuse its
// parsed source and definitions across thousands of individual previews.
static MATH: LazyLock<Source> = LazyLock::new(|| {
    let id = RootedPath::new(VirtualRoot::Project, VirtualPath::new("math.typ").unwrap()).intern();
    Source::new(id, include_str!("math.typ").into())
});

struct Resources {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    families: HashMap<&'static str, String>,
}
static RESOURCES: LazyLock<Resources> = LazyLock::new(|| {
    let mut fonts = vec![];
    let mut families = HashMap::new();
    let mut add = |key: &'static str, bytes: Bytes| {
        for f in Font::iter(bytes) {
            families.entry(key).or_insert_with(|| f.info().family.clone());
            fonts.push(f);
        }
    };
    for (key, file) in [
        ("serif", "AritaBuriKR-Medium.ttf"),
        ("serif-bold", "AritaBuriKR-Bold.ttf"),
        ("serif-semi", "AritaBuriKR-SemiBold.ttf"),
        ("dotum", "AritaDotumKR-SemiBold.ttf"),
        ("dotum-bold", "AritaDotumKR-Bold.ttf"),
        ("sans", "NotoSansCJKkr-Regular.otf"),
    ] {
        add(key, Bytes::new(templates::asset(&format!("fonts/{file}")).unwrap()));
    }
    add("ui", Bytes::new(include_bytes!("../../assets/ui/Pretendard-Regular.ttf").as_slice()));
    add("ui-bold", Bytes::new(include_bytes!("../../assets/ui/Pretendard-SemiBold.ttf").as_slice()));
    add("ui-heavy", Bytes::new(include_bytes!("../../assets/ui/Pretendard-ExtraBold.ttf").as_slice()));
    #[cfg(windows)]
    if let Some(windir) = std::env::var_os("WINDIR") {
        let dir = std::path::PathBuf::from(windir).join("Fonts");
        for (k, file) in [
            ("malgun", "malgun.ttf"),
            ("malgun-bold", "malgunbd.ttf"),
            ("times", "times.ttf"),
            ("times", "timesi.ttf"),
        ] {
            if let Ok(b) = std::fs::read(dir.join(file)) {
                add(k, Bytes::new(b));
            }
        }
    }
    for file in typst_assets::fonts() {
        add("default", Bytes::new(file));
    }
    Resources {
        book: LazyHash::new(FontBook::from_fonts(&fonts)),
        library: LazyHash::new(Library::default()),
        fonts,
        families,
    }
});
/// Advance of an unstyled Arita Buri Medium question number, in em.
pub fn number_width(number: usize) -> f64 {
    static MEDIUM: LazyLock<typst::text::FontInstance> = LazyLock::new(|| {
        let font = RESOURCES.fonts.iter().find(|f| f.info().family == font("serif")).unwrap();
        font.clone().instantiate(Default::default(), typst::layout::Abs::pt(11.), &Default::default())
    });
    let face = MEDIUM.ttf();
    format!("{number}.")
        .chars()
        .filter_map(|c| face.glyph_hor_advance(face.glyph_index(c)?))
        .map(f64::from)
        .sum::<f64>()
        / f64::from(face.units_per_em())
}

pub fn font(key: &str) -> &'static str {
    RESOURCES.families.get(key).map(String::as_str).unwrap_or("Noto Sans CJK KR")
}
pub fn text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
// usvg 0.47 applies the parent's target width to each styled run separately.
// Use natural advances for mixed text only, keeping the editable SVG intact.
fn svg_for_typesetting(bytes: Bytes) -> Bytes {
    let Ok(xml) = std::str::from_utf8(&bytes) else { return bytes };
    if !xml.contains("textLength") || !xml.contains("tspan") {
        return bytes;
    }
    let Ok(doc) = roxmltree::Document::parse(xml) else { return bytes };
    let mut result = String::new();
    let mut start = 0;
    for node in doc.descendants().filter(|n| n.has_tag_name("text") || n.has_tag_name("tspan")) {
        if let Some(attr) = node.attribute_node("textLength")
            && node.children().any(|child| child.has_tag_name("tspan"))
        {
            let range = attr.range();
            result.push_str(&xml[start..range.start]);
            start = range.end;
        }
    }
    if start == 0 {
        return bytes;
    }
    result.push_str(&xml[start..]);
    Bytes::new(result.into_bytes())
}

#[test]
fn mixed_svg_text_uses_one_natural_line() {
    let svg = r#"<svg><text textLength="318" lengthAdjust="spacingAndGlyphs">(y−a)<tspan baseline-shift="super">2</tspan>=4b(x−b−1)</text><text textLength="30">AB</text></svg>"#;
    let output = svg_for_typesetting(Bytes::new(svg.as_bytes()));
    assert_eq!(&*output, svg.replace(r#"textLength="318""#, "").as_bytes());
}

#[derive(Default)]
pub struct Files {
    files: HashMap<FileId, Bytes>,
}
impl Files {
    pub fn add(&mut self, ext: &str, bytes: Bytes) -> String {
        let bytes = if ext == "svg" { svg_for_typesetting(bytes) } else { bytes };
        let name = format!("asset{}.{}", self.files.len(), ext);
        let path = RootedPath::new(VirtualRoot::Project, VirtualPath::new(&name).unwrap()).intern();
        self.files.insert(path, bytes);
        text(&name)
    }
    pub fn compile(&self, src: String) -> Result<PagedDocument> {
        // Shared by page layout, equation previews and the inline editor.
        let source = Source::detached(if src.contains('$') {
            format!("#import \"/math.typ\": *\n{src}")
        } else {
            src
        });
        let doc = Local { source, files: &self.files };
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| typst::compile::<PagedDocument>(&doc)))
                .map_err(|_| anyhow::anyhow!("수식 또는 그림 조판을 마치지 못했습니다."))?;
        match result.output {
            Ok(p) => Ok(p),
            Err(e) => {
                let messages = e.iter().take(3).map(|d| d.message.to_string()).collect::<Vec<_>>();
                bail!("{}", messages.join(" · "))
            }
        }
    }
}
struct Local<'a> {
    source: Source,
    files: &'a HashMap<FileId, Bytes>,
}
impl World for Local<'_> {
    fn library(&self) -> &LazyHash<Library> {
        &RESOURCES.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        &RESOURCES.book
    }
    fn main(&self) -> FileId {
        self.source.id()
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main() {
            Ok(self.source.clone())
        } else if id == MATH.id() {
            Ok(MATH.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.files.get(&id).cloned().ok_or(FileError::AccessDenied)
    }
    fn font(&self, index: usize) -> Option<Font> {
        RESOURCES.fonts.get(index).cloned()
    }
    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}
