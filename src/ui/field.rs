//! In-place editing of printable fields. Keep the draft separate until the
//! user commits. A live edit of the same field cannot be silently overwritten.
use super::*;
use arbor_native::render::{FieldHit, layout::PW};
use serde_json::Value;

pub(super) fn field_box(painter: &Painter, rect: Rect, editing: bool) {
    let tint = Color32::from_rgba_unmultiplied(69, 199, 157, 14);
    if editing {
        // Keep the focus ring legible against both white paper and a solid header.
        painter.rect_stroke(rect.expand(1.), 4, (1., Color32::from_white_alpha(200)), StrokeKind::Outside);
    }
    let edge = Color32::from_rgba_unmultiplied(19, 132, 99, if editing { 235 } else { 125 });
    painter.rect(rect, 3, tint, (if editing { 1.6 } else { 1. }, edge), StrokeKind::Outside);
}

// One label only, invalidated on typing, a change of master or a new page resolution.
// The sheet already contains the exact printed text until the first edit.
struct Preview {
    hit: FieldHit,
    text: String,
    pixels: u32,
    advances: Vec<f32>,
    prefix: f32,
    total: f32,
    image: Option<(TextureHandle, Vec2)>,
}

impl Preview {
    fn new(ctx: &Context, hit: &FieldHit, before: &str, text: &str, pixels: u32) -> Result<Self> {
        // Decorations such as "UNIT 02" belong to the master. Keep them visible
        // but exclude them from the text buffer, hit testing and selection.
        let (prefix, suffix) = if before.is_empty() || hit.displayed == before {
            ("", "")
        } else {
            hit.displayed.split_once(before).unwrap_or_default()
        };
        let displayed = format!("{prefix}{text}{suffix}");
        let label = hit.preview(&displayed, pixels)?;
        let total = label.advances.iter().sum();
        let start = prefix.chars().count();
        let prefix = label.advances.iter().take(start).sum();
        let advances = label.advances.into_iter().skip(start).take(text.chars().count()).collect();
        let image = (displayed != hit.displayed).then(|| {
            let pic = label.pixels;
            let data = ColorImage::from_rgba_premultiplied(
                [pic.width() as usize, pic.height() as usize],
                pic.as_raw(),
            );
            (ctx.load_texture("paper-draft", data, TextureOptions::LINEAR), Vec2::from(label.offset))
        });
        Ok(Self { hit: hit.clone(), text: text.into(), pixels, advances, prefix, total, image })
    }

    fn layout(&self, ui: &Ui, face: &FontId, width: f32) -> Arc<Galley> {
        // Let TextEdit manage IME, selection and navigation. Its invisible
        // glyphs must use the typesetter's advances, including tracking and fit.
        let mut galley =
            ui.fonts_mut(|f| f.layout_no_wrap(self.text.clone(), face.clone(), Color32::TRANSPARENT));
        let galley_mut = Arc::make_mut(&mut galley);
        let row = Arc::make_mut(&mut galley_mut.rows[0].row);
        let scale = width / (self.hit.rect[2] * PW) as f32;
        if row.glyphs.len() == self.advances.len() {
            let mut x = self.prefix * scale;
            for (g, advance) in row.glyphs.iter_mut().zip(&self.advances) {
                g.pos.x = x;
                g.advance_width = advance * scale;
                x += g.advance_width;
            }
            row.size.x = x.min(width);
            galley_mut.rect.max.x = (self.total * scale).min(width);
        }
        galley
    }

    fn paint(&self, painter: &Painter, target: Rect, bg: Color32) {
        if let Some((texture, offset)) = &self.image {
            let label = target.shrink(3.);
            let pixel = label.width() / (self.hit.rect[2] as f32 * self.pixels as f32);
            let dest = Rect::from_min_size(label.min + *offset * pixel, texture.resolution_vec2() * pixel);
            painter.rect_filled(target, 2, bg);
            painter.with_clip_rect(target).image(
                texture.id(),
                dest,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
    }
}

/// TextEdit owns the selection, while the model owns the contents. Keep a
/// focused field attached to its characters when another process inserts text
/// or when an external change arrives in the middle of an IME composition.
fn remap_input(ctx: &egui::Context, id: Id, old: &str, new: &str) {
    if old == new {
        return;
    }
    if let Some(mut state) = TextEdit::load_state(ctx, id) {
        if let Some(cursor) = state.cursor.char_range() {
            let r = cursor.as_sorted_char_range();
            let span = arbor_native::sync::map_selection(old, new, r.start.0..r.end.0);
            let mut range = egui::text::CCursorRange::two(
                egui::text::CCursor::new(span.start),
                egui::text::CCursor::new(span.end),
            );
            if cursor.primary.index < cursor.secondary.index {
                std::mem::swap(&mut range.primary, &mut range.secondary);
            }
            state.cursor.set_char_range(Some(range));
        }
        state.clear_undoer();
        state.store(ctx, id);
    }
}

pub(super) fn tracked_input(
    ui: &mut Ui,
    id: Id,
    text: &mut String,
    build: impl for<'a> FnOnce(&'a mut String) -> TextEdit<'a>,
) -> Response {
    let key = id.with("last-edit-buffer");
    if ui.memory(|m| m.has_focus(id))
        && let Some(last) = ui.data_mut(|d| d.get_temp::<String>(key))
    {
        remap_input(ui.ctx(), id, &last, text);
    }
    let response = ui.add(build(text).id(id));
    // Keep the anchor when Windows activates the MCP client instead.
    // Response::has_focus also requires the OS window to be foreground.
    if ui.memory(|m| m.has_focus(id)) {
        ui.data_mut(|d| d.insert_temp(key, text.clone()));
    } else if response.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(key));
    }
    response
}

pub(super) struct Draft {
    pub page: usize,
    // Several labels can edit the same value on one page.
    pub index: Option<usize>,
    pub click: Option<Pos2>,
    pub opening_press: bool,
    pub key: String,
    before: String,
    text: String,
    spec: Value,
    first: bool,
    template: String,
    last_rect: Option<Rect>,
    warning: String,
    preview: Option<Preview>,
}
impl Draft {
    pub(super) fn changed(&self) -> bool {
        self.text != self.before
    }
}
fn read(p: &Project, key: &str) -> Option<String> {
    if let Some(id) = key.strip_prefix("score:") {
        let q = p.regions.get(p.question(id).ok()?)?;
        return Some(q.info.score.map(|n| n.to_string()).unwrap_or_default());
    }
    if key == "exam_type" && p.template_id() == "prop_axis" {
        return Some(templates::axis_title_parts(p.title()).1.into());
    }
    if key == "title" {
        return Some(p.title().into());
    }
    let m = &p.settings;
    if let Some(d) = &m.preset {
        return Some(
            match key {
                "subject" => &m.subject,
                "subtitle" => &m.subtitle,
                "footer" => &m.footer,
                "accent" => &d.accent,
                _ => return None,
            }
            .clone(),
        );
    }
    Some(p.field(key).to_owned())
}
fn edited(p: &Project, draft: &Draft) -> Result<Project> {
    let k = draft.key.as_str();
    let value = draft.text.trim();
    let mut next = p.clone();
    ensure!(
        draft.template == p.template_id() && read(p, k).as_deref() == Some(draft.before.as_str()),
        "편집 중에 다른 곳에서 같은 항목을 수정했습니다. 바뀐 내용을 확인하세요."
    );
    if k == "exam_type" && p.template_id() == "prop_axis" {
        let (year, _) = templates::axis_title_parts(p.title());
        ensure!(!value.is_empty(), "시험 구분을 입력하세요.");
        if year.is_empty() {
            next.set_title(value);
        } else {
            next.set_title(&format!("{year}학년도 {value}"));
        }
    } else if k == "title" {
        ensure!(!value.is_empty(), "문서 제목을 입력하세요.");
        next.set_title(value);
    } else if let Some(id) = k.strip_prefix("score:") {
        let i = p.question(id)?;
        let score = if value.is_empty() {
            None
        } else {
            Some(value.parse::<u8>().ok().filter(|v| *v <= 100).context("배점은 0~100 사이로 입력하세요.")?)
        };
        next.regions[i].info.score = score;
    } else if let Some(d) = &mut next.settings.preset {
        let target = match k {
            "subject" => &mut next.settings.subject,
            "subtitle" => &mut next.settings.subtitle,
            "footer" => &mut next.settings.footer,
            "accent" => &mut d.accent,
            _ => bail!("표시 항목이 바뀌었습니다."),
        };
        *target = value.to_owned();
    } else {
        let input = if k == "chapter_number" { format!("{value:0>2}") } else { value.to_owned() };
        next.fields.insert(k.to_owned(), input);
    }
    next.validate()?;
    Ok(next)
}
impl Editor {
    /// Paper entry is a draft until Enter/blur. Keep it active and remap its
    /// selection when someone edits a different part of the same title. For
    /// overlapping edits put the local value in the normal conflict flow, so
    /// the "save a copy" choice includes the user's draft.
    pub(super) fn prepare_shared_field(&mut self, incoming: &Project) {
        let Some(mut draft) = self.paper_input.take() else {
            return;
        };
        let remote = read(incoming, &draft.key);
        if incoming.template_id() == draft.template
            && let Some(value) = remote
        {
            if draft.before == value {
                self.paper_input = Some(draft);
                return;
            }
            let textual = matches!(draft.key.as_str(), "title" | "subject" | "subtitle" | "footer")
                || matches!(draft.spec["type"].as_str(), Some("text" | "textarea"));
            let combined = if draft.before == draft.text || draft.text == value {
                Some(value.clone())
            } else if textual {
                arbor_native::sync::merge_text(&draft.before, &draft.text, &value).ok()
            } else {
                None
            };
            if let Some(next) = combined {
                let id = Id::unique(("paper-entry", &self.doc.id, draft.page, &draft.key)).with("input");
                remap_input(&self.ctx, id, &draft.text, &next);
                draft.text = next;
                draft.before = value;
                draft.warning.clear();
                self.paper_input = Some(draft);
                return;
            }
        }
        if draft.text == draft.before {
            return;
        }
        match edited(&self.doc.project, &draft) {
            Ok(local) => self.update("", true, |p| *p = local),
            Err(e) => self.problem(format!(
                "편집 중에 문서가 변경됐습니다. 아래 입력을 복사해 보관할 수 있습니다.\n\n{}\n\n{e}",
                draft.text
            )),
        }
    }
    fn field_spec(&self, key: &str) -> Option<&'static Value> {
        self.doc.project.native()?["fields"].as_array()?.iter().find(|f| f["key"] == key)
    }

    pub(super) fn inline_field(&self, key: &str) -> bool {
        key != "accent"
            && !matches!(
                self.field_spec(key).and_then(|s| s["type"].as_str()),
                Some("color" | "select" | "checkbox" | "textarea")
            )
    }

    pub(super) fn open_field(&mut self, page: usize, key: String) {
        self.commit_field(true);
        let p = &self.doc.project;
        let Some(before) = read(p, &key) else {
            return;
        };
        let spec = if key == "exam_type" && p.template_id() == "prop_axis" {
            let (year, _) = templates::axis_title_parts(p.title());
            serde_json::json!({"type":"text","max_length": if year.is_empty() {32} else {24}})
        } else {
            self.field_spec(&key).cloned().unwrap_or_default()
        };
        let field = Draft {
            page,
            key,
            index: None,
            click: None,
            opening_press: false,
            before: before.clone(),
            text: before,
            spec,
            first: true,
            template: p.template_id().into(),
            last_rect: None,
            warning: String::new(),
            preview: None,
        };
        self.paper_input = Some(field);
        self.focus_body = false;
        self.ctx.request_repaint();
    }
    pub(super) fn commit_field(&mut self, outside: bool) {
        let Some(mut d) = self.paper_input.take() else {
            return;
        };
        if d.text == d.before {
            return;
        }
        match edited(&self.doc.project, &d) {
            Ok(next) => {
                self.update("", true, |p| *p = next);
                self.title();
            }
            Err(e) if outside => self.toast(format!("{e} 변경을 취소했습니다."), true),
            Err(e) => {
                d.warning = e.to_string();
                d.first = true;
                self.paper_input = Some(d);
            }
        }
        self.ctx.request_repaint();
    }
    pub(super) fn field_keys(&mut self) -> bool {
        if self.paper_input.is_none() {
            return false;
        }
        let ctx = &self.ctx;
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.paper_input = None;
            return true;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::S)) {
            self.commit_field(false);
            return self.paper_input.is_some();
        }
        // Finish before another control can change the document, including
        // Save As, the document picker, or a different page under the pointer.
        if let Some(d) = &self.paper_input
            && let Some(r) = d.last_rect
            && ctx.input(|i| {
                i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.contains(p))
            })
        {
            self.commit_field(true);
        }
        self.paper_input.is_some()
    }
    pub(super) fn draw_field(
        &mut self,
        painter: &Painter,
        viewport: Rect,
        anchor: Option<Rect>,
        pixels: u32,
    ) {
        let Some(d) = &mut self.paper_input else {
            return;
        };
        let Some(target) = anchor.filter(|r| r.intersects(viewport)) else {
            self.commit_field(true);
            return;
        };
        let c = colors();
        let ctx = self.ctx.clone();
        let key = &d.key;
        let mode = d.spec["type"].as_str().unwrap_or("text");
        let color_entry = key == "accent" || mode == "color";
        let choice = mode == "select" || mode == "checkbox";
        let multi = mode == "textarea";
        let popup = color_entry || choice || multi;

        let is_score = key.starts_with("score:");
        let cap = d.spec["max_length"].as_u64().map_or_else(
            || match key.as_str() {
                "title" => 55,
                "subject" => 32,
                "subtitle" => 50,
                "accent" => 7,
                _ if is_score => 3,
                _ => 60,
            },
            |n| n as usize,
        );
        let space = viewport.shrink(8.);
        let hit = self.worker.book.as_ref().and_then(|book| {
            let fields = book.fields.get(d.page)?;
            match d.index {
                Some(i) => fields.get(i).filter(|f| f.field == *key),
                None => fields.iter().find(|f| f.field == *key),
            }
        });
        let align = match hit.map(|f| f.align) {
            Some("center") => Align2::CENTER_CENTER,
            Some("right") => Align2::RIGHT_CENTER,
            _ => Align2::LEFT_CENTER,
        };
        let ink = hit.map_or(Color32::from_rgb(25, 37, 34), |f| hex(&f.color));
        let size = if is_score { 15. } else { (target.height() - 6.).max(8.) };
        let face = if hit.is_some_and(|f| f.bold) { bold(size) } else { normal(size) };
        let inline_hit = hit.filter(|_| !popup && pixels > 0);
        let preferred = if color_entry {
            292.
        } else if choice {
            198.
        } else if multi {
            390.
        } else {
            target.width().max(if is_score { 56. } else { 30. })
        };
        let w = if popup { preferred.min(space.width().max(96.)) } else { preferred };
        let h = if color_entry {
            484_f32.min(space.height())
        } else if multi {
            188.
        } else if popup {
            124.
        } else {
            target.height().max(ctx.fonts_mut(|f| f.row_height(&face)) + 6.)
        };
        let x = target.center().x - w / 2.;
        let y = if popup { target.bottom() + 6. } else { target.center().y - h / 2. };
        let origin = if !popup {
            pos2(x, y)
        } else {
            pos2(
                x.clamp(space.left(), (space.right() - w).max(space.left())),
                y.clamp(space.top(), (space.bottom() - h).max(space.top())),
            )
        };
        let band = self
            .doc
            .project
            .settings
            .preset
            .as_ref()
            .filter(|p| p.header == "band" && matches!(key.as_str(), "title" | "subtitle"))
            .map(|p| hex(&p.accent));
        let mut commit = false;
        let mut blur = false;
        let first = d.first;
        let id = Id::unique(("paper-entry", &self.doc.id, d.page, &d.key));
        let ret = Area::new(id)
            .fade_in(false)
            .fixed_pos(origin)
            .constrain_to(space)
            .constrain(popup)
            .order(Order::Foreground)
            .movable(false)
            .default_size(vec2(w, h))
            .show(&ctx, |ui| {
                if !popup {
                    ui.set_clip_rect(viewport);
                }
                let frame = if popup {
                    Frame::new()
                        .fill(c.surface)
                        .stroke((1., c.stroke))
                        .inner_margin(12)
                        .corner_radius(9)
                        .shadow(egui::epaint::Shadow {
                            offset: [0, 5],
                            blur: 19,
                            spread: 0,
                            color: Color32::from_black_alpha(37),
                        })
                } else {
                    Frame::NONE.inner_margin(Margin::symmetric(3, 3))
                };
                frame.show(ui, |ui| {
                    ui.set_width((w - if popup { 26. } else { 6. }).max(24.));
                    ui.spacing_mut().item_spacing.y = 4.;
                    if popup && !color_entry {
                        label(ui, d.spec["label"].as_str().unwrap_or("강조 색상"));
                        ui.add_space(3.);
                    }
                    if color_entry {
                        let name = d.spec["label"].as_str().unwrap_or("강조 색상");
                        ScrollArea::vertical()
                            .max_height((h - 26.).max(180.))
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                if let Some(value) = picker::picker(ui, id, name, &d.text, true) {
                                    d.text = value;
                                }
                            });
                        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                            commit = true;
                        }
                    } else if choice {
                        let choices = if mode == "checkbox" {
                            vec!["true", "false"]
                        } else {
                            d.spec["options"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(Value::as_str)
                                .collect()
                        };
                        for v in choices {
                            let caption = match v {
                                "true" => "표시",
                                "false" => "숨기기",
                                _ => v,
                            };
                            if button(
                                ui,
                                if d.text == v { ph::CHECK } else { "" },
                                caption,
                                ui.available_width(),
                                30.,
                                if d.text == v { Kind::On } else { Kind::Bare },
                            )
                            .clicked()
                            {
                                d.text = v.into();
                                commit = true;
                            }
                        }
                    } else {
                        let width = ui.available_width();
                        let preview = &mut d.preview;
                        let mut layout = |ui: &Ui, buffer: &dyn TextBuffer, _: f32| {
                            let text = buffer.as_str();
                            if let Some(hit) = inline_hit {
                                if !preview
                                    .as_ref()
                                    .is_some_and(|p| &p.hit == hit && p.pixels == pixels && p.text == text)
                                {
                                    *preview = Preview::new(ui.ctx(), hit, &d.before, text, pixels).ok();
                                }
                                if let Some(p) = preview {
                                    return p.layout(ui, &face, width);
                                }
                            }
                            ui.fonts_mut(|f| f.layout_no_wrap(text.into(), face.clone(), ink))
                        };
                        ui.visuals_mut().selection.bg_fill =
                            Color32::from_rgba_unmultiplied(70, 154, 235, 85);
                        if inline_hit.is_some() {
                            // egui recolors selected glyphs even when the layout is transparent.
                            // Only the selection background should overlay the typeset label.
                            ui.visuals_mut().selection.stroke.color = Color32::TRANSPARENT;
                        }
                        if !multi {
                            ui.visuals_mut().text_cursor.stroke.color = ink;
                        }
                        let box_ui = if multi {
                            TextEdit::multiline(&mut d.text)
                                .desired_rows(5)
                                .font(normal(14.))
                                .frame(input_frame())
                        } else {
                            TextEdit::singleline(&mut d.text)
                                .min_size(vec2(width, h - 6.))
                                .font(face.clone())
                                .layouter(&mut layout)
                                .margin(0)
                                .align(align)
                                .frame(Frame::NONE)
                                .text_color(ink)
                        };
                        let output =
                            box_ui.id(id.with("input")).desired_width(width).char_limit(cap).show(ui);
                        let r = output.response;
                        if r.changed() {
                            d.warning.clear();
                        }
                        if first {
                            r.request_focus();
                            let mut state = TextEdit::load_state(&ctx, r.id).unwrap_or_default();
                            let range = if let Some(pos) = d.click.take().filter(|_| !multi && !is_score) {
                                // The press hit the sheet before this TextEdit existed.
                                // Transfer the ongoing gesture to its native selection handler.
                                if ctx.input(|i| i.pointer.primary_down()) {
                                    d.opening_press = true;
                                    ctx.set_dragged_id(r.id);
                                }
                                let offset = pos - output.galley_pos + vec2(output.galley.rect.left(), 0.);
                                egui::text::CCursorRange::one(output.galley.cursor_from_pos(offset))
                            } else {
                                egui::text::CCursorRange::two(
                                    egui::text::CCursor::new(0),
                                    egui::text::CCursor::new(d.text.chars().count()),
                                )
                            };
                            state.cursor.set_char_range(Some(range));
                            state.store(&ctx, r.id);
                        }
                        // The sheet can still receive the opening release as a
                        // click. It must not take focus back from this input.
                        if d.opening_press && !ctx.input(|i| i.pointer.primary_down()) {
                            d.opening_press = false;
                            if ctx.input(|i| i.pointer.primary_released()) {
                                r.request_focus();
                            }
                        }
                        if multi {
                            commit = primary(ui, ph::CHECK, "적용").clicked()
                                || ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
                        } else if !first && r.lost_focus() && !ctx.memory(|m| m.has_focus(r.id)) {
                            commit = ui.input(|i| i.key_pressed(Key::Enter));
                            blur = !commit;
                        }
                    }
                    if !d.warning.is_empty() {
                        ui.colored_label(c.danger, &d.warning);
                    }
                });
            });
        let paper = painter.with_clip_rect(viewport);
        if !popup {
            let bg = band.unwrap_or(Color32::WHITE);
            if let Some(preview) = d.preview.as_ref().filter(|_| inline_hit.is_some()) {
                preview.paint(&paper, target, bg);
            } else {
                paper.rect_filled(target, 2, bg);
            }
        }
        field_box(&paper, target, true);
        d.last_rect = Some(if popup { ret.response.rect } else { target }.expand(2.));
        d.first = false;
        if blur || commit {
            self.commit_field(blur);
        }
    }
}

#[test]
fn every_template_accepts_edits_to_its_printed_fields() -> Result<()> {
    use std::collections::BTreeSet;
    let dir = tempfile::tempdir()?;
    let lib = Library::open(dir.path())?;
    let doc = lib.create("함수", false)?;
    let mut base = doc.project.clone();
    base.settings.subject = "수학".into();
    let mut editor = Editor::new(&egui::Context::default(), lib, doc, None, Default::default());
    let mut engine = arbor_native::render::Engine::default();
    for (id, preset) in templates::builtin()
        .into_iter()
        .map(|p| (p.id.clone(), Some(p)))
        .chain(templates::IDS.into_iter().map(|id| (id.to_owned(), None)))
    {
        let mut p = base.clone();
        let count = templates::find(&id).and_then(templates::count).unwrap_or(2);
        p.regions = (0..count).map(|i| Region::new(&p.pages[0].id, i, "문항".into())).collect();
        templates::apply(&mut p, &id, preset)?;
        let book = engine.compose(&p, &editor.doc.assets)?;
        editor.doc.project = p;
        let mut seen = BTreeSet::new();
        for (page, fields) in book.fields.iter().enumerate() {
            for hit in fields {
                let key = hit.field.as_str();
                if !seen.insert(key) {
                    continue;
                }
                let value = match key {
                    "chapter_number" => "03",
                    "bar_color" | "accent" => "#123456",
                    "show_original_variant" => "false",
                    "sections" => "극한\n미분",
                    "series" if id == "arbor_press" => "J-WEB",
                    _ => "수열",
                };
                editor.open_field(page, key.into());
                let draft = editor.paper_input.as_mut().with_context(|| format!("{id}/{key}"))?;
                assert_ne!(draft.before, value, "{id}/{key}");
                draft.text = value.into();
                editor.commit_field(false);
                if let Some(draft) = &editor.paper_input {
                    bail!("{id}/{key}: {}", draft.warning);
                }
                assert_eq!(read(&editor.doc.project, key).as_deref(), Some(value), "{id}/{key}");
            }
        }
        assert!(!seen.is_empty(), "{id}");
    }
    Ok(())
}

#[test]
fn anchor_paper_edits_validate_against_current_fields() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let lib = Library::open(dir.path())?;
    let mut doc = lib.create("함수", false)?;
    templates::apply(&mut doc.project, "anchor", None)?;
    let mut editor = Editor::new(&egui::Context::default(), lib, doc, None, Default::default());

    for (key, text, outside) in
        [("subject", "수학Ⅱ", false), ("chapter_number", "3", true), ("title", "미분", false)]
    {
        editor.open_field(0, key.into());
        editor.paper_input.as_mut().unwrap().text = text.into();
        editor.commit_field(outside);
        if let Some(draft) = &editor.paper_input {
            bail!("{key}: {}", draft.warning);
        }
    }
    let project = &editor.doc.project;
    assert_eq!(project.field("subject"), "수학Ⅱ");
    assert_eq!(project.field("chapter_number"), "03");
    assert_eq!(project.title(), "미분");

    editor.open_field(0, "subject".into());
    editor.paper_input.as_mut().unwrap().text = "가".repeat(21);
    editor.commit_field(false);
    assert!(editor.paper_input.as_ref().unwrap().warning.contains("대단원"));
    assert_eq!(editor.doc.project.field("subject"), "수학Ⅱ");
    Ok(())
}

#[test]
fn axis_body_edit_preserves_year_and_portable_title() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let lib = Library::open(dir.path())?;
    let mut doc = lib.create("2027학년도 S2_H2", false)?;
    templates::apply(&mut doc.project, "prop_axis", None)?;
    let mut editor = Editor::new(&egui::Context::default(), lib, doc, None, Default::default());
    editor.open_field(1, "exam_type".into());
    let draft = editor.paper_input.as_mut().unwrap();
    assert_eq!(draft.text, "S2_H2");
    draft.text = "기말 시험".into();
    editor.commit_field(false);
    assert_eq!(editor.doc.project.title(), "2027학년도 기말 시험");
    assert!(!editor.doc.project.fields.contains_key("exam_type"));
    assert_eq!(templates::axis_title_parts(" 2028 학년도  연습 "), ("2028", "연습"));
    assert_eq!(templates::axis_title_parts("기존 제목"), ("", "기존 제목"));
    Ok(())
}
