use super::*;
use serde_json::{Value, json};
mod connect;
mod content;
pub(super) mod design;
pub(super) mod figure;
mod library;
mod review;
pub(super) use review::time_label;

fn dialog(id: impl std::hash::Hash + std::fmt::Debug) -> Modal {
    let uid = Id::unique(id);
    Modal::new(uid)
        .area(Modal::default_area(uid).fade_in(false).default_size(vec2(720., 900.)))
        .backdrop_color(if colors().surface.r() < 100 {
            Color32::from_rgba_unmultiplied(4, 9, 10, 156)
        } else {
            Color32::from_rgba_unmultiplied(17, 33, 29, 92)
        })
        .frame(
            Frame::new()
                .shadow(egui::epaint::Shadow {
                    offset: [0, 7],
                    blur: 26,
                    spread: 0,
                    color: Color32::from_black_alpha(53),
                })
                .fill(colors().surface)
                .stroke((1., colors().stroke))
                .inner_margin(Margin::symmetric(25, 19))
                .corner_radius(15),
        )
}
fn bottom(ui: &mut Ui, draw: impl FnOnce(&mut Ui)) {
    ui.add_space(15.);
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 37.), Sense::hover());
    let area = r.expand2(vec2(25., 17.));
    let p = ui.painter().with_clip_rect(ui.ctx().content_rect());
    p.rect_filled(area, CornerRadius { nw: 0, ne: 0, sw: 14, se: 14 }, colors().sidebar);
    p.hline(area.x_range(), area.top(), (1., colors().line));
    let mut footer = ui.new_child(UiBuilder::new().max_rect(r).layout(Layout::right_to_left(Align::Center)));
    footer.spacing_mut().item_spacing.x = 9.;
    draw(&mut footer);
}
fn note(ui: &mut Ui, s: &str) {
    Frame::new().fill(colors().soft).inner_margin(11).corner_radius(6).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(s).color(colors().strong).size(13.5));
    });
}
impl Editor {
    pub(super) fn dialogs(&mut self) {
        let ctx = self.ctx.clone();
        if let Some(task) = &self.task {
            dialog("progress").show(&ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(strong(&task.title, 15.));
                });
            });
            return;
        }
        if let Some(msg) = self.error.clone() {
            let response = dialog("error").show(&ctx, |ui| {
                ui.set_width(452.);
                let close = dialog_title(ui, "확인이 필요합니다", ph::WARNING_CIRCLE);
                ScrollArea::vertical().max_height(315.).show(ui, |ui| {
                    ui.label(&msg);
                });
                bottom(ui, |ui| {
                    if primary(ui, "", "확인").clicked() || close {
                        self.error = None;
                    }
                    if plain(ui, ph::COPY, "내용 복사").clicked() {
                        ctx.copy_text(msg.clone());
                    }
                });
            });
            if response.should_close() {
                self.error = None;
            }
            return;
        }
        let which = self.modal;
        let (title, glyph, w) = match which {
            Dialog::None => return,
            Dialog::New => ("새 문서", "", 382.),
            Dialog::Delete => ("문항 삭제", "", 356.),
            Dialog::Checklist => ("검수할 문항", "", 510.),
            Dialog::Library => {
                if self.library.tab == 2 {
                    ("일괄 편집", ph::FOLDERS, 928.)
                } else {
                    ("문서 열기", ph::FOLDERS, 666.)
                }
            }
            Dialog::Manage => ("내 템플릿 관리", ph::SLIDERS_HORIZONTAL, 518.),
            Dialog::Templates => ("템플릿 선택", ph::STACK_SIMPLE, 744.),
            Dialog::Designer => (
                if self.designer.previous.is_some() { "템플릿 수정" } else { "템플릿 만들기" },
                ph::PENCIL_RULER,
                778.,
            ),
            Dialog::History => ("변경 기록", ph::CLOCK_COUNTER_CLOCKWISE, 820.),
            Dialog::Mcp => ("MCP 연결", ph::PLUGS_CONNECTED, 566.),
            Dialog::Search => ("찾기 및 바꾸기", ph::MAGNIFYING_GLASS, 482.),
            Dialog::Equation => {
                (if !self.eq.replacing { "수식 넣기" } else { "수식 수정" }, ph::MATH_OPERATIONS, 498.)
            }
            Dialog::Source => ("문항 검수", ph::COLUMNS, 988.),
            Dialog::Figure => ("그림 편집", ph::IMAGE, 786.),
            Dialog::Conflict => ("새로운 변경 사항이 있습니다", ph::GIT_BRANCH, 510.),
            Dialog::Close => ("문서 닫기", ph::FLOPPY_DISK, 510.),
            Dialog::Help => ("ARBOR 사용 안내", ph::BOOK_OPEN, 624.),
            Dialog::Problems => ("조판 확인", ph::WARNING, 544.),
        };
        let screen = ctx.content_rect();
        let response = dialog(("arbor-popup", which as u8)).show(&ctx, |ui| {
            ui.set_width(f32::min(w, screen.width() - 72.));
            ui.set_max_height((screen.height() - 72.).max(250.));
            let actual_title = match (which, self.selected) {
                (Dialog::Source, Some(i)) => format!("{}번 문항 검수", self.output_number(i)),
                (Dialog::Delete, Some(i)) => format!("{}번 문항 삭제", i + 1),
                _ => title.to_owned(),
            };
            if dialog_title(ui, &actual_title, glyph) {
                self.close_dialog();
                return;
            }
            ScrollArea::vertical()
                .id_salt("modal-body")
                .max_height((screen.height() - 135.).max(235.))
                .auto_shrink([false, true])
                .show(ui, |ui| match which {
                    Dialog::New => self.new_view(ui),
                    Dialog::Delete => self.delete_view(ui),
                    Dialog::Checklist => self.checklist_view(ui),
                    Dialog::Library => self.library_view(ui),
                    Dialog::Templates => self.gallery_view(ui),
                    Dialog::Manage => self.manage_view(ui),
                    Dialog::Designer => self.design_view(ui),
                    Dialog::History => self.history_view(ui),
                    Dialog::Mcp => self.mcp_view(ui),
                    Dialog::Search => self.find_view(ui),
                    Dialog::Equation => self.equation_view(ui),
                    Dialog::Figure => self.figure_view(ui),
                    Dialog::Source => self.compare_view(ui),
                    Dialog::Conflict => self.conflict_view(ui),
                    Dialog::Close => self.close_view(ui),
                    Dialog::Help => self.help_view(ui),
                    Dialog::Problems => self.problems_view(ui),
                    Dialog::None => {}
                });
        });
        if self.modal == which {
            self.dialog_first = false;
            if response.should_close() {
                self.close_dialog();
            }
        }
    }
    pub(super) fn save_conflict_copy(&mut self) -> Result<()> {
        let d = self.lib.fork(&self.doc.id, &self.doc.project)?;
        self.activate(d, false);
        self.notify("별도의 사본으로 저장했습니다.");
        Ok(())
    }
    fn conflict_view(&mut self, ui: &mut Ui) {
        ui.label(format!(
            "지금 편집 중인 버전은 {}입니다. 이 문서는 다른 창이나 MCP에서 버전 {}으로 변경됐습니다.",
            self.doc.project.revision,
            self.remote_revision.unwrap_or_default()
        ));
        if let Some(e) = &self.save_error {
            ui.colored_label(colors().danger, e);
        }
        ui.add_space(8.);
        note(
            ui,
            "사본을 만들면 지금 편집하던 내용과 다른 창에서 저장한 내용이 모두 남습니다. 최신 버전을 열면 이 창에서 아직 저장하지 못한 변경 사항은 사라집니다.",
        );
        bottom(ui, |ui| {
            if primary(ui, ph::COPY, "사본으로 저장").clicked() {
                self.act(Self::save_conflict_copy);
            }
            if secondary(ui, ph::ARROW_CLOCKWISE, "최신 버전 열기").clicked() {
                self.act(|s| {
                    let d = s.lib.load(&s.doc.id)?;
                    s.activate(d, false);
                    Ok(())
                });
            }
            if plain(ui, "", "취소").clicked() {
                self.close_dialog();
            }
        });
    }
    fn close_view(&mut self, ui: &mut Ui) {
        ui.label(strong(format!("‘{}’의 변경 사항을 저장하시겠습니까?", self.filename()), 15.));
        if let Some(b) = &self.doc.binding {
            ui.label(muted(b.path.display().to_string()));
        } else {
            ui.label(muted("저장을 누르면 파일 위치를 선택할 수 있습니다."));
        }
        if let Some(error) = &self.save_error {
            ui.colored_label(colors().danger, error);
        }
        if self.doc.binding.is_some() || self.doc.local_base.is_none() {
            ui.label(muted("저장 안 함을 선택하면 이 PC에 기록된 작업은 보관함으로 이동합니다."));
        } else {
            ui.label(muted("저장 안 함을 선택하면 기존 문서함의 내용으로 돌아갑니다."));
        }
        bottom(ui, |ui| {
            if primary(ui, ph::FLOPPY_DISK, "저장").clicked() {
                self.act(Self::save_current);
            }
            if secondary(ui, "", "저장 안 함").clicked() {
                self.act(|s| {
                    s.lib.discard(&s.doc)?;
                    s.quit();
                    Ok(())
                });
            }
            if plain(ui, "", "취소").clicked() {
                self.close_dialog();
            }
        });
    }
    fn problems_view(&mut self, ui: &mut Ui) {
        if let Some(ref problem) = self.worker.problem {
            ui.colored_label(colors().danger, problem);
        }
        if let Err(e) = self.doc.project.validate_output() {
            ui.colored_label(colors().danger, e.to_string());
        }
        if let Some(book) = self.worker.book.clone() {
            for issue in &book.issues {
                ui.horizontal(|ui| {
                    if secondary(
                        ui,
                        ph::ARROW_RIGHT,
                        &format!("{}쪽  ·  {}번", issue.page + 1, issue.index + 1),
                    )
                    .clicked()
                    {
                        self.preview = false;
                        self.close_dialog();
                        self.select(Some(issue.index), true, false);
                    }
                    ui.label(&issue.message);
                });
            }
        }
        ui.add_space(9.);
        note(
            ui,
            "문항 길이와 글자 크기, 수식 구분자, 그림 파일을 확인하세요. 해결 전에도 다른 이름으로 ARBOR 작업 파일에 저장할 수 있습니다.",
        );
    }
    fn help_view(&mut self, ui: &mut Ui) {
        note(
            ui,
            &keys(
                "종이나 왼쪽 목록에서 Ctrl+클릭으로 문항을 하나씩 선택하거나 해제하고, Shift+클릭으로 범위를 선택하세요. Ctrl+C로 복사한 뒤 다른 창에서 Ctrl+V를 누르면 선택한 문항 뒤에 붙습니다. 선택한 문항이 없으면 맨 끝에 추가됩니다.",
            ),
        );
        ui.add_space(5.);
        Grid::new("keyboard-help").num_columns(4).spacing([14., 10.]).show(ui, |ui| {
            for (k, v, k2, v2) in [
                ("Ctrl+N", "새 창", "Ctrl+O", "파일 열기"),
                ("Ctrl+C", "문항·텍스트 복사", "Ctrl+V", "문항·텍스트·그림 붙이기"),
                ("Ctrl+S", "현재 문서 저장", "Ctrl+Shift+S", "다른 이름으로 저장"),
                ("Ctrl+Z / Y", "실행 취소 / 다시 실행", "Ctrl+P", "인쇄"),
                ("Ctrl+Enter", "문항 추가", "Ctrl+D", "문항 복제"),
                ("Ctrl+B / I / U", "굵게 / 기울임 / 밑줄", "Ctrl+M", "수식 열기"),
                (
                    if cfg!(target_os = "macos") { "Cmd+F" } else { "Ctrl+F / H" },
                    "찾기 / 바꾸기",
                    "두 번 클릭",
                    "문항 크게 편집",
                ),
                ("F11", "인쇄 미리보기", "Esc", "편집·미리보기 닫기"),
            ] {
                small_tag(ui, &keys(k), colors().green, colors().tint);
                ui.label(v);
                small_tag(ui, &keys(k2), colors().green, colors().tint);
                ui.label(v2);
                ui.end_row();
            }
        });
        section(ui, "문항 작성");
        ui.label("수식은 $x^2$처럼 입력합니다. 수식만 한 줄에 두면 별도 줄로 표시됩니다. 문장을 선택한 뒤 조건 박스로 묶거나, 원본 대조에서 구간을 잘라 그림으로 넣을 수 있습니다.");
        section(ui, "저장과 내보내기");
        ui.label(keys("Ctrl+S로 현재 파일에 저장합니다. 자동 저장은 이 PC의 복구본만 갱신합니다. 사본 저장은 현재 파일을 바꾸지 않습니다. ARBOR 파일에는 삭제한 내용과 검수 메모도 남습니다. 다른 PC에서 파일을 열고 변경 기록에서 이전 버전을 복원할 수 있습니다. 학생에게는 일반 PDF를 전달하세요.").as_ref());
        ui.add_space(6.);
        let os = match (std::env::consts::OS, std::env::consts::ARCH) {
            ("macos", "aarch64") => "macOS Apple Silicon",
            ("macos", "x86_64") => "macOS Intel",
            ("windows", "x86_64") => "Windows 11 x64",
            (os, _) => os,
        };
        ui.label(muted(format!("ARBOR Native  {}    ·    {os}", env!("CARGO_PKG_VERSION"))));
        ui.label(muted(self.lib.root.display().to_string()));
    }
}

impl Editor {
    fn new_view(&mut self, ui: &mut Ui) {
        label(ui, "문서 제목");
        let r = field(ui, "new-title", &mut self.new_title, "제목 없는 문서", 55);
        if self.dialog_first {
            r.request_focus();
            let mut state = TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(self.new_title.chars().count()),
            )));
            state.store(ui.ctx(), r.id);
        }
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        ui.add_space(8.);
        let c = colors();
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 67.), Sense::click());
        let p = ui.painter();
        p.rect_filled(rect, 8, if response.hovered() { c.tint_hover } else { c.tint });
        ph::draw(p, rect.left_center() + vec2(25., 0.), "BookOpen", 19., c.green);
        p.text(
            rect.left_center() + vec2(46., -10.),
            Align2::LEFT_CENTER,
            "예제 문서로 시작하기",
            bold(13.8),
            c.accent,
        );
        p.text(
            rect.left_center() + vec2(46., 11.),
            Align2::LEFT_CENTER,
            "수식과 그래프가 담긴 12문항",
            normal(12.5),
            c.muted,
        );
        ph::draw(p, rect.right_center() - vec2(20., 0.), ph::CARET_RIGHT, 16., c.accent);
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.act(|s| s.new_doc(true));
            return;
        }
        bottom(ui, |ui| {
            let allowed = !self.new_title.trim().is_empty();
            if ui.add_enabled_ui(allowed, |ui| primary(ui, "", "만들기")).inner.clicked()
                || (enter && allowed)
            {
                self.act(|s| s.new_doc(false));
            }
            if secondary(ui, "", "취소").clicked() {
                self.close_dialog();
            }
        });
    }
    fn delete_view(&mut self, ui: &mut Ui) {
        if self.question().is_none() {
            self.close_dialog();
            return;
        }
        ui.label("현재 문항을 삭제하고 뒤의 문항 번호를 정리합니다. 원본과 변경 기록은 계속 보관됩니다.");
        bottom(ui, |ui| {
            if button(ui, ph::TRASH, "문항 삭제", 0., 34., Kind::Warn).clicked() {
                self.close_dialog();
                self.structure("delete", None);
            }
            if secondary(ui, "", "취소").clicked() {
                self.close_dialog();
            }
        });
    }
    fn checklist_view(&mut self, ui: &mut Ui) {
        let total = self.doc.project.regions.len();
        let pending =
            self.doc.project.regions.iter().enumerate().filter(|(_, q)| !q.info.reviewed).collect::<Vec<_>>();
        ui.label(muted(format!("{} / {total}문항 검수 완료", total - pending.len())));
        ui.add_space(6.);
        let mut open = None;
        if pending.is_empty() {
            ui.label("검수할 문항이 없습니다.");
        }
        ScrollArea::vertical().max_height(480.).show(ui, |ui| {
            for (i, q) in pending {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::click());
                let p = ui.painter();
                let c = colors();
                if resp.hovered() {
                    p.rect_filled(r, 6, c.tint);
                }
                p.text(
                    r.left_center() + vec2(14., 0.),
                    Align2::LEFT_CENTER,
                    format!("{:02}", i + 1),
                    bold(13.8),
                    c.green,
                );
                let compact = q.text.split_whitespace().collect::<Vec<_>>().join(" ");
                let caption = fit_title(
                    p,
                    if compact.is_empty() { "내용이 없는 문항" } else { &compact },
                    r.width() - 90.,
                    normal(13.4),
                );
                p.text(r.left_center() + vec2(52., 0.), Align2::LEFT_CENTER, caption, normal(13.4), c.ink);
                ph::draw(p, r.right_center() - vec2(16., 0.), ph::CARET_RIGHT, 16., c.muted);
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    open = Some(i);
                }
            }
        });
        if let Some(i) = open {
            self.close_dialog();
            self.select(Some(i), true, true);
            self.act(Self::open_source);
        }
    }
}
