use super::*;

use arbor_native::{boxes, render::layout::anchor_sections};
use serde_json::Value;

pub(super) fn sample_page(p: &Painter, r: Rect, d: &Preset) {
    let s = r.width() / 80.;
    let a = hex(&d.accent);
    let rect = |x: f32, y: f32, w: f32, h: f32, color: Color32| {
        p.rect_filled(Rect::from_min_size(r.min + vec2(x, y) * s, vec2(w, h) * s), 0.6 * s, color);
    };
    let light = Color32::from_rgb(210, 217, 218);
    let strong = Color32::from_rgb(181, 191, 193);
    let plain = d.header == "plain";
    let band = d.header == "band";
    let frame = d.header == "frame";
    p.rect_filled(r, 2, Color32::WHITE);
    p.rect_stroke(r, 2, (s, Color32::from_rgb(223, 228, 229)), StrokeKind::Inside);
    if band {
        rect(7., 7., 66., 20., a);
    }
    if frame {
        p.rect_stroke(
            Rect::from_min_size(r.min + vec2(7., 7.) * s, vec2(66., 20.) * s),
            1,
            (s, a),
            StrokeKind::Inside,
        );
    }
    let shade = if band { Color32::WHITE } else { a };
    let left = if frame || band { 11. } else { 8. };
    rect(if plain { 33. } else { left }, 10., 14., 2.8, shade);
    rect(if plain { 22. } else { left }, 16.5, if plain { 36. } else { 34. }, 4.8, shade);
    if d.names && !plain {
        rect(51., 21., 7., 1., strong);
        rect(62., 21., 8., 1., strong);
    }
    if !band && !frame {
        rect(7.5, 27., 65., if plain { 1. } else { 1.8 }, a);
    }
    if d.columns == 2 && d.divider {
        rect(40., 32., 0.9, 63., light);
    }
    let rows = d.rows.min(3);
    for col in 0..d.columns {
        for row in 0..rows {
            let x = 8. + col as f32 * 36.;
            let y = 33. + row as f32 * 64. / rows as f32;
            if d.numbers {
                rect(x, y, 5., 2.7, a);
            }
            for (i, v) in [1., 0.92, 0.69].into_iter().enumerate() {
                rect(
                    x,
                    y + 5. + i as f32 * 3.8,
                    v * if d.columns == 2 { 27. } else { 62. },
                    1.9,
                    if i == 0 { strong } else { light },
                );
            }
            if rows < 3 {
                for i in 0..5 {
                    rect(x + i as f32 * 5., y + 19., 3., 1.8, light);
                }
            }
        }
    }
    rect(8., 97., 64., 1., light);
    rect(37., 101., 6., 1.4, strong);
}
pub(super) fn tile(
    ui: &mut Ui,
    w: f32,
    h: f32,
    d: &Preset,
    thumb: Option<&TextureHandle>,
    selected: bool,
) -> Response {
    let c = colors();
    let (r, resp) = ui.allocate_exact_size(vec2(w, h + 26.), Sense::click());
    let area = Rect::from_min_size(r.min, vec2(w, h));
    let p = ui.painter_at(r);
    p.rect_filled(
        area,
        7,
        if selected {
            c.tint
        } else if resp.hovered() {
            c.hover
        } else {
            c.soft
        },
    );
    p.rect_stroke(
        area,
        7,
        (
            if selected { 1.5 } else { 1. },
            if selected {
                c.green
            } else if resp.hovered() {
                c.hot
            } else {
                c.line
            },
        ),
        StrokeKind::Inside,
    );
    let pw = (w - 19.).min((h - 17.) * 80. / 106.);
    let paper = Rect::from_center_size(area.center(), vec2(pw, pw * 106. / 80.));
    if let Some(t) = thumb {
        p.image(t.id(), paper, Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), Color32::WHITE);
    } else {
        sample_page(&p, paper, d);
    }
    if selected {
        let center = area.right_top() + vec2(-14., 14.);
        p.circle(center, 8.5, c.primary, (1.5, c.surface));
        ph::draw(&p, center, ph::CHECK, 11.5, c.on_primary);
    }
    let font = if selected { bold(12.7) } else { normal(12.5) };
    let caption = fit_title(&p, &d.name, w, font.clone());
    p.text(
        area.center_bottom() + vec2(0., 15.),
        Align2::CENTER_CENTER,
        caption,
        font,
        if selected { c.green } else { c.strong },
    );
    resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, &d.name));
    resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(&d.name)
}
pub(super) fn layout_controls(ui: &mut Ui, d: &mut Preset) {
    let c = colors();
    ui.horizontal(|ui| {
        ui.label("단 구성");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            let (r, _) = ui.allocate_exact_size(vec2(114., 34.), Sense::hover());
            ui.painter().rect_filled(r, 7, c.control);
            for n in [1, 2] {
                let box_rect = Rect::from_min_size(r.min + vec2(57. * (n - 1) as f32, 0.), vec2(57., 34.));
                let resp = ui.interact(box_rect, ui.scope_id().with(("columns", n)), Sense::click());
                let fg = if d.columns == n { c.green } else { c.muted };
                if d.columns == n || resp.hovered() {
                    ui.painter().rect_filled(
                        box_rect.shrink(1.),
                        6,
                        if d.columns == n { c.tint } else { c.hover },
                    );
                }
                ph::draw(
                    ui.painter(),
                    box_rect.left_center() + vec2(18., 0.),
                    if n == 1 { ph::RECTANGLE } else { ph::COLUMNS },
                    14.,
                    fg,
                );
                ui.painter().text(
                    box_rect.left_center() + vec2(28., 0.),
                    Align2::LEFT_CENTER,
                    format!("{n}단"),
                    normal(12.5),
                    fg,
                );
                resp.widget_info(|| {
                    WidgetInfo::selected(egui::Role::Button, true, d.columns == n, format!("{n}단"))
                });
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    d.columns = n;
                }
            }
            ui.painter().rect_stroke(r, 7, (1., c.stroke), StrokeKind::Inside);
            ui.painter().vline(r.center().x, r.y_range(), (1., c.stroke));
        });
    });
    ui.horizontal(|ui| {
        ui.label("페이지당 문항");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let dropdown = drop_control(ui, &format!("{}문항", d.rows * d.columns), 114., 33.);
            Popup::menu(&dropdown).width(114.).show(|ui| {
                for n in 1..=5 {
                    if ui.selectable_value(&mut d.rows, n, format!("{}문항", d.columns * n)).clicked() {
                        ui.close();
                    }
                }
            });
        });
    });
}

impl Editor {
    pub(super) fn inspector_panel(&mut self, ui: &mut Ui, width: f32) {
        let panel = (width * 0.214).clamp(284., 320.).round() + 1.;
        let c = colors();
        Panel::right("properties")
            .exact_size(panel)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(c.surface))
            .show(ui, |ui| {
                let outer = ui.max_rect();
                ui.set_width(panel);
                ui.spacing_mut().item_spacing.y = 0.;
                let (top, _) = ui.allocate_exact_size(vec2(panel, 54.), Sense::hover());
                ui.painter().hline(top.x_range(), top.bottom() - 0.5, (1., c.line));
                let mut heading = ui.new_child(
                    UiBuilder::new()
                        .max_rect(top.shrink2(vec2(15., 0.)))
                        .layout(Layout::left_to_right(Align::Center)),
                );
                let ui2 = &mut heading;
                if self.selected.is_some() {
                    if tool(ui2, ph::ARROW_LEFT, "문서 설정으로", false).clicked() {
                        self.select(None, false, false);
                    }
                    ui2.label(strong("문항 편집", 15.));
                    ui2.with_layout(Layout::right_to_left(Align::Center), |ui| self.question_nav(ui));
                } else {
                    ui2.add_space(8.);
                    symbol(ui2, ph::SLIDERS_HORIZONTAL, 17., c.strong);
                    ui2.add_space(2.);
                    ui2.label(strong("문서 설정", 15.));
                    ui2.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if tool(ui, ph::X, "문서 설정 닫기", false).clicked() {
                            self.inspector = false;
                        }
                    });
                }
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt(("inspector", &self.doc.id, self.selected))
                    .show(ui, |ui| {
                        Frame::new().inner_margin(Margin::symmetric(23, 19)).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 8.;
                            ui.set_width(panel - 47.);
                            if let Some(i) = self.selected {
                                self.question_panel(ui, i);
                            } else {
                                self.document_panel(ui);
                            }
                        });
                    });
                ui.painter().vline(outer.left() + 0.5, outer.y_range(), (1., c.stroke));
            });
    }
    pub(super) fn question_nav(&mut self, ui: &mut Ui) {
        let Some(i) = self.selected else {
            return;
        };
        let len = self.doc.project.regions.len();
        ui.spacing_mut().item_spacing.x = 3.;
        let next =
            ui.add_enabled_ui(i + 1 < len, |ui| button(ui, ph::CARET_RIGHT, "", 22., 25., Kind::Bare)).inner;
        let text = format!("{} / {len}", i + 1);
        ui.label(muted(text));
        let prev = ui.add_enabled_ui(i > 0, |ui| button(ui, ph::CARET_LEFT, "", 22., 25., Kind::Bare)).inner;
        if next.on_hover_text("다음 문항").clicked() && i + 1 < len {
            self.select(Some(i + 1), true, false);
            self.scroll_list = true;
        }
        if prev.on_hover_text("이전 문항").clicked() && i > 0 {
            self.select(Some(i - 1), true, false);
            self.scroll_list = true;
        }
    }
    fn axis_title_inputs(&mut self, ui: &mut Ui) {
        let p = &self.doc.project;
        let raw = p.fields.get("title").map(String::as_str).unwrap_or_else(|| p.title());
        let (year, _) = templates::axis_title_parts(raw);
        // Preserve trailing spaces while typing a multi-word exam name.
        let mut exam =
            if year.is_empty() { raw } else { raw.split_once("학년도").unwrap().1.trim_start() }.to_owned();
        let buffer = ui.make_persistent_id(("axis-year-draft", &self.doc.id, year));
        let mut input = ui.data_mut(|d| d.get_temp::<String>(buffer)).unwrap_or_else(|| year.to_owned());
        label(ui, "학년도");
        let response = field(ui, ("axis-year", &self.doc.id), &mut input, "2027", 8);
        let digits = input.trim().trim_end_matches("학년도").trim();
        let valid = digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit());
        let clear_year = input.trim().is_empty() && !year.is_empty() && !exam.trim().is_empty();
        if response.lost_focus() || valid || clear_year {
            ui.data_mut(|d| d.remove::<String>(buffer));
        } else if response.changed() {
            ui.data_mut(|d| d.insert_temp(buffer, input.clone()));
        }
        if !valid && !input.is_empty() && response.has_focus() {
            ui.label("학년도는 네 자리로 입력하세요.");
        }
        let change_year = response.changed() && (clear_year || (valid && exam.trim().chars().count() <= 24));
        let year = if change_year { digits } else { year };
        label(ui, "시험 구분");
        let resp = field(
            ui,
            ("document-title", &self.doc.id),
            &mut exam,
            "S2_H2",
            if year.is_empty() { 32 } else { 24 },
        );
        if self.focus_field.as_deref() == Some("title") {
            self.focus_field = None;
            resp.request_focus();
            resp.scroll_to_me(None);
        }
        if exam.chars().count() > 24 {
            ui.label("학년도를 추가하려면 시험 구분을 24자 이내로 줄이세요.");
        }
        if change_year || resp.changed() {
            let title = if year.is_empty() { exam } else { format!("{year}학년도 {exam}") };
            self.update("title", true, |p| p.set_title(&title));
        }
    }
    fn document_panel(&mut self, ui: &mut Ui) {
        let c = colors();
        ui.spacing_mut().item_spacing.y = 8.;
        if self.doc.project.template_id() == "prop_axis" {
            self.axis_title_inputs(ui);
        } else {
            label(ui, "문서 제목");
            let mut title = self
                .doc
                .project
                .fields
                .get("title")
                .cloned()
                .unwrap_or_else(|| self.doc.project.title().to_owned());
            let resp = field(
                ui,
                ("document-title", &self.doc.id),
                &mut title,
                "제목 입력",
                single_line_title_limit(&self.doc.project),
            );
            if resp.changed() {
                self.update("title", true, |p| p.set_title(&title));
            }
            if self.focus_field.as_deref() == Some("title") {
                self.focus_field = None;
                resp.request_focus();
                resp.scroll_to_me(None);
            }
        }
        let current = self.doc.project.settings.preset.clone();
        ui.add_space(8.);
        if current.is_some() {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.;
                let w = ui.available_width();
                ui.allocate_ui_with_layout(vec2(81., 59.), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(81.);
                    self.page_input(ui, "subject", "과목", 32);
                });
                ui.allocate_ui_with_layout(vec2(w - 91., 59.), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(w - 91.);
                    self.page_input(ui, "subtitle", "단원명", 50);
                });
            });
        } else if let Some(t) = self.doc.project.native() {
            for f in t["fields"].as_array().unwrap() {
                let key = f["key"].as_str().unwrap();
                if key != "title" {
                    self.native_field(ui, f, key);
                }
            }
            if t["pagination"] == "anchor_stages" {
                self.anchor_controls(ui);
            }
        }
        ui.add_space(18.);
        rule(ui);
        ui.add_space(11.);
        ui.horizontal(|ui| {
            ui.label(strong("템플릿", 14.));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 1.;
                let arrow = button(ui, ph::CARET_RIGHT, "", 14., 20., Kind::Bare);
                if link(ui, "전체 보기", 12.5, c.green).clicked() || arrow.clicked() {
                    self.act(Self::open_gallery);
                }
            });
        });
        ui.add_space(7.);
        let mut examples = templates::builtin().to_vec();
        let id = self.doc.project.template_id().to_owned();
        if !examples.iter().any(|a| a.id == id) {
            examples.insert(
                0,
                current.clone().unwrap_or_else(|| Preset {
                    id: id.clone(),
                    name: self.doc.project.template_name().into(),
                    ..Default::default()
                }),
            );
        }
        let w = ui.available_width();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.;
            for d in examples.iter().take(3) {
                if tile(ui, (w - 20.) / 3., 96., d, self.thumbs.get(&d.id), d.id == id).clicked()
                    && d.id != id
                {
                    self.act(|s| s.apply_preset(&d.id, Some(d.clone())));
                }
            }
        });
        ui.add_space(5.);
        if button(ui, ph::PLUS, "템플릿 만들기", w, 35., Kind::Border).clicked() {
            self.new_design(None);
        }
        ui.add_space(18.);
        rule(ui);
        ui.add_space(11.);
        ui.horizontal(|ui| {
            ui.label(strong(if current.is_some() { "페이지 설정" } else { "출력 설정" }, 14.));
            if current.is_some() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(30., 20.), Sense::hover());
                    ui.painter().rect_stroke(r, 5, (1., c.stroke), StrokeKind::Inside);
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, "A4", normal(11.5), c.muted);
                });
            }
        });
        ui.add_space(8.);
        let mut spec = current.clone();
        if let Some(d) = &mut spec {
            layout_controls(ui, d);
            toggle(ui, "학번·이름란", &mut d.names);
            toggle(ui, "문항 번호", &mut d.numbers);
        }
        let mut wm = self.doc.project.options.watermark.unwrap_or_else(|| {
            self.doc.project.native().is_some_and(|t| t["watermark"]["default_enabled"] != false)
        });
        if toggle(ui, "워터마크", &mut wm) {
            self.update("", true, |p| p.options.watermark = Some(wm));
        }
        ui.add_space(6.);
        rule(ui);
        ui.add_space(3.);
        if self.focus_field.as_deref().is_some_and(|v| matches!(v, "footer" | "accent")) {
            self.extra_settings = true;
        }
        let (r, resp) = ui.allocate_exact_size(vec2(w, 25.), Sense::click());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, "추가 설정", normal(12.5), c.muted);
        ph::draw(
            ui.painter(),
            r.right_center() - vec2(8., 0.),
            if self.extra_settings { ph::CARET_DOWN } else { ph::CARET_RIGHT },
            14.,
            c.muted,
        );
        resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, self.extra_settings, "추가 설정"));
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.extra_settings = !self.extra_settings;
        }
        if self.extra_settings {
            if let Some(d) = &mut spec {
                ui.add_enabled_ui(d.columns == 2, |ui| {
                    toggle(ui, "단 사이 구분선", &mut d.divider);
                });
                self.page_input(ui, "footer", "꼬리말", 60);
                let ret = ui
                    .scope(|ui| picker::picker(ui, ("accent", &self.doc.id), "강조 색상", &d.accent, false));
                if let Some(v) = ret.inner {
                    d.accent = v;
                }
                if self.focus_field.as_deref() == Some("accent") {
                    ret.response.scroll_to_me(None);
                    self.focus_field = None;
                }
            }
            let mut hide = self.doc.project.options.exclude_subtitles.unwrap_or(false);
            if toggle(ui, "원문 소제목 숨기기", &mut hide) {
                self.update("", true, |p| p.options.exclude_subtitles = Some(hide));
            }
            let mut sort = self.doc.project.options.sort_by_number.unwrap_or(false);
            if toggle(ui, "원문 번호순 정렬", &mut sort) {
                self.update("", true, |p| p.options.sort_by_number = Some(sort));
            }
        }
        if spec != current && self.doc.project.settings.preset == current {
            let changed_color = spec.as_ref().map(|p| &p.accent) != current.as_ref().map(|p| &p.accent);
            self.update(if changed_color { "sheet-accent" } else { "" }, true, |p| p.settings.preset = spec);
        }
    }
    fn page_input(&mut self, ui: &mut Ui, key: &str, title: &str, max: usize) {
        label(ui, title);
        let m = &self.doc.project.settings;
        let mut val = match key {
            "subject" => &m.subject,
            "subtitle" => &m.subtitle,
            _ => &m.footer,
        }
        .clone();
        let response = field(
            ui,
            (&self.doc.id, key),
            &mut val,
            if key == "footer" { "문서 제목과 동일" } else { title },
            max,
        );
        if self.focus_field.as_deref() == Some(key) {
            self.focus_field = None;
            response.request_focus();
            response.scroll_to_me(None);
        }
        if response.changed() {
            self.update(key, true, |p| match key {
                "subject" => p.settings.subject = val,
                "subtitle" => p.settings.subtitle = val,
                _ => p.settings.footer = val,
            });
        }
    }
    fn native_field(&mut self, ui: &mut Ui, f: &Value, key: &str) {
        let mut val = self.doc.project.field(key).to_owned();
        let old = val.clone();
        let title = f["label"].as_str().unwrap_or(key);
        if f["type"] != "color" {
            label(ui, title);
        }
        let cap = f["max_length"].as_u64().unwrap_or(60) as usize;
        let resp = match f["type"].as_str().unwrap_or("text") {
            "select" if key == "per_page" => {
                ui.horizontal(|ui| {
                    for opt in f["options"].as_array().unwrap().iter().filter_map(Value::as_str) {
                        ui.selectable_value(&mut val, opt.into(), opt);
                    }
                })
                .response
            }
            "select" => {
                ComboBox::from_id_salt(key)
                    .width(ui.available_width())
                    .selected_text(&val)
                    .show_ui(ui, |ui| {
                        for opt in f["options"].as_array().unwrap().iter().filter_map(Value::as_str) {
                            ui.selectable_value(&mut val, opt.into(), opt);
                        }
                    })
                    .response
            }
            "range" | "integer" => {
                let mut n = val.parse::<u32>().unwrap_or(1);
                let lo = f["min"].as_u64().unwrap_or(0) as u32;
                let hi = f["max"].as_u64().unwrap_or(99) as u32;
                let r = ui.add(DragValue::new(&mut n).range(lo..=hi).speed(0.2));
                if r.changed() {
                    val = if key == "chapter_number" { format!("{n:02}") } else { n.to_string() };
                }
                r
            }
            "checkbox" => {
                let mut yes = val == "true";
                let r = ui.checkbox(&mut yes, "사용");
                val = yes.to_string();
                r
            }
            "textarea" => super::field::tracked_input(
                ui,
                Id::unique(("template-input", &self.doc.id, key)),
                &mut val,
                |text| {
                    TextEdit::multiline(text)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY)
                        .frame(input_frame())
                        .char_limit(cap)
                },
            ),
            "color" => {
                ui.scope(|ui| {
                    if let Some(value) = picker::picker(ui, (&self.doc.id, key), title, &val, false) {
                        val = value;
                    }
                })
                .response
            }
            _ => field(ui, (&self.doc.id, key), &mut val, "입력", cap),
        };
        if self.focus_field.as_deref() == Some(key) {
            self.focus_field = None;
            resp.request_focus();
            resp.scroll_to_me(None);
        }
        if val != old {
            self.update(key, true, |p| {
                p.fields.insert(key.to_owned(), val);
            });
        }
    }
    fn anchor_controls(&mut self, ui: &mut Ui) {
        let mut sections = anchor_sections(&self.doc.project);
        for (key, title) in [("green", "GREEN 시작"), ("red", "RED 시작")] {
            let mut id = sections.get(key).cloned().unwrap_or_default();
            let old = id.clone();
            let n = self
                .doc
                .project
                .question(&id)
                .ok()
                .map(|v| format!("{}번", v + 1))
                .unwrap_or_else(|| "없음".to_owned());
            ui.horizontal(|ui| {
                ui.label(muted(title));
                ComboBox::from_id_salt(key).width(109.).selected_text(n).show_ui(ui, |ui| {
                    ui.selectable_value(&mut id, String::new(), "없음");
                    for (i, q) in self.doc.project.regions.iter().enumerate().skip(1) {
                        ui.selectable_value(&mut id, q.id.clone(), format!("{}번", i + 1));
                    }
                });
            });
            if old != id {
                if id.is_empty() {
                    sections.remove(key);
                    if key == "green" {
                        sections.remove("red");
                    }
                } else {
                    sections.insert(key.to_owned(), id);
                }
                let mut next = self.doc.project.clone();
                next.options.anchor_sections = Some(sections.clone());
                self.act(|s| {
                    next.validate_sections()?;
                    s.update("", true, |p| p.options = next.options);
                    Ok(())
                });
            }
        }
        if plain(ui, ph::ARROWS_COUNTER_CLOCKWISE, "자동 감지").clicked() {
            self.update("", true, |p| p.options.anchor_sections = None);
        }
    }
    fn question_panel(&mut self, ui: &mut Ui, i: usize) {
        if i >= self.doc.project.regions.len() {
            return;
        }
        let has_source = self.doc.project.regions[i].has_source();
        let width = ui.available_width();
        let num = self.output_number(i);
        ui.horizontal(|ui| {
            ui.label(strong(format!("{num:02}번 문항"), 14.));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                let more = button(ui, ph::DOTS_THREE, "", 26., 26., Kind::Bare).on_hover_text("문항 작업");
                Popup::menu(&more).width(208.).show(|ui| {
                    ui.set_width(194.);
                    ui.spacing_mut().item_spacing.y = 2.;
                    if i > 0 && menu_row(ui, ph::ARROW_UP, "위로 이동", "") {
                        self.structure("move", Some(i));
                    }
                    if i + 1 < self.doc.project.regions.len()
                        && menu_row(ui, ph::ARROW_DOWN, "아래로 이동", "")
                    {
                        self.structure("move", Some(i + 2));
                    }
                    if menu_row(ui, ph::COPY, "문항 복제", "Ctrl D") {
                        self.structure("duplicate", None);
                    }
                    if menu_row(ui, ph::ARROW_COUNTER_CLOCKWISE, "문서 기본 서식으로", "") {
                        self.update("", true, |p| p.regions[i].info.style.clear());
                    }
                    if menu_row(ui, ph::TRASH, "문항 삭제", "") {
                        self.show(Dialog::Delete);
                    }
                });
                if button(ui, ph::MAXIMIZE, "", 26., 26., Kind::Bare)
                    .on_hover_text("크게 편집 및 원본 비교")
                    .clicked()
                {
                    self.act(Self::open_source);
                }
            });
        });
        if self.selected != Some(i) {
            // A menu action just moved or duplicated the question.
            return;
        }
        ui.add_space(6.);
        if self.inline {
            note_for_editor(ui);
        } else {
            self.question_input(ui, false);
        }
        if let Some(book) = &self.worker.book {
            for e in book.issues.iter().filter(|e| e.index == i).take(2) {
                ui.colored_label(colors().danger, &e.message);
            }
        }
        ui.add_space(3.);
        if arbor_native::render::layout::supports_full_column(&self.doc.project) {
            let default = arbor_native::render::layout::full_column_default(&self.doc.project, i);
            let mut full = self.doc.project.regions[i].full_column_override().unwrap_or(default);
            if ui
                .checkbox(&mut full, "긴 문항 · 한 단 전체 사용")
                .on_hover_text(
                    "이 문항을 단 맨 위부터 아래까지 배치합니다. 다음 문항은 다음 단에서 시작합니다.",
                )
                .changed()
            {
                self.update("full_column", true, |p| {
                    p.regions[i].set_full_column_override((full != default).then_some(full));
                });
            }
        }
        self.score_input(ui, i);
        if self.doc.project.regions[i].extra.get("ocr_stale") == Some(&Value::Bool(true)) {
            ui.colored_label(colors().warning, "원본 영역이 바뀐 문항입니다. 원본과 대조하세요.");
        }
        ui.add_space(6.);
        if button(
            ui,
            ph::SQUARE_SPLIT_HORIZONTAL,
            if has_source { "원본과 비교하기" } else { "크게 편집하기" },
            width,
            36.,
            Kind::Border,
        )
        .clicked()
        {
            self.act(Self::open_source);
        }
        if button(ui, ph::CLOCK_COUNTER_CLOCKWISE, "이 문항 변경 기록", width, 36., Kind::Border).clicked()
        {
            self.act(Self::open_history);
        }
        ui.add_space(18.);
        rule(ui);
        ui.add_space(11.);
        self.question_notes(ui, i);
    }
    pub(super) fn score_input(&mut self, ui: &mut Ui, i: usize) {
        ui.horizontal(|ui| {
            ui.label(if self.doc.project.settings.preset.is_some() {
                "배점"
            } else {
                "배점 · 학습지에 표시"
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label("점");
                let mut value =
                    self.doc.project.regions[i].info.score.map(|n| n.to_string()).unwrap_or_default();
                let id = Id::unique(("score", &self.doc.id, &self.doc.project.regions[i].id));
                let r = super::field::tracked_input(ui, id, &mut value, |text| {
                    TextEdit::singleline(text)
                        .font(normal(13.))
                        .hint_text("없음")
                        .align(Align2::CENTER_CENTER)
                        .desired_width(60.)
                        .char_limit(3)
                        .frame(input_frame().inner_margin(Margin::symmetric(9, 6)))
                });
                if r.changed() && value.bytes().all(|x| x.is_ascii_digit()) {
                    let score = value.parse::<u16>().ok().map(|x| x.min(100) as u8);
                    self.update("score", true, |p| p.regions[i].info.score = score);
                }
                if self.focus_field.as_deref() == Some("score") {
                    r.request_focus();
                    self.focus_field = None;
                    r.scroll_to_me(None);
                }
            });
        });
    }
    pub(super) fn question_notes(&mut self, ui: &mut Ui, i: usize) {
        let info = self.doc.project.regions[i].info.clone();
        label(ui, "검수 메모");
        let mut note = info.note;
        let id = Id::unique(("memo", &self.doc.id, &self.doc.project.regions[i].id, ui.layer_id()));
        if super::field::tracked_input(ui, id, &mut note, |text| {
            TextEdit::multiline(text)
                .hint_text("인쇄되지 않는 메모")
                .desired_rows(2)
                .min_size(vec2(0., 66.))
                .frame(input_frame())
                .desired_width(f32::INFINITY)
                .char_limit(4000)
        })
        .changed()
        {
            self.update("note", false, |p| p.regions[i].info.note = note);
        }
        ui.add_space(5.);
        if button(
            ui,
            if info.reviewed { ph::CHECKS } else { ph::CHECK },
            if info.reviewed { "검수 완료됨" } else { "검수 완료" },
            ui.available_width(),
            37.,
            if info.reviewed { Kind::Accent } else { Kind::On },
        )
        .clicked()
        {
            self.update("", false, |p| p.regions[i].info.reviewed = !info.reviewed);
        }
    }
    pub(super) fn question_input(&mut self, ui: &mut Ui, wide: bool) {
        let Some(i) = self.selected else {
            return;
        };
        let c = colors();
        let width = ui.available_width();
        let viewport = ui.ctx().content_rect().height();
        let (min, fraction) = if wide { (230_f32, 0.32) } else { (207_f32, 0.30) };
        let max = (viewport * 0.58).max(min);
        let height_key = Id::unique(("question-editor-height", wide));
        let h = ui.data_mut(|d| d.get_temp::<f32>(height_key)).unwrap_or(viewport * fraction).clamp(min, max);
        let id = self.body_id();
        let focused = ui.memory(|m| m.has_focus(id));
        let frame = Frame::new()
            .corner_radius(8)
            .stroke((1., if focused { c.focus } else { c.stroke }))
            .fill(c.control);
        let result = frame.show(ui, |ui| {
            ui.set_width(width - 2.);
            ui.spacing_mut().item_spacing.y = 0.;
            let (r, _) = ui.allocate_exact_size(vec2(width - 2., 39.), Sense::hover());
            ui.painter().rect_filled(r, CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, c.soft);
            ui.painter().hline(r.x_range(), r.bottom() - 0.5, (1., c.line));
            let mut strip = ui.new_child(
                UiBuilder::new()
                    .max_rect(r.shrink2(vec2(4., 0.)))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            strip.spacing_mut().item_spacing.x = 0.;
            let w = ((width - 10.) / 4.).min(79.);
            for (kind, g, name) in [
                (0, ph::FUNCTION, "수식"),
                (1, ph::IMAGE, "그림"),
                (2, ph::RECTANGLE_DASHED, "박스"),
                (3, "", "① 선택지"),
            ] {
                if button(&mut strip, g, name, w, 27., Kind::Bare).clicked() {
                    match kind {
                        0 => self.open_equation(None),
                        1 => self.act(|s| s.pick_picture(None)),
                        2 => self.act(|s| s.box_edit(None, false)),
                        _ => self.act(|s| s.replace_span(s.span()?, "\n\n①  ②  ③  ④  ⑤ ", false)),
                    }
                }
            }
            Frame::new().inner_margin(Margin::symmetric(10, 11)).show(ui, |ui| {
                ui.set_width(width - 22.);
                self.body_editor(ui, h - 22.);
            });
        });
        // The web editor exposes a small vertical resize handle in this
        // corner. Preserve the chosen height across questions in the window.
        let corner = result.response.rect.right_bottom() - vec2(3., 3.);
        let area = Rect::from_min_max(corner - vec2(14., 14.), corner);
        let grip = ui
            .interact(area, height_key.with("drag"), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::ResizeVertical)
            .on_hover_text("위아래로 크기 조절 · 두 번 눌러 기본 높이로");
        for inset in [4., 8.] {
            ui.painter().line_segment(
                [corner - vec2(inset, 0.), corner - vec2(0., inset)],
                (1., if grip.hovered() || grip.dragged() { c.green } else { c.muted }),
            );
        }
        if grip.double_clicked() {
            ui.data_mut(|d| d.remove::<f32>(height_key));
            ui.ctx().request_repaint();
        } else if grip.dragged() {
            let next = (h + grip.drag_delta().y).clamp(min, max);
            ui.data_mut(|d| d.insert_temp(height_key, next));
            ui.ctx().request_repaint();
        }
        if focused {
            ui.painter().rect_stroke(
                result.response.rect.expand(1.5),
                9,
                (2., c.focus.gamma_multiply(0.14)),
                StrokeKind::Outside,
            );
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if self.code_view {
                    "수식은 $...$ 사이에 입력하세요."
                } else {
                    "수식이나 그림을 눌러 수정하세요."
                })
                .size(11.8)
                .color(c.muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if link(ui, if self.code_view { "수식으로 보기" } else { "코드로 보기" }, 12., c.green)
                    .clicked()
                {
                    self.code_view = !self.code_view;
                    if let Some(r) = self.cursor.clone() {
                        self.set_cursor(r);
                    }
                }
            });
        });
        let unlinked = media::edits::unlinked(&self.doc.project.regions[i])
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if !unlinked.is_empty() {
            CollapsingHeader::new(format!("연결되지 않은 원본 그림 {}개", unlinked.len()))
                .default_open(true)
                .id_salt(("unlinked", i))
                .show(ui, |ui| {
                    for source in unlinked {
                        if secondary(ui, ph::IMAGE, &format!("{}  ·  연결", source)).clicked() {
                            self.act(|s| s.open_figure(Some(source)));
                        }
                    }
                });
        }
        if let Some(b) = self.doc.project.regions[i].box_structure.clone() {
            let active: Vec<_> = b.boxes.iter().filter(|b| b.status != "dismissed").collect();
            if !active.is_empty() {
                let must = active.iter().any(|v| v.status == "review");
                CollapsingHeader::new(format!("조건 박스 {}개", active.len()))
                    .default_open(must)
                    .id_salt(("boxes", i, must, wide))
                    .show(ui, |ui| {
                        for (n, item) in active.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if let Some(span) = item.range() {
                                    let raw = &self.doc.project.regions[i].text;
                                    let tip = boxes::slice(raw, span.clone()).to_owned();
                                    if link(ui, &format!("{}번", n + 1), 12., c.strong)
                                        .on_hover_text(tip)
                                        .clicked()
                                    {
                                        self.set_cursor(span);
                                    }
                                } else {
                                    ui.colored_label(c.warning, "확인 필요");
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if link(ui, "제외", 12., c.muted).clicked() {
                                        self.act(|s| s.box_edit(Some(&item.id), true));
                                    }
                                    if link(ui, "선택 범위에 연결", 12., c.green).clicked() {
                                        self.act(|s| s.box_edit(Some(&item.id), false));
                                    }
                                });
                            });
                        }
                    });
            }
        }
    }
}
fn note_for_editor(ui: &mut Ui) {
    ui.label(muted("큰 편집창에서 수정 중입니다."));
}
