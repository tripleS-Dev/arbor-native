//! Use the built-in Windows PDF renderer and multi-frame TIFF decoder in memory.
use super::{HEIGHT, WIDTH, check_size};
use anyhow::{Context, Result, ensure};
use image::{DynamicImage, RgbaImage};
use windows::{
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
        ExifOrientationMode,
    },
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

pub(super) fn decode(bytes: Vec<u8>, pdf: bool, index: u32) -> Result<DynamicImage> {
    // The UI thread may use a single-threaded apartment. Wait on WinRT only in an MTA.
    std::thread::Builder::new()
        .spawn(move || {
            // SAFETY: This fresh thread owns the apartment. Drop all WinRT handles before teardown.
            unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
            let result = frame(bytes, pdf, index);
            unsafe { RoUninitialize() };
            result
        })?
        .join()
        .map_err(|_| anyhow::anyhow!("원본 페이지 디코딩 오류"))?
}

fn frame(bytes: Vec<u8>, pdf: bool, index: u32) -> Result<DynamicImage> {
    let input = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&input)?;
    writer.WriteBytes(&bytes)?;
    ensure!(writer.StoreAsync()?.join()? as usize == bytes.len(), "원본 데이터를 읽을 수 없습니다.");
    writer.DetachStream()?;
    drop(bytes);
    input.Seek(0)?;
    let (stream, index) = if pdf { (pdf_page(&input, index)?, 0) } else { (input, index) };
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    ensure!(index < decoder.FrameCount()?, "원본 이미지에 해당 프레임이 없습니다.");
    let frame = decoder.GetFrameAsync(index)?.join()?;
    let (w, h) = (frame.OrientedPixelWidth()?, frame.OrientedPixelHeight()?);
    check_size(w, h)?;
    let pixels = frame
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Straight,
            &BitmapTransform::new()?,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?;
    let rgba = RgbaImage::from_raw(w, h, pixels.to_vec()).context("잘못된 원본 이미지 크기입니다.")?;
    Ok(DynamicImage::ImageRgba8(rgba))
}

fn pdf_page(input: &InMemoryRandomAccessStream, index: u32) -> Result<InMemoryRandomAccessStream> {
    let doc = PdfDocument::LoadFromStreamAsync(input)?.join()?;
    let count = doc.PageCount()?;
    ensure!(!doc.IsPasswordProtected()? && index < count && count <= 300, "PDF 암호 또는 쪽수를 확인하세요.");
    let page = doc.GetPage(index)?;
    // Size already includes the PDF rotation. Round the raster bounds outwards.
    let size = page.Size()?;
    let (w, h) = (f64::from(size.Width), f64::from(size.Height));
    ensure!(w.is_finite() && h.is_finite() && w > 0. && h > 0., "잘못된 PDF 용지 크기입니다.");
    let scale = (WIDTH as f64 / w).min(HEIGHT as f64 / h);
    let options = PdfPageRenderOptions::new()?;
    options.SetDestinationWidth(((w * scale).ceil() as u32).clamp(1, WIDTH))?;
    options.SetDestinationHeight(((h * scale).ceil() as u32).clamp(1, HEIGHT))?;
    let output = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&output, &options)?.join()?;
    page.Close()?;
    output.Seek(0)?;
    Ok(output)
}
