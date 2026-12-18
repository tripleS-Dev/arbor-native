//! End-to-end input at the 1440-point reference width. Events are fed into
//! the isolated eframe window only. No OS-level mouse or keyboard injection.
use super::*;
use std::io::Write;

const BODY: &str = "양수 $x^2$의 값을 구하시오.";

pub(super) fn pointer(raw: &mut RawInput, x: f32, y: f32, pressed: bool) {
    modified_pointer(raw, x, y, pressed, Modifiers::NONE);
}
fn modified_pointer(raw: &mut RawInput, x: f32, y: f32, pressed: bool, modifiers: Modifiers) {
    let pos = pos2(x, y);
    raw.events.push(Event::PointerMoved(pos));
    raw.events.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers });
}
fn key(raw: &mut RawInput, key: Key, ctrl: bool) {
    let mods = if ctrl { Modifiers::CTRL | Modifiers::COMMAND } else { Modifiers::NONE };
    for pressed in [true, false] {
        raw.events.push(Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: mods });
    }
}
impl Qa {
    pub(super) fn inject_controls(&self, raw: &mut RawInput) {
        let f = self.frames;
        // A rendering pass can take 2 ms or 70 ms. Use the same pointer
        // intervals on both, with a distinct single click before the double.
        raw.time = Some(50. + f64::from(f) * 0.045);
        match f {
            5 | 6 => pointer(raw, 565., 88., f == 5),
            10 | 11 => pointer(raw, 774., 221., f == 10),
            14 | 15 => pointer(raw, 609., 421., f == 14),
            17 => {
                key(raw, Key::A, true);
                raw.events.push(Event::Text("#A23456".into()));
            }
            20 | 57 | 73 => key(raw, Key::Escape, false),
            24 | 43 | 71 => key(raw, Key::Z, true),
            29 | 30 => pointer(raw, 419., 376., f == 29),
            34 => {
                key(raw, Key::A, true);
                raw.events.push(Event::Text(BODY.into()));
            }
            38 => key(raw, Key::A, true),
            40 => key(raw, Key::B, true),
            46..=49 => pointer(raw, 416., 376., f == 46 || f == 48),
            61 | 62 => pointer(raw, 402., 252., f == 61),
            66 => {
                key(raw, Key::A, true);
                raw.events.push(Event::Text("변경된 제목".into()));
            }
            68 => key(raw, Key::Enter, false),
            78 | 79 => pointer(raw, 416., 376., f == 78),
            83 => pointer(raw, 1408., 518., true),
            84 => raw.events.push(Event::PointerMoved(pos2(1408., 552.))),
            85 => raw.events.push(Event::PointerMoved(pos2(1408., 582.))),
            86 => pointer(raw, 1408., 582., false),
            93..=96 => pointer(raw, 1408., 582., f == 93 || f == 95),
            101 | 102 | 111 | 112 => {
                modified_pointer(raw, 797., 376., f == 101 || f == 111, Modifiers::CTRL | Modifiers::COMMAND);
            }
            116 | 117 => {
                modified_pointer(raw, 797., 376., f == 116, Modifiers::SHIFT);
            }
            121 | 122 => pointer(raw, 416., 376., f == 121),
            125 => key(raw, Key::N, true),
            _ => {}
        }
    }
}
impl Editor {
    pub(super) fn record_controls(&self) {
        let qa = self.qa.as_ref().unwrap();
        let f = qa.frames;
        let text = &self.doc.project.regions[0].text;
        let (test, ok) = match f {
            9 => ("open_palette", Popup::is_any_open(&self.ctx)),
            13 => ("saturation", self.style().color != "#20262B"),
            19 => ("hex", self.style().color.eq_ignore_ascii_case("#A23456")),
            22 => ("escape_palette", !Popup::is_any_open(&self.ctx)),
            27 => ("undo_color", self.style().color.eq_ignore_ascii_case("#20262B")),
            33 => {
                ("select_body", self.selected == Some(0) && self.ctx.memory(|m| m.has_focus(self.body_id())))
            }
            37 => ("replace_with_math", text == BODY),
            42 => ("range_bold", *text == format!("**{BODY}**")),
            45 => ("range_undo", text == BODY),
            55 => ("double_click", self.inline && self.modal == Dialog::Source),
            60 => ("close_review", !self.inline && self.modal == Dialog::None),
            65 => ("click_title", self.paper_input.is_some()),
            70 => ("commit_title", self.doc.project.title() == "변경된 제목" && self.paper_input.is_none()),
            74 => ("undo_title", self.doc.project.title() == "지수와 로그 단원평가"),
            90 => (
                "resize_question",
                self.ctx
                    .data_mut(|d| d.get_temp::<f32>(Id::unique(("question-editor-height", false))))
                    .is_some_and(|h| h > 290.),
            ),
            99 => (
                "reset_height",
                self.ctx
                    .data_mut(|d| d.get_temp::<f32>(Id::unique(("question-editor-height", false))))
                    .is_none(),
            ),
            105 => ("ctrl_add", self.selection.items.iter().copied().eq([0, 2])),
            114 => ("ctrl_remove", self.selection.items.iter().copied().eq([0])),
            119 => ("shift_range", self.selection.items.iter().copied().eq([0, 1, 2])),
            124 => ("single_again", self.selection.items.iter().copied().eq([0])),
            129 => (
                "new_window_preserves_parent",
                self.doc.project.regions.len() == 12
                    && self.modal == Dialog::None
                    && self.error.is_none()
                    && self.selected == Some(0),
            ),
            _ => return,
        };
        let status = serde_json::json!({"test":test,"ok":ok,"frame":f,"color":self.style().color,
           "selection":self.selected,"body":text.chars().take(40).collect::<String>(),"modal":self.modal as u8,
           "title":self.doc.project.title(),"problem":self.error,"popup":Popup::is_any_open(&self.ctx)});
        if let Ok(mut file) =
            std::fs::OpenOptions::new().create(true).append(true).open(qa.folder.join("controls.jsonl"))
        {
            let _ = writeln!(file, "{status}");
        }
    }
}
