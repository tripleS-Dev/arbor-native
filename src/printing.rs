use anyhow::Result;
#[cfg(not(target_os = "macos"))]
use arbor_native::render::Book;

#[cfg(not(any(windows, target_os = "macos")))]
pub fn print(_: &Book, _: &str) -> Result<String> {
    anyhow::bail!("인쇄는 Windows와 macOS에서 지원합니다.")
}

#[cfg(target_os = "macos")]
pub fn print(pdf: &[u8], title: &str) -> Result<String> {
    use anyhow::Context;
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::NSPrintInfo;
    use objc2_foundation::{NSData, NSString};
    use objc2_pdf_kit::{PDFDocument, PDFPrintScalingMode};

    let main = MainThreadMarker::new().context("인쇄 창은 메인 스레드에서 열어야 합니다.")?;
    let data = NSData::with_bytes(pdf);
    // SAFETY: PDFKit receives our own validated export. AppKit runs synchronously on the main thread.
    let doc = unsafe { PDFDocument::initWithData(PDFDocument::alloc(), &data) }
        .context("인쇄용 PDF를 열 수 없습니다.")?;
    let job = unsafe {
        doc.printOperationForPrintInfo_scalingMode_autoRotate(
            Some(&NSPrintInfo::sharedPrintInfo()),
            PDFPrintScalingMode::PageScaleDownToFit,
            true,
            main,
        )
    }
    .context("인쇄 작업을 만들 수 없습니다.")?;
    job.setJobTitle(Some(&NSString::from_str(title)));
    job.setShowsPrintPanel(true);
    Ok(if job.runOperation() {
        "인쇄 작업을 보냈습니다."
    } else {
        "인쇄를 취소했거나 완료하지 못했습니다."
    }
    .into())
}

#[cfg(windows)]
pub fn print(book: &Book, title: &str) -> Result<String> {
    use anyhow::{Context, ensure};
    use windows_sys::Win32::{
        Foundation::GlobalFree, Graphics::Gdi::*, Storage::Xps::*, UI::Controls::Dialogs::*,
    };
    struct Job {
        dialog: PRINTDLGW,
        started: bool,
    }
    impl Drop for Job {
        fn drop(&mut self) {
            // All resources are returned to the caller by PrintDlgW.
            unsafe {
                if !self.dialog.hDC.is_null() {
                    if self.started {
                        AbortDoc(self.dialog.hDC);
                    }
                    DeleteDC(self.dialog.hDC);
                }
                if !self.dialog.hDevMode.is_null() {
                    GlobalFree(self.dialog.hDevMode);
                }
                if !self.dialog.hDevNames.is_null() {
                    GlobalFree(self.dialog.hDevNames);
                }
            }
        }
    }
    let n = u16::try_from(book.sheets.len()).context("인쇄 가능한 쪽 수를 초과했습니다.")?;
    let mut job = Job {
        dialog: PRINTDLGW {
            lStructSize: std::mem::size_of::<PRINTDLGW>() as u32,
            nMinPage: 1,
            nFromPage: 1,
            nMaxPage: n,
            nToPage: n,
            nCopies: 1,
            Flags: PD_RETURNDC | PD_USEDEVMODECOPIESANDCOLLATE | PD_NOSELECTION | PD_HIDEPRINTTOFILE,
            ..Default::default()
        },
        started: false,
    };
    // SAFETY: the dialog, DC, null-terminated name, and BGRA pixels live through all GDI calls.
    unsafe {
        if PrintDlgW(&mut job.dialog) == 0 {
            let err = CommDlgExtendedError();
            ensure!(err == 0, "인쇄 장치를 확인하세요. Windows 오류 {err:#x}");
            return Ok("인쇄를 취소했습니다.".into());
        }
        let dc = job.dialog.hDC;
        let (first, last) = if job.dialog.Flags & PD_PAGENUMS != 0 {
            (job.dialog.nFromPage, job.dialog.nToPage)
        } else {
            (1, n)
        };
        ensure!(!dc.is_null() && first >= 1 && last >= first && last <= n, "인쇄 범위를 확인하세요.");
        let name: Vec<u16> = title.encode_utf16().chain([0]).collect();
        let info = DOCINFOW {
            cbSize: std::mem::size_of::<DOCINFOW>() as i32,
            lpszDocName: name.as_ptr(),
            ..Default::default()
        };
        let (w, h) = (GetDeviceCaps(dc, HORZRES as i32), GetDeviceCaps(dc, VERTRES as i32));
        ensure!(w > 0 && h > 0 && StartDocW(dc, &info) > 0, "인쇄 작업을 시작할 수 없습니다.");
        job.started = true;
        for k in first..=last {
            let mut img = book.raster(k as usize - 1, 2480)?;
            let (iw, ih) = (img.width() as i32, img.height() as i32);
            for px in img.pixels_mut() {
                px.0.swap(0, 2);
            }
            let ratio = (w as f64 / iw as f64).min(h as f64 / ih as f64);
            let (tw, th) = ((iw as f64 * ratio) as i32, (ih as f64 * ratio) as i32);
            let bitmap = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: iw,
                    biHeight: -ih,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            ensure!(StartPage(dc) > 0, "{k}쪽 인쇄를 시작할 수 없습니다.");
            SetStretchBltMode(dc, HALFTONE);
            let result = StretchDIBits(
                dc,
                (w - tw) / 2,
                (h - th) / 2,
                tw,
                th,
                0,
                0,
                iw,
                ih,
                img.as_raw().as_ptr().cast(),
                &bitmap,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            ensure!(result > 0 && EndPage(dc) > 0, "{k}쪽을 인쇄할 수 없습니다.");
        }
        ensure!(EndDoc(dc) > 0, "인쇄를 마칠 수 없습니다.");
        job.started = false;
        Ok(format!("{}쪽을 인쇄 대기열에 보냈습니다.", last - first + 1))
    }
}
