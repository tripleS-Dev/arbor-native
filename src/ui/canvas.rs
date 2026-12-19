use super::*;
use arbor_native::render::layout::{HEIGHT, WIDTH};
use eframe::egui::epaint::Shadow;

const GAP: f32 = 28.;
const START: f32 = 29.;
const PAD: f32 = 32.;

#[derive(Clone, Copy)]
pub(super) struct CanvasOrigin {
    offset: Vec2,
    size: Vec2,
    left: f32,
}

impl CanvasOrigin {
    fn zoom_offset(self, anchor: Vec2, size: Vec2, left: f32) -> Vec2 {
        let point = self.offset + anchor - vec2(self.left, START);
        let page = (point.y / (self.size.y + GAP)).floor().max(0.);
        let local = point.y - page * (self.size.y + GAP);
        // Only the paper scales. Margins and inter-page gaps stay in screen units.
        let y = local.clamp(0., self.size.y) * (size.y / self.size.y - 1.) + local;
        vec2(left + point.x * size.x / self.size.x, START + page * (size.y + GAP) + y) - anchor
    }
}

impl Editor {
    pub(super) fn canvas(&mut self, ui: &mut Ui) {
        CentralPanel::default()
            .frame(Frame::new().fill(if self.preview { colors().preview } else { colors().desk }))
            .show(ui, |ui| {
                let Some(book) = self.worker.book.clone() else {
                    ui.centered_and_justified(|ui| {
                        if let Some(e) = &self.worker.problem {
                            ui.label(RichText::new(e).color(colors().danger));
                        } else {
                            ui.spinner();
                        }
                    });
                    return;
                };
                let viewport = ui.available_rect_before_wrap();
                let w = viewport.width();
                let h = viewport.height();
                let pad = PAD;
                let gap = GAP;
                let base = 794.;
                let wheel = ui.input(|i| i.zoom_delta());
                let wheel_zoom = (wheel - 1.).abs() > 0.001
                    && self.modal == Dialog::None
                    && ui.rect_contains_pointer(viewport);
                if wheel_zoom {
                    self.zoom = Zoom::Percent((self.scale * wheel * 100.).round().clamp(35., 180.) as u16);
                }
                let max_w = (w - pad * 2.).max(160.);
                let percent = match self.zoom {
                    Zoom::Auto => (max_w / base * 100.).floor().min(100.),
                    Zoom::Page => ((max_w / base).min((h - 66.) / 1123.) * 100.).floor(),
                    Zoom::Width => (max_w / base * 100.).floor(),
                    Zoom::Percent(v) => v as f32,
                }
                .clamp(35., 180.);
                self.scale = percent / 100.;
                let width = (base * self.scale).round();
                let height = (width * 3508. / 2480.).round();
                let stride = height + gap;
                let start = START;
                let size = vec2(width, height);
                let mut left = ((w - width) * 0.5).floor().max(pad);
                let mut scroll =
                    ScrollArea::both().id_salt(("document", &self.doc.id)).auto_shrink([false, false]);
                let mut offset = None;
                if let Some(old) = self.canvas_origin
                    && old.size != size
                {
                    let anchor = ui
                        .input(|i| i.pointer.hover_pos())
                        .filter(|_| wheel_zoom)
                        .unwrap_or(viewport.center())
                        - viewport.min;
                    let target = old.zoom_offset(anchor, size, left);
                    scroll = scroll.horizontal_scroll_offset(target.x.max(0.));
                    offset = Some(target.y.max(0.));
                }
                if let Some(n) = self.go_to.take() {
                    offset = Some(n as f32 * stride);
                }
                if self.worker.ready == self.epoch
                    && let Some(i) = self.go_question.take()
                    && let Some((pg, slot)) = book.locate(i)
                {
                    let top = pg as f32 * stride + start + slot.y as f32 / HEIGHT as f32 * height;
                    let bottom = top + book.heights[i] as f32 / HEIGHT as f32 * height;
                    let y = self.canvas_origin.map_or(0., |a| a.offset.y);
                    if top < y + 18. || bottom > y + h - 20. {
                        offset = Some((top - h * 0.19).max(0.));
                    }
                }
                if let Some(o) = offset {
                    scroll = scroll.vertical_scroll_offset(o);
                }
                let mut current = self.page;
                let mut selected = None;
                let mut select_field = None;
                let mut double = false;
                let mods = ui.input(questions::click_modifiers);
                let multi = mods.shift || mods.command || mods.ctrl;
                let mut field_rect = None;
                let ppp = ui.ctx().pixels_per_point();
                let mut field_pixels = 0;
                let result = scroll.show_viewport(ui, |ui, view| {
                    let full_width = ui.available_width().max(width + pad * 2.);
                    left = ((full_width - width) * 0.5).floor();
                    let full_height = height * book.sheets.len() as f32
                        + gap * book.sheets.len().saturating_sub(1) as f32
                        + 2. * start;
                    let (area, _) = ui.allocate_exact_size(vec2(full_width, full_height), Sense::hover());
                    let first = (view.top() / stride).floor().max(0.) as usize;
                    let last = ((view.bottom() / stride).floor() as usize + 1).min(book.sheets.len());
                    let painter = ui.painter().clone();
                    current = ((view.center().y / stride).floor() as usize)
                        .min(book.sheets.len().saturating_sub(1));
                    for n in first..last {
                        let page = &book.sheets[n];
                        let min = area.min + vec2(left, start + n as f32 * stride);
                        let paper = Rect::from_min_size(min, vec2(width, height));
                        let shadow = Shadow {
                            offset: [0, 5],
                            blur: 20,
                            spread: 0,
                            color: Color32::from_black_alpha(if self.dark { 45 } else { 16 }),
                        };
                        painter.add(shadow.as_shape(paper, 1));
                        painter.rect_filled(paper, 1, Color32::WHITE);
                        painter.rect_stroke(
                            paper,
                            1,
                            (0.7, Color32::from_black_alpha(22)),
                            StrokeKind::Outside,
                        );
                        let tile = self.worker.canvas_tile(n, (width * ppp * 1.3) as u32);
                        let pixels = tile.as_ref().map_or(0, |t| t.resolution()[0] as u32);
                        if let Some(texture) = tile {
                            painter.image(
                                texture.id(),
                                paper,
                                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                Color32::WHITE,
                            );
                        } else {
                            ui.place(
                                Rect::from_center_size(paper.center(), vec2(22., 22.)),
                                Spinner::new().color(colors().green),
                            );
                        }
                        if self.preview {
                            continue;
                        }
                        let response = ui.interact(paper, ui.scope_id().with(("paper", n)), Sense::click());
                        let press = if response.is_pointer_button_down_on() {
                            ui.input(|i| {
                                i.pointer.primary_pressed().then(|| i.pointer.press_origin()).flatten()
                            })
                        } else {
                            None
                        };
                        let pointer = press.or_else(|| response.hover_pos());
                        let click = (response.clicked() || response.double_clicked())
                            && !self.paper_input.as_ref().is_some_and(|d| d.opening_press);
                        if click {
                            selected = Some(None);
                        }
                        // Text labels sit above the editable color band. Only
                        // highlight the topmost target, just as for a click.
                        let mut hovered = None;
                        for (index, field) in book.fields[n].iter().enumerate() {
                            let [x, y, bw, bh] = field.rect;
                            let rect = Rect::from_min_size(
                                min + vec2(width * x as f32, height * y as f32),
                                vec2(width * bw as f32, height * bh as f32),
                            )
                            .expand(3.);
                            let active = self.paper_input.as_ref().is_some_and(|e| {
                                e.page == n && e.key == field.field && e.index.is_none_or(|i| i == index)
                            });
                            if active && field_rect.is_none() {
                                field_rect = Some(rect);
                                field_pixels = pixels;
                            }
                            if pointer.is_some_and(|p| rect.contains(p)) {
                                hovered = (!active).then_some((index, &field.field, rect));
                            }
                        }
                        if let Some((index, key, rect)) = hovered {
                            if click || (press.is_some() && self.inline_field(key)) {
                                select_field = Some((n, key.clone(), rect, Some(index)));
                                field_pixels = pixels;
                            } else {
                                field::field_box(&painter, rect, false);
                            }
                            ui.ctx().set_cursor_icon(if matches!(key.as_str(), "accent" | "bar_color") {
                                CursorIcon::PointingHand
                            } else {
                                CursorIcon::Text
                            });
                        }
                        for slot in &page.slots {
                            let Some(i) = book.index_in(&self.doc.project, slot) else {
                                continue;
                            };
                            let pos = min
                                + vec2(width * (slot.x / WIDTH) as f32, height * (slot.y / HEIGHT) as f32);
                            let line = slot.h;
                            let rect = Rect::from_min_size(
                                pos,
                                vec2(width * (slot.w / WIDTH) as f32, height * (line / HEIGHT) as f32),
                            )
                            .expand((6. * self.scale).clamp(2., 9.));
                            let over = pointer.is_some_and(|p| rect.contains(p));
                            let active = self.selection.items.contains(&i);
                            let problem = book.issues.iter().any(|e| e.index == slot.index);
                            if active || over || problem {
                                let color = if problem {
                                    Color32::from_rgb(190, 65, 56)
                                } else {
                                    Color32::from_rgb(13, 129, 91)
                                };
                                painter.rect_filled(
                                    rect.shrink(5. * self.scale),
                                    5,
                                    Color32::from_rgba_unmultiplied(
                                        22,
                                        158,
                                        113,
                                        if active { 10 } else { 6 },
                                    ),
                                );
                                painter.rect_stroke(
                                    rect,
                                    8,
                                    (
                                        if active { 1.25 } else { 1. },
                                        color.gamma_multiply(if active || problem { 0.63 } else { 0.38 }),
                                    ),
                                    StrokeKind::Inside,
                                );
                            }
                            if let Some(preset) = &self.doc.project.settings.preset
                                && let Some(score) = self.doc.project.regions[i].info.score
                            {
                                let badge = Rect::from_min_size(
                                    pos + vec2(
                                        if preset.numbers {
                                            if slot.number < 100 { 38. } else { 53. }
                                        } else {
                                            0.
                                        },
                                        3.,
                                    ) * self.scale,
                                    vec2(25. + 6.5 * (score.to_string().len() as f32 - 1.), 21.) * self.scale,
                                )
                                .expand(3.);
                                let score_key = format!("score:{}", self.doc.project.regions[i].id);
                                if self
                                    .paper_input
                                    .as_ref()
                                    .is_some_and(|e| e.page == n && e.key == score_key)
                                {
                                    field_rect = Some(badge);
                                }
                                if !multi && pointer.is_some_and(|p| badge.contains(p)) {
                                    painter.rect_stroke(
                                        badge,
                                        4,
                                        (1.25, Color32::from_rgb(86, 161, 137)),
                                        StrokeKind::Outside,
                                    );
                                    ui.ctx().set_cursor_icon(CursorIcon::Text);
                                    if click {
                                        select_field = Some((n, score_key, badge, None));
                                    }
                                    continue;
                                }
                            }
                            if over {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                if click {
                                    selected = Some(Some(i));
                                    double = !multi && response.double_clicked();
                                }
                            }
                        }
                    }
                });
                self.canvas_origin = Some(CanvasOrigin { offset: result.state.clamped_offset(), size, left });
                self.page = current;
                if let Some((n, key, rect, index)) = select_field {
                    self.open_field(n, key);
                    if let Some(draft) = &mut self.paper_input {
                        draft.index = index;
                        draft.click =
                            ui.input(|i| i.pointer.press_origin().or_else(|| i.pointer.interact_pos()));
                    }
                    field_rect = Some(rect);
                } else if let Some(index) = selected {
                    if double && index.is_some() {
                        self.select(index, false, false);
                        self.act(Self::open_source);
                    } else if let Some(i) = index {
                        self.click_question(i, mods, None);
                    } else {
                        self.select(None, false, false);
                    }
                }
                self.draw_field(ui.painter(), viewport, field_rect, field_pixels);
            });
        let hovered = self.ctx.input(|i| !i.raw.hovered_files.is_empty());
        if hovered {
            let painter = self.ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("drop-zone")));
            let r = self.ctx.content_rect().shrink(9.);
            painter.rect_filled(r, 9, Color32::from_rgba_unmultiplied(230, 246, 237, 239));
            painter.rect_stroke(r, 9, (2., colors().green), StrokeKind::Inside);
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                "여기에 ARBOR 파일 또는 그림을 놓으세요",
                bold(22.),
                colors().accent,
            );
        }
    }
}

#[test]
fn wheel_zoom_keeps_page_eight_under_pointer() {
    let anchor = vec2(620., 250.);
    let old = CanvasOrigin {
        offset: vec2(0., START + 7. * (898. + GAP) + 449. - anchor.y),
        size: vec2(635., 898.),
        left: 82.,
    };
    let new_size = vec2(1429., 2021.);
    let target = old.zoom_offset(anchor, new_size, PAD);
    let point = target + anchor;
    assert!((point.x - PAD - 538. / 635. * new_size.x).abs() < 0.01);
    assert!((point.y - START - 7. * (2021. + GAP) - 1010.5).abs() < 0.01);
}
