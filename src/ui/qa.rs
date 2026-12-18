//! Off-screen, isolated native window for layout and IPC integration checks.
//! QA is activated only by an explicit --qa command line flag.
use super::*;
mod collaboration;
mod files;
mod interaction;

impl Qa {
    pub(super) fn inject(&mut self, raw: &mut RawInput) {
        if self.scene == "font-export" {
            match self.frames {
                5 | 6 => interaction::pointer(raw, 409., 92., self.frames == 5),
                9 | 10 => interaction::pointer(raw, 1345., 31., self.frames == 9),
                _ => {}
            }
            return;
        }
        if self.scene == "history-restore" {
            match self.frames {
                10 | 11 => interaction::pointer(raw, 772., 219., self.frames == 10),
                17 | 18 => interaction::pointer(raw, 1060., 744., self.frames == 17),
                _ => {}
            }
            return;
        }
        if self.scene == "files" {
            self.inject_files(raw);
            return;
        }
        if self.scene == "live-fields" {
            self.inject_fields(raw);
            return;
        }
        if self.scene.starts_with("axis-title-") {
            match self.frames {
                7 | 8 if self.scene.ends_with("focus") => {
                    interaction::pointer(raw, 668., 200., self.frames == 7)
                }
                17 if self.scene.ends_with("drag") => interaction::pointer(raw, 556., 200., true),
                18 if self.scene.ends_with("drag") => raw.events.push(Event::PointerMoved(pos2(647., 200.))),
                19 if self.scene.ends_with("drag") => raw.events.push(Event::PointerMoved(pos2(783., 200.))),
                20 if self.scene.ends_with("drag") => interaction::pointer(raw, 783., 200., false),
                _ => {}
            }
            return;
        }
        if self.scene == "field-subtitle-drag" {
            match self.frames {
                6 => interaction::pointer(raw, 505., 210., true),
                7 => raw.events.push(Event::PointerMoved(pos2(451., 210.))),
                8 => raw.events.push(Event::PointerMoved(pos2(408., 210.))),
                9 => interaction::pointer(raw, 408., 210., false),
                _ => {}
            }
            return;
        }
        if let Some(state) = self.scene.strip_prefix("field-") {
            let pos = if state.starts_with("subtitle-") { pos2(432., 210.) } else { pos2(402., 252.) };
            match self.frames {
                5 => raw.events.push(Event::PointerMoved(pos)),
                6 | 7 if !state.ends_with("hover") => {
                    interaction::pointer(raw, pos.x, pos.y, self.frames == 6)
                }
                10 if state.ends_with("typing") => raw.events.push(Event::Text("수학 ".into())),
                _ => {}
            }
            return;
        }
        if self.scene == "controls" {
            self.inject_controls(raw);
            return;
        }
        if self.scene == "picker" && matches!(self.frames, 5 | 6) {
            let pos = pos2(569., 88.);
            raw.events.push(Event::PointerMoved(pos));
            raw.events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: self.frames == 5,
                modifiers: Modifiers::NONE,
            });
        }
        if self.scene != "live" {
            return;
        }
        let ime = |s: &str| Event::Ime(ImeEvent::Preedit { text: s.to_owned(), active_range_chars: None });
        let command = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::CTRL | Modifiers::COMMAND,
        };
        let event = match self.stage {
            2 => Event::Text("편집기 입력 · ".into()),
            4 => ime("ㅎ"),
            5 => ime("하"),
            8 => Event::Ime(ImeEvent::Commit("한글 ".into())),
            10 if self.folder.join("undo-request").exists() => command(Key::Z),
            12 if self.folder.join("redo-request").exists() => command(Key::Y),
            _ => return,
        };
        raw.events.push(event);
        self.stage += 1;
    }
}
impl Editor {
    pub(super) fn capture(&mut self) {
        if self.qa.as_ref().is_some_and(|q| q.scene == "controls") {
            self.record_controls();
        }
        let Some(qa) = &mut self.qa else {
            return;
        };
        self.ctx.request_repaint_after(Duration::from_millis(70));
        if qa.requested {
            return;
        }
        if qa.scene == "files" && qa.stage < 25 && qa.started.elapsed() < Duration::from_secs(25) {
            self.qa_files();
            return;
        }
        if qa.scene == "live-fields" && qa.stage < 30 && qa.started.elapsed() < Duration::from_secs(30) {
            self.qa_fields();
            return;
        }
        if qa.scene == "live" && qa.stage < 14 && qa.started.elapsed() < Duration::from_secs(30) {
            self.qa_sync();
            return;
        }
        if qa.frames == 3 && !self.worker.page_drawn(0) && qa.started.elapsed() < Duration::from_secs(4) {
            return;
        }
        if qa.scene.starts_with("axis-title-")
            && qa.frames == 5
            && (self.worker.ready != self.epoch || !self.worker.page_drawn(0))
            && qa.started.elapsed() < Duration::from_secs(5)
        {
            return;
        }
        qa.frames += 1;
        if qa.frames == 4 {
            let scene = qa.scene.clone();
            match scene.as_str() {
                "figure" | "dark-figure" => self.act(|s| {
                    s.select(Some(2), true, true);
                    let span = media::edits::links(&s.question().unwrap().text)[0].chars.clone();
                    s.set_cursor(span);
                    s.open_figure(None)?;
                    s.test_figure_dialog()
                }),
                "question" | "dark-question" => self.select(Some(0), true, true),
                "questions" => {
                    self.sidebar_tab = 0;
                    self.select(Some(0), true, true);
                }
                "new" => self.new_prompt(),
                "accent" => self.open_field(0, "accent".into()),
                "axis-title-focus" | "axis-title-drag" => self.act(|s| {
                    s.apply_preset("prop_axis", None)?;
                    s.update("", true, |p| p.set_title("정적분을 대하는 태도"));
                    Ok(())
                }),
                "inline-title" => {
                    self.inspector = false;
                    self.zoom = Zoom::Percent(110);
                    self.open_field(0, "title".into());
                }
                "review" => self.show(Dialog::Checklist),
                "edit" => {
                    self.select(Some(1), false, true);
                    self.act(Self::open_source);
                }
                "pages" => {
                    self.sidebar_tab = 1;
                }
                "preview" => {
                    self.preview = true;
                    self.zoom = Zoom::Page;
                }
                "templates" => self.act(Self::open_gallery),
                "designer" => self.new_design(None),
                "batch" => {
                    self.act(Self::open_library);
                    self.library.checked = self.library.docs.iter().take(4).map(|d| d.id.clone()).collect();
                    self.library.pattern = "{nn}회 {title}".into();
                    self.library.tab = 2;
                }
                "source" => {
                    self.select(Some(0), false, false);
                    self.act(Self::open_source);
                }
                "help" => self.show(Dialog::Help),
                "find" => {
                    self.query.find = "값".into();
                    self.show(Dialog::Search);
                }
                "library" => self.act(Self::open_library),
                "equation" | "dark-equation" => {
                    self.select(Some(0), false, false);
                    self.open_equation(Some(0));
                }
                "mcp" => self.show(Dialog::Mcp),
                "dark-mcp" => {
                    self.select(Some(1), false, false);
                    self.client = 1;
                    self.readonly = true;
                    self.show(Dialog::Mcp);
                }
                "fit" | "dark-fit" => {
                    self.zoom = Zoom::Page;
                    self.jump(0);
                }
                "mcp-compact" => {
                    self.show(Dialog::Mcp);
                    self.client = 1;
                }
                "history" => self.act(Self::open_history),
                "history-restore" | "history-preview" => self.act(|s| {
                    let dir = s.qa.as_ref().unwrap().folder.clone();
                    let source = Library::open(dir.join("first-pc"))?;
                    let mut d = source.create("편집 기록 확인", false)?;
                    let token = arbor_native::uid();
                    for n in 1..=5 {
                        d.project.regions[0].set_text(format!("다음 식의 값을 구하시오. $x + {n}$"));
                        d.project = source.save_input(&d.id, &d.project, Some(&token))?;
                    }
                    let file = dir.join("이동.ARBOR");
                    source.snapshot(&d.id, d.project.revision)?.publish_zip(&file, None)?;
                    s.activate(s.lib.import(&file)?, false);
                    s.open_doc_history()
                }),
                "history-diff" => {
                    // Generate meaningful demo history in the isolated QA library.
                    self.select(Some(0), false, false);
                    self.update("", true, |p| {
                        let q = &mut p.regions[0];
                        q.set_text(q.text.replacen("다음 식의 값은?", "다음 식의 값을 구하시오.", 1));
                        q.info.reviewed = true;
                    });
                    self.act(Self::open_history);
                }
                _ => {}
            }
            return;
        }
        if qa.scene == "history-restore" {
            if qa.frames < 24 {
                return;
            }
            let p = &self.doc.project;
            if self.modal == Dialog::None
                && p.regions[0].text.ends_with("$x + 3$")
                && self
                    .lib
                    .project(&self.doc.id, Some(p.revision - 1))
                    .is_ok_and(|old| old.regions[0].text.ends_with("$x + 5$"))
            {
                let _ = std::fs::write(qa.folder.join("restored.txt"), p.revision.to_string());
            }
        }
        if qa.scene == "designer"
            && qa.frames < 120
            && self.designer.worker.as_ref().is_some_and(|w| !w.page_drawn(0))
        {
            return;
        }
        if qa.scene == "controls"
            && (qa.frames < 130
                || (!qa.folder.join("child-window.png").exists()
                    && qa.started.elapsed() < Duration::from_secs(25)))
        {
            return;
        }
        if qa.scene == "child-window" && !matches!(&self.doc.project.regions[..], [q] if q.text.is_empty()) {
            let _ = std::fs::write(qa.folder.join("gui.log"), "Ctrl+N did not create a blank document");
        }
        if qa.scene.starts_with("axis-title-") && qa.frames < 24 {
            return;
        }
        if qa.scene == "picker" && qa.frames < 30 {
            return;
        }
        if qa.frames < 13
            || qa.started.elapsed() < Duration::from_millis(550)
            || (self.worker.ready != self.epoch && qa.frames < 120)
        {
            return;
        }
        qa.requested = true;
        let path = qa.folder.join(format!("{}.png", qa.scene));
        let ctx = self.ctx.clone();
        self.force_exit = true;
        self.ctx.request_screenshot(move |img| {
            let bytes: Vec<_> = img.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
            let _ = image::save_buffer(
                &path,
                &bytes,
                img.width() as u32,
                img.height() as u32,
                image::ColorType::Rgba8,
            );
            ctx.send_viewport_cmd(ViewportCommand::Close);
            ctx.request_repaint();
        });
    }
}
impl Editor {
    fn qa_sync(&mut self) {
        let qa = self.qa.as_mut().unwrap();
        if qa.frames == 3 && !self.worker.page_drawn(0) && qa.started.elapsed() < Duration::from_secs(4) {
            return;
        }
        qa.frames += 1;
        if qa.frames == 4 {
            self.select(Some(0), false, true);
            self.set_cursor(0..0);
            return;
        }
        if qa.frames < 8 || self.worker.ready != self.epoch || !self.worker.page_drawn(0) {
            return;
        }
        match qa.stage {
            0 => {
                let data = serde_json::json!({"document_id":self.doc.id,"question_id":self.doc.project.regions[0].id,"revision":self.doc.project.revision});
                let _ = std::fs::write(qa.folder.join("live-ready.json"), data.to_string());
                qa.stage = 1;
            }
            1 if self.doc.project.regions[0].text.starts_with("MCP 수정 · ") => {
                qa.stamp = chrono::Utc::now().timestamp_millis();
                qa.stage = 2;
                self.ctx.request_repaint();
            }
            3 if !self.dirty && self.doc.project.regions[0].text.contains("편집기 입력 · ") => {
                let data = serde_json::json!({"received_ms":qa.stamp,"rendered_ms":chrono::Utc::now().timestamp_millis(),
                    "cursor":self.cursor.as_ref().map(|r|r.start),"revision":self.doc.project.revision,"page":self.page,"selection":self.selected});
                let _ = std::fs::write(qa.folder.join("live-result.json"), data.to_string());
                self.group = None;
                qa.stage = 4;
            }
            6 if self.doc.project.regions[0].text.contains("입력 · 하") => {
                let _ = std::fs::write(
                    qa.folder.join("live-composing.json"),
                    self.doc.project.revision.to_string(),
                );
                qa.stage = 7;
            }
            7 if self.doc.project.regions[0].text.ends_with(" · MCP 후속") => {
                qa.stage = 8;
                self.ctx.request_repaint();
            }
            9 | 11 | 13 if !self.dirty => {
                let file = match qa.stage {
                    9 => "live-ime.json",
                    11 => "live-undo.json",
                    _ => "live-redo.json",
                };
                let state = serde_json::json!({"revision":self.doc.project.revision,
                    "cursor":self.cursor.as_ref().map(|r|r.start),"selection":self.selected,"page":self.page,
                    "text":self.doc.project.regions[0].text});
                let _ = std::fs::write(qa.folder.join(file), state.to_string());
                qa.stage += 1;
            }
            _ => {}
        }
    }
}
