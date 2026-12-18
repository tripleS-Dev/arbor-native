use super::*;
use arbor_native::{boxes, model::MAX_TEXT};
use regex::{Regex, RegexBuilder};
type Hit = (usize, Range<usize>);

fn search(q: &Query) -> Option<Regex> {
    if q.find.is_empty() {
        return None;
    }
    RegexBuilder::new(&regex::escape(&q.find)).case_insensitive(!q.case).build().ok()
}
fn matches(p: &Project, re: &Regex) -> Vec<Hit> {
    let mut out = vec![];
    for (i, r) in p.regions.iter().enumerate() {
        let (mut byte, mut pos) = (0, 0);
        for m in re.find_iter(&r.text) {
            let start = pos + r.text[byte..m.start()].chars().count();
            pos = start + m.as_str().chars().count();
            byte = m.end();
            out.push((i, start..pos));
            if out.len() >= 10_000 {
                return out;
            }
        }
    }
    out
}
impl Editor {
    pub(super) fn find_view(&mut self, ui: &mut Ui) {
        let before = self.query.case;
        ui.horizontal(|ui| {
            label(ui, "찾을 내용");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.checkbox(&mut self.query.case, "대소문자 구분");
            });
        });
        let r = field(ui, "search-text", &mut self.query.find, "문항 본문에서 찾기", 2000);
        if self.dialog_first {
            r.request_focus();
        }
        if before != self.query.case || r.changed() {
            self.query.current = 0;
        }
        ui.add_space(4.);
        label(ui, "바꿀 내용");
        field(ui, "replace-text", &mut self.query.replace, "비워 두면 삭제됩니다", 5000);
        let regex = search(&self.query);
        let found = regex.as_ref().map(|re| matches(&self.doc.project, re)).unwrap_or_default();
        let n = found.len();
        self.query.current = self.query.current.min(n.saturating_sub(1));
        ui.add_space(4.);
        if n == 0 {
            if self.query.find.is_empty() {
                ui.label(muted("수식과 그림 참조를 포함해 모든 문항 본문을 검색합니다."));
            } else {
                ui.label(muted("일치하는 내용이 없습니다."));
            }
            return;
        }
        let advance = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        ui.horizontal(|ui| {
            let count = if n == 10000 { "10,000+".to_owned() } else { n.to_string() };
            ui.label(strong(format!("{} / {}개", self.query.current + 1, count), 14.));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if secondary(ui, ph::ARROW_DOWN, "다음").clicked() || advance {
                    self.query.current = (self.query.current + 1) % n;
                }
                if secondary(ui, ph::ARROW_UP, "이전").clicked() {
                    self.query.current = (self.query.current + n - 1) % n;
                }
            });
        });
        let (i, span) = found[self.query.current].clone();
        if self.selected != Some(i) || self.cursor.as_ref() != Some(&span) {
            self.select(Some(i), true, false);
            self.set_cursor(span.clone());
            self.focus_body = false;
        }
        let text = &self.doc.project.regions[i].text;
        Frame::new().fill(colors().soft).inner_margin(12).corner_radius(7).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(strong(format!("{}번 문항", i + 1), 13.));
            let mut job = egui::text::LayoutJob::default();
            let base =
                egui::TextFormat { font_id: normal(14.), color: colors().strong, ..Default::default() };
            let start = span.start.saturating_sub(45);
            let end = span.end.saturating_add(60);
            job.append(boxes::slice(text, start..span.start), 0., base.clone());
            job.append(
                boxes::slice(text, span.clone()),
                0.,
                egui::TextFormat {
                    background: colors().tint,
                    color: colors().green,
                    font_id: bold(14.),
                    ..Default::default()
                },
            );
            job.append(boxes::slice(text, span.end..end), 0., base);
            ui.label(job);
        });
        bottom(ui, |ui| {
            if primary(ui, "", "바꾸기").clicked() {
                let value = self.query.replace.clone();
                self.act(|s| s.replace_span(span, &value, false));
                self.focus_body = false;
            }
            if secondary(ui, "", "모두 바꾸기").clicked() {
                self.act(|s| {
                    let re = regex.as_ref().unwrap();
                    let mut updated = s.doc.project.clone();
                    let mut changed = 0usize;
                    for q in &mut updated.regions {
                        let mut output = String::new();
                        let mut begin = 0;
                        for m in re.find_iter(&q.text) {
                            output.push_str(&q.text[begin..m.start()]);
                            output.push_str(&s.query.replace);
                            begin = m.end();
                            changed += 1;
                            ensure!(output.len() <= 4 * MAX_TEXT, "바꾸면 본문 길이 제한을 넘습니다.");
                        }
                        if begin != 0 {
                            output.push_str(&q.text[begin..]);
                            ensure!(output.chars().count() <= MAX_TEXT, "바꾸면 본문 길이 제한을 넘습니다.");
                            q.set_text(output);
                        }
                    }
                    updated.validate()?;
                    s.update("", true, |p| *p = updated);
                    s.close_dialog();
                    s.cursor = None;
                    s.notify(format!("{changed}곳을 바꿨습니다. {CMD}+Z로 한 번에 되돌릴 수 있습니다."));
                    Ok(())
                });
            }
            if plain(ui, ph::ARROW_SQUARE_OUT, "문항 열기").clicked() {
                self.close_dialog();
                self.focus_body = true;
            }
        });
    }
}

impl Editor {
    pub(super) fn equation_view(&mut self, ui: &mut Ui) {
        let c = colors();
        let width = ui.available_width();
        let mut changed = self.dialog_first;
        let id = Id::unique("math-source");
        let examples = [
            ("분수", r"\frac{a}{b}"),
            ("거듭제곱", "x^{2}"),
            ("근호", r"\sqrt{x}"),
            ("아래첨자", "x_{1}"),
            ("로그", r"\log_{2} x"),
            ("합", r"\sum_{i=1}^{n} i"),
            ("적분", r"\int_{0}^{1} x\,dx"),
            ("극한", r"\lim_{x\to 0}"),
            ("삼각함수", r"\sin\theta"),
            ("부등호", r"\leq"),
        ];
        let item_width = (width - 28.) / 5.;
        for row in examples.chunks(5) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.;
                for &(name, v) in row {
                    let (rect, resp) = ui.allocate_exact_size(vec2(item_width, 70.), Sense::click());
                    let p = ui.painter();
                    let fg = if resp.hovered() { c.green } else { c.ink };
                    p.rect_filled(rect, 7, if resp.hovered() { c.tint } else { c.soft });
                    if let Some(tex) = self.math_cache.get(&self.ctx, v).texture {
                        let size = tex.resolution_vec2();
                        let k = 0.5_f32.min((item_width - 15.) / size.x).min(34. / size.y);
                        p.image(
                            tex.id(),
                            Rect::from_center_size(rect.center() - vec2(0., 10.), size * k),
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                            fg,
                        );
                    } else {
                        p.text(rect.center() - vec2(0., 10.), Align2::CENTER_CENTER, v, normal(12.), fg);
                    }
                    p.text(
                        rect.center_bottom() - vec2(0., 15.),
                        Align2::CENTER_CENTER,
                        name,
                        normal(11.8),
                        c.strong,
                    );
                    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, name));
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        let mut state = TextEdit::load_state(&self.ctx, id).unwrap_or_default();
                        let end = self.eq.expr.chars().count();
                        let span = state
                            .cursor
                            .char_range()
                            .map(|r| r.as_sorted_char_range())
                            .map(|r| r.start.0.min(end)..r.end.0.min(end))
                            .unwrap_or(end..end);
                        if end - span.len() + v.chars().count() > 16384 {
                            self.notify("수식을 더 짧게 입력하세요.");
                            continue;
                        }
                        self.eq.expr.replace_range(
                            boxes::byte(&self.eq.expr, span.start)..boxes::byte(&self.eq.expr, span.end),
                            v,
                        );
                        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(
                            egui::text::CCursor::new(span.start + v.chars().count()),
                        )));
                        state.store(&self.ctx, id);
                        ui.memory_mut(|m| m.request_focus(id));
                        changed = true;
                    }
                }
            });
        }
        ui.add_space(10.);
        label(ui, "수식 입력 · LaTeX");
        let focused = ui.memory(|m| m.has_focus(id));
        let enter = focused && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        let r = ui.add(
            TextEdit::multiline(&mut self.eq.expr)
                .id(id)
                .desired_width(f32::INFINITY)
                .desired_rows(3)
                .min_size(vec2(0., 86.))
                .frame(input_frame().stroke((1., if focused { c.focus } else { c.stroke })))
                .font(normal(14.))
                .char_limit(16384)
                .hint_text(r"예) \frac{1}{2} + x^2"),
        );
        if self.dialog_first {
            r.request_focus();
        }
        if focused {
            ui.painter().rect_stroke(
                r.rect.expand(1.5),
                8,
                (2.5, c.focus.gamma_multiply(0.15)),
                StrokeKind::Outside,
            );
        }
        changed |= r.changed();
        if changed {
            self.update_math_sample();
        }
        ui.add_space(5.);
        let (r, _) = ui.allocate_exact_size(vec2(width, 100.), Sense::hover());
        ui.painter().rect_filled(r, 7, c.soft);
        if let Some(t) = &self.eq.sample {
            let size = t.resolution_vec2();
            let k = (0.62_f32).min((width - 26.) / size.x).min(80. / size.y);
            ui.painter().image(
                t.id(),
                Rect::from_center_size(r.center(), size * k),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                c.ink,
            );
        } else if self.eq.issue.is_empty() {
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                "수식을 입력하면 여기에 표시됩니다.",
                normal(13.),
                c.muted,
            );
        } else {
            let field = ui.interact(r, ui.scope_id().with("math-error"), Sense::hover());
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                "수식 기호나 괄호를 확인해 주세요.",
                normal(13.),
                c.danger,
            );
            field.on_hover_text(&self.eq.issue);
        }
        ui.add_space(4.);
        toggle(ui, "별도 줄에 넣기", &mut self.eq.block);
        if self.eq.stale {
            ui.colored_label(c.danger,"편집 중인 수식이 다른 곳에서 바뀌었습니다. 입력한 수식을 복사한 뒤 최신 수식을 다시 열어 주세요.");
        }
        ui.add_space(8.);
        bottom(ui, |ui| {
            let enabled = self.eq.sample.is_some() && !self.eq.stale;
            let caption = if self.eq.replacing { "수식 변경" } else { "수식 삽입" };
            let apply =
                ui.add_enabled_ui(enabled, |ui| button(ui, "", caption, 79., 37., Kind::Accent)).inner;
            if enabled && (apply.clicked() || enter) {
                self.act(|s| {
                    let raw = &s.question().context("문항을 선택하세요.")?.text;
                    let (span, val) = equation_edit(raw, &s.eq);
                    s.replace_span(span, &val, false)?;
                    s.close_dialog();
                    Ok(())
                });
            }
            if button(ui, "", "취소", 53., 37., Kind::Border).clicked() {
                self.close_dialog();
            }
            if self.eq.stale && plain(ui, ph::COPY, "수식 복사").clicked() {
                self.ctx.copy_text(self.eq.expr.clone());
            }
        });
    }
    fn update_math_sample(&mut self) {
        self.eq.sample = None;
        self.eq.issue.clear();
        if self.eq.expr.trim().is_empty() {
            return;
        }
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::ui::rich::math_image(self.eq.expr.trim())
        })) {
            Ok(Ok(pic)) => {
                self.eq.sample = Some(self.ctx.load_texture("equation", pic, TextureOptions::LINEAR))
            }
            Ok(Err(e)) => self.eq.issue = format!("{e:#}"),
            Err(_) => self.eq.issue = "수식이 너무 복잡합니다. 기호를 확인하세요.".into(),
        }
    }
}

impl Editor {
    pub(super) fn compare_view(&mut self, ui: &mut Ui) {
        let Some(i) = self.selected.filter(|i| *i < self.doc.project.regions.len()) else {
            self.close_dialog();
            return;
        };
        let screen = self.ctx.content_rect();
        let h = (screen.height() * 0.70).min(660.).min(screen.height() - 219.).max(275.);
        let c = colors();
        let width = ui.available_width();
        let (body, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
        let mid = body.min.x + (width + 50.) * 1.16 / 2.16 - 25.;
        let left = Rect::from_min_max(body.min, pos2(mid, body.bottom()));
        let right = Rect::from_min_max(pos2(mid, body.top()), body.max);
        let paint = ui.painter().with_clip_rect(ui.ctx().content_rect());
        let full = body.expand2(vec2(25., 0.));
        paint.rect_filled(Rect::from_min_max(full.min, left.max), 0, c.desk);
        paint.hline(full.x_range(), full.top(), (1., c.line));
        paint.vline(mid, body.y_range(), (1., c.line));
        paint.hline(full.x_range(), full.bottom(), (1., c.line));
        let left = left.shrink2(vec2(0., 18.));
        let right = right.shrink2(vec2(0., 18.));
        let mut original = ui.new_child(UiBuilder::new().max_rect(left).layout(Layout::top_down(Align::Min)));
        let mut input = ui.new_child(UiBuilder::new().max_rect(right).layout(Layout::top_down(Align::Min)));
        ScrollArea::vertical()
            .id_salt(("compare", i))
            .auto_shrink([false, false])
            .max_height(left.height())
            .show(&mut original, |ui| {
                ui.set_width(left.width() - 24.);
                self.preview_column(ui, i);
            });
        ScrollArea::vertical()
            .id_salt(("review", i))
            .auto_shrink([false, false])
            .max_height(right.height())
            .show(&mut input, |ui| {
                Frame::new().inner_margin(Margin { left: 24, ..Default::default() }).show(ui, |ui| {
                    ui.set_width(right.width() - 24.);
                    ui.label(strong("문항 본문", 14.6));
                    ui.add_space(5.);
                    self.question_input(ui, true);
                    ui.add_space(10.);
                    self.question_notes(ui, i);
                });
            });
        ui.add_space(7.);
        let next = i + 1 < self.doc.project.regions.len();
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(vec2(118., 37.), Layout::right_to_left(Align::Center), |ui| {
                self.question_nav(ui)
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 9.;
                if button(
                    ui,
                    ph::CHECK,
                    if next { "검수 후 다음 문항" } else { "검수 마치기" },
                    0.,
                    37.,
                    Kind::Accent,
                )
                .clicked()
                {
                    if !self.doc.project.regions[i].info.reviewed {
                        self.update("", false, |p| p.regions[i].info.reviewed = true);
                    }
                    if next {
                        self.select(Some(i + 1), true, true);
                        self.scroll_list = true;
                    } else {
                        self.act(|s| {
                            s.flush()?;
                            s.close_dialog();
                            Ok(())
                        });
                    }
                }
                if button(ui, "", "닫기", 54., 37., Kind::Border).clicked() {
                    self.close_dialog();
                }
            });
        });
    }
    fn preview_column(&mut self, ui: &mut Ui, i: usize) {
        let c = colors();
        if let Some(err) = &self.comparison.problem {
            ui.label(strong("원본 이미지", 14.));
            ui.colored_label(c.warning, err);
        }
        if let Some(tex) = self.comparison.source.clone() {
            ui.horizontal(|ui| {
                ui.label(strong("원본 이미지", 14.5));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let z = &mut self.comparison.zoom;
                    if ui
                        .add_enabled_ui(*z < 300, |ui| tool(ui, ph::PLUS, "원본 확대", false))
                        .inner
                        .clicked()
                    {
                        *z = (*z + 20).min(300);
                    }
                    ui.label(muted(format!("{z}%")));
                    if ui
                        .add_enabled_ui(*z > 80, |ui| tool(ui, ph::MINUS, "원본 축소", false))
                        .inner
                        .clicked()
                    {
                        *z = z.saturating_sub(20).max(80);
                    }
                    if self.comparison.crop.is_some() && secondary(ui, ph::CROP, "선택 영역 삽입").clicked()
                    {
                        self.act(Self::apply_crop);
                    }
                });
            });
            Frame::new().inner_margin(13).corner_radius(8).stroke((1., c.stroke)).fill(Color32::WHITE).show(
                ui,
                |ui| {
                    let width = ui.available_width();
                    ui.set_width(width);
                    ScrollArea::both()
                        .id_salt(("source-image", i))
                        .auto_shrink([false, true])
                        .max_height(395.)
                        .show(ui, |ui| {
                            let size = tex.resolution_vec2();
                            let k = width * self.comparison.zoom as f32 / (100. * size.x);
                            let (r, _) = ui
                                .allocate_exact_size(vec2(width.max(size.x * k), size.y * k), Sense::hover());
                            let paper = Rect::from_center_size(r.center(), size * k);
                            ui.painter().image(
                                tex.id(),
                                paper,
                                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                Color32::WHITE,
                            );
                            let resp = ui
                                .interact(
                                    paper,
                                    ui.scope_id().with(("crop-source", i)),
                                    Sense::click_and_drag(),
                                )
                                .on_hover_cursor(CursorIcon::Crosshair);
                            if resp.clicked() {
                                self.comparison.crop = None;
                            }
                            if resp.drag_started() {
                                self.comparison.start = ui.input(|s| s.pointer.press_origin());
                            }
                            if (resp.dragged() || resp.drag_stopped())
                                && let (Some(start), Some(end)) =
                                    (self.comparison.start, resp.interact_pointer_pos())
                            {
                                let section = Rect::from_two_pos(start, end).intersect(paper);
                                let a = section.min - paper.min;
                                let b = section.max - paper.min;
                                self.comparison.crop = (section.width() > 4. && section.height() > 4.)
                                    .then_some([
                                        a.x / paper.width(),
                                        a.y / paper.height(),
                                        b.x / paper.width(),
                                        b.y / paper.height(),
                                    ]);
                            }
                            if let Some([x, y, x1, y1]) = self.comparison.crop {
                                let rect = Rect::from_min_max(
                                    paper.min + vec2(x * paper.width(), y * paper.height()),
                                    paper.min + vec2(x1 * paper.width(), y1 * paper.height()),
                                );
                                ui.painter().rect_filled(
                                    rect,
                                    1,
                                    Color32::from_rgba_unmultiplied(51, 182, 113, 36),
                                );
                                ui.painter().rect_stroke(rect, 1, (2., c.green), StrokeKind::Inside);
                            }
                            resp.on_hover_text("원본의 일부를 드래그해 본문에 그림으로 넣을 수 있습니다.");
                        });
                },
            );
            ui.add_space(12.);
        }
        ui.label(strong("인쇄 미리보기", 14.5));
        ui.add_space(6.);
        Frame::new()
            .inner_margin(Margin::symmetric(20, 18))
            .corner_radius(8)
            .stroke((1., c.stroke))
            .fill(Color32::WHITE)
            .show(ui, |ui| {
                let width = ui.available_width();
                ui.set_width(width);
                if let Some(book) = self.worker.book.clone()
                    && let Some((pg, slot)) = book.locate_id(&self.doc.project.regions[i].id)
                    && let Some(texture) = self.worker.texture(pg, 2064)
                {
                    let uv = Rect::from_min_size(
                        pos2((slot.x / 2480.) as f32, (slot.y / 3508.) as f32),
                        vec2(
                            (slot.w / 2480.) as f32,
                            ((book.heights[slot.index] + 62.).min(slot.h) / 3508.) as f32,
                        ),
                    );
                    let h = (width * uv.height() / uv.width() * 3508. / 2480.).max(1.);
                    let (r, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
                    ui.painter().image(texture.id(), r, uv, Color32::WHITE);
                } else if let Some(e) = &self.worker.problem {
                    ui.colored_label(c.danger, e);
                } else {
                    ui.spinner();
                }
            });
        if let Some(book) = self.worker.book.as_ref() {
            for issue in book.issues.iter().filter(|e| e.index == i) {
                ui.colored_label(c.danger, &issue.message);
            }
        }
        let ocr = self.doc.project.regions[i].ocr();
        let original = ["markdown", "raw_text"]
            .into_iter()
            .find_map(|k| ocr[k].as_str().filter(|v| !v.trim().is_empty()))
            .map(str::to_owned);
        if let Some(s) = original {
            ui.add_space(9.);
            CollapsingHeader::new("OCR 원문 보기").id_salt(("ocr", i)).show(ui, |ui| {
                ui.add(Label::new(RichText::new(&s).font(normal(13.5))).wrap().selectable(true));
                if secondary(ui, "", "원문을 본문에 적용").clicked() {
                    self.act(|s2| {
                        ensure!(s.chars().count() <= MAX_TEXT, "원문 길이가 10만 자를 초과합니다.");
                        s2.update("", true, |p| p.regions[i].set_text(s));
                        s2.set_cursor(0..0);
                        Ok(())
                    });
                }
            });
        }
    }
    fn apply_crop(&mut self) -> Result<()> {
        let [l, t, r, b] = self.comparison.crop.context("그림 영역을 골라 주세요.")?;
        let source =
            self.doc.assets.source(&self.doc.project, self.question().context("문항을 선택하세요.")?)?;
        let w = source.width() as f32;
        let h = source.height() as f32;
        let x = (l * w) as u32;
        let y = (t * h) as u32;
        let width = ((r * w).ceil() as u32).min(source.width()).saturating_sub(x);
        let height = ((b * h).ceil() as u32).min(source.height()).saturating_sub(y);
        ensure!(width > 0 && height > 0, "선택한 영역이 너무 작습니다.");
        self.insert_image(source.crop_imm(x, y, width, height), None)?;
        self.comparison.crop = None;
        Ok(())
    }
}

// Keep source delimiters independent of the user's line-placement choice.
fn equation_edit(raw: &str, eq: &Equation) -> (Range<usize>, String) {
    let mut span = eq.span.clone();
    let old = boxes::slice(raw, span.clone());
    let expr = eq.expr.trim();
    let (open, close) = match old {
        v if eq.replacing && v.starts_with(r"\[") => (r"\[", r"\]"),
        v if eq.replacing && v.starts_with(r"\(") => (r"\(", r"\)"),
        v if (eq.replacing && v.starts_with("$$")) || expr.contains('\n') => ("$$", "$$"),
        _ => ("$", "$"),
    };
    let mut val = format!("{open}{expr}{close}");
    if eq.block == eq.was_block {
        return (span, val);
    }
    let before = &raw[..boxes::byte(raw, span.start)];
    let after = &raw[boxes::byte(raw, span.end)..];
    if eq.block {
        let newline = if raw.contains("\r\n") { "\r\n" } else { "\n" };
        if !before.rsplit('\n').next().unwrap().trim().is_empty() {
            val.insert_str(0, newline);
        }
        if !after.split('\n').next().unwrap().trim().is_empty() {
            val.push_str(newline);
        }
    } else {
        // Join the entire formula list, preserving other formulas and punctuation.
        let left = before.rsplit('\n').next().unwrap();
        let right = after.split('\n').next().unwrap().trim_end_matches('\r');
        let prefix = &before[..before.len() - left.len()];
        let suffix = &after[right.len()..];
        if let Some(prev) = prefix.strip_suffix('\n') {
            let prev = prev.trim_end_matches('\r');
            if !prev.rsplit('\n').next().unwrap().trim().is_empty() {
                span.start -= before[prev.len()..].chars().count();
                val.insert_str(0, left);
                if !prev.ends_with(char::is_whitespace) && !left.starts_with(char::is_whitespace) {
                    val.insert(0, ' ');
                }
            }
        }
        if let Some(next) = suffix.strip_prefix("\r\n").or_else(|| suffix.strip_prefix('\n'))
            && !next.split('\n').next().unwrap().trim().is_empty()
        {
            span.end += right.chars().count() + suffix.len() - next.len();
            val.push_str(right);
            if next.starts_with(|c: char| c.is_alphanumeric()) && !right.ends_with(char::is_whitespace) {
                val.push(' ');
            }
        }
    }
    (span, val)
}

#[cfg(test)]
mod math_tests {
    use super::*;
    fn change(raw: &str, block: bool) -> String {
        let m = boxes::equations(raw).remove(0);
        let eq = Equation {
            expr: "z".into(),
            replacing: true,
            block,
            was_block: m.block,
            span: raw[..m.bytes.start].chars().count()..raw[..m.bytes.end].chars().count(),
            ..Default::default()
        };
        let (span, value) = equation_edit(raw, &eq);
        let mut result = raw.to_string();
        result.replace_range(boxes::byte(raw, span.start)..boxes::byte(raw, span.end), &value);
        result
    }
    #[test]
    fn placement_changes_only_requested_breaks() {
        assert_eq!(change("함수🎋 $$x$$의 값", false), "함수🎋 $$z$$의 값");
        assert_eq!(change("함수\n$x$의 값", true), "함수\n$z$\n의 값");
        assert_eq!(change("함수\n$x$\n의 값", true), "함수\n$z$\n의 값");
        assert_eq!(change("값🎋\r\n\\[x\\], $y$\r\n확인", false), "값🎋 \\[z\\], $y$ 확인");
        assert_eq!(change("앞\n\n$x$\n\n뒤", false), "앞\n\n$z$\n\n뒤");
    }
}
