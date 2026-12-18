use super::*;
use arbor_native::{boxes, model::Style, render::Engine};
use serde_json::{Value, json};
use std::{io::Write, path::Path};
impl Editor {
    pub(super) fn start(
        &mut self,
        title: &str,
        job: impl FnOnce() -> Result<Finished> + Send + 'static,
    ) -> Result<()> {
        ensure!(self.task.is_none(), "다른 파일 작업이 진행 중입니다.");
        let (tx, receiver) = mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::Builder::new().name("arbor-files".into()).stack_size(16 * 1024 * 1024).spawn(
            move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job))
                    .unwrap_or_else(|_| Err(anyhow::anyhow!("파일 처리 중 오류가 발생했습니다.")));
                let _ = tx.send(result);
                ctx.request_repaint();
            },
        )?;
        self.task = Some(Task { title: title.into(), receiver });
        Ok(())
    }
    pub(super) fn poll_task(&mut self) {
        let Some(job) = &self.task else {
            return;
        };
        match job.receiver.try_recv() {
            Ok(result) => {
                self.task = None;
                match result {
                    #[cfg(target_os = "macos")]
                    Ok(Finished::Print(pdf, title)) => self.act(|s| {
                        s.notify(crate::printing::print(&pdf, &title)?);
                        Ok(())
                    }),
                    Ok(Finished::Open(doc, ids, errors)) => {
                        if self.modal == Dialog::Library && self.library.tab == 2 {
                            self.library.filter.clear();
                            for id in ids {
                                if !self.library.checked.contains(&id) {
                                    self.library.checked.push(id);
                                }
                            }
                            self.act(Self::refresh_library);
                        } else {
                            self.activate(*doc, true);
                            self.recovery_notice();
                            if ids.len() > 1 {
                                self.act(Self::open_library);
                                self.library.checked = ids;
                                self.library.tab = 2;
                            }
                        }
                        if !errors.is_empty() {
                            self.problem(format!("다음 파일을 열지 못했습니다.\n\n{}", errors.join("\n")));
                        }
                    }
                    Ok(Finished::Batch(rows)) => self.act(|s| s.batch_done(rows)),
                    Ok(Finished::UndoBatch(reload, n)) => self.act(|s| {
                        s.library.undo_group = None;
                        s.library.last_changed = 0;
                        if reload {
                            s.activate(s.lib.load(&s.doc.id)?, false);
                        }
                        s.refresh_library()?;
                        s.show(Dialog::Library);
                        s.notify(format!("{n}개 문서를 일괄 편집 전으로 되돌렸습니다."));
                        Ok(())
                    }),
                    Ok(Finished::Written(msg, link)) => {
                        if let Some(b) = link {
                            self.doc.binding = Some(b);
                            self.doc.file_issue = None;
                            self.title();
                        }
                        self.notify(msg);
                        if self.exit_after_write {
                            self.exit_after_write = false;
                            if self.file_changed() {
                                self.show(Dialog::Close);
                            } else {
                                self.quit();
                            }
                        }
                    }
                    Ok(Finished::Bundle(n, path)) => {
                        self.notify(format!("{n}개 파일을 묶어 저장했습니다. {}", path.display()))
                    }
                    Err(e) => {
                        self.exit_after_write = false;
                        self.problem(format!("{e:#}"));
                    }
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.task = None;
                self.exit_after_write = false;
                self.problem("파일 처리 작업이 중단되었습니다.");
            }
            Err(mpsc::TryRecvError::Empty) => self.ctx.request_repaint_after(Duration::from_millis(140)),
        }
    }
    pub(super) fn new_window(&mut self) -> Result<()> {
        let mut command = std::process::Command::new(std::env::current_exe()?);
        command.arg("--new-window");
        if let Some(qa) = &self.qa {
            command.arg("--qa").arg(&qa.folder).arg("child-window");
        }
        command.spawn().context("새 창을 열 수 없습니다.")?;
        Ok(())
    }
    pub(super) fn new_prompt(&mut self) {
        self.new_title = "제목 없는 문서".into();
        self.show(Dialog::New);
    }
    pub(super) fn new_doc(&mut self, demo: bool) -> Result<()> {
        self.flush()?;
        let title = self.new_title.trim();
        let doc = self.lib.create(if title.is_empty() { "제목 없는 문서" } else { title }, demo)?;
        self.activate(doc, true);
        Ok(())
    }
    pub(super) fn pick_files(&mut self) -> Result<()> {
        // macOS filters on the final extension. The importer verifies the ARBOR payload.
        let pdf_ext = if cfg!(target_os = "macos") { "pdf" } else { "arbor.pdf" };
        let files = rfd::FileDialog::new()
            .set_title("ARBOR 파일 열기")
            .add_filter("ARBOR 문서", &["arbor", pdf_ext])
            .pick_files();
        if let Some(paths) = files {
            self.import(paths)?;
        }
        Ok(())
    }
    pub(super) fn import(&mut self, paths: Vec<PathBuf>) -> Result<()> {
        self.flush()?;
        ensure!((1..=100).contains(&paths.len()), "한 번에 1~100개 문서를 여세요.");
        let lib = self.lib.clone();
        self.start("문서와 원본 자산을 확인하는 중", move || {
            let mut first = None;
            let mut ids = vec![];
            let mut errors = vec![];
            for path in paths {
                match lib.open_file(&path) {
                    Ok(d) => {
                        if ids.contains(&d.id) {
                            continue;
                        }
                        ids.push(d.id.clone());
                        if first.is_none() {
                            first = Some(Box::new(d));
                        }
                    }
                    Err(e) => errors
                        .push(format!("{} · {e:#}", path.file_name().unwrap_or_default().to_string_lossy())),
                }
            }
            let doc = first.with_context(|| format!("파일을 열 수 없습니다.\n\n{}", errors.join("\n")))?;
            Ok(Finished::Open(doc, ids, errors))
        })
    }
    pub(super) fn save_current(&mut self) -> Result<()> {
        self.output(Output::Save)
    }
    pub(super) fn output(&mut self, mode: Output) -> Result<()> {
        let fmt = match mode {
            Output::Save if self.doc.binding.as_ref().is_some_and(|b| b.pdf) => Format::Hybrid,
            Output::Print => Format::Print,
            Output::Pdf => Format::PlainPdf,
            _ => Format::Arbor,
        };
        self.flush()?;
        if fmt != Format::Arbor {
            self.doc.project.validate_output()?;
        }
        let (path, expected) = if fmt == Format::Print {
            (PathBuf::new(), None)
        } else if mode == Output::Save
            && let Some(b) = &self.doc.binding
        {
            (b.path.clone(), Some(b.digest.clone()))
        } else {
            let stem = archive::filename(
                self.doc.project.title(),
                if mode == Output::Copy { " (사본).ARBOR" } else { fmt.suffix() },
            );
            let ext = if fmt == Format::Arbor { "arbor" } else { "pdf" };
            let Some(path) = rfd::FileDialog::new()
                .set_title(match mode {
                    Output::Copy => "사본 저장",
                    Output::SaveAs => "다른 이름으로 저장",
                    _ => fmt.name(),
                })
                .add_filter(fmt.name(), &[ext])
                .set_file_name(stem)
                .save_file()
            else {
                self.exit_after_write = false;
                return Ok(());
            };
            let lower = path.to_string_lossy().to_ascii_lowercase();
            ensure!(
                match fmt {
                    Format::Hybrid => lower.ends_with(".arbor") || lower.ends_with(".arbor.pdf"),
                    Format::PlainPdf => lower.ends_with(".pdf") && !lower.ends_with(".arbor.pdf"),
                    _ => lower.ends_with(".arbor"),
                },
                "{} 확장자로 저장하세요.",
                fmt.suffix()
            );
            let expected = self
                .doc
                .binding
                .as_ref()
                .filter(|b| arbor_native::library::same_path(&b.path, &path))
                .map(|b| b.digest.clone());
            (path, expected)
        };
        let closing = self.modal == Dialog::Close;
        self.write_output(mode, fmt, path, expected)?;
        self.exit_after_write = closing;
        Ok(())
    }
    /// The save dialog (or an existing file binding) has resolved a path.
    /// The caller has flushed the current model to the document library.
    pub(super) fn write_output(
        &mut self,
        mode: Output,
        fmt: Format,
        path: PathBuf,
        expected: Option<String>,
    ) -> Result<()> {
        if mode == Output::Copy
            && let Some(b) = &self.doc.binding
        {
            ensure!(
                !arbor_native::library::same_path(&b.path, &path),
                "사본은 현재 파일과 다른 이름이나 위치를 선택하세요."
            );
        }
        self.close_dialog();
        let lib = self.lib.clone();
        let doc = self.doc.clone();
        let cached = self
            .worker
            .book
            .clone()
            .filter(|_| self.worker.ready == self.epoch && self.worker.problem.is_none());
        self.start(
            if fmt == Format::Print {
                "인쇄 준비 중"
            } else {
                "파일을 저장하고 확인하는 중"
            },
            move || {
                let revision = doc.project.revision;
                if fmt == Format::Arbor {
                    lib.snapshot(&doc.id, revision)?.publish_zip(&path, expected.as_deref())?;
                } else {
                    let book = match cached {
                        Some(b) => b,
                        None => Arc::new(Engine::default().compose(&doc.project, &doc.assets)?),
                    };
                    #[cfg(not(target_os = "macos"))]
                    if fmt == Format::Print {
                        book.check(&doc.project)?;
                        let message = crate::printing::print(&book, doc.project.title())?;
                        return Ok(Finished::Written(message, None));
                    }
                    let pdf = book.pdf(&doc.project)?;
                    #[cfg(target_os = "macos")]
                    if fmt == Format::Print {
                        return Ok(Finished::Print(pdf, doc.project.title().to_owned()));
                    }
                    if fmt == Format::PlainPdf {
                        archive::atomic(&path, None, |f| {
                            f.write_all(&pdf)?;
                            Ok(())
                        })?;
                    } else {
                        lib.snapshot(&doc.id, revision)?.publish_container(
                            &pdf,
                            &path,
                            expected.as_deref(),
                        )?;
                    }
                }
                let binding = if matches!(mode, Output::Copy | Output::Pdf) {
                    None
                } else {
                    Some(lib.bind(&doc.id, revision, &path, fmt == Format::Hybrid)?)
                };
                Ok(Finished::Written(
                    format!(
                        "{}  ·  {}",
                        match mode {
                            Output::Copy => "사본을 저장했습니다",
                            Output::Pdf => "PDF를 내보냈습니다",
                            _ => "파일에 저장했습니다",
                        },
                        path.file_name().unwrap_or_default().to_string_lossy()
                    ),
                    binding,
                ))
            },
        )
    }
    pub(super) fn bundle(&mut self, fmt: Format) -> Result<()> {
        self.flush()?;
        let targets = self.batch_targets()?;
        let Some(path) = rfd::FileDialog::new()
            .add_filter("ZIP 묶음", &["zip"])
            .set_file_name("ARBOR 편집본.zip")
            .save_file()
        else {
            return Ok(());
        };
        ensure!(path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")), ".zip 확장자를 입력하세요.");
        let lib = self.lib.clone();
        self.start("선택한 문서를 묶는 중", move || {
            let mut seen = std::collections::HashSet::new();
            archive::atomic(&path, None, |f| {
                let mut bundle = zip::ZipWriter::new(f);
                let mut engine = Engine::default();
                for target in &targets {
                    let doc = lib.load(&target.id)?;
                    ensure!(
                        doc.project.revision == target.revision,
                        "문서가 변경되었습니다. 목록을 새로 고쳐 주세요."
                    );
                    let title = doc.project.title();
                    let mut name = archive::filename(title, fmt.suffix());
                    let mut i = 2;
                    while !seen.insert(name.to_lowercase()) {
                        name = archive::filename(
                            &format!("{} ({i})", title.chars().take(98).collect::<String>()),
                            fmt.suffix(),
                        );
                        i += 1;
                    }
                    let tmp = tempfile::NamedTempFile::new_in(lib.root.join("tmp"))?;
                    if fmt == Format::Arbor {
                        lib.snapshot(&target.id, target.revision)?.publish_zip(tmp.path(), None)?;
                    } else {
                        let pdf = engine
                            .compose(&doc.project, &doc.assets)?
                            .pdf(&doc.project)
                            .with_context(|| title.to_owned())?;
                        if fmt == Format::Hybrid {
                            lib.snapshot(&target.id, target.revision)?.publish_container(
                                &pdf,
                                tmp.path(),
                                None,
                            )?;
                        } else {
                            std::fs::write(tmp.path(), pdf)?;
                        }
                    }
                    bundle.start_file(
                        name,
                        zip::write::SimpleFileOptions::default()
                            .compression_method(zip::CompressionMethod::Stored)
                            .large_file(true),
                    )?;
                    std::io::copy(&mut std::fs::File::open(tmp.path())?, &mut bundle)?;
                }
                bundle.finish()?;
                Ok(())
            })?;
            Ok(Finished::Bundle(targets.len(), path))
        })
    }
    pub(super) fn structure(&mut self, action: &str, position: Option<usize>) {
        self.act(|s| {
            let mut next = s.doc.project.clone();
            let id = s.question().map(|q| q.id.clone());
            let selected = Structure::new(action, id, position).execute(&mut next)?;
            s.update("", true, |p| *p = next);
            s.only_unreviewed = false;
            s.question_filter.clear();
            s.sidebar_tab = 0;
            s.select(selected, true, action == "add");
            s.scroll_list = true;
            if action == "delete" {
                s.notify(format!("문항을 삭제했습니다. {CMD}+Z로 되돌릴 수 있습니다."));
            }
            Ok(())
        });
    }
    pub(super) fn style(&self) -> Style {
        let base = &self.doc.project.settings.style;
        self.question().and_then(|r| base.with(&r.info.style).ok()).unwrap_or_else(|| base.clone())
    }
    pub(super) fn set_style(&mut self, k: &str, val: Value) {
        let index = self.selected;
        self.act(|s| {
            let mut map = serde_json::Map::new();
            map.insert(k.to_owned(), val.clone());
            let style = s.style().with(&map)?;
            s.update(if k == "color" { "text-color" } else { "" }, true, |p| {
                if let Some(i) = index {
                    p.regions[i].info.style.insert(k.into(), val);
                } else {
                    p.settings.style = style;
                    if k == "size" {
                        p.settings.native_size = false;
                    }
                }
            });
            Ok(())
        });
    }
    pub(super) fn toggle_style(&mut self, k: &str) {
        if self.selected.is_some() && self.cursor.as_ref().is_some_and(|r| !r.is_empty()) {
            let (start, end) = match k {
                "bold" => ("**", "**"),
                "italic" => ("*", "*"),
                "underline" => ("<u>", "</u>"),
                _ => return,
            };
            self.act(|s| {
                let span = s.cursor.clone().unwrap();
                let val = boxes::slice(&s.question().unwrap().text, span.clone()).to_owned();
                let result =
                    if val.starts_with(start) && val.ends_with(end) && val.len() >= start.len() + end.len() {
                        val[start.len()..val.len() - end.len()].to_owned()
                    } else {
                        format!("{start}{val}{end}")
                    };
                s.replace_span(span, &result, true)
            });
        } else {
            let new = !json!(self.style())[k].as_bool().unwrap_or(false);
            self.set_style(k, json!(new));
        }
    }
    pub(super) fn span(&self) -> Result<Range<usize>> {
        let text = &self.question().context("문항을 먼저 선택하세요.")?.text;
        let n = text.chars().count();
        Ok(self.cursor.clone().filter(|r| r.end <= n).unwrap_or(n..n))
    }
    pub(super) fn body_id(&self) -> Id {
        Id::unique((
            "question-text",
            &self.doc.id,
            self.question().map(|r| &r.id),
            self.inline,
            self.code_view,
        ))
    }
    pub(super) fn set_cursor(&mut self, span: Range<usize>) {
        let id = self.body_id();
        let visible = self
            .question()
            .map(|q| super::rich::view_range(&q.text, span.clone(), self.code_view))
            .unwrap_or_else(|| span.clone());
        let mut state = TextEdit::load_state(&self.ctx, id).unwrap_or_default();
        state.clear_undoer();
        state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(visible.start),
            egui::text::CCursor::new(visible.end),
        )));
        state.store(&self.ctx, id);
        self.cursor = Some(span);
        self.focus_body = true;
        self.inspector = true;
    }
    pub(super) fn replace_span(&mut self, span: Range<usize>, insert: &str, select: bool) -> Result<()> {
        let i = self.selected.context("문항을 먼저 선택하세요.")?;
        let mut t = self.doc.project.regions[i].text.clone();
        ensure!(
            span.start <= span.end && span.end <= t.chars().count(),
            "텍스트 선택 범위를 다시 확인하세요."
        );
        t.replace_range(boxes::byte(&t, span.start)..boxes::byte(&t, span.end), insert);
        ensure!(t.chars().count() <= arbor_native::model::MAX_TEXT, "문항당 10만 자까지 입력할 수 있습니다.");
        self.update("", true, |p| p.regions[i].set_text(t));
        let end = span.start + insert.chars().count();
        self.set_cursor(if select { span.start..end } else { end..end });
        Ok(())
    }
    pub(super) fn box_edit(&mut self, id: Option<&str>, dismiss: bool) -> Result<()> {
        let i = self.selected.context("문항을 선택하세요.")?;
        let q = &self.doc.project.regions[i];
        let s = self.span()?;
        ensure!(dismiss || !s.is_empty(), "본문에서 박스로 묶을 문장을 드래그해 선택하세요.");
        let mut info = q.box_structure.clone().unwrap_or_else(|| boxes::BoxStructure::new(&q.text));
        info.change(id, (!dismiss).then_some(s))?;
        self.update("", true, |p| {
            p.regions[i].box_structure = Some(info);
            p.regions[i].info.reviewed = false;
        });
        self.cursor = None;
        Ok(())
    }
    pub(super) fn pick_picture(&mut self, span: Option<Range<usize>>) -> Result<()> {
        ensure!(self.selected.is_some(), "그림을 넣을 문항을 선택하세요.");
        if let Some(file) =
            rfd::FileDialog::new().add_filter("그림", &["png", "jpg", "jpeg", "webp", "svg"]).pick_file()
        {
            self.place_image(&file, span)?;
        }
        Ok(())
    }
    pub(super) fn place_image(&mut self, path: &Path, span: Option<Range<usize>>) -> Result<()> {
        ensure!(std::fs::metadata(path)?.len() <= 15 * archive::MIB, "그림은 15 MiB 이하로 선택하세요.");
        let bytes = std::fs::read(path)?;
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("svg")) {
            self.insert_media(media::prepared_svg(bytes)?, span)
        } else {
            self.insert_image(media::image(&bytes)?, span)
        }
    }
    pub(super) fn paste_image(&mut self, pic: Arc<ColorImage>) -> Result<()> {
        let data: Vec<_> = pic.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
        let img = image::RgbaImage::from_raw(pic.width() as u32, pic.height() as u32, data)
            .context("클립보드 그림 형식을 읽을 수 없습니다.")?;
        self.insert_image(image::DynamicImage::ImageRgba8(img), None)
    }
    pub(super) fn insert_image(
        &mut self,
        img: image::DynamicImage,
        replace: Option<Range<usize>>,
    ) -> Result<()> {
        self.insert_media(media::prepared(img)?, replace)
    }
    fn insert_media(&mut self, (name, data): (String, Vec<u8>), replace: Option<Range<usize>>) -> Result<()> {
        let span = replace.clone().unwrap_or(self.span()?);
        self.lib.add_media(&self.doc.id, &name, &data)?;
        self.doc.assets.insert(name.clone(), data);
        let text = format!("![그림]({name})");
        self.replace_span(span, &if replace.is_some() { text } else { format!("\n\n{text}\n\n") }, false)
    }
    pub(super) fn open_equation(&mut self, index: Option<usize>) {
        if self.selected.is_none() {
            self.notify("수식을 넣을 문항을 선택하세요.");
            return;
        }
        let raw = &self.question().unwrap().text;
        let span = self.span().unwrap_or_default();
        let at = boxes::byte(raw, span.start);
        let all = boxes::equations(raw);
        let hit = match index {
            Some(i) => all.get(i),
            None => all.iter().find(|m| m.bytes.contains(&at) && boxes::byte(raw, span.end) <= m.bytes.end),
        };
        let eq = if let Some(m) = hit {
            Equation {
                expr: raw[m.inner.clone()].to_owned(),
                block: m.block,
                was_block: m.block,
                replacing: true,
                span: raw[..m.bytes.start].chars().count()..raw[..m.bytes.end].chars().count(),
                ..Default::default()
            }
        } else {
            Equation {
                expr: boxes::slice(raw, span.clone()).trim_matches('$').to_owned(),
                span,
                ..Default::default()
            }
        };
        self.eq = eq;
        self.show(Dialog::Equation);
    }
    pub(super) fn open_source(&mut self) -> Result<()> {
        let q = self.question().context("대조할 문항을 선택하세요.")?;
        let mut comparison = Comparison { zoom: 100, ..Default::default() };
        if q.has_source() {
            match self.doc.assets.source(&self.doc.project, q) {
                Ok(img) => {
                    let rgba = img.thumbnail(1800, 2400).into_rgba8();
                    let image = ColorImage::from_rgba_unmultiplied(
                        [rgba.width() as usize, rgba.height() as usize],
                        rgba.as_raw(),
                    );
                    comparison.source =
                        Some(self.ctx.load_texture("source-crop", image, TextureOptions::LINEAR));
                }
                Err(e) => {
                    comparison.problem = Some(format!("{e:#}"));
                }
            }
        }
        self.comparison = comparison;
        self.inline = true;
        self.focus_body = true;
        if let Some(range) = self.cursor.clone() {
            self.set_cursor(range);
        }
        self.show(Dialog::Source);
        Ok(())
    }
    pub(super) fn apply_preset(&mut self, id: &str, design: Option<Preset>) -> Result<()> {
        let mut next = self.doc.project.clone();
        templates::apply(&mut next, id, design)?;
        self.update("", true, |p| *p = next);
        self.close_dialog();
        self.jump(0);
        Ok(())
    }
}
