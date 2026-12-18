use super::*;
use arbor_native::{media::edits, render};

#[derive(Default)]
pub(in crate::ui) struct Draft {
    id: String,
    question: String,
    body: String,
    source: String,
    occurrence: Option<usize>,
    at: usize,
    original: Option<String>,
    svg: String,
    texture: Option<TextureHandle>,
    error: String,
    width: u8,
    align: usize,
    initial_align: usize,
    auto: bool,
    refresh: Option<Instant>,
    confirm: bool,
}
const ALIGN: [&str; 3] = ["left", "center", "right"];

impl Draft {
    fn draw(&mut self, ctx: &egui::Context, g: Result<media::Graphic>) {
        self.refresh = None;
        self.texture = None;
        self.error.clear();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| render::graphic(g?)))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("그림을 표시할 수 없습니다.")));
        match result {
            Ok(image) => {
                let rgba = image.into_rgba8();
                let pic = ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    &rgba,
                );
                self.texture = Some(ctx.load_texture("figure-preview", pic, TextureOptions::LINEAR));
            }
            Err(e) => self.error = format!("{e:#}"),
        }
    }
    fn stale(&self, q: Option<&Region>) -> bool {
        q.is_none_or(|q| q.id != self.question || q.text != self.body)
    }
}
impl Editor {
    pub(in crate::ui) fn test_figure_dialog(&mut self) -> Result<()> {
        let old = self.figure.source.clone();
        self.figure.svg = self.figure.svg.replacen("#293632", "#183a78", 1);
        self.figure.width = 52;
        self.figure.auto = false;
        self.figure.align = 2;
        self.apply_figure(false)?;
        self.flush()?;
        let fresh = self.lib.load(&self.doc.id)?;
        let q = &fresh.project.regions[2];
        let link = &edits::links(&q.text)[0];
        ensure!(
            link.src != old && link.placement.width_percent == Some(52) && link.placement.align == "right",
            "그림 배치 오류"
        );
        ensure!(
            String::from_utf8(fresh.assets.figure(q, link.src)?.data)?.contains("#183a78"),
            "SVG 저장 오류"
        );
        self.set_cursor(link.chars.clone());
        self.open_figure(None)?;
        ensure!(self.figure.texture.is_some(), "그림 미리보기 오류");
        std::fs::write(self.qa.as_ref().unwrap().folder.join("figure-ok.txt"), link.src)?;
        Ok(())
    }
    pub(in crate::ui) fn open_figure(&mut self, unlinked: Option<String>) -> Result<()> {
        let q = self.question().context("그림을 넣을 문항을 선택하세요.")?;
        let span = self.span()?;
        let (source, occurrence, layout) = if let Some(src) = unlinked {
            (src, None, media::Placement::default())
        } else {
            let entry = edits::links(&q.text)
                .into_iter()
                .find(|l| l.chars == span)
                .context("그림을 다시 선택하세요.")?;
            (entry.src.to_owned(), Some(entry.occurrence), entry.placement)
        };
        let graphic = self.doc.assets.figure(q, &source);
        let original = graphic
            .as_ref()
            .ok()
            .filter(|g| g.ext == "svg")
            .map(|g| String::from_utf8_lossy(&g.data).into_owned());
        let ratio = graphic.as_ref().map_or(0.58, |g| layout.auto_ratio(q, g));
        let align = ALIGN.iter().position(|a| *a == layout.align).unwrap_or(1);
        let mut draft = Draft {
            id: arbor_native::uid(),
            question: q.id.clone(),
            body: q.text.clone(),
            source,
            occurrence,
            at: span.start,
            svg: original.clone().unwrap_or_default(),
            original,
            align,
            initial_align: align,
            auto: layout.width_percent.is_none(),
            width: layout.width_percent.unwrap_or((ratio * 100.).round() as u8),
            ..Default::default()
        };
        draft.draw(&self.ctx, graphic);
        self.figure = draft;
        self.show(Dialog::Figure);
        Ok(())
    }
    pub(in crate::ui) fn apply_figure(&mut self, remove: bool) -> Result<()> {
        let f = &self.figure;
        ensure!(!f.stale(self.question()), "문항이 바뀌었습니다. 그림을 다시 열어 주세요.");
        let i = self.selected.context("문항을 선택하세요.")?;
        let mut q = self.doc.project.regions[i].clone();
        let new = f.occurrence.is_none();
        let replace = f.original.as_ref().is_some_and(|old| old != &f.svg);
        let mut op = edits::Change {
            action: if remove {
                "delete"
            } else if new {
                "insert"
            } else if replace {
                "edit"
            } else {
                "layout"
            }
            .into(),
            question_id: q.id.clone(),
            source: Some(f.source.clone()),
            occurrence: f.occurrence,
            ..Default::default()
        };
        if !remove {
            ensure!(f.texture.is_some() && f.refresh.is_none(), "미리보기를 확인하세요.");
            op.at = new.then_some(f.at);
            op.width_percent = Some(if f.auto { 0 } else { f.width });
            op.align = (new || f.align != f.initial_align).then(|| ALIGN[f.align].into());
            if replace && !new {
                op.svg = Some(f.svg.clone());
            }
        }
        let mut inserts = vec![];
        op.apply(&mut q, &self.doc.assets, &mut inserts)?;
        ensure!(q.text.chars().count() <= arbor_native::model::MAX_TEXT, "본문 길이를 확인하세요.");
        let cursor = arbor_native::sync::map_selection(&f.body, &q.text, f.at..f.at);
        for (name, data) in inserts {
            self.lib.add_media(&self.doc.id, &name, &data)?;
            self.doc.assets.insert(name, data);
        }
        if q != self.doc.project.regions[i] {
            self.update("", true, |p| p.regions[i] = q);
        }
        self.close_dialog();
        self.set_cursor(cursor);
        Ok(())
    }

    pub(super) fn figure_view(&mut self, ui: &mut Ui) {
        let c = colors();
        let stale = self.figure.stale(self.question());
        let f = &mut self.figure;
        let new = f.occurrence.is_none();
        let editable = f.original.is_some() && !new;
        let h = (ui.ctx().content_rect().height() - 360.).clamp(180., 340.);
        if let Some(t) = f.refresh {
            if t.elapsed() >= Duration::from_millis(300) {
                let g = media::validate_svg(f.svg.as_bytes()).map(|[width, height]| media::Graphic {
                    data: f.svg.as_bytes().to_vec(),
                    ext: "svg",
                    width,
                    height,
                    ratio: None,
                });
                f.draw(&self.ctx, g);
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(60));
            }
        }
        if new {
            ui.label(muted(
                "연결되지 않은 원본 그림입니다. 본문의 커서 위치에 넣은 뒤 그림을 눌러 수정할 수 있습니다.",
            ));
        }
        let preview = |ui: &mut Ui| {
            ui.horizontal(|ui| {
                ui.label(strong("그림 미리보기", 14.));
                small_tag(ui, if f.original.is_some() { "SVG" } else { "이미지" }, c.green, c.tint);
            });
            ui.add_space(6.);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
            let p = ui.painter_at(r);
            p.rect_filled(r, 8, Color32::WHITE);
            p.rect_stroke(r, 8, (1., c.stroke), StrokeKind::Inside);
            if let Some(tex) = &f.texture {
                let size = tex.resolution_vec2();
                let scale = ((r.width() - 24.) / size.x).min((r.height() - 24.) / size.y);
                p.image(
                    tex.id(),
                    Rect::from_center_size(r.center(), size * scale),
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
            } else {
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    "그림을 확인하세요",
                    normal(14.),
                    Color32::DARK_GRAY,
                );
            }
        };
        if editable {
            ui.columns(2, |col| {
                preview(&mut col[0]);
                let ui = &mut col[1];
                ui.horizontal(|ui| {
                    ui.label(strong("SVG 코드", 14.));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if link(ui, "코드 복사", 12., c.green).clicked() {
                            self.ctx.copy_text(f.svg.clone());
                        }
                        if link(ui, "변경 취소", 12., c.muted).clicked() {
                            f.svg.clone_from(f.original.as_ref().unwrap());
                            f.refresh = Some(Instant::now());
                        }
                    });
                });
                ui.add_space(6.);
                ScrollArea::both()
                    .id_salt(("svg-scroll", &f.id))
                    .max_height(h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let input = TextEdit::multiline(&mut f.svg)
                            .id(Id::unique(("svg-input", &f.id)))
                            .code_editor()
                            .font(FontId::monospace(12.5))
                            .desired_width(f32::INFINITY)
                            .min_size(vec2(ui.available_width(), h - 9.))
                            .char_limit(2 * 1024 * 1024);
                        if ui.add(input).changed() {
                            f.refresh = Some(Instant::now());
                            f.confirm = false;
                        }
                    });
            });
        } else {
            preview(ui);
        }
        ui.add_space(12.);
        ui.columns(2, |cols| {
            cols[0].horizontal(|ui| {
                ui.label(strong("너비", 13.5));
                ui.allocate_ui_with_layout(vec2(83., 31.), Layout::top_down(Align::Min), |ui| {
                    toggle(ui, "자동", &mut f.auto);
                });
                ui.spacing_mut().slider_width = (ui.available_width() - 66.).max(60.);
                ui.add_enabled(!f.auto, Slider::new(&mut f.width, 1..=100).suffix("%"));
            });
            cols[1].horizontal(|ui| {
                ui.label(strong("정렬", 13.5));
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 34.),
                    Layout::top_down(Align::Min),
                    |ui| {
                        segmented(ui, "figure-align", &mut f.align, &["왼쪽", "가운데", "오른쪽"]);
                    },
                );
            });
        });
        ui.add_space(7.);
        if stale {
            ui.colored_label(
                c.danger,
                "다른 곳에서 문항이 바뀌었습니다. 필요하면 코드를 복사한 뒤 다시 열어 주세요.",
            );
        } else if f.confirm {
            ui.colored_label(c.warning, "이 그림을 본문에서 삭제할까요? 이전 그림은 변경 기록에 남습니다.");
        } else if !f.error.is_empty() {
            ui.colored_label(c.danger, &f.error);
        } else if f.refresh.is_some() {
            ui.label(muted("그림을 확인하는 중입니다."));
        } else {
            ui.label(muted("너비는 문항 본문을 기준으로 합니다. 용지에서 실제 크기와 위치를 확인하세요."));
        }
        let enabled = !stale && f.texture.is_some() && f.refresh.is_none();
        bottom(ui, |ui| {
            if self.figure.confirm {
                if ui
                    .add_enabled_ui(!stale, |ui| button(ui, ph::TRASH, "그림 삭제", 110., 37., Kind::Warn))
                    .inner
                    .clicked()
                {
                    self.act(|s| s.apply_figure(true));
                }
                if button(ui, "", "돌아가기", 84., 37., Kind::Border).clicked() {
                    self.figure.confirm = false;
                }
                return;
            }
            if ui
                .add_enabled_ui(enabled, |ui| {
                    button(ui, "", if new { "본문에 연결" } else { "적용" }, 100., 37., Kind::Accent)
                })
                .inner
                .clicked()
            {
                self.act(|s| s.apply_figure(false));
                return;
            }
            if button(ui, "", "취소", 65., 37., Kind::Border).clicked() {
                self.close_dialog();
                return;
            }
            if !new && !stale {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if plain(ui, ph::IMAGE, "파일로 교체").clicked() {
                        self.act(|s| {
                            let span = s.span()?;
                            s.pick_picture(Some(span))?;
                            if s.figure.stale(s.question()) {
                                s.close_dialog();
                            }
                            Ok(())
                        });
                    }
                    if plain(ui, ph::TRASH, "삭제").clicked() {
                        self.figure.confirm = true;
                    }
                });
            }
        });
    }
}
