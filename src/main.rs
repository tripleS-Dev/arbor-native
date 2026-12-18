#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
mod graphics;
mod icon;
mod printing;
mod ui;
mod window;

use anyhow::{Context, Result};
use arbor_native::library::Library;
use eframe::egui;
use std::path::{Path, PathBuf};
fn main() {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    let new_window = first.as_deref() == Some(std::ffi::OsStr::new("--new-window"));
    let mode = if new_window { args.next() } else { first.clone() };
    let qa = if mode.as_deref() == Some(std::ffi::OsStr::new("--qa")) {
        let Some(folder) = args.next().map(PathBuf::from) else {
            return;
        };
        let scene = args.next().unwrap_or_else(|| "editor".into()).to_string_lossy().to_string();
        if !scene.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return;
        }
        let _ = std::fs::create_dir_all(&folder);
        let dir = folder.clone();
        std::panic::set_hook(Box::new(move |e| {
            let _ = std::fs::write(dir.join("gui.log"), e.to_string());
        }));
        Some(ui::Qa {
            folder,
            scene,
            frames: 0,
            requested: false,
            started: std::time::Instant::now(),
            stage: 0,
            stamp: 0,
        })
    } else {
        None
    };
    let log = qa.as_ref().map(|q| q.folder.join("gui.log"));
    let dimension = |v: Option<std::ffi::OsString>, d: f32| {
        v.and_then(|s| s.to_str()?.parse::<f32>().ok())
            .filter(|v| v.is_finite() && (500.0..=8192.).contains(v))
            .unwrap_or(d)
    };
    let qa_size = [dimension(args.next(), 1480.), dimension(args.next(), 940.)];
    if let Err(e) = run(qa, mode.as_deref().map(Path::new), new_window, qa_size) {
        if let Some(log) = log {
            let _ = std::fs::write(log, format!("{e:#}"));
        } else {
            rfd::MessageDialog::new()
                .set_title("ARBOR를 열 수 없습니다")
                .set_level(rfd::MessageLevel::Error)
                .set_description(format!("{e:#}"))
                .show();
        }
    }
}
fn run(qa: Option<ui::Qa>, file: Option<&Path>, new_window: bool, qa_size: [f32; 2]) -> Result<()> {
    let lib = if let Some(q) = &qa { Library::open(q.folder.join("ui-library")) } else { Library::local() }
        .context("문서함을 열 수 없습니다")?;
    let mut initial_error = None;
    let doc = if new_window {
        lib.create("제목 없는 문서", false).context("새 문서를 만들 수 없습니다")?
    } else if let Some(file) = file.filter(|_| qa.is_none()) {
        lib.open_file(file).or_else(|e| {
            initial_error = Some(format!("{e:#}"));
            lib.startup().context("기본 문서를 열 수 없습니다")
        })?
    } else {
        lib.startup().context("시작 문서를 열 수 없습니다")?
    };
    let icon = egui::IconData { rgba: icon::mark(128), width: 128, height: 128 };
    let placement = if qa.is_some() {
        window::WindowState { size: qa_size, maximized: false }
    } else {
        window::WindowState::load(&lib)
    };
    let mut view = egui::ViewportBuilder::default()
        .with_inner_size(placement.size)
        .with_min_inner_size(window::MIN_SIZE)
        .with_maximized(placement.maximized)
        .with_icon(icon)
        .with_drag_and_drop(true);
    if qa.is_some() {
        view = view.with_position([-4800., 40.]).with_active(false);
    }
    let options = eframe::NativeOptions {
        viewport: view,
        renderer: eframe::Renderer::Wgpu,
        #[cfg(windows)]
        wgpu_options: {
            let software_only =
                std::env::var_os("ARBOR_SOFTWARE_RENDERING").as_deref() == Some(std::ffi::OsStr::new("1"));
            let setup = graphics::setup(software_only).context("Windows 그래픽 초기화 실패")?;
            eframe::WgpuConfiguration { wgpu_setup: setup.into(), ..Default::default() }
        },
        ..Default::default()
    };
    eframe::run_native(
        "ARBOR",
        options,
        Box::new(move |cc| {
            if let (Some(q), Some(state)) = (&qa, &cc.wgpu_render_state) {
                let info = state.adapter.get_info();
                std::fs::write(
                    q.folder.join("renderer.txt"),
                    format!("{:?} {:?} {}", info.backend, info.device_type, info.name),
                )?;
            }
            #[cfg(target_os = "macos")]
            window::route_quit_to_window();
            let mut app = ui::Editor::new(&cc.egui_ctx, lib, doc, qa, placement);
            if let Some(e) = initial_error {
                app.problem(e);
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!(e.to_string()))
    .context("편집기 창을 실행할 수 없습니다")
}
