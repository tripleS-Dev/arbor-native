use super::*;
pub(in crate::ui) fn time_label(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso)
        .map(|t| t.with_timezone(&chrono::Local).format("%Y.%m.%d  %H:%M:%S").to_string())
        .unwrap_or_else(|_| iso.chars().take(24).collect())
}
fn caption(s: &str) -> &str {
    match s {
        "title" => "제목",
        "font" => "글꼴",
        "size" => "크기",
        "line" => "줄 간격",
        "bold" => "굵게",
        "italic" => "기울임",
        "underline" => "밑줄",
        "align" => "정렬",
        "color" => "색상",
        "columns" => "단 수",
        "rows" => "단별 문항",
        "margin" => "여백",
        "subject" => "과목",
        "subtitle" => "단원명",
        "footer" => "꼬리말",
        "accent" => "강조색",
        "numbers" => "문항 번호",
        "names" => "학번·이름란",
        "divider" => "단 구분선",
        "watermark" => "워터마크",
        "score" => "배점",
        "sort_by_number" => "번호순 정렬",
        "exclude_subtitles" => "소제목 숨김",
        "chapter_number" => "단원 번호",
        "series" => "시리즈",
        "header" => "머리말",
        "left" => "왼쪽",
        "right" => "오른쪽",
        "center" => "가운데",
        "justify" => "양쪽",
        "serif" => "아리따 부리",
        "sans" => "본고딕",
        "dotum" => "아리따 돋움",
        "malgun" => "맑은 고딕",
        "name" => "이름",
        "rule" => "밑줄형",
        "band" => "색상 띠",
        "frame" => "테두리형",
        "plain" => "가운데 정렬",
        "review" => "확인 필요",
        "dismissed" => "제외",
        "manual" => "직접 지정",
        "matched" => "연결됨",
        _ => s,
    }
}
fn display(v: &Value) -> String {
    match v {
        Value::Null => "없음".into(),
        Value::String(s) if s.is_empty() => "없음".into(),
        Value::String(s) => caption(s).to_owned(),
        Value::Bool(v) => {
            if *v {
                "켜짐".into()
            } else {
                "꺼짐".into()
            }
        }
        Value::Array(items) if items.iter().all(Value::is_number) => {
            items.iter().map(Value::to_string).collect::<Vec<_>>().join(", ")
        }
        Value::Array(items) => items
            .iter()
            .enumerate()
            .map(|(n, x)| format!("{}번 · {}", n + 1, display(x.get("status").unwrap_or(x))))
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Object(v) if v.is_empty() => "기본값".into(),
        Value::Object(v) => v
            .iter()
            .map(|(k, x)| format!("{}  {}", caption(k), if x.is_object() { "…".into() } else { display(x) }))
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Number(n) => n.to_string(),
    }
}
fn values(change: &Value) -> (String, String) {
    let a = &change["before"];
    let b = &change["after"];
    if matches!(change["key"].as_str(), Some("text" | "title" | "note")) {
        return (a.as_str().unwrap_or_default().to_owned(), b.as_str().unwrap_or_default().to_owned());
    }
    if let (Some(x), Some(y)) = (a.as_object(), b.as_object()) {
        let keys = x
            .keys()
            .chain(y.keys())
            .filter(|k| x.get(*k) != y.get(*k))
            .collect::<std::collections::BTreeSet<_>>();
        let filtered = |src: &Value| {
            display(&Value::Object(keys.iter().map(|&k| (k.clone(), src[k].clone())).collect()))
        };
        return (filtered(a), filtered(b));
    }
    (display(a), display(b))
}
fn comparison(ui: &mut Ui, text: &str, spans: &[Range<usize>], positive: bool, dark: bool) {
    let c = colors();
    if text.is_empty() {
        ui.label(muted("없음"));
        return;
    }
    let color = if positive {
        if dark { hex("#245b45") } else { hex("#b9e8d2") }
    } else if dark {
        hex("#67372e")
    } else {
        hex("#ffd9cf")
    };
    let format =
        TextFormat { font_id: normal(13.5), line_height: Some(22.), color: c.ink, ..Default::default() };
    let changed =
        TextFormat { background: color, color: if positive { c.accent } else { c.danger }, ..format.clone() };
    let mut job = egui::text::LayoutJob::default();
    let mut pos = 0;
    for s in spans {
        job.append(&text[pos..s.start], 0., format.clone());
        job.append(&text[s.clone()], 0., changed.clone());
        pos = s.end;
    }
    job.append(&text[pos..], 0., format);
    ui.add(Label::new(job).wrap().selectable(true));
}
impl Editor {
    pub(in crate::ui) fn open_history(&mut self) -> Result<()> {
        self.flush()?;
        let filter = self.question().map(|q| q.id.clone()).unwrap_or_default();
        self.history = HistoryUi { filter, ..Default::default() };
        self.load_history(false)?;
        self.show(Dialog::History);
        Ok(())
    }
    pub(in crate::ui) fn open_doc_history(&mut self) -> Result<()> {
        self.flush()?;
        self.history = HistoryUi::default();
        self.load_history(false)?;
        self.show(Dialog::History);
        Ok(())
    }
    fn load_history(&mut self, more: bool) -> Result<()> {
        let region = (!self.history.filter.is_empty()).then_some(self.history.filter.as_str());
        let count = if more { self.history.events.len() } else { 0 };
        let entries = self.lib.history(&self.doc.id, count, region)?;
        if !more {
            self.history.events.clear();
            self.history.selected.clear();
            self.history.event = Value::Null;
        }
        self.history.revision = entries["revision"].as_u64().unwrap_or_default();
        self.history.events.extend(entries["items"].as_array().unwrap().iter().cloned());
        self.history.more = entries["more"] == true;
        if self.history.selected.is_empty()
            && let Some(item) = self.history.events.first()
        {
            self.history.selected = item["id"].as_str().unwrap().to_owned();
            self.history.event = self.lib.event(&self.doc.id, &self.history.selected)?;
        }
        Ok(())
    }
    fn history_left(&mut self, ui: &mut Ui, h: f32) {
        let names = self
            .doc
            .project
            .regions
            .iter()
            .enumerate()
            .map(|(i, q)| (q.id.as_str(), format!("{}번 문항", i + 1)))
            .collect::<Vec<_>>();
        let mut opts = vec![("", "문서 전체")];
        opts.extend(names.iter().map(|(key, s)| (*key, s.as_str())));
        let filter = select_option(ui, "history-document", &mut self.history.filter, &opts, 36.);
        if filter {
            self.act(|s| s.load_history(false));
        }
        if self.history.revision != self.doc.project.revision
            && plain(ui, ph::ARROW_CLOCKWISE, "새 변경 기록 보기").clicked()
        {
            self.act(|s| s.load_history(false));
        }
        let mut pick = None;
        let mut more = false;
        let c = colors();
        ui.add_space(4.);
        ScrollArea::vertical()
            .id_salt(("events", &self.history.filter))
            .max_height((h - 55.).min(ui.available_height()))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                for e in &self.history.events {
                    let key = e["id"].as_str().unwrap_or_default();
                    let selected = key == self.history.selected;
                    let w = ui.available_width();
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 67.), Sense::click());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let p = ui.painter_at(r);
                    if selected || resp.hovered() {
                        p.rect_filled(r, 8, if selected { c.tint } else { c.hover });
                    }
                    let current = e["revision"] == self.doc.project.revision;
                    let name = fit_title(
                        &p,
                        e["label"].as_str().unwrap_or("변경"),
                        w - if current { 65. } else { 25. },
                        bold(13.8),
                    );
                    let tw = p.layout_no_wrap(name.clone(), bold(13.8), c.ink).size().x;
                    p.text(
                        r.min + vec2(12., 21.),
                        Align2::LEFT_CENTER,
                        name,
                        bold(13.8),
                        if selected { c.green } else { c.ink },
                    );
                    if current {
                        p.text(r.min + vec2(tw + 26., 21.), Align2::LEFT_CENTER, "현재", bold(11.2), c.green);
                    }
                    let details = format!(
                        "{} · {}",
                        time_label(e["at"].as_str().unwrap_or("")),
                        e["actor"].as_str().unwrap_or("")
                    );
                    p.text(
                        r.min + vec2(12., 46.),
                        Align2::LEFT_CENTER,
                        fit_title(&p, &details, w - 23., normal(12.4)),
                        normal(12.4),
                        c.muted,
                    );
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        pick = Some(key.to_owned());
                    }
                }
                if self.history.events.is_empty() {
                    ui.label(muted("이 문항의 기록이 없습니다."));
                }
                if self.history.more {
                    more = secondary(ui, ph::CARET_DOWN, "이전 기록 더 보기").clicked();
                }
            });
        if let Some(key) = pick {
            self.act(|s| {
                s.history.event = s.lib.event(&s.doc.id, &key)?;
                s.history.selected = key;
                Ok(())
            });
        }
        if more {
            self.act(|s| s.load_history(true));
        }
    }

    fn history_detail(&mut self, ui: &mut Ui, rev: Option<u64>, fresh: bool) {
        let c = colors();
        let event = &self.history.event;
        if event.is_null() {
            note(ui, "선택한 문항의 변경 기록이 없습니다.");
            return;
        }
        ui.spacing_mut().item_spacing.y = 6.;
        ui.label(strong(event["label"].as_str().unwrap_or("이전 기록"), 16.8));
        let suffix = rev.map(|n| format!(" · 버전 {n}")).unwrap_or_default();
        ui.label(muted(format!(
            "{} · {}{}",
            event["actor"].as_str().unwrap_or("가져온 기록"),
            time_label(event["at"].as_str().unwrap_or("")),
            suffix
        )));
        let changes = event["changes"].as_array().map(Vec::as_slice).unwrap_or_default();
        if changes.is_empty() {
            ui.add_space(12.);
            note(ui, "문서가 처음 저장된 시점이거나, 변경 전후 내용이 없는 기록입니다.");
            return;
        }
        let mut restore = None;
        for change in changes {
            ui.add_space(7.);
            ui.separator();
            ui.add_space(6.);
            ui.label(strong(change["field"].as_str().unwrap_or("항목"), 14.2));
            ui.add_space(1.);
            let (a, b) = values(change);
            let (removed, added) = arbor_native::sync::highlight_spans(&a, &b);
            let question = change["region_id"].as_str().and_then(|id| self.doc.project.question(id).ok());
            for (key, heading, text, highlights, positive) in
                [("before", "변경 전", a, removed, false), ("after", "변경 후", b, added, true)]
            {
                let valid_text = change["key"] == "text"
                    && question.is_some_and(|i| self.doc.project.regions[i].text != text)
                    && text.chars().count() <= arbor_native::model::MAX_TEXT;
                let valid_title = change["key"] == "title"
                    && arbor_native::model::single_line(&text, 180)
                    && self.doc.project.title() != text;
                let can_apply = change[key].is_string() && (valid_text || valid_title);
                Frame::new().fill(c.soft).corner_radius(7).inner_margin(Margin::symmetric(12, 11)).show(
                    ui,
                    |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.set_height(17.);
                            ui.label(RichText::new(heading).font(bold(12.4)).color(c.muted));
                            if can_apply {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add_enabled(
                                            fresh,
                                            Label::new(
                                                RichText::new("이 내용 적용").color(c.green).font(bold(12.5)),
                                            )
                                            .sense(Sense::click()),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        restore = Some((question.filter(|_| valid_text), text.clone()));
                                    }
                                });
                            }
                        });
                        comparison(ui, &text, &highlights, positive, self.dark);
                    },
                );
                if !positive {
                    ui.add_space(6.);
                }
            }
        }
        if let Some((index, text)) = restore {
            self.act(|s| {
                let mut p = s.doc.project.clone();
                if let Some(i) = index {
                    p.regions[i].set_text(text);
                } else {
                    p.set_title(&text);
                }
                p.validate()?;
                s.update("", true, |doc| *doc = p);
                s.flush()?;
                s.close_dialog();
                if let Some(i) = index {
                    s.select(Some(i), true, false);
                }
                s.notify("선택한 내용을 적용했습니다.");
                Ok(())
            });
        }
    }
    pub(super) fn history_view(&mut self, ui: &mut Ui) {
        let c = colors();
        let screen = ui.ctx().content_rect();
        let h = (screen.height() * 0.60).min(595.).min(screen.height() - 232.).max(238.);
        ui.label(muted(keys("복원하면 모든 문항과 그림이 선택한 시점으로 돌아갑니다. Ctrl+Z로 취소할 수 없으며, 변경 기록에서 직전 버전을 복원할 수 있습니다.")));
        ui.add_space(14.);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        let left = Rect::from_min_max(r.min - vec2(25., 0.), pos2(r.left() + 273., r.bottom() + 1.));
        let p = ui.painter().with_clip_rect(screen.intersect(ui.clip_rect().expand2(vec2(26., 0.))));
        p.rect_filled(left, 0, c.sidebar);
        p.vline(left.right(), left.y_range(), (1., c.line));
        p.hline(left.left()..=r.right() + 25., r.top(), (1., c.line));
        let mut nav = ui.new_child(
            UiBuilder::new().max_rect(left.shrink2(vec2(15., 16.))).layout(Layout::top_down(Align::Min)),
        );
        self.history_left(&mut nav, h);
        let detail = Rect::from_min_max(pos2(left.right() + 25., r.top() + 23.), r.max - vec2(0., 16.));
        let mut right = ui.new_child(UiBuilder::new().max_rect(detail).layout(Layout::top_down(Align::Min)));
        let fresh = self.doc.project.revision == self.history.revision;
        // A typing run occupies one row. Keep that row selected while previewing
        // an individual save, including the first keystroke in the run.
        let end = self.history.selected.strip_prefix('v').and_then(|s| s.parse::<u64>().ok());
        if let (Some(last), Some(first)) = (end, self.history.event["first_revision"].as_u64())
            && first < last
        {
            let mut n = self.history.event["revision"].as_u64().unwrap_or(last);
            right.horizontal(|ui| {
                ui.label(muted("연속 입력 중간 버전"));
                if ui.add(Slider::new(&mut n, first..=last)).changed() {
                    self.act(|s| {
                        s.history.event = s.lib.event(&s.doc.id, &format!("v{n}"))?;
                        Ok(())
                    });
                }
            });
            right.add_space(8.);
        }
        let rev = end.map(|last| self.history.event["revision"].as_u64().unwrap_or(last));
        ScrollArea::vertical()
            .id_salt(("history-detail", &self.history.selected))
            .max_height(right.available_height())
            .auto_shrink([false, false])
            .show(&mut right, |ui| self.history_detail(ui, rev, fresh));
        bottom(ui, |ui| {
            let can_restore = fresh && rev.is_some_and(|n| n != self.doc.project.revision);
            if ui
                .add_enabled_ui(can_restore, |ui| {
                    button(ui, ph::ARROW_COUNTER_CLOCKWISE, "문서 전체 복원", 140., 37., Kind::Accent)
                })
                .inner
                .clicked()
                && let Some(target) = rev
            {
                self.act(|s| {
                    s.lib.restore(&s.doc.id, s.history.revision, target, "편집기")?;
                    s.activate(s.lib.load(&s.doc.id)?, false);
                    s.notify("선택한 버전을 새 버전으로 복원했습니다.");
                    Ok(())
                });
            }
            if button(ui, "", "닫기", 53., 37., Kind::Border).clicked() {
                self.close_dialog();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if rev.is_some() {
                    ui.label(muted(format!("현재 버전 {}", self.doc.project.revision)));
                } else {
                    ui.label(muted("문서 상태가 없는 이전 기록은 비교만 가능합니다."));
                }
            });
        });
    }
}
