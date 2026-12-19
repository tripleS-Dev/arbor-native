use super::review::time_label;
use super::*;
use crate::ui::bars::FONTS;
use arbor_native::library::{Batch, Target, batch_title};

impl Editor {
    pub(in crate::ui) fn open_library(&mut self) -> Result<()> {
        self.flush()?;
        self.library.tab = 0;
        self.library.filter.clear();
        self.refresh_library()?;
        self.show(Dialog::Library);
        Ok(())
    }
    pub(in crate::ui) fn refresh_library(&mut self) -> Result<()> {
        let b = &mut self.library;
        b.docs = self.lib.list(b.tab == 1)?;
        if b.tab == 0 {
            b.docs.sort_by(|a, b| b.opened.cmp(&a.opened));
        }
        if b.tab != 1 {
            b.checked.retain(|k| b.docs.iter().any(|d| &d.id == k));
        }
        self.gallery = templates::builtin().into_iter().chain(self.lib.presets(false)?).collect();
        Ok(())
    }
    pub(in crate::ui) fn batch_targets(&self) -> Result<Vec<Target>> {
        let b = &self.library;
        ensure!((1..=100).contains(&b.checked.len()), "일괄 편집할 문서를 1~100개 선택하세요.");
        b.checked
            .iter()
            .map(|id| {
                let d = b.docs.iter().find(|d| &d.id == id).context("문서 목록을 새로 고치세요.")?;
                Ok(Target {
                    id: d.id.clone(),
                    revision: d.revision,
                    title: b.titles.get(id).map(|s| s.trim().to_owned()),
                })
            })
            .collect()
    }
    fn apply_batch(&mut self) -> Result<()> {
        self.flush()?;
        let b = &self.library;
        let mut style = serde_json::Map::new();
        if !b.size.trim().is_empty() {
            let size = b
                .size
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && (7.0..=36.0).contains(v))
                .context("글자 크기를 7~36 사이로 입력하세요.")?;
            style.insert("size".into(), json!(size));
        }
        if !b.font.is_empty() {
            style.insert("font".into(), json!(b.font));
        }
        let request = Batch {
            targets: self.batch_targets()?,
            pattern: (!b.pattern.trim().is_empty()).then(|| b.pattern.trim().to_owned()),
            template_id: (!b.preset.is_empty()).then(|| b.preset.clone()),
            style: (!style.is_empty()).then_some(style),
            fields: None,
        };
        let lib = self.lib.clone();
        self.start("선택한 문서의 변경을 확인하고 적용하는 중", move || {
            lib.batch(&request, true, "편집기")?;
            Ok(Finished::Batch(lib.batch(&request, false, "편집기")?))
        })
    }
    pub(in crate::ui) fn batch_done(&mut self, result: Vec<BatchRow>) -> Result<()> {
        let n = result.iter().filter(|r| r.changed).count();
        self.library.undo_group = result.iter().find_map(|r| r.batch_id.clone());
        self.library.last_changed = n;
        if result.iter().any(|r| r.id == self.doc.id && r.changed) {
            self.activate(self.lib.load(&self.doc.id)?, false);
        }
        self.library.titles.clear();
        self.library.pattern.clear();
        self.library.font.clear();
        self.library.size.clear();
        self.library.preset.clear();
        self.refresh_library()?;
        self.show(Dialog::Library);
        if n == 0 {
            self.notify("이미 같은 설정으로 저장된 문서입니다.");
        }
        Ok(())
    }
    fn undo_group(&mut self) -> Result<()> {
        let id = self.library.undo_group.clone().context("취소할 일괄 편집이 없습니다.")?;
        let lib = self.lib.clone();
        let current = self.doc.id.clone();
        self.start("일괄 편집 전으로 되돌리는 중", move || {
            let items = lib.undo_batch(&id, "편집기")?;
            Ok(Finished::UndoBatch(items.iter().any(|r| r["id"] == current), items.len()))
        })
    }
    fn file_row(&mut self, ui: &mut Ui, d: &Summary, archived: bool) {
        let current = d.id == self.doc.id;
        let c = colors();
        let w = ui.available_width();
        let (row, _) = ui.allocate_exact_size(vec2(w, 66.), Sense::hover());
        if !ui.is_rect_visible(row) {
            return;
        }
        let r = Rect::from_min_max(row.min, row.max - vec2(204., 0.));
        let resp = ui.interact(r, ui.scope_id().with(("open", &d.id)), Sense::click());
        let p = ui.painter();
        if resp.hovered() || resp.has_focus() {
            p.rect_filled(row, 7, c.hover);
        }
        p.hline(row.x_range(), row.bottom(), (1., c.line));
        let symbol = row.left_center() + vec2(25., 0.);
        p.rect_filled(Rect::from_center_size(symbol, vec2(36., 38.)), 7, c.tint);
        ph::draw(p, symbol, ph::FILE_TEXT, 20., c.green);
        let title = fit_title(p, &d.title, r.width() - 105., bold(14.3));
        let tw = p.layout_no_wrap(title.clone(), bold(14.3), c.ink).size().x;
        p.text(
            row.min + vec2(56., 21.),
            Align2::LEFT_CENTER,
            title,
            bold(14.3),
            if resp.hovered() || current { c.green } else { c.ink },
        );
        if matches!(d.kind.as_str(), "예제" | "사본" | "demo" | "copy") {
            let rect = Rect::from_center_size(row.min + vec2(81. + tw, 21.), vec2(32., 18.));
            p.rect_filled(rect, 4, c.soft);
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                if matches!(d.kind.as_str(), "예제" | "demo") { "예제" } else { "사본" },
                normal(11.),
                c.muted,
            );
        }
        let state = if d.unsaved {
            "미저장"
        } else if d.path.is_none() {
            "내 문서"
        } else {
            "파일"
        };
        let details = format!("{state}  ·  {}문항  ·  {}", d.question_count, d.filename);
        p.text(
            row.min + vec2(56., 44.),
            Align2::LEFT_CENTER,
            fit_title(p, &details, r.width() - 62., normal(12.5)),
            normal(12.5),
            c.muted,
        );
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &d.title));
        let click = resp
            .on_hover_text(format!(
                "{}\n{}",
                d.path.as_ref().map_or_else(|| "이 PC의 문서함".into(), |p| p.display().to_string()),
                d.id
            ))
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked();
        let mut buttons = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_max(r.right_top(), row.max - vec2(4., 0.)))
                .layout(Layout::right_to_left(Align::Center)),
        );
        let ui = &mut buttons;
        ui.spacing_mut().item_spacing.x = 2.;
        if archived {
            if secondary(ui, ph::ARROW_U_UP_LEFT, "복원").clicked() || click {
                self.act(|s| {
                    s.lib.archive(&d.id, d.revision, false)?;
                    s.refresh_library()
                });
            }
        } else {
            if tool(ui, ph::ARCHIVE, "보관함으로 이동", false).clicked() {
                self.act(|s| {
                    s.lib.archive(&d.id, d.revision, true)?;
                    if current {
                        let next = match s.lib.list(false)?.first() {
                            Some(d) => s.lib.open_for_editing(&d.id)?,
                            None => s.lib.create("제목 없는 문서", false)?,
                        };
                        s.activate(next, true);
                        s.show(Dialog::Library);
                    }
                    s.refresh_library()
                });
            }
            if tool(ui, ph::COPY, "문서 사본 만들기", false).clicked() {
                self.act(|s| {
                    let p = s.lib.project(&d.id, None)?;
                    let copy = s.lib.fork(&d.id, &p)?;
                    s.activate(copy, true);
                    s.notify("사본을 열었습니다.");
                    Ok(())
                });
            }
            if click {
                self.act(|s| {
                    if current {
                        s.close_dialog();
                    } else {
                        s.activate(s.lib.open_for_editing(&d.id)?, true);
                        s.recovery_notice();
                    }
                    Ok(())
                });
            }
        }
        ui.add_space(8.);
        let date = time_label(&d.updated);
        ui.label(muted(date.chars().take(17).collect::<String>()));
    }
    fn library_tabs(&mut self, ui: &mut Ui) {
        let c = colors();
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, 43.), Sense::hover());
        ui.painter().hline(r.x_range(), r.bottom() - 0.5, (1., c.line));
        let mut x = r.left();
        for (index, name) in
            [(0, "최근 문서"), (3, "복구 문서"), (4, "내 문서"), (2, "일괄 편집"), (1, "보관함")]
        {
            let chosen = self.library.tab == index;
            let font = bold(13.6);
            let tw = ui.painter().layout_no_wrap(name.into(), font.clone(), c.ink).size().x;
            let hit = Rect::from_min_size(pos2(x, r.top()), vec2(tw, r.height()));
            let resp =
                ui.interact(hit.expand2(vec2(5., 0.)), ui.scope_id().with(("tab", index)), Sense::click());
            ui.painter().text(
                hit.center(),
                Align2::CENTER_CENTER,
                name,
                font,
                if chosen || resp.hovered() { c.green } else { c.muted },
            );
            if chosen {
                ui.painter().hline(hit.x_range(), hit.bottom() - 1., (2., c.green));
            }
            resp.widget_info(|| WidgetInfo::selected(egui::Role::Tab, true, chosen, name));
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !chosen {
                self.library.tab = index;
                self.library.filter.clear();
                self.act(Self::refresh_library);
            }
            x += tw + 24.;
        }
        let mut controls =
            ui.new_child(UiBuilder::new().max_rect(r).layout(Layout::right_to_left(Align::Center)));
        if self.library.tab == 2
            && button(&mut controls, ph::UPLOAD, "파일 추가", 95., 32., Kind::On).clicked()
        {
            self.act(Self::pick_files);
        }
        if tool(&mut controls, ph::ARROW_CLOCKWISE, "목록 새로 고침", false).clicked() {
            self.act(Self::refresh_library);
        }
        ui.add_space(10.);
    }
    fn dropzone(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        let c = colors();
        let compact = ui.ctx().content_rect().height() < 610.;
        let (r, resp) = ui.allocate_exact_size(vec2(w, if compact { 51. } else { 89. }), Sense::click());
        let hovered = resp.hovered() || ui.input(|i| !i.raw.hovered_files.is_empty());
        let painter = ui.painter_at(r.expand(1.));
        painter.rect_filled(r, 9, if hovered { c.tint_hover } else { c.tint });
        painter.rect_stroke(r, 9, (1., if hovered { c.green } else { c.line }), StrokeKind::Inside);
        ph::draw(&painter, r.left_center() + vec2(35., 0.), ph::UPLOAD, 25., c.green);
        painter.text(
            r.min + vec2(64., if compact { 25.5 } else { 33. }),
            Align2::LEFT_CENTER,
            ".ARBOR 파일을 놓거나 클릭해서 열기",
            bold(15.2),
            c.accent,
        );
        if !compact {
            painter.text(
                r.min + vec2(64., 57.),
                Align2::LEFT_CENTER,
                "여러 파일을 함께 선택할 수 있습니다. ZIP형과 PDF형을 모두 지원합니다.",
                normal(12.5),
                c.muted,
            );
        }
        let target = Rect::from_center_size(r.right_center() - vec2(66., 0.), vec2(87., 35.));
        painter.rect(target, 7, c.control, (1., c.stroke), StrokeKind::Inside);
        painter.text(target.center(), Align2::CENTER_CENTER, "파일 선택", bold(13.5), c.strong);
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, "ARBOR 파일 열기"));
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.act(Self::pick_files);
        }
        ui.add_space(9.);
    }
    fn batch_options(&mut self, ui: &mut Ui) {
        let c = colors();
        let mut undo = false;
        let b = &mut self.library;
        let w = ui.available_width();
        Frame::new().fill(c.soft).inner_margin(16).corner_radius(9).show(ui, |ui| {
            let w = w - 32.;
            ui.set_width(w);
            let (area, _) = ui.allocate_exact_size(vec2(w, 86.), Sense::hover());
            let available = w - 42.;
            let mut x = area.left();
            for (n, (caption, scale)) in
                [("새 제목 규칙", 0.41), ("템플릿", 0.247), ("글꼴", 0.203), ("크기 (pt)", 0.140)]
                    .iter()
                    .enumerate()
            {
                let width = available * scale;
                let r = Rect::from_min_size(pos2(x, area.top()), vec2(width, 86.));
                let mut item =
                    ui.new_child(UiBuilder::new().max_rect(r).layout(Layout::top_down(Align::Min)));
                let ui = &mut item;
                ui.set_width(width);
                label(ui, caption);
                ui.add_space(1.);
                match n {
                    0 => {
                        let response = field(ui, "batch-pattern", &mut b.pattern, "예) {nn}회 {title}", 180);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 11.;
                            for (value, text) in
                                [("{title}", "+ 현재 제목"), ("{file}", "+ 파일명"), ("{nn}", "+ 01, 02…")]
                            {
                                if link(ui, text, 11.5, c.green).clicked() {
                                    b.pattern.push_str(value);
                                    response.request_focus();
                                }
                            }
                        });
                    }
                    1 => {
                        let mut choices = vec![("", "유지")];
                        choices.extend(self.gallery.iter().map(|d| (d.id.as_str(), d.name.as_str())));
                        choices.extend(
                            templates::current()
                                .iter()
                                .map(|t| (t["id"].as_str().unwrap(), t["name"].as_str().unwrap())),
                        );
                        select_option(ui, "batch-template", &mut b.preset, &choices, 37.);
                    }
                    2 => {
                        let mut choices = vec![("", "유지")];
                        choices.extend(FONTS);
                        select_option(ui, "batch-font", &mut b.font, &choices, 37.);
                    }
                    _ => {
                        field(ui, "batch-size", &mut b.size, "유지", 6);
                    }
                }
                x += width + 14.;
            }
        });
        if b.undo_group.is_some() {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{}개 문서에 변경을 적용했습니다.", b.last_changed))
                        .font(bold(13.))
                        .color(c.green),
                );
                undo = plain(ui, ph::ARROW_U_UP_LEFT, "일괄 편집 취소").clicked();
            });
        } else {
            ui.add_space(4.);
            ui.label(muted(
                "선택한 문서만 변경합니다. 아래에서 파일별로 새 제목을 직접 입력할 수도 있습니다.",
            ));
        }
        if undo {
            self.act(Self::undo_group);
        }
        ui.add_space(7.);
    }
    fn library_filter(&mut self, ui: &mut Ui, total: usize) {
        let b = &mut self.library;
        let c = colors();
        ui.horizontal(|ui| {
            let title = match b.tab {
                1 => "보관한 문서",
                2 => "변경 미리보기",
                3 => "파일에 저장하지 않은 작업",
                4 => "파일 연결이 없는 문서",
                _ => "최근 문서",
            };
            ui.label(strong(title, 14.7));
            ui.label(RichText::new(total.to_string()).font(bold(14.)).color(c.green));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(10, 7))
                    .corner_radius(7)
                    .fill(c.control)
                    .stroke((1., c.stroke))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            symbol(ui, ph::MAGNIFYING_GLASS, 14., c.placeholder);
                            ui.add(
                                TextEdit::singleline(&mut b.filter)
                                    .char_limit(180)
                                    .desired_width(157.)
                                    .font(normal(12.7))
                                    .frame(Frame::NONE)
                                    .margin(0)
                                    .hint_text("제목 또는 파일명 검색"),
                            );
                        });
                    });
            });
        });
    }
    fn check_mark(ui: &mut Ui, rect: Rect, checked: bool, key: &str, caption: &str) -> bool {
        let c = colors();
        let hit = Rect::from_center_size(rect.left_center() + vec2(21., 0.), vec2(33., 32.));
        let r = Rect::from_center_size(hit.center(), vec2(16., 16.));
        let resp = ui.interact(hit, ui.scope_id().with(("check", key)), Sense::click());
        if checked {
            ui.painter().rect_filled(r, 3, c.primary);
            ph::draw(ui.painter(), r.center(), ph::CHECK, 15., c.on_primary);
        } else {
            ui.painter().rect(
                r,
                3,
                c.control,
                (1., if resp.hovered() { c.green } else { c.placeholder }),
                StrokeKind::Inside,
            );
        }
        resp.widget_info(|| WidgetInfo::selected(egui::Role::CheckBox, true, checked, caption));
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }
    fn batch_table(&mut self, ui: &mut Ui, docs: &[Summary]) {
        let c = colors();
        let w = ui.available_width();
        let b = &mut self.library;
        let (r, _) = ui.allocate_exact_size(vec2(w, 34.), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius { nw: 7, ne: 7, sw: 0, se: 0 }, c.hover);
        let all = !docs.is_empty() && docs.iter().all(|d| b.checked.contains(&d.id));
        if Self::check_mark(ui, r, all, "all", "검색 결과 모두 선택") {
            if all {
                b.checked.retain(|id| !docs.iter().any(|d| &d.id == id));
            } else {
                for d in docs {
                    if !b.checked.contains(&d.id) {
                        b.checked.push(d.id.clone());
                    }
                }
            }
        }
        for (text, x) in [("현재 제목", 45.), ("새 제목", w * 0.396), ("적용 템플릿", w * 0.788)]
        {
            ui.painter().text(r.left_center() + vec2(x, 0.), Align2::LEFT_CENTER, text, bold(12.3), c.muted);
        }
        let template = self
            .gallery
            .iter()
            .find(|d| d.id == b.preset)
            .map(|d| d.name.as_str())
            .or_else(|| templates::find(&b.preset)?["name"].as_str());
        let h = (ui.ctx().content_rect().height() - 526.).clamp(129., 344.);
        ui.spacing_mut().item_spacing.y = 0.;
        ScrollArea::vertical()
            .id_salt("batch-table")
            .max_height(h)
            .min_scrolled_height(93.)
            .auto_shrink([false, true])
            .show_rows(ui, 59., docs.len(), |ui, range| {
                for idx in range {
                    let d = &docs[idx];
                    let (r, _) = ui.allocate_exact_size(vec2(w, 59.), Sense::hover());
                    let selected = b.checked.iter().position(|id| id == &d.id);
                    let active = selected.is_some();
                    if active {
                        ui.painter().rect_filled(r, 0, c.soft);
                    }
                    ui.painter().hline(r.x_range(), r.bottom(), (1., c.line));
                    let p = ui.painter();
                    let hit =
                        Rect::from_min_max(r.min + vec2(41., 0.), r.right_bottom() - vec2(w * 0.62, 0.));
                    let title = fit_title(p, &d.title, hit.width() - 23., bold(13.3));
                    p.text(r.min + vec2(45., 18.), Align2::LEFT_CENTER, title, bold(13.3), c.ink);
                    let filename = format!("{} · {}문항", d.filename, d.question_count);
                    p.text(
                        r.min + vec2(45., 40.),
                        Align2::LEFT_CENTER,
                        fit_title(p, &filename, hit.width() - 24., normal(12.)),
                        normal(12.),
                        c.muted,
                    );
                    ph::draw(p, r.left_center() + vec2(w * 0.373, 0.), ph::ARROW_RIGHT, 15., c.muted);
                    let caption =
                        if active { template.unwrap_or(&d.template_name) } else { &d.template_name };
                    p.text(
                        r.left_center() + vec2(w * 0.788, 0.),
                        Align2::LEFT_CENTER,
                        fit_title(p, caption, w * 0.207, normal(12.9)),
                        normal(12.9),
                        c.strong,
                    );
                    if Self::check_mark(ui, r, active, &d.id, &d.title)
                        || ui
                            .interact(hit, ui.scope_id().with(("doc-name", &d.id)), Sense::click())
                            .on_hover_text(&filename)
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                    {
                        if active {
                            b.checked.retain(|k| k != &d.id);
                        } else {
                            b.checked.push(d.id.clone());
                        }
                    }
                    let input =
                        Rect::from_center_size(r.left_center() + vec2(w * 0.586, 0.), vec2(w * 0.38, 32.));
                    let mut name = if let Some(k) = selected {
                        b.titles.get(&d.id).cloned().unwrap_or_else(|| {
                            if b.pattern.trim().is_empty() {
                                d.title.clone()
                            } else {
                                batch_title(b.pattern.trim(), &d.title, &d.filename, k + 1)
                            }
                        })
                    } else {
                        d.title.clone()
                    };
                    let mut entry =
                        ui.new_child(UiBuilder::new().max_rect(input).layout(Layout::top_down(Align::Min)));
                    if !active {
                        entry.disable();
                    }
                    let response = entry.add(
                        TextEdit::singleline(&mut name)
                            .id_salt(("title", &d.id))
                            .char_limit(180)
                            .frame(input_frame().inner_margin(Margin::symmetric(11, 7)))
                            .font(normal(13.1))
                            .desired_width(f32::INFINITY),
                    );
                    if response.changed() {
                        b.titles.insert(d.id.clone(), name);
                    }
                }
            });
        ui.spacing_mut().item_spacing.y = 7.;
    }
    pub(super) fn library_view(&mut self, ui: &mut Ui) {
        self.library_tabs(ui);
        let batch = self.library.tab == 2;
        let archived = self.library.tab == 1;
        if batch {
            ui.label(muted("일괄 변경은 이 PC의 복구본에 적용됩니다. 파일에 반영하려면 개별 저장하거나 ZIP으로 받으세요."));
            self.batch_options(ui);
        } else if !archived {
            self.dropzone(ui);
        }
        let key = self.library.filter.trim().to_lowercase();
        let docs: Vec<_> = self
            .library
            .docs
            .iter()
            .filter(|d| match self.library.tab {
                3 => d.unsaved,
                4 => d.path.is_none(),
                _ => true,
            })
            .filter(|d| {
                key.is_empty()
                    || d.title.to_lowercase().contains(&key)
                    || d.filename.to_lowercase().contains(&key)
                    || d.template_name.to_lowercase().contains(&key)
            })
            .cloned()
            .collect();
        self.library_filter(ui, docs.len());
        // Reserve the footer before allocating the independently scrolling list.
        let available = (ui.clip_rect().bottom() - ui.cursor().top() - 80.).clamp(66., 423.);
        if docs.is_empty() {
            let (r, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), available.min(114.)), Sense::hover());
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                if key.is_empty() {
                    "이곳에 저장된 문서가 없습니다."
                } else {
                    "검색 결과가 없습니다."
                },
                normal(13.3),
                colors().muted,
            );
        } else if batch {
            self.batch_table(ui, &docs);
        } else {
            let h = (available / 66.).floor() * 66.;
            ui.spacing_mut().item_spacing.y = 0.;
            ScrollArea::vertical()
                .id_salt(("file-list", archived))
                .min_scrolled_height(66.)
                .max_height(h)
                .auto_shrink([false, true])
                .show_rows(ui, 66., docs.len(), |ui, range| {
                    for i in range {
                        let d = &docs[i];
                        ui.push_id(&d.id, |ui| self.file_row(ui, d, archived));
                    }
                });
            ui.spacing_mut().item_spacing.y = 7.;
        }
        if batch {
            self.batch_footer(ui);
        } else {
            ui.add_space(7.);
            bottom(ui, |ui| {
                if button(ui, ph::STACK, "일괄 편집", 107., 37., Kind::Accent).clicked() {
                    self.library.tab = 2;
                    self.library.filter.clear();
                    self.act(Self::refresh_library);
                }
                if button(ui, ph::FILE_PLUS, "새 문서", 92., 37., Kind::Border).clicked() {
                    self.new_prompt();
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.label(muted(keys(if archived {
                        "보관한 문서를 복원해 다시 편집할 수 있습니다."
                    } else {
                        "Ctrl+S로 파일에 저장합니다. 자동 저장은 이 PC에만 적용됩니다."
                    })));
                });
            });
        }
    }
    fn batch_footer(&mut self, ui: &mut Ui) {
        let b = &self.library;
        let n = b.checked.len();
        let has_changes = !b.pattern.trim().is_empty()
            || !b.font.is_empty()
            || !b.preset.is_empty()
            || !b.size.is_empty()
            || b.checked.iter().any(|k| b.titles.contains_key(k));
        let valid = (1..=100).contains(&n);
        let done = b.undo_group.is_some() && !has_changes;
        if n > 100 {
            ui.colored_label(
                colors().danger,
                "한 번에 100개까지 선택할 수 있습니다. 일부 문서의 선택을 해제해 주세요.",
            );
        }
        ui.add_space(10.);
        bottom(ui, |ui| {
            if done {
                if button(ui, "", "완료", 70., 37., Kind::Accent).clicked() {
                    self.close_dialog();
                }
            } else if ui
                .add_enabled_ui(valid && has_changes, |ui| {
                    button(ui, ph::CHECK, &format!("{n}개 변경 적용"), 130., 37., Kind::Accent)
                })
                .inner
                .clicked()
            {
                self.act(Self::apply_batch);
            }
            if ui
                .add_enabled_ui(valid && !has_changes, |ui| {
                    button(ui, ph::DOWNLOAD_SIMPLE, "선택 파일 받기", 129., 37., Kind::Border)
                })
                .inner
                .on_hover_text(if has_changes {
                    "문서에 변경 내용을 먼저 적용하세요."
                } else {
                    "선택한 파일을 하나의 ZIP으로 저장합니다."
                })
                .clicked()
            {
                let fmt = match self.library.format.as_str() {
                    "pdf" => Format::PlainPdf,
                    _ => Format::Arbor,
                };
                self.act(|s| s.bundle(fmt));
            }
            ui.allocate_ui_with_layout(vec2(124., 37.), Layout::top_down(Align::Min), |ui| {
                ui.set_width(124.);
                select_option(
                    ui,
                    "bundle-format",
                    &mut self.library.format,
                    &[("", "ARBOR"), ("pdf", "PDF")],
                    37.,
                );
            });
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.label(RichText::new(format!("{n}개")).font(bold(13.4)).color(colors().green));
                ui.label(muted("선택"));
            });
        });
    }
}

#[test]
fn recent_documents_footer_fits_small_windows() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let lib = Library::open(temp.path())?;
    let doc = lib.startup()?;
    for n in 0..8 {
        lib.create(&format!("QA {n}"), false)?;
    }
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, lib, doc, None, Default::default());
    editor.refresh_library()?;
    editor.modal = Dialog::Library;
    for size in [vec2(880., 490.), vec2(920., 560.), vec2(1280., 900.)] {
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let mut frame =
            || ctx.run_ui(RawInput { screen_rect: Some(screen), ..Default::default() }, |_| editor.dialogs());
        for _ in 0..3 {
            frame().textures_delta.clear();
        }
        let mut output = frame();
        output.textures_delta.clear();
        let button = output.shapes.iter().rev().find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == "일괄 편집" => {
                Some((s.clip_rect, t.visual_bounding_rect().center()))
            }
            _ => None,
        });
        let (clip, center) = button.expect("recent documents footer");
        assert!(center.y > screen.center().y, "expected the footer, not the tab");
        assert!(
            clip.intersect(screen).contains_rect(Rect::from_center_size(center, vec2(10., 36.))),
            "{size:?} {clip:?} {center:?}"
        );
    }
    Ok(())
}
