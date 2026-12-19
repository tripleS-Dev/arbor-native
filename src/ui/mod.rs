mod actions;
mod backdrop;
mod bars;
mod canvas;
mod dialogs;
mod field;
mod glyph;
mod inspector;
mod live;
mod navigator;
mod picker;
mod qa;
mod questions;
mod rich;
mod theme;
mod worker;

use anyhow::{Context as _, Result, bail, ensure};
use arbor_native::{
    archive,
    edit::Structure,
    library::{BatchRow, Binding, Library, OpenDocument, RevisionConflict, Summary},
    media,
    model::{Preset, Project, Region},
    templates,
};
use eframe::egui::{self, *};
use glyph as ph;
use std::{
    ops::Range,
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use theme::*;

#[derive(Default, Clone, Copy, PartialEq)]
enum Zoom {
    #[default]
    Auto,
    Page,
    Width,
    Percent(u16),
}
#[derive(Default, Clone, Copy, PartialEq)]
enum Dialog {
    #[default]
    None,
    New,
    Delete,
    Checklist,
    Library,
    Templates,
    Manage,
    Designer,
    History,
    Mcp,
    Search,
    Equation,
    Figure,
    Source,
    Close,
    Conflict,
    Help,
    Problems,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Output {
    Save,
    SaveAs,
    Copy,
    Pdf,
    Print,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Format {
    Arbor,
    PlainPdf,
    Hybrid,
    Print,
}
impl Format {
    fn suffix(self) -> &'static str {
        match self {
            Self::PlainPdf | Self::Print => ".pdf",
            Self::Hybrid => ".arbor.pdf",
            Self::Arbor => ".ARBOR",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Arbor => "ARBOR 작업 파일",
            Self::PlainPdf => "PDF 문서",
            Self::Hybrid => "PDF형 ARBOR",
            Self::Print => "인쇄",
        }
    }
}
#[derive(Default)]
struct Query {
    find: String,
    replace: String,
    current: usize,
    case: bool,
}
#[derive(Default)]
struct LibraryUi {
    docs: Vec<Summary>,
    checked: Vec<String>,
    tab: usize,
    filter: String,
    pattern: String,
    preset: String,
    font: String,
    size: String,
    format: String,
    last_changed: usize,
    undo_group: Option<String>,
    titles: std::collections::HashMap<String, String>,
}
#[derive(Default)]
struct HistoryUi {
    events: Vec<serde_json::Value>,
    event: serde_json::Value,
    selected: String,
    more: bool,
    filter: String,
    revision: u64,
}
#[derive(Default)]
struct Designer {
    preset: Preset,
    previous: Option<Preset>,
    worker: Option<worker::Worker>,
    sent: Option<(Preset, u64)>,
    epoch: u64,
}
#[derive(Default)]
struct Equation {
    expr: String,
    block: bool,
    was_block: bool,
    replacing: bool,
    span: Range<usize>,
    sample: Option<TextureHandle>,
    issue: String,
    stale: bool,
}
#[derive(Default)]
struct Comparison {
    source: Option<TextureHandle>,
    zoom: u16,
    problem: Option<String>,
    start: Option<Pos2>,
    crop: Option<[f32; 4]>,
}
struct Change {
    project: Project,
    selected: Option<usize>,
}
struct Notice {
    msg: String,
    error: bool,
    until: Instant,
}
enum Finished {
    #[cfg(target_os = "macos")]
    Print(Vec<u8>, String),
    Open(Box<OpenDocument>, Vec<String>, Vec<String>),
    Batch(Vec<BatchRow>),
    UndoBatch(bool, usize),
    Written(String, Option<Binding>),
    Bundle(usize, PathBuf),
}
struct Task {
    title: String,
    receiver: mpsc::Receiver<Result<Finished>>,
}
pub struct Editor {
    ctx: egui::Context,
    placement: crate::window::WindowState,
    lib: Library,
    doc: OpenDocument,
    worker: worker::Worker,
    epoch: u64,
    edited: Option<Instant>,
    dirty: bool,
    save_error: Option<String>,
    base: Project,
    live: live::Live,
    generation: u64,
    undo: Vec<Change>,
    redo: Vec<Change>,
    group: Option<(String, Instant, String)>,
    task: Option<Task>,
    notice: Option<Notice>,
    error: Option<String>,
    remote_revision: Option<u64>,
    selected: Option<usize>,
    selection: questions::Selection,
    cursor: Option<Range<usize>>,
    focus_body: bool,
    focus_field: Option<String>,
    go_to: Option<usize>,
    go_question: Option<usize>,
    scroll_list: bool,
    page: usize,
    total: usize,
    zoom: Zoom,
    scale: f32,
    canvas_origin: Option<canvas::CanvasOrigin>,
    preview: bool,
    outline: bool,
    inspector: bool,
    sidebar_tab: usize,
    nav_page: Option<usize>,
    nav_offset: f32,
    only_unreviewed: bool,
    only_reviewed: bool,
    question_filter: String,
    dragging: Option<String>,
    inline: bool,
    paper_input: Option<field::Draft>,
    modal: Dialog,
    dialog_first: bool,
    query: Query,
    eq: Equation,
    figure: dialogs::figure::Draft,
    comparison: Comparison,
    thumbs: std::collections::HashMap<String, TextureHandle>,
    gallery: Vec<Preset>,
    hidden: Vec<Preset>,
    designer: Designer,
    history: HistoryUi,
    library: LibraryUi,
    new_title: String,
    math_cache: rich::MathCache,
    dark: bool,
    extra_settings: bool,
    code_view: bool,
    client: usize,
    readonly: bool,
    force_exit: bool,
    exit_after_write: bool,
    qa: Option<Qa>,
    backdrop: backdrop::Backdrop,
    ime: live::Composition,
}
pub struct Qa {
    pub folder: PathBuf,
    pub scene: String,
    pub frames: u32,
    pub requested: bool,
    pub started: Instant,
    pub stage: u8,
    pub stamp: i64,
}
impl Editor {
    pub fn new(
        ctx: &egui::Context,
        lib: Library,
        doc: OpenDocument,
        qa: Option<Qa>,
        placement: crate::window::WindowState,
    ) -> Self {
        let dark = if let Some(q) = &qa {
            q.scene.starts_with("dark")
        } else {
            lib.pref("theme").as_deref() == Some("dark")
        };
        setup(ctx, dark);

        let mut worker = worker::Worker::new(ctx);
        worker.layout(1, &doc.project, doc.assets.clone());
        let _ = lib.mark_opened(&doc.id);
        let base = doc.project.clone();
        let live = live::Live::new(ctx, &lib, &doc);
        let mut app = Self {
            ctx: ctx.clone(),
            placement,
            lib,
            doc,
            new_title: String::new(),
            math_cache: rich::MathCache::default(),
            dark,
            extra_settings: false,
            code_view: false,
            worker,
            epoch: 1,
            edited: None,
            dirty: false,
            save_error: None,
            base,
            live,
            generation: 0,
            undo: vec![],
            redo: vec![],
            group: None,
            task: None,
            notice: None,
            error: None,
            remote_revision: None,
            selected: None,
            selection: Default::default(),
            cursor: None,
            focus_body: false,
            focus_field: None,
            go_to: Some(0),
            go_question: None,
            scroll_list: false,
            page: 0,
            total: 1,
            zoom: Zoom::Auto,
            scale: 1.,
            canvas_origin: None,
            preview: false,
            outline: true,
            inspector: true,
            sidebar_tab: 1,
            nav_page: None,
            nav_offset: 0.,
            only_unreviewed: false,
            only_reviewed: false,
            question_filter: String::new(),
            dragging: None,
            inline: false,
            paper_input: None,
            modal: Dialog::None,
            dialog_first: false,
            query: Query::default(),
            eq: Equation::default(),
            figure: Default::default(),
            comparison: Comparison::default(),
            thumbs: dialogs::design::thumbnails(ctx),
            gallery: vec![],
            hidden: vec![],
            designer: Designer::default(),
            history: HistoryUi::default(),
            library: LibraryUi::default(),
            client: 0,
            readonly: false,
            force_exit: false,
            exit_after_write: false,
            qa,
            backdrop: backdrop::Backdrop::default(),
            ime: live::Composition::default(),
        };
        if app.doc.project.regions.len() == 1 && app.doc.project.regions[0].text.is_empty() {
            app.select(Some(0), false, true);
        }
        app.title();
        app.recovery_notice();
        app
    }
    fn recovery_notice(&mut self) {
        if let Some(issue) = &self.doc.file_issue {
            self.problem(format!("{issue}\n이 PC의 복구본을 열었습니다. 다른 이름으로 저장하세요."));
        } else if self.doc.unsaved() {
            self.notify("파일에 저장하지 않은 작업을 이 PC에서 복구했습니다.");
        }
    }
    fn file_changed(&self) -> bool {
        self.dirty || self.doc.unsaved() || self.paper_input.as_ref().is_some_and(field::Draft::changed)
    }
    fn filename(&self) -> String {
        self.doc
            .binding
            .as_ref()
            .and_then(|b| b.path.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.doc.project.title().to_owned())
    }
    fn title(&self) {
        let mark = if self.file_changed() { "● " } else { "" };
        self.ctx.send_viewport_cmd(ViewportCommand::Title(format!("{mark}{}  —  ARBOR", self.filename())));
    }
    fn question(&self) -> Option<&Region> {
        self.selected.and_then(|i| self.doc.project.regions.get(i))
    }
    fn notify(&mut self, msg: impl Into<String>) {
        self.toast(msg, false);
    }
    fn toast(&mut self, msg: impl Into<String>, error: bool) {
        self.notice = Some(Notice {
            msg: msg.into(),
            error,
            until: Instant::now() + Duration::from_secs(if error { 7 } else { 3 }),
        });
        self.ctx.request_repaint();
    }
    pub fn problem(&mut self, e: impl std::fmt::Display) {
        self.error = Some(e.to_string());
        self.ctx.request_repaint();
    }
    fn act(&mut self, op: impl FnOnce(&mut Self) -> Result<()>) {
        if let Err(e) = op(self) {
            self.problem(format!("{e:#}"));
        }
    }
    fn show(&mut self, d: Dialog) {
        self.modal = d;
        self.dialog_first = true;
        self.ctx.request_repaint();
    }
    fn close_dialog(&mut self) {
        if self.modal == Dialog::Designer {
            self.designer = Designer::default();
        }
        if self.modal == Dialog::Figure {
            self.figure = Default::default();
        }
        if matches!(self.modal, Dialog::Equation | Dialog::Figure) && self.inline && self.question().is_some()
        {
            self.show(Dialog::Source);
            self.focus_body = true;
            return;
        }
        if self.inline {
            self.inline = false;
            self.comparison = Comparison::default();
            if let Some(r) = self.cursor.clone()
                && self.question().is_some()
            {
                self.set_cursor(r);
            }
        }
        self.modal = Dialog::None;
        self.dialog_first = false;
        self.ctx.request_repaint();
    }
    fn select(&mut self, i: Option<usize>, jump: bool, focus: bool) {
        let index = i.filter(|&i| i < self.doc.project.regions.len());
        let navigate = self.modal == Dialog::Source && index.is_some() && index != self.selected;
        if index != self.selected {
            self.group = None;
            self.cursor = None;
            self.inline = false;
            self.code_view = false;
            self.comparison = Comparison::default();
        }
        self.selected = index;
        self.selection = questions::Selection::single(index);
        self.focus_body = focus;
        self.focus_field = None;
        if jump {
            self.go_question = index;
        } else {
            self.scroll_list = true;
        }
        if focus || index.is_some() {
            self.inspector = true;
        }
        if navigate {
            self.act(Self::open_source);
        }
        self.ctx.request_repaint();
    }
    fn jump(&mut self, i: usize) {
        self.go_question = None;
        self.go_to = Some(i.min(self.total.saturating_sub(1)));
        self.page = self.go_to.unwrap();
        self.ctx.request_repaint();
    }
    fn activate(&mut self, d: OpenDocument, reset: bool) {
        if d.id != self.doc.id && self.doc.unsaved() {
            self.notify("이전 문서의 미저장 작업은 ‘복구 문서’에 남아 있습니다.");
        }
        let prev = self.question().map(|r| r.id.clone());
        self.base = d.project.clone();
        self.live.track(&d);
        self.doc = d;
        self.worker.clear();
        self.dirty = false;
        self.edited = None;
        self.save_error = None;
        self.undo.clear();
        self.redo.clear();
        self.group = None;
        self.remote_revision = None;
        self.epoch += 1;
        self.worker.layout(self.epoch, &self.doc.project, self.doc.assets.clone());
        self.paper_input = None;
        self.inline = false;
        self.close_dialog();
        self.query = Query::default();
        self.cursor = None;
        self.error = None;
        self.comparison = Comparison::default();
        self.ime = live::Composition::default();
        self.focus_field = None;
        self.focus_body = false;
        self.code_view = false;
        self.go_question = None;
        self.canvas_origin = None;
        self.dragging = None;
        if reset {
            self.selected = None;
            self.sidebar_tab = 1;
            self.only_unreviewed = false;
            self.only_reviewed = false;
            self.question_filter.clear();
            self.jump(0);
            self.preview = false;
            if self.doc.project.regions.len() == 1 && self.doc.project.regions[0].text.is_empty() {
                self.select(Some(0), false, true);
            }
        } else {
            self.selected = prev.and_then(|id| self.doc.project.question(&id).ok());
        }
        self.selection = questions::Selection::single(self.selected);
        self.title();
        let _ = self.lib.mark_opened(&self.doc.id);
    }
    fn changed(&mut self, layout: bool) {
        self.dirty = true;
        self.title();
        self.generation += 1;
        if self.remote_revision.is_none() {
            self.save_error = None;
        }
        let now = Instant::now();
        self.edited = Some(now);
        if layout {
            self.epoch += 1;
        }
        self.ctx.request_repaint();
    }
    fn checkpoint(&mut self, group: &str) {
        let same = !group.is_empty()
            && self
                .group
                .as_ref()
                .is_some_and(|(id, t, _)| id == group && t.elapsed() < Duration::from_millis(700));
        let continued = self.ime.continue_group(group);
        if !same && !continued {
            self.undo.push(Change { project: self.doc.project.clone(), selected: self.selected });
            if self.undo.len() > 80 {
                self.undo.remove(0);
            }
        }
        if same {
            self.group.as_mut().unwrap().1 = Instant::now();
        } else {
            self.group = (!group.is_empty()).then(|| (group.into(), Instant::now(), arbor_native::uid()));
        }
        self.redo.clear();
    }
    fn update(&mut self, group: &str, layout: bool, f: impl FnOnce(&mut Project)) {
        self.checkpoint(group);
        f(&mut self.doc.project);
        self.changed(layout);
    }
    fn undo(&mut self, redo: bool) {
        let previous = self.question().map(|q| q.id.clone());
        let source = if redo { &mut self.redo } else { &mut self.undo };
        let Some(mut change) = source.pop() else {
            return;
        };
        change.project.revision = self.doc.project.revision;
        let old = Change {
            project: std::mem::replace(&mut self.doc.project, change.project),
            selected: self.selected,
        };
        if redo {
            self.undo.push(old);
        } else {
            self.redo.push(old);
        }
        let changed_source = self.modal == Dialog::Source
            && self.selected == change.selected
            && self.question().map(|q| &q.id) != previous.as_ref();
        self.group = None;
        self.cursor = None;
        self.select(change.selected, true, false);
        if self.modal == Dialog::Source {
            if self.question().is_none() {
                self.close_dialog();
            } else if changed_source {
                self.act(Self::open_source);
            }
        }
        self.changed(true);
        self.title();
    }
    fn tick(&mut self) {
        self.worker.poll(&self.ctx, self.epoch);
        if let Some(b) = &self.worker.book {
            self.total = b.sheets.len().max(1);
            self.page = self.page.min(self.total - 1);
        }
        if self.worker.sent != self.epoch {
            if self.edited.is_none_or(|t| t.elapsed() >= Duration::from_millis(85)) {
                self.worker.layout(self.epoch, &self.doc.project, self.doc.assets.clone());
            } else {
                self.ctx.request_repaint_after(Duration::from_millis(85));
            }
        }
        self.synchronize();
        self.poll_task();
    }
    fn exit(&mut self) {
        if self.force_exit {
            return;
        }
        self.commit_field(false);
        if self.paper_input.is_some() {
            self.ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            return;
        }
        self.ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        if self.task.is_some() {
            self.notify("현재 작업이 끝난 뒤 닫을 수 있습니다.");
            return;
        }
        let pending = self.flush().is_err();
        if self.modal == Dialog::Conflict {
            return;
        }
        if pending || self.file_changed() {
            self.show(Dialog::Close);
        } else {
            self.quit();
        }
    }
    fn quit(&mut self) {
        self.force_exit = true;
        self.ctx.send_viewport_cmd(ViewportCommand::Close);
    }
    fn shortcuts(&mut self) {
        #[cfg(target_os = "macos")]
        if self.ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::W)) {
            self.exit();
            return;
        }
        if self.modal == Dialog::None
            && self.error.is_none()
            && self.ctx.input_mut(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        Event::Key { key: Key::N, pressed: true, repeat: false, modifiers, .. }
                            if modifiers.matches_exact(Modifiers::COMMAND)
                    )
                }) && i.consume_key(Modifiers::COMMAND, Key::N)
            })
        {
            self.act(Self::new_window);
            return;
        }
        // egui installs a text field's arrow filter after two focused
        // passes. An immediate arrow key must still move only the caret,
        // never also move keyboard focus to a neighboring control.
        if let Some(id) = self.ctx.memory(|m| m.focused())
            && self.ctx.input(|i| {
                [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown]
                    .iter()
                    .any(|k| i.key_pressed(*k))
                    && !i.key_pressed(Key::Tab)
            })
            && TextEdit::load_state(&self.ctx, id).is_some()
        {
            self.ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        if self.field_keys() {
            return;
        }
        if Popup::is_any_open(&self.ctx) && self.ctx.input(|i| i.key_pressed(Key::Escape)) {
            return;
        }
        // Both rich editors use the document-level undo stack. A widget's
        // own undo stack may otherwise contain stale projected math tokens.
        if self.modal == Dialog::Source
            && self.task.is_none()
            && self.error.is_none()
            && self.ctx.memory(|m| m.has_focus(self.body_id()))
        {
            let ctx = self.ctx.clone();
            if let Some(img) = ctx.input(|i| {
                i.events
                    .iter()
                    .find_map(|e| if let Event::PasteImage(img) = e { Some(img.clone()) } else { None })
            }) {
                self.act(|s| s.paste_image(img));
            }
            let key = |mods, key| ctx.input_mut(|i| i.consume_key(mods, key));
            let ctrl = Modifiers::COMMAND;
            if key(ctrl | Modifiers::SHIFT, Key::S) {
                self.act(|s| s.output(Output::SaveAs));
            } else if key(ctrl, Key::S) {
                self.act(Self::save_current);
            } else if key(ctrl | Modifiers::SHIFT, Key::Z) || key(ctrl, Key::Y) {
                self.undo(true);
            } else if key(ctrl, Key::Z) {
                self.undo(false);
            } else if key(ctrl, Key::B) {
                self.toggle_style("bold");
            } else if key(ctrl, Key::I) {
                self.toggle_style("italic");
            } else if key(ctrl, Key::U) {
                self.toggle_style("underline");
            } else if key(ctrl, Key::M) {
                self.open_equation(None);
            }
            return;
        }
        if self.modal == Dialog::Library && self.task.is_none() && self.error.is_none() {
            let drops = self
                .ctx
                .input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect::<Vec<_>>());
            if !drops.is_empty() {
                self.act(|s| s.import(drops));
            }
        }
        if self.modal != Dialog::None || self.error.is_some() || self.task.is_some() {
            return;
        }
        self.question_clipboard();
        let ctx = self.ctx.clone();
        let key = |mods, key| ctx.input_mut(|i| i.consume_key(mods, key));
        let ctrl = Modifiers::COMMAND;
        let shift = ctrl | Modifiers::SHIFT;
        if key(shift, Key::S) {
            self.act(|s| s.output(Output::SaveAs));
        } else if key(ctrl, Key::S) {
            self.act(Self::save_current);
        } else if key(ctrl, Key::O) {
            self.act(Self::pick_files);
        } else if key(ctrl, Key::F) || (!cfg!(target_os = "macos") && key(ctrl, Key::H)) {
            self.show(Dialog::Search);
        } else if key(ctrl, Key::P) {
            self.act(|s| s.output(Output::Print));
        } else if key(shift, Key::Z) || key(ctrl, Key::Y) {
            self.undo(true);
        } else if key(ctrl, Key::Z) {
            self.undo(false);
        } else if key(ctrl, Key::B) {
            self.toggle_style("bold");
        } else if key(ctrl, Key::I) {
            self.toggle_style("italic");
        } else if key(ctrl, Key::U) {
            self.toggle_style("underline");
        } else if key(ctrl, Key::Enter) {
            self.structure("add", None);
        } else if key(ctrl, Key::D) && self.selected.is_some() {
            self.structure("duplicate", None);
        } else if key(ctrl, Key::M) {
            self.open_equation(None);
        } else if key(Modifiers::NONE, Key::F11) {
            self.preview = !self.preview;
            self.jump(self.page);
        } else if key(Modifiers::NONE, Key::Escape) {
            if self.preview {
                self.preview = false;
                self.jump(self.page);
            } else if self.inline {
                self.inline = false;
            } else if self.selected.is_some() {
                self.select(None, false, false);
            }
        }
        if !ctx.egui_wants_keyboard_input() {
            if key(Modifiers::NONE, Key::PageDown) {
                self.jump(self.page + 1);
            }
            if key(Modifiers::NONE, Key::PageUp) {
                self.jump(self.page.saturating_sub(1));
            }
        }
        let drops: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !drops.is_empty() {
            let is_pic = |f: &PathBuf| {
                f.extension().and_then(|s| s.to_str()).is_some_and(|s| {
                    matches!(s.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp" | "svg")
                })
            };
            if drops.len() == 1 && is_pic(&drops[0]) {
                self.act(|s| s.place_image(&drops[0], None));
            } else {
                self.act(|s| s.import(drops));
            }
        }
        if self.question().is_some()
            && let Some(img) = ctx.input(|i| {
                i.events
                    .iter()
                    .find_map(|e| if let Event::PasteImage(img) = e { Some(img.clone()) } else { None })
            })
        {
            self.act(|s| s.paste_image(img));
        }
    }
    fn status_popup(&mut self) {
        if self.notice.as_ref().is_some_and(|n| n.until <= Instant::now()) {
            self.notice = None;
        }
        if let Some(n) = &self.notice {
            self.ctx.request_repaint_after(n.until.saturating_duration_since(Instant::now()));
            Area::new(Id::unique("toast"))
                .order(Order::Foreground)
                .interactable(false)
                .anchor(Align2::CENTER_BOTTOM, [0., -52.])
                .show(&self.ctx, |ui| {
                    Frame::new()
                        .fill(if n.error { colors().danger } else { colors().accent })
                        .corner_radius(9)
                        .inner_margin(Margin::symmetric(17, 11))
                        .show(ui, |ui| {
                            ui.set_max_width(510.);
                            ui.label(RichText::new(&n.msg).font(bold(14.)).color(colors().surface));
                        });
                });
        }
    }
}
impl eframe::App for Editor {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        // With 125% Windows scaling, adjacent panels can end on opposite
        // sides of a half-pixel. Match their surface in that gap.
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(qa) = self.qa.as_mut() {
            qa.inject(raw);
        }
        self.ime.input(ctx, &raw.events);
    }
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if self.qa.is_none() {
            ctx.input(|i| self.placement.observe(i.viewport()));
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            self.exit();
        }
        self.tick();
    }
    fn on_exit(&mut self) {
        if self.qa.is_none() {
            self.placement.save(&self.lib);
        }
    }
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.shortcuts();
        let width = ui.available_width();
        #[cfg(windows)]
        let was_dark = self.dark;
        self.bars(ui, width);
        #[cfg(windows)]
        if self.ctx.cumulative_frame_nr() == 0 || self.dark != was_dark {
            crate::window::set_caption_colors(_frame, colors().surface, colors().dark);
        }
        if !self.preview {
            if self.outline && (width >= 1120. || !self.inspector) {
                self.navigator(ui);
            }
            if self.inspector {
                self.inspector_panel(ui, width);
            }
        }
        self.canvas(ui);
        if self.modal_backdrop(ui) {
            self.dialogs();
        }
        self.status_popup();
        if !self.ctx.input(|i| i.pointer.primary_down()) {
            self.dragging = None;
        }
        self.capture();
        if !self.force_exit {
            self.publish();
        }
        self.share_view();
    }
}
