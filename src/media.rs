//! Resolve figures only from a verified project ZIP or content-addressed local media.
use crate::{
    archive::{self, FileZip, Hashes, MIB},
    model::{Page, Project, Region},
    page_source,
};
use anyhow::{Context, Result, ensure};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use regex::Regex;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::{Cursor, Read, Seek},
    path::Path,
    sync::{Arc, LazyLock, Mutex, RwLock},
};
use zip::ZipArchive;
pub mod edits;
mod groups;
mod placement;
pub use groups::group_source_figures;
pub use placement::Placement;

pub(crate) static MEDIA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^editor-[a-f0-9]{64}\.(?:png|svg)$").unwrap());
pub(crate) static FIGURE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:figure_\d+\.png|source\.png#crop=\d+,\d+,\d+,\d+)$").unwrap());
static VECTOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^vectors/[a-f0-9]{32}/(?:figure\.svg|original\.png)$").unwrap());
pub static MARKDOWN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"!\[([^\]\n]*)\]\(([^)\n]+)\)").unwrap());
pub fn dimensions(bytes: &[u8]) -> Result<(u32, u32)> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    ensure!(
        matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP)),
        "PNG, JPEG, WebP 그림만 지원합니다."
    );
    let (w, h) = reader.into_dimensions()?;
    ensure!(w > 0 && h > 0 && w as u64 * h as u64 <= 24_000_000, "그림은 2,400만 화소 이하로 선택하세요.");
    Ok((w, h))
}
pub fn image(bytes: &[u8]) -> Result<DynamicImage> {
    dimensions(bytes)?;
    let mut decoder = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.into_decoder()?;
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    Ok(img)
}
pub fn png(img: &DynamicImage) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}
pub fn prepared(img: DynamicImage) -> Result<(String, Vec<u8>)> {
    ensure!(
        u64::from(img.width()) * u64::from(img.height()) <= 24_000_000,
        "그림은 2,400만 화소 이하로 선택하세요."
    );
    let img = if img.width().max(img.height()) > 2400 { img.thumbnail(2400, 2400) } else { img };
    let bytes = png(&DynamicImage::ImageRgba8(img.into_rgba8()))?;
    Ok((format!("editor-{}.png", archive::digest(&bytes)), bytes))
}
pub fn prepared_svg(bytes: Vec<u8>) -> Result<(String, Vec<u8>)> {
    validate_svg(&bytes)?;
    Ok((format!("editor-{}.svg", archive::digest(&bytes)), bytes))
}
pub(crate) fn check_insert(name: &str, bytes: &[u8]) -> Result<()> {
    ensure!(MEDIA.is_match(name) && archive::digest(bytes) == name[7..71], "삽입 이미지 해시가 다릅니다.");
    if name.ends_with(".svg") {
        validate_svg(bytes)?;
    } else {
        ensure!(image::guess_format(bytes)? == ImageFormat::Png, "PNG 형식이 아닙니다.");
        dimensions(bytes)?;
    }
    Ok(())
}
// SVG paint-order accepts a non-repeating subset. Unspecified operations
// follow the specified ones in their default order.
fn paint_order(value: &str) -> bool {
    if value.trim() == "normal" {
        return true;
    }
    let mut seen = 0;
    for word in value.split_ascii_whitespace() {
        let bit = match word {
            "fill" => 1,
            "stroke" => 2,
            "markers" => 4,
            _ => return false,
        };
        if seen & bit != 0 {
            return false;
        }
        seen |= bit;
    }
    seen != 0
}

pub fn validate_svg(bytes: &[u8]) -> Result<[f64; 2]> {
    ensure!(bytes.len() <= 2 * 1024 * 1024, "SVG가 2 MiB보다 큽니다.");
    let xml = std::str::from_utf8(bytes)?;
    ensure!(!xml.contains("<!"), "SVG 선언은 허용되지 않습니다.");
    let doc = roxmltree::Document::parse_with_options(
        xml,
        roxmltree::ParsingOptions { nodes_limit: 20_000, ..Default::default() },
    )?;
    let root = doc.root_element();
    ensure!(root.tag_name().name() == "svg", "SVG 형식이 아닙니다.");
    let view: Vec<f64> = root
        .attribute("viewBox")
        .context("SVG viewBox가 없습니다.")?
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|x| !x.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()?;
    ensure!(
        view.len() == 4
            && view[0] == 0.
            && view[1] == 0.
            && view[2] > 0.
            && view[3] > 0.
            && view.iter().all(|x| x.is_finite()),
        "SVG 크기를 확인하세요."
    );
    let tags = "svg g defs path rect circle ellipse line polyline polygon text tspan clipPath marker linearGradient radialGradient stop title desc";
    let attrs = "id viewBox width height x y x1 y1 x2 y2 cx cy r rx ry d points fill fill-rule fill-opacity stroke stroke-width stroke-linecap stroke-linejoin stroke-miterlimit stroke-dasharray stroke-dashoffset stroke-opacity opacity transform font-family font-size font-weight font-style text-anchor dominant-baseline alignment-baseline baseline-shift dx dy letter-spacing textLength lengthAdjust clip-path clip-rule clipPathUnits marker-start marker-mid marker-end markerWidth markerHeight refX refY orient markerUnits gradientUnits gradientTransform spreadMethod offset stop-color stop-opacity fx fy fr preserveAspectRatio vector-effect version";
    let mut drawing = false;
    for e in doc.descendants() {
        ensure!(!e.is_pi(), "SVG 처리 명령은 지원하지 않습니다.");
        if !e.is_element() {
            continue;
        }
        let tag = e.tag_name();
        ensure!(
            tag.namespace().is_none_or(|ns| ns == "http://www.w3.org/2000/svg")
                && tags.split_whitespace().any(|s| s == tag.name()),
            "지원하지 않는 SVG 요소입니다."
        );
        drawing |= matches!(
            tag.name(),
            "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "text"
        );
        for a in e.attributes() {
            let v = a.value().to_ascii_lowercase();
            ensure!(
                a.namespace().is_none()
                    && (attrs.split_whitespace().any(|s| s == a.name())
                        || (a.name() == "paint-order" && paint_order(a.value())))
                    && !v.contains(['\\', '<', '>', ':'])
                    && !v.contains("//")
                    && (!v.contains("url")
                        || (v.starts_with("url(#")
                            && v.ends_with(')')
                            && v[5..v.len() - 1]
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c)))),
                "외부 참조 또는 허용되지 않는 SVG 속성입니다."
            );
        }
    }
    ensure!(drawing, "내용이 없는 SVG입니다.");
    Ok([view[2], view[3]])
}
pub fn verify_vectors<R: Read + Seek>(z: &mut ZipArchive<R>, hashes: &Hashes, r: &Region) -> Result<()> {
    let f = r.figures();
    let dir = f["asset_dir"].as_str().context("그림 자산 폴더 누락")?;
    let source = f["source"].as_str().context("그림 원본 경로 누락")?;
    ensure!(
        f["version"] == 1
            && r.ocr()["asset_dir"] == dir
            && hashes.get(source).is_some_and(|s| f["source_sha256"] == *s),
        "원본과 그림의 연결이 다릅니다."
    );
    let (w, h) = dimensions(&archive::member(z, source, 48 * MIB)?)?;
    ensure!(f["source_size"] == serde_json::json!([w, h]), "원본 그림 크기가 일치하지 않습니다.");
    for (key, item) in f["items"].as_object().context("그림 정보 오류")? {
        ensure!(
            FIGURE.is_match(key) && (item.get("history").is_none() || item["history"].is_array()),
            "그림 참조 또는 이력 오류"
        );
        for v in std::iter::once(item).chain(item["history"].as_array().into_iter().flatten()) {
            ensure!(matches!(v["status"].as_str(), Some("ready" | "error")), "그림 상태 오류");
            for (k, ext) in [("svg", "figure.svg"), ("original", "original.png")] {
                if v["status"] != "ready" && (k == "svg" || v[k].is_null()) {
                    continue;
                }
                let path = v[k].as_str().context("그림 버전 경로가 없습니다.")?;
                let name = format!("{dir}/{path}");
                ensure!(
                    VECTOR.is_match(path)
                        && path.ends_with(ext)
                        && hashes.get(&name).is_some_and(|s| v[format!("{k}_sha256")] == *s),
                    "그림 버전 해시 오류"
                );
                let data = archive::member(z, &name, 48 * MIB)?;
                let [a, b] = if k == "svg" {
                    validate_svg(&data)?
                } else {
                    let [x, y, x2, y2]: [u32; 4] = serde_json::from_value(v["bbox"].clone())?;
                    ensure!(
                        x < x2 && y < y2 && x2 <= w && y2 <= h,
                        "그림 자르기 범위가 원본을 벗어났습니다."
                    );
                    let (a, b) = dimensions(&data)?;
                    [a as f64, b as f64]
                };
                ensure!(
                    v["size"][0].as_f64() == Some(a) && v["size"][1].as_f64() == Some(b),
                    "그림 크기가 다릅니다."
                );
            }
        }
    }
    Ok(())
}

pub struct Assets {
    zip: Mutex<FileZip>,
    // Each Assets belongs to one immutable source ZIP. Keep at most one restored page.
    restored: Mutex<Option<(String, Arc<DynamicImage>)>>,
    extra: RwLock<BTreeMap<String, Vec<u8>>>,
    identity: std::path::PathBuf,
}
pub struct Graphic {
    pub data: Vec<u8>,
    pub ext: &'static str,
    pub width: f64,
    pub height: f64,
    pub ratio: Option<f64>,
}
impl Assets {
    pub fn open(zip: &Path, extra: Vec<(String, Vec<u8>)>) -> Result<Self> {
        Ok(Self {
            zip: Mutex::new(archive::open_zip(zip)?),
            restored: Mutex::new(None),
            extra: RwLock::new(extra.into_iter().collect()),
            identity: zip.to_owned(),
        })
    }
    pub(crate) fn identity(&self) -> &Path {
        &self.identity
    }
    pub(crate) fn contains_insert(&self, name: &str) -> bool {
        self.extra.read().is_ok_and(|map| map.contains_key(name))
    }
    pub fn insert(&self, name: String, bytes: Vec<u8>) {
        self.extra.write().unwrap().insert(name, bytes);
    }
    pub fn get(&self, key: &str) -> Result<Vec<u8>> {
        if let Some(name) = key.strip_prefix("editor/media/")
            && let Some(bytes) = self.extra.read().unwrap().get(name)
        {
            return Ok(bytes.clone());
        }
        self.read_member(key, 48 * MIB)
    }
    fn read_member(&self, key: &str, limit: u64) -> Result<Vec<u8>> {
        archive::member(
            &mut *self.zip.lock().map_err(|_| anyhow::anyhow!("원본 문서를 다시 열어 주세요."))?,
            key,
            limit,
        )
    }
    fn restore(&self, page: &Page, source: &page_source::Source<'_>) -> Result<Arc<DynamicImage>> {
        let mut cache = self.restored.lock().map_err(|_| anyhow::anyhow!("원본 문서를 다시 열어 주세요."))?;
        if let Some((_, img)) = cache.as_ref().filter(|(id, _)| *id == page.id) {
            return Ok(Arc::clone(img));
        }
        let bytes = self.read_member(source.path, archive::MAX_PDF)?;
        let img = Arc::new(page_source::render(bytes, source, page)?);
        *cache = Some((page.id.clone(), img.clone()));
        Ok(img)
    }
    pub fn source(&self, p: &Project, r: &Region) -> Result<DynamicImage> {
        ensure!(r.has_source(), "직접 작성한 문항입니다. 원본 이미지가 없습니다.");
        if r.extra.get("ocr_stale") != Some(&Value::Bool(true))
            && let Some(key) = r.ocr()["crop"].as_str()
        {
            return image(&self.get(key)?);
        }
        let page = p.pages.iter().find(|pg| pg.id == r.page_id).context("원본 페이지를 찾을 수 없습니다.")?;
        let img = if p.schema_version >= 2
            && let Some(source) = page_source::sources(p).get(page.image.as_str())
        {
            self.restore(page, source)
                .with_context(|| format!("{}의 {}쪽을 복원할 수 없습니다.", source.path, source.number))?
        } else {
            Arc::new(image(&self.get(&page.image)?)?)
        };
        let [x, y, right, bottom] = r.xyxy;
        let (x, y) = (x.floor() as u32, y.floor() as u32);
        let (right, bottom) = (right.ceil() as u32, bottom.ceil() as u32);
        ensure!(
            x < right && y < bottom && right <= img.width() && bottom <= img.height(),
            "문항 원본 좌표가 이미지 크기를 벗어났습니다."
        );
        Ok(img.crop_imm(x, y, right - x, bottom - y))
    }
    pub fn figure(&self, r: &Region, src: &str) -> Result<Graphic> {
        let layout = &r.ocr()["layout"];
        let full =
            layout["size"][0].as_f64().or_else(|| r.figures()["source_size"][0].as_f64()).filter(|n| *n > 0.);
        let (data, svg, ratio) = if MEDIA.is_match(src) {
            let data = self.get(&format!("editor/media/{src}"))?;
            ensure!(archive::digest(&data) == src[7..71], "삽입 이미지 해시가 다릅니다.");
            (data, src.ends_with(".svg"), None)
        } else {
            ensure!(FIGURE.is_match(src), "지원하지 않는 그림 경로입니다. {src}");
            let dir = r.ocr()["asset_dir"].as_str().context("OCR 이미지 경로가 없습니다.")?;
            let item = &r.figures()["items"][src];
            if item["status"] == "ready" {
                let path = item["svg"].as_str().context("벡터 경로가 없습니다.")?;
                let ratio = full.and_then(|w| item["size"][0].as_f64().map(|a| a / w));
                (self.get(&format!("{dir}/{path}"))?, true, ratio)
            } else if let Some(crop) = src.strip_prefix("source.png#crop=") {
                let coords: Vec<u32> = crop.split(',').map(str::parse).collect::<Result<_, _>>()?;
                let (x, y, w, h) = (coords[0], coords[1], coords[2], coords[3]);
                let img = image(&self.get(&format!("{dir}/source.png"))?)?;
                ensure!(
                    w > 0
                        && h > 0
                        && w <= img.width()
                        && h <= img.height()
                        && x <= img.width() - w
                        && y <= img.height() - h,
                    "그림 범위가 원본을 벗어납니다."
                );
                (png(&img.crop_imm(x, y, w, h))?, false, Some(w as f64 / img.width() as f64))
            } else {
                let data = self.get(&format!("{dir}/{src}"))?;
                let ratio = full.and_then(|w| dimensions(&data).ok().map(|(a, _)| a as f64 / w));
                (data, false, ratio)
            }
        };
        let [width, height] = if svg {
            validate_svg(&data)?
        } else {
            let (w, h) = dimensions(&data)?;
            [w as f64, h as f64]
        };
        Ok(Graphic { data, ext: if svg { "svg" } else { "png" }, width, height, ratio })
    }
}
