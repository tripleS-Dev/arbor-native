//! Schemas 2 and 3 omit exactly the page images derivable from the uploaded originals.
use crate::{
    archive::safe_path,
    model::{Page, Project},
    valid_id,
};
use anyhow::{Context, Result, ensure};
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageReader, Rgb, RgbImage, imageops};
use serde_json::Value;
use std::{collections::HashMap, io::Cursor};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

pub struct Source<'a> {
    pub path: &'a str,
    pub number: u32,
    pub sha256: Option<&'a Value>,
}

pub fn sources(project: &Project) -> HashMap<&str, Source<'_>> {
    let mut originals = HashMap::new();
    for item in project.originals.iter() {
        let Some(id) = item["id"].as_str().filter(|s| !s.is_empty()) else {
            return HashMap::new();
        };
        if originals.insert(id, item).is_some() {
            return HashMap::new();
        }
    }
    project
        .pages
        .iter()
        .filter_map(|page| {
            let original = originals.get(page.extra.get("original_id")?.as_str()?)?;
            source(page, original).map(|s| (page.image.as_str(), s))
        })
        .collect()
}

fn source<'a>(page: &Page, original: &'a Value) -> Option<Source<'a>> {
    let path = original["path"].as_str()?;
    let (dir, filename) = path.split_once('/')?;
    let (stem, ext) = filename.rsplit_once('.')?;
    let number = page.extra.get("source_page")?.as_u64()?;
    let transform = page.extra.get("transform").unwrap_or(&Value::Null);
    if !valid_id(&page.id)
        || page.image != format!("pages/{}/page.png", page.id)
        || !safe_path(path)
        || !dir.eq_ignore_ascii_case("originals")
        || stem.is_empty()
        || stem.contains('/')
        || !matches!(
            ext.to_ascii_lowercase().as_str(),
            "pdf" | "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tif" | "tiff"
        )
        || !(1..=300).contains(&number)
        || original.get("page_count").is_some_and(|n| n.as_u64().is_none_or(|count| number > count))
        || original
            .get("selected_pages")
            .is_some_and(|list| list.as_array().is_none_or(|a| !a.iter().any(|v| v.as_u64() == Some(number))))
        || !(transform.is_null() || transform.is_object())
        || transform.get("mode").is_some_and(|v| v != "contain_white_padding")
        || !matches!(transform["preprocessing"]["applied"], Value::Null | Value::Bool(false))
    {
        return None;
    }
    Some(Source { path, number: number as u32, sha256: original.get("sha256") })
}

const WIDTH: u32 = 2480;
const HEIGHT: u32 = 3508;

fn check_size(w: u32, h: u32) -> Result<()> {
    ensure!(
        w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 60_000_000,
        "원본 이미지 크기가 올바르지 않습니다."
    );
    Ok(())
}

fn decode(bytes: Vec<u8>, ext: &str, index: u32) -> Result<DynamicImage> {
    if matches!(ext, "pdf" | "tif" | "tiff") {
        #[cfg(windows)]
        return windows::decode(bytes, ext == "pdf", index);
        #[cfg(target_os = "macos")]
        return macos::decode(bytes, ext == "pdf", index);
        #[cfg(not(any(windows, target_os = "macos")))]
        anyhow::bail!("PDF와 TIFF 원본 복원은 Windows와 macOS에서 지원합니다.");
    }
    if index > 0 {
        let (mut frames, orientation) = match ext {
            "webp" => {
                let mut decoder = image::codecs::webp::WebPDecoder::new(Cursor::new(bytes))?;
                let (w, h) = decoder.dimensions();
                check_size(w, h)?;
                let orientation = decoder.orientation()?;
                (decoder.into_frames(), orientation)
            }
            "png" => {
                let mut decoder = image::codecs::png::PngDecoder::new(Cursor::new(bytes))?;
                let (w, h) = decoder.dimensions();
                check_size(w, h)?;
                ensure!(decoder.is_apng()?, "원본 이미지에 해당 프레임이 없습니다.");
                let orientation = decoder.orientation()?;
                (decoder.apng()?.into_frames(), orientation)
            }
            _ => anyhow::bail!("원본 이미지에 해당 프레임이 없습니다."),
        };
        let frame = frames.nth(index as usize).context("원본 이미지에 해당 프레임이 없습니다.")??;
        let mut image = DynamicImage::ImageRgba8(frame.into_buffer());
        image.apply_orientation(orientation);
        return Ok(image);
    }
    let mut decoder = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.into_decoder()?;
    let (w, h) = decoder.dimensions();
    check_size(w, h)?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

fn on_white(image: DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.into_rgb8();
    }
    let rgba = image.into_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        Rgb([r, g, b].map(|v| 255 - (((255 - v) as u16 * a as u16 + 127) / 255) as u8))
    })
}

fn image_size(page: &Page, w: u32, h: u32) -> Result<(u32, u32)> {
    let t = page.extra.get("transform").unwrap_or(&Value::Null);
    // Early projects padded small images without scaling them.
    if let (Some(cw), Some(ch)) = (t["content_width"].as_u64(), t["content_height"].as_u64())
        && (1..WIDTH as u64).contains(&cw)
        && (1..HEIGHT as u64).contains(&ch)
        && t["original_size"] == serde_json::json!([cw, ch])
    {
        ensure!(
            w as u64 == cw
                && h as u64 == ch
                && t["pad_x"] == (WIDTH - w) / 2
                && t["pad_y"] == (HEIGHT - h) / 2,
            "저장된 페이지 크기와 원본이 일치하지 않습니다."
        );
        return Ok((w, h));
    }
    Ok(fit_size(w, h))
}

fn fit_size(w: u32, h: u32) -> (u32, u32) {
    let scale = (WIDTH as f64 / w as f64).min(HEIGHT as f64 / h as f64);
    let scaled = |n| (n as f64 * scale).round_ties_even().max(1.) as u32;
    (scaled(w), scaled(h))
}

pub fn render(bytes: Vec<u8>, source: &Source<'_>, page: &Page) -> Result<DynamicImage> {
    let ext = source.path.rsplit_once('.').context("원본 확장자가 없습니다.")?.1.to_ascii_lowercase();
    let mut content = on_white(decode(bytes, &ext, source.number - 1)?);
    let (w, h) = content.dimensions();
    let target = if ext == "pdf" {
        // WinRT can return a raster larger than the requested bounds. Keep
        // in-bounds pages unchanged and fit the complete page before cropping.
        if w > WIDTH || h > HEIGHT { fit_size(w, h) } else { (w, h) }
    } else {
        image_size(page, w, h)?
    };
    if target != (w, h) {
        content = imageops::resize(&content, target.0, target.1, imageops::FilterType::Lanczos3);
    }
    ensure!(content.width() <= WIDTH && content.height() <= HEIGHT, "페이지 크기 오류");
    let x = (WIDTH - content.width()) / 2;
    let y = (HEIGHT - content.height()) / 2;
    let mut canvas = RgbImage::from_pixel(WIDTH, HEIGHT, Rgb([255; 3]));
    imageops::replace(&mut canvas, &content, x.into(), y.into());
    Ok(DynamicImage::ImageRgb8(canvas))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_rasters_fit_without_clipping() {
        assert_eq!(fit_size(2481, 3508), (2480, 3507));
        assert_eq!(fit_size(2480, 3509), (2479, 3508));
        assert_eq!(fit_size(3508, 2480), (2480, 1753));
        assert_eq!(fit_size(1, 60000), (1, 3508));
    }
}
