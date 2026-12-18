use arbor_native::library::Library;
use eframe::egui::ViewportInfo;
use serde::{Deserialize, Serialize};

pub const MIN_SIZE: [f32; 2] = [920., 560.];

#[cfg(target_os = "macos")]
pub fn route_quit_to_window() {
    use objc2::{MainThreadMarker, sel};
    use objc2_app_kit::NSApplication;

    // Each editor process owns one window. winit's default terminate: bypasses
    // its CloseRequested event and the editor's save/discard dialog.
    let app = NSApplication::sharedApplication(MainThreadMarker::new().expect("main event loop"));
    let Some(menu) = app.mainMenu().and_then(|m| m.itemAtIndex(0)).and_then(|i| i.submenu()) else {
        return;
    };
    for index in 0..menu.numberOfItems() {
        if let Some(item) = menu.itemAtIndex(index)
            && item.action() == Some(sel!(terminate:))
        {
            // SAFETY: NSWindow's performClose: has the standard single-sender action signature.
            unsafe { item.setAction(Some(sel!(performClose:))) };
        }
    }
}

#[cfg(windows)]
pub fn set_caption_colors(
    window: &impl eframe::wgpu::rwh::HasWindowHandle,
    background: eframe::egui::Color32,
    text: eframe::egui::Color32,
) {
    use eframe::wgpu::rwh::RawWindowHandle;
    use windows_sys::Win32::{
        Graphics::Dwm::{DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DwmSetWindowAttribute},
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW},
        },
    };

    let Ok(handle) = window.window_handle() else { return };
    let RawWindowHandle::Win32(win) = handle.as_raw() else { return };
    let mut contrast = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    // SAFETY: the output buffer is a writable HIGHCONTRASTW of the requested size.
    let ok =
        unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, contrast.cbSize, (&raw mut contrast).cast(), 0) };
    if ok != 0 && contrast.dwFlags & HCF_HIGHCONTRASTON != 0 {
        return;
    }

    // Windows 11 can keep the system backdrop even after the caption buttons change theme.
    for (attr, color) in [(DWMWA_CAPTION_COLOR, background), (DWMWA_TEXT_COLOR, text)] {
        let colorref = u32::from_le_bytes([color.r(), color.g(), color.b(), 0]);
        // SAFETY: the borrowed HWND is live and both attributes take a COLORREF by pointer.
        // Older Windows versions ignore unsupported attributes and retain the viewport theme.
        unsafe {
            DwmSetWindowAttribute(
                win.hwnd.get() as _,
                attr as u32,
                (&raw const colorref).cast(),
                size_of::<u32>() as u32,
            );
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct WindowState {
    pub size: [f32; 2],
    pub maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        // Let Windows fit the first window to the work area, including the
        // current monitor's taskbar and DPI. Keep a separate restore size.
        Self { size: [1280., 740.], maximized: true }
    }
}

fn usable(size: [f32; 2]) -> bool {
    size.into_iter().zip(MIN_SIZE).all(|(v, min)| (min..=8192.).contains(&v))
}

impl WindowState {
    pub fn load(lib: &Library) -> Self {
        lib.pref("window")
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .filter(|state| usable(state.size))
            .unwrap_or_default()
    }

    pub fn observe(&mut self, viewport: &ViewportInfo) {
        if viewport.minimized == Some(true) || viewport.fullscreen == Some(true) {
            return;
        }
        if let Some(maximized) = viewport.maximized {
            self.maximized = maximized;
        }
        if !self.maximized
            && let Some(rect) = viewport.inner_rect
        {
            let size = [rect.width(), rect.height()];
            if usable(size) {
                self.size = size;
            }
        }
    }

    pub fn save(&self, lib: &Library) {
        if let Ok(value) = serde_json::to_string(self) {
            let _ = lib.set_pref("window", &value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Pos2, Rect, vec2};

    #[test]
    fn remember_restored_size_across_maximize_and_minimize() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let lib = Library::open(dir.path().to_owned())?;
        let mut state = WindowState::load(&lib);
        assert!(state.maximized);
        let mut view = ViewportInfo {
            maximized: Some(false),
            inner_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1180., 680.))),
            ..Default::default()
        };
        state.observe(&view);
        state.save(&lib);
        assert!(!WindowState::load(&lib).maximized);
        view.maximized = Some(true);
        view.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1536., 788.)));
        state.observe(&view);
        view.minimized = Some(true);
        view.maximized = Some(false);
        state.observe(&view);
        state.save(&lib);
        let saved = WindowState::load(&lib);
        assert!(saved.maximized);
        assert_eq!(saved.size, [1180., 680.]);
        lib.set_pref("window", r#"{"size":[0,0],"maximized":false}"#)?;
        assert_eq!(WindowState::load(&lib).size, WindowState::default().size);
        Ok(())
    }
}
