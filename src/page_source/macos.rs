//! Core Graphics and ImageIO work off the UI thread, including in the CLI.
use super::{HEIGHT, WIDTH, check_size};
use anyhow::{Context, Result, ensure};
use image::{DynamicImage, RgbaImage, metadata::Orientation};
use objc2_core_foundation::{
    CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGDataProvider, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, CGPDFBox, CGPDFDocument, CGPDFPage,
};
use objc2_image_io::{
    CGImageSource, kCGImagePropertyOrientation, kCGImagePropertyPixelHeight, kCGImagePropertyPixelWidth,
};

pub(super) fn decode(bytes: Vec<u8>, pdf: bool, index: u32) -> Result<DynamicImage> {
    let data = CFData::from_bytes(&bytes);
    drop(bytes);
    if pdf { pdf_page(&data, index as usize) } else { tiff_frame(&data, index as usize) }
}

fn pdf_page(data: &CFData, index: usize) -> Result<DynamicImage> {
    let provider = CGDataProvider::with_cf_data(Some(data)).context("PDF 데이터를 읽을 수 없습니다.")?;
    let doc = CGPDFDocument::with_provider(Some(&provider)).context("잘못된 PDF입니다.")?;
    let count = CGPDFDocument::number_of_pages(Some(&doc));
    ensure!(
        !CGPDFDocument::is_encrypted(Some(&doc)) && index < count && count <= 300,
        "PDF 암호 또는 쪽수를 확인하세요."
    );
    let page = CGPDFDocument::page(Some(&doc), index + 1).context("PDF 쪽을 읽을 수 없습니다.")?;
    let crop = CGPDFBox::CropBox;
    let size = CGPDFPage::box_rect(Some(&page), crop).size;
    let (mut w, mut h) = (size.width, size.height);
    ensure!(w.is_finite() && h.is_finite() && w > 0. && h > 0., "잘못된 PDF 용지 크기입니다.");
    if CGPDFPage::rotation_angle(Some(&page)).rem_euclid(180) == 90 {
        std::mem::swap(&mut w, &mut h);
    }
    let scale = (WIDTH as f64 / w).min(HEIGHT as f64 / h);
    let width = ((w * scale).ceil() as u32).clamp(1, WIDTH);
    let height = ((h * scale).ceil() as u32).clamp(1, HEIGHT);
    raster(width, height, |ctx, rect| {
        let transform = CGPDFPage::drawing_transform(Some(&page), crop, rect, 0, true);
        CGContext::concat_ctm(Some(ctx), transform);
        CGContext::draw_pdf_page(Some(ctx), Some(&page));
    })
}

fn tiff_frame(data: &CFData, index: usize) -> Result<DynamicImage> {
    // SAFETY: the source retains immutable CFData. Check the frame before both indexed accesses.
    let source = unsafe { CGImageSource::with_data(data, None) }.context("잘못된 TIFF입니다.")?;
    ensure!(
        unsafe { source.r#type() }.is_some_and(|kind| kind.to_string() == "public.tiff"),
        "TIFF 원본 형식이 일치하지 않습니다."
    );
    ensure!(unsafe { source.count() } > index, "원본 이미지에 해당 프레임이 없습니다.");
    let props = unsafe { source.properties_at_index(index, None) }.context("TIFF 정보가 없습니다.")?;
    // SAFETY: ImageIO image property dictionaries have CFString keys and CFType values.
    let props = unsafe { CFRetained::cast_unchecked::<CFDictionary<CFString, CFType>>(props) };
    let number = |key: &CFString| u32::try_from(props.get(key)?.downcast_ref::<CFNumber>()?.as_i64()?).ok();
    // SAFETY: ImageIO exports these immutable property keys on all supported macOS versions.
    let (w, h, orientation) = unsafe {
        (
            number(kCGImagePropertyPixelWidth).context("TIFF 너비가 없습니다.")?,
            number(kCGImagePropertyPixelHeight).context("TIFF 높이가 없습니다.")?,
            number(kCGImagePropertyOrientation).unwrap_or(1),
        )
    };
    check_size(w, h)?;
    let frame = unsafe { source.image_at_index(index, None) }.context("TIFF를 읽을 수 없습니다.")?;
    ensure!(
        CGImage::width(Some(&frame)) == w as usize && CGImage::height(Some(&frame)) == h as usize,
        "TIFF 크기가 일치하지 않습니다."
    );
    let mut image = raster(w, h, |ctx, rect| CGContext::draw_image(Some(ctx), rect, Some(&frame)))?;
    if let Some(o) = u8::try_from(orientation).ok().and_then(Orientation::from_exif) {
        image.apply_orientation(o);
    }
    Ok(image)
}

fn raster(w: u32, h: u32, draw: impl FnOnce(&CGContext, CGRect)) -> Result<DynamicImage> {
    check_size(w, h)?;
    let mut pixels = RgbaImage::from_pixel(w, h, image::Rgba([255; 4]));
    let space = CGColorSpace::new_device_rgb().context("RGB 색상 공간을 만들 수 없습니다.")?;
    // SAFETY: the context borrows exactly h rows of w RGBA pixels until dropped below.
    // Compositing over opaque white also makes premultiplied and straight alpha equivalent.
    let ctx = unsafe {
        CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            w as usize,
            h as usize,
            8,
            w as usize * 4,
            Some(&space),
            CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0,
        )
    }
    .context("원본 페이지를 그릴 수 없습니다.")?;
    draw(&ctx, CGRect::new(CGPoint::new(0., 0.), CGSize::new(w.into(), h.into())));
    drop(ctx);
    Ok(DynamicImage::ImageRgba8(pixels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{Document, Stream, dictionary};
    use std::io::Cursor;
    use tiff::encoder::{TiffEncoder, colortype::RGB8};

    #[test]
    fn multi_frame_tiff_preserves_order_and_orientation() -> Result<()> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut encoder = TiffEncoder::new(&mut buf)?;
            encoder.write_image::<RGB8>(1, 1, &[0, 255, 0])?;
            encoder.write_image::<RGB8>(1, 2, &[255, 0, 0, 0, 0, 255])?;
        }
        let bytes = buf.into_inner();
        let pixels = decode(bytes.clone(), false, 1)?.into_rgb8();
        assert_eq!(pixels.dimensions(), (1, 2));
        assert!(pixels[(0, 0)][0] > 200 && pixels[(0, 1)][2] > 200);
        assert!(decode(bytes, false, 2).is_err());
        Ok(())
    }

    #[test]
    fn pdf_respects_crop_rotation_and_page_bounds() -> Result<()> {
        let mut doc = Document::with_version("1.7");
        let pages = doc.new_object_id();
        let content = doc.add_object(Stream::new(dictionary! {}, b"0 g 0 0 100 200 re f".to_vec()));
        let page = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages, "Contents" => content, "Resources" => dictionary! {},
            "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()],
            "CropBox" => vec![0.into(), 0.into(), 100.into(), 200.into()], "Rotate" => 90,
        });
        doc.objects.insert(
            pages,
            dictionary! {
                "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1,
            }
            .into(),
        );
        let root = doc.add_object(dictionary! {"Type" => "Catalog", "Pages" => pages});
        doc.trailer.set("Root", root);
        let mut bytes = vec![];
        doc.save_to(&mut bytes)?;
        let pixels = decode(bytes.clone(), true, 0)?.into_rgb8();
        assert_eq!(pixels.dimensions(), (WIDTH, WIDTH / 2));
        assert!(pixels[(WIDTH / 2, WIDTH / 4)][0] < 10);
        assert!(decode(bytes, true, 1).is_err());
        Ok(())
    }
}
