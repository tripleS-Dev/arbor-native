use super::*;
use arbor_native::boxes::equations;
use regex::Regex;
use std::sync::LazyLock;

pub(super) fn excerpt(q: &Region) -> String {
    static FORM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\[a-zA-Z]+|\{|\}|\\,").unwrap());
    let line = q.text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    if line.is_empty() {
        return if q.has_source() { "원본 이미지".into() } else { "새 문항".into() };
    }
    let line: String = line.chars().take(140).collect();
    let mut s = String::new();
    let mut pos = 0;
    for m in equations(&line) {
        s.push_str(&line[pos..m.bytes.start]);
        let latex = &line[m.inner];
        if latex.chars().count() > 28 {
            s.push('…');
        } else {
            s.push_str(&FORM.replace_all(latex, |c: &regex::Captures<'_>| match &c[0] {
                r"\log" => "log",
                r"\times" => "×",
                r"\sqrt" => "√",
                r"\le" | r"\leq" => "≤",
                r"\ge" | r"\geq" => "≥",
                r"\pi" => "π",
                r"\theta" => "θ",
                r"\sin" => "sin",
                r"\cos" => "cos",
                r"\tan" => "tan",
                r"\infty" => "∞",
                r"\int" => "∫",
                r"\frac" | r"\dfrac" => "분수 ",
                _ => "",
            }));
        }
        pos = m.bytes.end;
    }
    s.push_str(&line[pos..]);
    s.replace(['#', '*', '$'], "").replace("<u>", "").replace("</u>", "").trim().to_owned()
}
impl Editor {
    pub(super) fn navigator(&mut self, ui: &mut Ui) {
        let c = colors();
        let width = (ui.ctx().content_rect().width() * 0.1425).clamp(183., 218.).round();
        Panel::left("navigator")
            .exact_size(width)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(c.sidebar))
            .show(ui, |ui| {
                let outer = ui.max_rect();
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.;
                let (tabs, _) = ui.allocate_exact_size(vec2(width, 51.), Sense::hover());
                ui.painter().rect_filled(tabs, 0, c.surface);
                ui.painter().hline(tabs.x_range(), tabs.bottom() - 0.5, (1., c.line));
                ui.painter().vline(outer.right() - 0.5, outer.y_range(), (1., c.stroke));
                let w = (width - 29.) / 2.;
                for (order, (caption, n, tab)) in
                    [("페이지", self.total, 1), ("문항", self.doc.project.regions.len(), 0)]
                        .into_iter()
                        .enumerate()
                {
                    let rect = Rect::from_min_size(
                        tabs.min + vec2(12. + order as f32 * (w + 5.), 0.),
                        vec2(w, tabs.height()),
                    );
                    let resp = ui.interact(rect, ui.scope_id().with(("navigation", tab)), Sense::click());
                    let active = self.sidebar_tab == tab;
                    let fg = if active || resp.hovered() { c.green } else { c.muted };
                    let size = ui.painter().layout_no_wrap(caption.into(), bold(13.5), fg).size().x;
                    let badge = (n.to_string().len() as f32 * 6.3 + 10.).max(17.);
                    let left = rect.center().x - (size + badge + 4.) * 0.5;
                    ui.painter().text(
                        pos2(left, rect.center().y),
                        Align2::LEFT_CENTER,
                        caption,
                        bold(13.5),
                        fg,
                    );
                    let tag = Rect::from_center_size(
                        pos2(left + size + 4. + badge * 0.5, rect.center().y),
                        vec2(badge, 17.),
                    );
                    ui.painter().rect_filled(tag, 5, if active { c.tint } else { c.hover });
                    ui.painter().text(tag.center(), Align2::CENTER_CENTER, n.to_string(), normal(11.5), fg);
                    if active {
                        ui.painter().hline(
                            rect.left() + 3.0..=rect.right() - 3.,
                            rect.bottom() - 1.,
                            (2., c.green),
                        );
                    }
                    resp.widget_info(|| WidgetInfo::selected(egui::Role::Tab, true, active, caption));
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.sidebar_tab = tab;
                        self.scroll_list = true;
                    }
                }
                let h = (ui.available_height() - 60.).max(96.);
                ui.allocate_ui_with_layout(vec2(width, h), Layout::top_down(Align::Min), |ui| {
                    ui.set_height(h);
                    ui.set_width(width);
                    if self.sidebar_tab == 0 {
                        Frame::new().inner_margin(Margin::symmetric(11, 7)).show(ui, |ui| {
                            ui.set_width(width - 22.);
                            self.question_list(ui);
                        });
                    } else {
                        self.thumbnails(ui);
                    }
                });
                let (bottom, _) = ui.allocate_exact_size(vec2(width, 60.), Sense::hover());
                ui.painter().rect_filled(bottom, 0, c.surface);
                ui.painter().hline(bottom.x_range(), bottom.top() + 0.5, (1., c.line));
                let mut controls = ui.new_child(
                    UiBuilder::new()
                        .max_rect(bottom.shrink2(vec2(18., 13.)))
                        .layout(Layout::top_down(Align::Center)),
                );
                if self.sidebar_tab == 0 {
                    if button(&mut controls, ph::PLUS, "문항 추가", width - 36., 34., Kind::Border).clicked()
                    {
                        self.structure("add", None);
                    }
                } else if button(
                    &mut controls,
                    ph::FOLDERS,
                    "최근 문서 및 복구",
                    width - 36.,
                    34.,
                    Kind::Border,
                )
                .clicked()
                {
                    self.act(Self::open_library);
                }
                ui.painter().vline(outer.right() - 0.5, outer.y_range(), (1., c.stroke));
            });
    }
    fn question_list(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        ui.spacing_mut().item_spacing.y = 6.;
        let response = field(ui, "questions-filter", &mut self.question_filter, "문항 검색", 180);
        if response.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.question_filter.clear();
        }
        let status = if self.only_unreviewed {
            "검수 전"
        } else if self.only_reviewed {
            "검수 완료"
        } else {
            "모든 문항"
        };
        let show = drop_control(ui, status, width, 31.);
        Popup::menu(&show).width(width).show(|ui| {
            for (index, label) in ["모든 문항", "검수 전", "검수 완료"].iter().enumerate() {
                if ui.selectable_label(status == *label, *label).clicked() {
                    self.only_unreviewed = index == 1;
                    self.only_reviewed = index == 2;
                    ui.close();
                }
            }
        });
        let total = self.doc.project.regions.len();
        let done = self.doc.project.regions.iter().filter(|q| q.info.reviewed).count();
        let filter = self.question_filter.trim().to_lowercase();
        let indices: Vec<_> = self
            .doc
            .project
            .regions
            .iter()
            .enumerate()
            .filter_map(|(i, q)| {
                if (self.only_unreviewed && q.info.reviewed) || (self.only_reviewed && !q.info.reviewed) {
                    return None;
                }
                if filter.is_empty()
                    || (i + 1).to_string() == filter
                    || q.text.to_lowercase().contains(&filter)
                    || q.info.note.to_lowercase().contains(&filter)
                {
                    Some(i)
                } else {
                    None
                }
            })
            .collect();
        let mut pages = vec![None; total];
        if let Some(book) = &self.worker.book {
            for (n, pg) in book.sheets.iter().enumerate() {
                for slot in &pg.slots {
                    if let Some(entry) = book.index_in(&self.doc.project, slot).and_then(|i| pages.get_mut(i))
                    {
                        *entry = Some(n + 1);
                    }
                }
            }
        }
        let mut click = None;
        let mods = ui.input(questions::click_modifiers);
        let mut target = None;
        let mut review = None;
        let h = (ui.available_height() - 4.).max(70.);
        let mut area = ScrollArea::vertical()
            .id_salt(("question-list", &self.doc.id))
            .auto_shrink([false, false])
            .max_height(h);
        if self.scroll_list {
            self.scroll_list = false;
            if let Some(i) = self.selected
                && let Some(row) = indices.iter().position(|n| *n == i)
            {
                area = area.vertical_scroll_offset((row as f32 * 59. - h * 0.38).max(0.));
            }
        }
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            if indices.is_empty() {
                area.show(ui, |ui| {
                    ui.add_space(25.);
                    ui.vertical_centered(|ui| {
                        ui.label(muted(if self.only_unreviewed && done == total {
                            "모든 문항을 검수했습니다."
                        } else {
                            "표시할 문항이 없습니다."
                        }));
                    });
                });
            } else {
                area.show_rows(ui, 57., indices.len(), |ui, rows| {
                    for row in rows {
                        let i = indices[row];
                        let q = &self.doc.project.regions[i];
                        let selected = self.selection.items.contains(&i);
                        let (r, _) = ui.allocate_exact_size(
                            vec2((ui.available_width() - 1.).max(96.), 57.),
                            Sense::hover(),
                        );
                        // A remote reorder can land between pointer down and
                        // pointer up. Track the document and question, not the row.
                        let res = ui.interact(
                            r,
                            Id::unique(("question-row", &self.doc.id, &q.id)),
                            Sense::click_and_drag(),
                        );
                        let title = excerpt(q);
                        res.widget_info(|| {
                            WidgetInfo::selected(
                                egui::Role::ListItem,
                                true,
                                selected,
                                format!("{}번 {title}", i + 1),
                            )
                        });
                        let painter = ui.painter_at(r);
                        if selected || res.hovered() {
                            painter.rect_filled(
                                r,
                                7,
                                if selected { colors().tint } else { Color32::from_rgb(239, 243, 241) },
                            );
                        }
                        let color = if selected { colors().green } else { colors().ink };
                        let rank = pos2(r.left() + 8., r.top() + 17.);
                        painter.text(
                            rank,
                            Align2::LEFT_CENTER,
                            format!("{:02}", i + 1),
                            bold(14.),
                            if selected { colors().green } else { colors().muted },
                        );
                        let x = r.left() + if i >= 99 { 43. } else { 36. };
                        let title = fit_title(&painter, &title, r.right() - x - 27., bold(13.5));
                        painter.text(pos2(x, rank.y), Align2::LEFT_CENTER, title, bold(13.5), color);
                        let mut detail =
                            pages[i].map(|n| format!("{n}쪽")).unwrap_or_else(|| "배치 중".into());
                        if let Some(score) = q.info.score {
                            detail += &format!("   ·   {score}점");
                        }
                        if !q.info.note.trim().is_empty() {
                            detail += "   ·   메모";
                        }
                        painter.text(
                            pos2(x, r.top() + 37.),
                            Align2::LEFT_CENTER,
                            detail,
                            normal(12.2),
                            colors().muted,
                        );
                        let c = pos2(r.right() - 14., rank.y + 1.);
                        let done = q.info.reviewed;
                        if done {
                            painter.circle_filled(c, 7., colors().green);
                            ph::draw(&painter, c, ph::CHECK, 11., colors().on_primary);
                        } else {
                            painter.circle_stroke(c, 5.2, (1.1, Color32::from_rgb(177, 193, 186)));
                        }
                        if !selected {
                            painter.hline(
                                r.left() + 8.0..=r.right() - 8.,
                                r.bottom() - 0.5,
                                (1., colors().line),
                            );
                        }
                        if res.clicked() {
                            if !mods.shift
                                && !mods.ctrl
                                && !mods.command
                                && res.interact_pointer_pos().is_some_and(|p| p.distance(c) < 11.)
                            {
                                review = Some(i);
                            } else {
                                click = Some(i);
                            }
                        }
                        if res.drag_started() {
                            self.dragging = Some(q.id.clone());
                        }
                        if self.dragging.is_some()
                            && ui.rect_contains_pointer(r)
                            && let Some(from) =
                                self.dragging.as_deref().and_then(|id| self.doc.project.question(id).ok())
                            && from != i
                        {
                            target = Some(i);
                            let at = if from < i { r.bottom() - 2. } else { r.top() + 1. };
                            painter.hline(r.x_range(), at, (2.5, colors().green));
                        }
                        if let Some(pos) = ui.ctx().pointer_hover_pos()
                            && res.hovered()
                            && pos.distance(c) < 11.
                        {
                            res.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(if done {
                                "검수 완료 해제"
                            } else {
                                "검수 완료"
                            });
                        } else {
                            res.on_hover_cursor(if self.dragging.is_some() {
                                CursorIcon::Grabbing
                            } else {
                                CursorIcon::PointingHand
                            });
                        }
                    }
                });
            }
        });
        if let Some(i) = click {
            self.click_question(i, mods, Some(&indices));
        }
        if let Some(i) = review {
            self.update("", false, |p| p.regions[i].info.reviewed = !p.regions[i].info.reviewed);
        }
        if ui.input(|i| i.pointer.primary_released())
            && let Some(key) = self.dragging.take()
            && let Ok(from) = self.doc.project.question(&key)
            && let Some(to) = target
        {
            self.select(Some(from), false, false);
            self.structure("move", Some(to + 1));
        }
    }
    fn thumbnails(&mut self, ui: &mut Ui) {
        let c = colors();
        let w = (ui.available_width() - 72.).clamp(100., 135.).round();
        let h = (w * 3508. / 2480.).round();
        let ppp = ui.ctx().pixels_per_point();
        let mut dest = None;
        let mut scroll = ScrollArea::vertical()
            .id_salt(("thumbs", &self.doc.id))
            .max_height(ui.available_height())
            .auto_shrink([false, false]);
        if self.nav_page != Some(self.page) || self.scroll_list {
            self.scroll_list = false;
            let top = self.page as f32 * (h + 48.) + 21.;
            let end = top + h + 34.;
            let avail = ui.available_height();
            let old = self.nav_offset;
            if end > old + avail {
                scroll = scroll.vertical_scroll_offset((end - avail + 10.).max(0.));
            } else if top < old + 12. || self.page == 0 {
                scroll = scroll.vertical_scroll_offset((top - 21.).max(0.));
            }
            self.nav_page = Some(self.page);
        }
        let view = scroll.show_rows(ui, h + 48., self.total, |ui, rows| {
            for n in rows {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h + 48.), Sense::click());
                let paper = Rect::from_center_size(r.center() - vec2(1., 1.), vec2(w, h));
                let current = n == self.page;
                let p = ui.painter();
                p.rect_filled(paper.expand(1.), 3, Color32::WHITE);
                if let Some(t) = self.worker.texture(n, (w * ppp * 1.45) as u32) {
                    p.image(t.id(), paper, Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), Color32::WHITE);
                }
                p.rect_stroke(
                    paper.expand(1.),
                    4,
                    if current {
                        Stroke::new(2., if self.dark { Color32::from_rgb(17, 129, 94) } else { c.green })
                    } else {
                        Stroke::new(1., if resp.hovered() { c.hot } else { c.stroke })
                    },
                    StrokeKind::Middle,
                );
                let bg = Rect::from_center_size(paper.center_bottom() + vec2(0., 18.5), vec2(22., 19.));
                if current {
                    p.rect_filled(bg, 5, c.tint);
                }
                p.text(
                    bg.center(),
                    Align2::CENTER_CENTER,
                    (n + 1).to_string(),
                    if current { bold(12.) } else { normal(12.) },
                    if current { c.green } else { c.muted },
                );
                resp.widget_info(|| {
                    WidgetInfo::selected(egui::Role::Button, true, current, format!("{}페이지로 이동", n + 1))
                });
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    dest = Some(n);
                }
            }
        });
        self.nav_offset = view.state.clamped_offset().y;
        if let Some(n) = dest {
            self.select(None, false, false);
            self.jump(n);
        }
    }
}
