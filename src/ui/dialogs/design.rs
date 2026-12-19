use super::*;
use crate::ui::{bars, inspector, worker};
use std::collections::HashMap;

struct Cover {
    preset: Preset,
    caption: String,
    native: bool,
    disabled: Option<String>,
    selected: bool,
}
impl Editor {
    pub(in crate::ui) fn open_gallery(&mut self) -> Result<()> {
        self.gallery = templates::builtin().into_iter().chain(self.lib.presets(false)?).collect();
        self.hidden = self.lib.presets(true)?;
        self.designer = Designer::default();
        self.show(Dialog::Templates);
        Ok(())
    }
    pub(in crate::ui) fn new_design(&mut self, previous: Option<Preset>) {
        let mut design =
            previous.clone().or_else(|| self.doc.project.settings.preset.clone()).unwrap_or_default();
        if previous.is_none() {
            design.name = "새 학습지".into();
            design.size = self.doc.project.settings.style.size;
            design.font = self.doc.project.settings.style.font.clone();
        }
        if self.qa.as_ref().is_some_and(|qa| qa.scene == "designer") {
            design.name = "주간 수학 과제".into();
            design.header = "band".into();
        }
        self.designer = Designer {
            preset: design,
            previous,
            worker: Some(worker::Worker::new(&self.ctx)),
            ..Default::default()
        };
        self.show(Dialog::Designer);
    }
    fn gallery_row(&mut self, ui: &mut Ui, title: &str, items: &[Cover]) {
        if items.is_empty() {
            return;
        }
        ui.add_space(4.);
        ui.label(strong(title, 14.6));
        ui.add_space(3.);
        let n = 5;
        let w = (ui.available_width() - (n - 1) as f32 * 12.) / n as f32;
        for row in items.chunks(n) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.;
                for a in row {
                    let d = &a.preset;
                    let result = ui
                        .add_enabled_ui(a.disabled.is_none(), |ui| {
                            ui.allocate_ui_with_layout(vec2(w, 187.), Layout::top_down(Align::Min), |ui| {
                                ui.set_width(w);
                                ui.spacing_mut().item_spacing.y = 0.;
                                let mut r =
                                    inspector::tile(ui, w, 143., d, self.thumbs.get(&d.id), a.selected);
                                let (caption, _) = ui.allocate_exact_size(vec2(w, 16.), Sense::hover());
                                ui.painter().text(
                                    caption.center(),
                                    Align2::CENTER_CENTER,
                                    &a.caption,
                                    normal(11.8),
                                    colors().muted,
                                );
                                if let Some(warning) = &a.disabled {
                                    r = r.on_disabled_hover_text(warning);
                                }
                                r.clicked()
                            })
                            .inner
                        })
                        .inner;
                    if result && a.disabled.is_none() {
                        if a.selected {
                            self.close_dialog();
                        } else {
                            self.act(|s| s.apply_preset(&d.id, (!a.native).then(|| d.clone())));
                        }
                    }
                }
            });
            ui.add_space(6.);
        }
    }
    pub(super) fn gallery_view(&mut self, ui: &mut Ui) {
        let p = &self.doc.project;
        let count = p.regions.len();
        let id = p.template_id();
        let to_item = |d: &Preset| {
            let changed = id == d.id && d.id.starts_with("custom_") && p.settings.preset.as_ref() != Some(d);
            Cover {
                preset: d.clone(),
                native: false,
                disabled: None,
                selected: id == d.id && !changed,
                caption: if changed {
                    "저장된 설정 적용".into()
                } else {
                    format!("{}단 · {}문항", d.columns, d.columns * d.rows)
                },
            }
        };
        let mut own = vec![];
        let mut builtin = vec![];
        let mut embedded = vec![];
        for d in &self.gallery {
            if d.id.starts_with("custom_") {
                own.push(to_item(d));
            } else {
                builtin.push(to_item(d));
            }
        }
        if let Some(d) = p.settings.preset.as_ref().filter(|d| !self.gallery.iter().any(|v| v.id == d.id)) {
            embedded.push(to_item(d));
        }
        let master: Vec<_> = templates::current()
            .iter()
            .map(|t| {
                let key = t["id"].as_str().unwrap();
                let caption = if let Some(n) = templates::count(t) {
                    format!("{n}문항 전용")
                } else {
                    match key {
                        "workbook_justn" => "한 쪽에 1문항",
                        "arbor_press" => "단원 간지 포함",
                        "anchor" | "anchor2" => "단계별 간지",
                        "just2" => "표지 · 1문항 / 2문항",
                        _ => "원본 배치",
                    }
                    .to_owned()
                };
                let disabled = if count == 0 {
                    Some("문항을 추가한 다음 사용할 수 있습니다.".to_owned())
                } else {
                    templates::check_count(t, count).err().map(|e| e.to_string())
                };
                Cover {
                    preset: Preset {
                        id: key.into(),
                        name: t["name"].as_str().unwrap().into(),
                        ..Default::default()
                    },
                    caption,
                    native: true,
                    disabled,
                    selected: id == key,
                }
            })
            .collect();
        ui.label(muted(format!("{count}문항 · 내용을 유지하고 서식과 기본 글꼴을 전환합니다.")));
        ui.add_space(8.);
        let h = (ui.ctx().content_rect().height() - 239.).clamp(200., 663.);
        ScrollArea::vertical().id_salt("gallery").max_height(h).auto_shrink([false, true]).show(ui, |ui| {
            self.gallery_row(ui, "학습지", &builtin);
            self.gallery_row(ui, "내 템플릿", &own);
            self.gallery_row(ui, "이 문서에만 포함된 양식", &embedded);
            self.gallery_row(ui, "ARBOR 시험지·교재", &master);
        });
        bottom(ui, |ui| {
            if button(ui, ph::PLUS, "템플릿 만들기", 130., 37., Kind::Accent).clicked() {
                self.new_design(None);
            }
            if button(ui, "", "닫기", 56., 37., Kind::Border).clicked() {
                self.close_dialog();
            }
            if !own.is_empty() || !self.hidden.is_empty() {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if plain(ui, ph::SLIDERS_HORIZONTAL, "내 템플릿 관리").clicked() {
                        self.show(Dialog::Manage);
                    }
                });
            }
        });
    }
    pub(super) fn manage_view(&mut self, ui: &mut Ui) {
        ui.label(muted("양식을 수정하거나 숨겨도 이미 만든 문서의 모양은 유지됩니다."));
        let own: Vec<_> = self.gallery.iter().filter(|d| d.id.starts_with("custom_")).cloned().collect();
        for (hidden, items) in [(false, own), (true, self.hidden.clone())] {
            if items.is_empty() {
                continue;
            }
            section(ui, if hidden { "숨긴 템플릿" } else { "내 템플릿" });
            for d in items {
                ui.push_id(&d.id, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(35., 46.), Sense::hover());
                        inspector::sample_page(ui.painter(), r, &d);
                        let title = fit_title(ui.painter(), &d.name, 210., bold(13.8));
                        ui.label(strong(title, 13.8)).on_hover_text(&d.name);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if plain(
                                ui,
                                if hidden { ph::EYE } else { ph::EYE_SLASH },
                                if hidden { "다시 표시" } else { "숨기기" },
                            )
                            .clicked()
                            {
                                self.act(|s| {
                                    s.lib.hide_preset(&d.id, !hidden)?;
                                    s.open_gallery()?;
                                    s.show(Dialog::Manage);
                                    Ok(())
                                });
                            }
                            if !hidden {
                                if plain(ui, ph::COPY, "복제").clicked() {
                                    self.new_design(None);
                                    self.designer.preset = d.clone();
                                    self.designer.preset.name =
                                        format!("{} 사본", d.name.chars().take(29).collect::<String>());
                                }
                                if plain(ui, ph::PENCIL_SIMPLE, "수정").clicked() {
                                    self.new_design(Some(d.clone()));
                                }
                            }
                        });
                    });
                    rule(ui);
                });
            }
        }
        bottom(ui, |ui| {
            if primary(ui, "", "완료").clicked() {
                self.close_dialog();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if plain(ui, ph::CARET_LEFT, "템플릿 목록").clicked() {
                    self.act(Self::open_gallery);
                }
            });
        });
    }
    fn save_design(&mut self, apply: bool) -> Result<()> {
        let d = self.lib.put_preset(self.designer.preset.clone(), self.designer.previous.as_ref())?;
        self.designer.previous = Some(d.clone());
        if apply {
            self.apply_preset(&d.id, Some(d.clone()))?;
        } else {
            self.open_gallery()?;
        }
        self.notify("내 템플릿에 저장했습니다.");
        Ok(())
    }
    pub(super) fn design_view(&mut self, ui: &mut Ui) {
        let c = colors();
        let h = (ui.ctx().content_rect().height() - 212.).clamp(282., 576.);
        let w = ui.available_width();
        let (body, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        let split = body.left() + w * 0.377 + 26.;
        let left = Rect::from_min_max(body.min, pos2(split - 26., body.bottom())).shrink2(vec2(0., 19.));
        let right = Rect::from_min_max(pos2(split, body.top()), body.max + vec2(25., 0.));
        let painter = ui.painter().with_clip_rect(ui.ctx().content_rect());
        painter.rect_filled(right, 0, c.desk);
        let total = body.expand2(vec2(25., 0.));
        painter.hline(total.x_range(), body.top(), (1., c.line));
        painter.hline(total.x_range(), body.bottom(), (1., c.line));
        let mut form = ui.new_child(UiBuilder::new().max_rect(left).layout(Layout::top_down(Align::Min)));
        ScrollArea::vertical()
            .id_salt("design-form")
            .max_height(left.height())
            .auto_shrink([false, false])
            .show(&mut form, |ui| {
                ui.set_width(left.width());
                ui.spacing_mut().item_spacing.y = 8.;
                let d = &mut self.designer.preset;
                label(ui, "템플릿 이름");
                let r = field(ui, "design-name", &mut d.name, "예) 주간 수학 과제", 32);
                if self.dialog_first {
                    r.request_focus();
                }
                ui.add_space(4.);
                label(ui, "머리말 모양");
                select_option(
                    ui,
                    "design-header",
                    &mut d.header,
                    &[
                        ("rule", "밑줄형"),
                        ("band", "색상 띠"),
                        ("frame", "테두리형"),
                        ("plain", "가운데 정렬"),
                    ],
                    37.,
                );
                ui.add_space(4.);
                if let Some(color) = picker::picker(ui, "design-accent", "강조 색상", &d.accent, false) {
                    d.accent = color;
                }
                ui.add_space(4.);
                let w = ui.available_width();
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.;
                    ui.allocate_ui_with_layout(vec2(w - 102., 58.), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(w - 102.);
                        label(ui, "기본 글꼴");
                        select_option(ui, "design-font", &mut d.font, &bars::FONTS, 37.);
                    });
                    ui.allocate_ui_with_layout(vec2(94., 58.), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(94.);
                        label(ui, "크기 (pt)");
                        let resp = ui.add_sized(
                            vec2(94., 37.),
                            DragValue::new(&mut d.size)
                                .custom_parser(crate::ui::bars::parse_font_size)
                                .range(7.0..=36.0)
                                .speed(0.1)
                                .max_decimals(1)
                                .custom_formatter(|v, _| {
                                    if v.fract() == 0. { format!("{v:.0}") } else { format!("{v:.1}") }
                                }),
                        );
                        if resp.changed() {
                            d.size = arbor_native::model::font_size_pt(d.size);
                        }
                    });
                });
                ui.add_space(9.);
                inspector::layout_controls(ui, d);
                ui.horizontal(|ui| {
                    ui.label("좌우 여백");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_sized(vec2(63., 30.), Label::new(format!("{} mm", d.margin)));
                        ui.spacing_mut().slider_width = 130.;
                        ui.add(Slider::new(&mut d.margin, 8..=30).show_value(false));
                    });
                });
                toggle(ui, "학번·이름란", &mut d.names);
                toggle(ui, "문항 번호", &mut d.numbers);
                ui.add_enabled_ui(d.columns == 2, |ui| {
                    let mut on = d.divider && d.columns == 2;
                    if toggle(ui, "단 사이 구분선", &mut on) {
                        d.divider = on;
                    }
                });
            });
        self.preview_design(&painter, right);
        ui.add_space(9.);
        ui.allocate_ui_with_layout(vec2(w, 37.), Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 9.;
            if button(ui, ph::CHECK, "저장 후 적용", 117., 37., Kind::Accent).clicked() {
                self.act(|s| s.save_design(true));
            }
            if button(ui, "", "저장만 하기", 91., 37., Kind::Border).clicked() {
                self.act(|s| s.save_design(false));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if plain(ui, ph::CARET_LEFT, "템플릿 목록").clicked() {
                    self.act(Self::open_gallery);
                }
            });
        });
    }
    fn preview_design(&mut self, p: &Painter, area: Rect) {
        let c = colors();
        let preview = &mut self.designer;
        let Some(ref mut worker) = preview.worker else {
            return;
        };
        // A separate queue and font cache leave the open document, its undo
        // stack, and MCP revision unchanged until the user presses Apply.
        let mut preset = preview.preset.clone();
        preset.name = "미리보기".into();
        let new = (preset, self.epoch);
        if preview.sent.as_ref() != Some(&new) {
            let mut model = self.doc.project.clone();
            model.settings.style = new.0.style();
            model.settings.preset = Some(new.0.clone());
            model.settings.native_size = false;
            model.options.watermark = None;
            preview.epoch += 1;
            preview.sent = Some(new);
            worker.layout(preview.epoch, &model, self.doc.assets.clone());
        }
        worker.poll(&self.ctx, preview.epoch);
        let width = 354_f32.min(area.width() - 50.).min((area.height() - 76.) * 2480. / 3508.);
        let paper = Rect::from_center_size(area.center() - vec2(0., 15.), vec2(width, width * 3508. / 2480.));
        p.add(
            egui::epaint::Shadow {
                offset: [0, 3],
                blur: 17,
                spread: 0,
                color: Color32::from_black_alpha(28),
            }
            .as_shape(paper, 0),
        );
        p.rect_filled(paper, 0, Color32::WHITE);
        if let Some(tex) = worker.canvas_tile(0, (width * self.ctx.pixels_per_point() * 1.7) as u32) {
            p.image(tex.id(), paper, Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), Color32::WHITE);
        } else {
            p.text(paper.center(), Align2::CENTER_CENTER, "미리보기 준비 중", normal(13.), Color32::GRAY);
        }
        let message = if worker.problem.is_some() {
            "미리보기를 만들 수 없습니다."
        } else {
            "첫 페이지 미리보기 · A4"
        };
        p.text(paper.center_bottom() + vec2(0., 21.), Align2::CENTER_CENTER, message, normal(12.5), c.muted);
    }
}
pub(in crate::ui) fn thumbnails(ctx: &egui::Context) -> HashMap<String, TextureHandle> {
    static PREVIEWS: include_dir::Dir<'_> = include_dir::include_dir!("$CARGO_MANIFEST_DIR/assets/previews");
    templates::current()
        .iter()
        .filter_map(|t| {
            let id = t["id"].as_str()?;
            let data = PREVIEWS
                .get_file(format!("{id}.png"))
                .map(|f| f.contents())
                .or_else(|| templates::asset(t["thumbnail"].as_str()?))?;
            let pic = media::image(data).ok()?.thumbnail(150, 212).into_rgba8();
            let color = ColorImage::from_rgba_unmultiplied(
                [pic.width() as usize, pic.height() as usize],
                pic.as_raw(),
            );
            Some((id.to_owned(), ctx.load_texture(id, color, TextureOptions::LINEAR)))
        })
        .collect()
}
