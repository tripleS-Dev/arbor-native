use super::*;
use serde_json::json;
pub(super) const FONTS: [(&str, &str); 4] =
    [("serif", "아리따 부리"), ("sans", "본고딕"), ("dotum", "아리따 돋움"), ("malgun", "맑은 고딕")];
pub(super) fn parse_font_size(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(arbor_native::model::font_size_pt)
}
pub(super) fn font_label(id: &str) -> &'static str {
    FONTS.iter().find(|f| f.0 == id).map_or("아리따 부리", |f| f.1)
}
fn separator(ui: &mut Ui, w: f32, h: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    ui.painter().vline(r.center().x, r.y_range(), (1., colors().stroke));
}
fn drop_button(ui: &mut Ui, glyph: &str, label: &str, w: f32, h: f32, primary: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let p = ui.painter();
    let over = resp.hovered() || resp.has_focus();
    let c = colors();
    let fg = if primary { c.on_primary } else { c.strong };
    if primary {
        p.rect_filled(r, 8, if over { c.primary_hover } else { c.primary });
    } else if over {
        p.rect_filled(r, 6, c.hover);
    }
    let dx = if primary { 24. } else { 13. };
    if !glyph.is_empty() {
        ph::draw(p, r.left_center() + vec2(dx, 0.), glyph, 17., fg);
    }
    if !label.is_empty() {
        p.text(
            r.left_center() + vec2(if primary { 40. } else { 6. }, 0.),
            Align2::LEFT_CENTER,
            label,
            if primary { bold(14.) } else { normal(12.5) },
            fg,
        );
    }
    ph::draw(
        p,
        r.right_center() - vec2(if primary { 21. } else { 8. }, 0.),
        ph::CARET_DOWN,
        if primary { 14. } else { 13. },
        fg,
    );
    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}
impl Editor {
    pub(super) fn bars(&mut self, ui: &mut Ui, width: f32) {
        let c = colors();
        Panel::top("titlebar")
            .exact_size(63.)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(c.surface).inner_margin(Margin {
                left: 25,
                right: 31,
                top: 0,
                bottom: 0,
            }))
            .show(ui, |ui| {
                ui.painter().hline(
                    ui.max_rect().expand(27.).x_range(),
                    ui.max_rect().bottom() - 0.5,
                    (1., c.line),
                );
                ui.horizontal_centered(|ui| self.titlebar(ui, width));
            });
        if !self.preview {
            Panel::top("format")
                .exact_size(51.)
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::new().fill(c.surface).inner_margin(Margin::symmetric(19, 0)))
                .show(ui, |ui| {
                    ui.painter().hline(
                        ui.max_rect().expand(21.).x_range(),
                        ui.max_rect().bottom() - 0.5,
                        (1., c.line),
                    );
                    ui.horizontal_centered(|ui| self.formatting(ui, width));
                });
        }
        Panel::bottom("status")
            .exact_size(34.)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(c.surface).inner_margin(Margin::symmetric(20, 0)))
            .show(ui, |ui| {
                ui.painter().hline(
                    ui.max_rect().expand(21.).x_range(),
                    ui.max_rect().top() + 0.5,
                    (1., c.line),
                );
                ui.horizontal_centered(|ui| self.statusbar(ui, width));
            });
    }
    fn titlebar(&mut self, ui: &mut Ui, width: f32) {
        let c = colors();
        ui.spacing_mut().item_spacing.x = 0.;
        let (r, file) = ui.allocate_exact_size(vec2(118., 43.), Sense::click());
        if file.hovered() || file.has_focus() {
            ui.painter().rect_filled(r.expand2(vec2(7., 0.)), 7, c.hover);
        }
        ph::wordmark(
            ui.painter(),
            Rect::from_center_size(r.left_center() + vec2(49., 0.), vec2(98., 21.3)),
            self.dark,
        );
        ph::draw(ui.painter(), r.right_center() - vec2(8., 0.), ph::CARET_DOWN, 14., c.muted);
        file.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, "ARBOR 파일 메뉴"));
        let file = file.on_hover_cursor(CursorIcon::PointingHand);
        Popup::menu(&file).width(235.).gap(5.).show(|ui| {
            ui.set_width(223.);
            ui.spacing_mut().item_spacing.y = 2.;
            if menu_row(ui, ph::FILE_PLUS, "새 창", "Ctrl N") {
                self.act(Self::new_window);
            }
            if menu_row(ui, ph::FILE_PLUS, "새 문서", "") {
                self.new_prompt();
            }
            if menu_row(ui, ph::FOLDER_OPEN, "파일 열기", "Ctrl O") {
                self.act(Self::pick_files);
            }
            if menu_row(ui, ph::FOLDERS, "최근 문서 및 복구", "") {
                self.act(Self::open_library);
            }
            if menu_row(ui, ph::FILES, "일괄 편집", "") {
                self.act(Self::open_batch);
            }
            rule(ui);
            if menu_row(ui, ph::FLOPPY_DISK, "저장", "Ctrl S") {
                self.act(Self::save_current);
            }
            if menu_row(ui, ph::FILE_ARROW_DOWN, "다른 이름으로 저장", "Ctrl Shift S") {
                self.act(|s| s.output(Output::SaveAs));
            }
            if menu_row(ui, ph::COPY, "사본 저장", "") {
                self.act(|s| s.output(Output::Copy));
            }
            rule(ui);
            if menu_row(ui, ph::FILE_TEXT, "PDF 내보내기", "") {
                self.act(|s| s.output(Output::Pdf));
            }
            if menu_row(ui, ph::PRINTER, "인쇄", "Ctrl P") {
                self.act(|s| s.output(Output::Print));
            }
            rule(ui);
            if menu_row(ui, ph::CLOCK_COUNTER_CLOCKWISE, "버전 기록", "") {
                self.act(Self::open_doc_history);
            }
            if menu_row(ui, ph::PLUGS_CONNECTED, "MCP 연결", "") {
                self.show(Dialog::Mcp);
            }
            if menu_row(ui, ph::BOOK_OPEN, "도움말 및 단축키", "") {
                self.show(Dialog::Help);
            }
        });
        separator(ui, 36., 22.);
        let title_id = Id::unique(("title", &self.doc.id));
        let first = self.focus_field.as_deref() == Some("@title");
        if first {
            // Establish ownership before TextEdit reads the first value.
            ui.memory_mut(|m| m.request_focus(title_id));
            self.focus_field = None;
        }
        let editing = ui.memory(|m| m.has_focus(title_id));
        let max = (ui.available_width() - if width > 1060. { 578. } else { 515. }).clamp(125., 455.);
        let tip = self.file_tip();
        let mut title = self
            .doc
            .project
            .fields
            .get("title")
            .cloned()
            .unwrap_or_else(|| self.doc.project.title().to_owned());
        if editing {
            let r = super::field::tracked_input(ui, title_id, &mut title, |text| {
                TextEdit::singleline(text)
                    .font(bold(15.6))
                    .desired_width(max - 18.)
                    .hint_text("제목 입력")
                    .frame(input_frame())
                    .char_limit(single_line_title_limit(&self.doc.project))
            });
            if r.changed() {
                self.update("title", true, |p| p.set_title(&title));
            }
            if first {
                let mut state = TextEdit::load_state(&self.ctx, title_id).unwrap_or_default();
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(title.chars().count()),
                )));
                state.store(&self.ctx, title_id);
            }
        } else {
            let name = fit_title(
                ui.painter(),
                if title.is_empty() { "제목 입력" } else { &title },
                max - 31.,
                bold(15.5),
            );
            let w = ui.painter().layout_no_wrap(name.clone(), bold(15.5), c.dark).size().x;
            let file = self
                .doc
                .binding
                .as_ref()
                .map(|_| fit_title(ui.painter(), &self.filename(), max - 6., normal(12.)));
            let file_width = file
                .as_ref()
                .map_or(0., |f| ui.painter().layout_no_wrap(f.clone(), normal(12.), c.muted).size().x);
            let (r, resp) = ui.allocate_exact_size(vec2((w + 28.).max(file_width + 6.), 46.), Sense::click());
            if resp.hovered() || resp.has_focus() {
                ui.painter().rect_filled(r.expand2(vec2(4., 0.)), 6, c.hover);
            }
            let pos = r.left_center() + vec2(2., if file.is_some() { -9. } else { 0. });
            ui.painter().text(pos, Align2::LEFT_CENTER, &name, bold(15.5), c.dark);
            ph::draw(ui.painter(), pos + vec2(w + 13., 0.), ph::PENCIL, 14., c.placeholder);
            if let Some(file) = file {
                ui.painter().text(
                    r.left_center() + vec2(2., 11.),
                    Align2::LEFT_CENTER,
                    file,
                    normal(12.),
                    c.muted,
                );
            }
            resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, "문서 제목 변경"));
            if resp
                .on_hover_text(format!("{tip}\n클릭하여 문서 제목 변경"))
                .on_hover_cursor(CursorIcon::Text)
                .clicked()
            {
                self.focus_field = Some("@title".into());
                self.ctx.request_repaint();
            }
        }
        ui.add_space(12.);
        let (glyph, status, fg) = if self.save_error.is_some() {
            (ph::SAVE_ALERT, "복구 저장 오류", c.danger)
        } else if self.doc.file_issue.is_some() {
            (ph::SAVE_ALERT, "파일 확인 필요", c.danger)
        } else if self.doc.binding.is_none() {
            (ph::FLOPPY_DISK, "저장 위치 미지정", c.muted)
        } else if self.file_changed() {
            (if self.dirty { ph::CLOCK } else { ph::FLOPPY_DISK }, "변경 사항 있음", c.warning)
        } else {
            (ph::CHECK_CIRCLE, "저장됨", c.success)
        };
        let (r, resp) = ui.allocate_exact_size(vec2(115., 30.), Sense::click());
        ph::draw(ui.painter(), r.left_center() + vec2(8., 0.), glyph, 16., fg);
        ui.painter().text(r.left_center() + vec2(22., 0.), Align2::LEFT_CENTER, status, normal(12.5), fg);
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, status));
        if resp
            .on_hover_text(format!("{tip}\n파일에 저장  {CMD}+S"))
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            if self.remote_revision.is_some() {
                self.show(Dialog::Conflict);
            } else {
                self.act(Self::save_current);
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.;
            let export = drop_button(ui, ph::DOWNLOAD_SIMPLE, "내보내기", 128., 37., true);
            Popup::menu(&export).width(277.).gap(7.).show(|ui| {
                ui.set_width(264.);
                ui.spacing_mut().item_spacing.y = 3.;
                if menu_row(ui, ph::FILE_TEXT, "PDF 내보내기", "") {
                    self.act(|s| s.output(Output::Pdf));
                }
                if menu_row(ui, ph::COPY, "ARBOR 사본 저장", "") {
                    self.act(|s| s.output(Output::Copy));
                }
                rule(ui);
                if menu_row(ui, ph::PRINTER, "인쇄", "Ctrl P") {
                    self.act(|s| s.output(Output::Print));
                }
            });
            if tool(
                ui,
                if self.dark { ph::SUN } else { ph::MOON },
                if self.dark { "라이트 모드로 전환" } else { "다크 모드로 전환" },
                false,
            )
            .clicked()
            {
                self.dark = !self.dark;
                apply_theme(&self.ctx, self.dark);
                let _ = self.lib.set_pref("theme", if self.dark { "dark" } else { "light" });
                self.ctx.request_repaint();
            }
            if self.preview {
                if plain(ui, "", "편집으로 돌아가기").clicked() {
                    self.preview = false;
                    self.jump(self.page);
                }
            } else {
                if tool(ui, ph::CLOCK_COUNTER_CLOCKWISE, "변경 기록", false).clicked() {
                    self.act(Self::open_doc_history);
                }
                separator(ui, 6., 18.);
                if plain(ui, ph::STACK, if width > 1060. { "일괄 편집" } else { "" })
                    .on_hover_text("여러 파일 일괄 편집")
                    .clicked()
                {
                    self.act(Self::open_batch);
                }
                if plain(ui, ph::FOLDER_OPEN, "파일 열기")
                    .on_hover_text(keys("파일 열기  Ctrl+O").as_ref())
                    .clicked()
                {
                    self.act(Self::pick_files);
                }
            }
        });
    }
    pub(super) fn open_batch(&mut self) -> Result<()> {
        self.open_library()?;
        self.library.tab = 2;
        Ok(())
    }
    fn file_tip(&self) -> String {
        let mut tip = match &self.doc.binding {
            Some(b) => format!(
                "{}\n파일 저장  {}",
                b.path.display(),
                b.saved_at.as_deref().map(dialogs::time_label).unwrap_or_else(|| "시간 정보 없음".into())
            ),
            None => "저장할 파일을 선택해 주세요.".into(),
        };
        tip.push_str(&format!("\n이 PC의 복구본  {}", dialogs::time_label(&self.doc.recovered_at)));
        if let Some(error) = self.save_error.as_ref().or(self.doc.file_issue.as_ref()) {
            tip.push_str(&format!("\n{error}"));
        } else if self.dirty {
            tip.push_str("\n복구본 저장 중");
        }
        tip
    }
    fn selected_or_first(&mut self) -> bool {
        if self.question().is_none() {
            let index = self
                .worker
                .book
                .as_ref()
                .and_then(|b| {
                    b.sheets.get(self.page)?.slots.iter().find_map(|s| b.index_in(&self.doc.project, s))
                })
                .unwrap_or(0);
            if self.doc.project.regions.is_empty() {
                self.structure("add", None);
            } else {
                self.select(Some(index), true, false);
            }
        }
        self.question().is_some()
    }
    fn formatting(&mut self, ui: &mut Ui, width: f32) {
        let c = colors();
        let compact = width < 1190.;
        ui.spacing_mut().item_spacing.x = if compact { 1. } else { 4. };
        let sep = |ui: &mut Ui| separator(ui, if compact { 8. } else { 17. }, 18.);
        let visible = self.outline && (width >= 1120. || !self.inspector);
        if tool(ui, ph::SIDEBAR, if visible { "페이지 목록 닫기" } else { "페이지 목록 열기" }, false)
            .clicked()
        {
            self.outline = !visible;
            if self.outline && width < 1120. {
                self.inspector = false;
            }
        }
        sep(ui);
        ui.add_enabled_ui(!self.undo.is_empty(), |ui| {
            if tool(ui, ph::ARROW_BEND_UP_LEFT, "실행 취소  Ctrl+Z", false).clicked() {
                self.undo(false);
            }
        });
        ui.add_enabled_ui(!self.redo.is_empty(), |ui| {
            if tool(ui, ph::ARROW_BEND_UP_RIGHT, "다시 실행  Ctrl+Y", false).clicked() {
                self.undo(true);
            }
        });
        if tool(ui, ph::PRINTER, "인쇄  Ctrl+P", false).clicked() {
            self.act(|s| s.output(Output::Print));
        }
        sep(ui);
        let style = self.style();
        const FONT_HEIGHT: f32 = 31.;
        let font = drop_control(ui, font_label(&style.font), if compact { 111. } else { 131. }, FONT_HEIGHT);
        Popup::menu(&font).width(151.).show(|ui| {
            for (id, name) in FONTS {
                if ui.selectable_label(style.font == id, name).clicked() {
                    self.set_style("font", json!(id));
                    ui.close();
                }
            }
        });
        ui.add_space(3.);
        let mut size = style.size;
        {
            let (rect, _) = ui.allocate_exact_size(vec2(88., FONT_HEIGHT), Sense::hover());
            ui.painter().rect_filled(rect, 6, c.control);
            ui.painter().rect_stroke(rect, 6, (1., c.stroke), StrokeKind::Inside);
            let inner = rect.shrink(1.);
            let ui = &mut ui
                .new_child(UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)));
            ui.spacing_mut().item_spacing.x = 0.;
            if button(ui, ph::MINUS, "", 26., inner.height(), Kind::Bare).on_hover_text("글자 작게").clicked()
            {
                size = ((size * 10. - 1.) / 10.).max(7.);
            }
            ui.spacing_mut().button_padding = vec2(0., 0.);
            ui.style_mut().visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::NONE;
            let response = ui.add_sized(
                [34., inner.height()],
                DragValue::new(&mut size)
                    .custom_parser(parse_font_size)
                    .range(7.0..=36.)
                    .speed(0.1)
                    .max_decimals(1)
                    .custom_formatter(
                        |v, _| if v.fract() == 0. { format!("{v:.0}") } else { format!("{v:.1}") },
                    )
                    .update_while_editing(false),
            );
            response.on_hover_text("글자 크기 (pt)");
            if button(ui, ph::PLUS, "", 26., inner.height(), Kind::Bare).on_hover_text("글자 크게").clicked()
            {
                size = ((size * 10. + 1.) / 10.).min(36.);
            }
        }
        if size != style.size {
            self.set_style("size", json!(arbor_native::model::font_size_pt(size)));
        }
        sep(ui);
        for (k, g, tip, v) in [
            ("bold", ph::TEXT_B, "굵게  Ctrl+B", style.bold),
            ("italic", ph::TEXT_ITALIC, "기울임  Ctrl+I", style.italic),
            ("underline", ph::TEXT_UNDERLINE, "밑줄  Ctrl+U", style.underline),
        ] {
            if tool(ui, g, tip, v).clicked() {
                self.toggle_style(k);
            }
        }
        let (r, col) = ui.allocate_exact_size(vec2(30., 30.), Sense::click());
        if col.hovered() {
            ui.painter().rect_filled(r, 6, c.hover);
        }
        col.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, "글자 색상"));
        ui.painter().text(r.center() - vec2(0., 2.), Align2::CENTER_CENTER, "A", bold(16.5), c.strong);
        ui.painter().hline(r.center().x - 8.0..=r.center().x + 8., r.bottom() - 6., (2.7, hex(&style.color)));
        let frame = Frame::popup(ui.style())
            .fill(c.surface)
            .inner_margin(Margin::symmetric(14, 16))
            .stroke((1., c.stroke))
            .corner_radius(11);
        Popup::menu(&col)
            .width(294.)
            .gap(7.)
            .frame(frame)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(264.);
                ui.set_max_height(477.);
                if let Some(v) = picker::picker(
                    ui,
                    ("text-color", &self.doc.id, self.selected),
                    "글자 색상",
                    &style.color,
                    true,
                ) {
                    self.set_style("color", json!(v));
                }
            });
        col.on_hover_text("글자 색상").on_hover_cursor(CursorIcon::PointingHand);
        sep(ui);
        let aligns = [
            ("left", ph::TEXT_ALIGN_LEFT, "왼쪽 정렬"),
            ("center", ph::TEXT_ALIGN_CENTER, "가운데 정렬"),
            ("right", ph::TEXT_ALIGN_RIGHT, "오른쪽 정렬"),
            ("justify", ph::TEXT_ALIGN_JUSTIFY, "양쪽 정렬"),
        ];
        let glyph = aligns.iter().find(|x| x.0 == style.align).map_or(ph::TEXT_ALIGN_LEFT, |x| x.1);
        let align = drop_button(ui, glyph, "", 42., 30., false).on_hover_text("문단 정렬");
        Popup::menu(&align).width(179.).show(|ui| {
            ui.set_width(164.);
            for (id, g, name) in aligns {
                if menu_row(ui, g, name, if style.align == id { "✓" } else { "" }) {
                    self.set_style("align", json!(id));
                }
            }
        });
        let line = drop_button(ui, ph::ROWS, "", 42., 30., false).on_hover_text("줄 간격");
        Popup::menu(&line).width(142.).show(|ui| {
            ui.set_width(128.);
            for v in [1.2, 1.4, 1.5, 1.6, 1.7, 1.8, 2., 2.2, 2.5] {
                if ui.selectable_label((style.line - v).abs() < 0.001, format!("{:.0}%", v * 100.)).clicked()
                {
                    self.set_style("line", json!(v));
                    ui.close();
                }
            }
        });
        sep(ui);
        if plain(ui, ph::FUNCTION, if compact { "" } else { "수식" })
            .on_hover_text(keys("수식 넣기  Ctrl+M").as_ref())
            .clicked()
            && self.selected_or_first()
        {
            self.open_equation(None);
        }
        if plain(ui, ph::IMAGE, if compact { "" } else { "그림" }).on_hover_text("이미지 넣기").clicked()
            && self.selected_or_first()
        {
            self.act(|s| s.pick_picture(None));
        }
        sep(ui);
        if plain(ui, ph::PLUS, if width < 980. { "" } else { "문항 추가" })
            .on_hover_text(keys("문항 추가  Ctrl+Enter").as_ref())
            .clicked()
        {
            self.structure("add", None);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if tool(ui, ph::PANEL_RIGHT, if self.inspector { "설정 닫기" } else { "설정 열기" }, false)
                .clicked()
            {
                self.inspector = !self.inspector;
                if width < 1120. && self.inspector {
                    self.outline = false;
                }
            }
            sep(ui);
            if plain(ui, ph::EYE, if width < 1040. { "" } else { "미리보기" })
                .on_hover_text("인쇄 미리보기  F11")
                .clicked()
            {
                self.preview = true;
                self.jump(self.page);
            }
            if tool(ui, ph::MAGNIFYING_GLASS, "찾기 및 바꾸기  Ctrl+F", false).clicked() {
                self.show(Dialog::Search);
            }
        });
    }
    pub(super) fn output_number(&self, i: usize) -> usize {
        self.doc
            .project
            .regions
            .get(i)
            .and_then(|q| self.worker.book.as_ref()?.locate_id(&q.id))
            .map_or(i + 1, |(_, slot)| slot.number)
    }
    fn statusbar(&mut self, ui: &mut Ui, width: f32) {
        let c = colors();
        ui.spacing_mut().item_spacing.x = 0.;
        let sep = |ui: &mut Ui| separator(ui, 29., 12.);
        let pg = link(ui, &format!("{} / {} 페이지", self.page + 1, self.total), 12., c.muted);
        Popup::menu(&pg).show(|ui| {
            ui.set_width(133.);
            ui.horizontal(|ui| {
                let mut n = self.page + 1;
                ui.label("페이지 이동");
                if ui.add(DragValue::new(&mut n).range(1..=self.total).update_while_editing(false)).changed()
                {
                    self.jump(n - 1);
                }
            });
        });
        sep(ui);
        let count = self.doc.project.regions.len();
        if link(ui, &format!("{count}문항"), 12., c.muted).clicked() {
            self.preview = false;
            self.sidebar_tab = 0;
            self.outline = true;
            self.only_unreviewed = false;
            self.only_reviewed = false;
            if width < 1120. {
                self.inspector = false;
            }
        }
        sep(ui);
        let reviewed = self.doc.project.regions.iter().filter(|q| q.info.reviewed).count();
        if link(ui, &format!("검수 {reviewed} / {count}"), 12., c.muted).clicked() {
            self.show(Dialog::Checklist);
        }
        if !self.preview
            && let Some(i) = self.selected
        {
            sep(ui);
            let caption = if self.selection.items.len() > 1 {
                format!("{}문항 선택 · 선택 해제", self.selection.items.len())
            } else {
                format!("{}번 서식 · 전체로 전환", self.output_number(i))
            };
            if link(ui, &caption, 12., c.green).clicked() {
                self.select(None, false, false);
            }
        }
        let problems = self.worker.book.as_ref().map_or(0, |b| b.issues.len())
            + usize::from(self.worker.problem.is_some());
        if problems > 0 {
            ui.add_space(14.);
            if link(ui, &format!("확인 필요 {problems}건"), 12., c.warning).clicked() {
                self.show(Dialog::Problems);
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            if button(ui, ph::ARROWS_HORIZONTAL, "", 25., 25., Kind::Bare)
                .on_hover_text("너비에 맞춤")
                .clicked()
            {
                self.zoom = Zoom::Width;
                self.jump(self.page);
            }
            let zoom = drop_button(ui, "", &format!("{}%", (self.scale * 100.).round()), 64., 26., false);
            Popup::menu(&zoom).width(144.).show(|ui| {
                ui.set_width(129.);
                for z in [
                    Zoom::Width,
                    Zoom::Page,
                    Zoom::Auto,
                    Zoom::Percent(50),
                    Zoom::Percent(75),
                    Zoom::Percent(90),
                    Zoom::Percent(100),
                    Zoom::Percent(120),
                    Zoom::Percent(150),
                    Zoom::Percent(180),
                ] {
                    let name = match z {
                        Zoom::Auto => "자동 맞춤".into(),
                        Zoom::Page => "한 쪽에 맞춤".into(),
                        Zoom::Width => "너비에 맞춤".into(),
                        Zoom::Percent(v) => format!("{v}%"),
                    };
                    if ui.selectable_label(self.zoom == z, name).clicked() {
                        self.zoom = z;
                        self.jump(self.page);
                        ui.close();
                    }
                }
            });
            if button(ui, ph::PLUS, "", 21., 25., Kind::Bare).on_hover_text("확대").clicked() {
                self.zoom_by(10);
            }
            let (track, resp) = ui.allocate_exact_size(vec2(100., 21.), Sense::click_and_drag());
            let y = track.center().y;
            let value = (self.scale * 100.).clamp(35., 180.);
            let x = track.left() + (value - 35.) / 145. * track.width();
            ui.painter().rect_filled(Rect::from_center_size(track.center(), vec2(100., 4.)), 2, c.track);
            ui.painter().rect_filled(
                Rect::from_min_max(pos2(track.left(), y - 2.), pos2(x, y + 2.)),
                2,
                c.success,
            );
            ui.painter().circle(pos2(x, y), 5.6, Color32::WHITE, (1., c.green));
            if (resp.dragged() || resp.clicked())
                && let Some(pos) = resp.interact_pointer_pos()
            {
                let val =
                    (35. + 145. * (pos.x - track.left()) / track.width()).round().clamp(35., 180.) as u16;
                self.zoom = Zoom::Percent(val);
            }
            if button(ui, ph::MINUS, "", 21., 25., Kind::Bare).on_hover_text("축소").clicked() {
                self.zoom_by(-10);
            }
            if !self.preview {
                separator(ui, 15., 12.);
                let (r, response) = ui.allocate_exact_size(vec2(74., 25.), Sense::click());
                let fg = if response.hovered() { c.green } else { c.muted };
                ph::draw(ui.painter(), r.left_center() + vec2(8., 0.), ph::PLUGS_CONNECTED, 14., fg);
                ui.painter().text(
                    r.left_center() + vec2(21., 0.),
                    Align2::LEFT_CENTER,
                    "MCP 연결",
                    normal(12.),
                    fg,
                );
                response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, "MCP 연결"));
                if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.show(Dialog::Mcp);
                }
            }
        });
    }
    pub(super) fn zoom_by(&mut self, step: i32) {
        self.zoom = Zoom::Percent(((self.scale * 100.).round() as i32 + step).clamp(35, 180) as u16);
    }
}
