//! Exercise cross-page selection, uncommitted paper fields, and conflict
//! recovery with a real stdio peer. This writes only the explicit QA folder.
use super::*;
use serde_json::{Value, json};

impl Qa {
    pub(super) fn inject_fields(&mut self, raw: &mut RawInput) {
        let press = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        match self.stage {
            4 => {
                raw.events.push(press(Key::Home));
                raw.events.push(Event::Text("로컬 ".into()));
            }
            7 => raw.events.push(press(Key::Enter)),
            10 => raw.events.push(Event::Text("ALPHA".into())),
            17 => {
                raw.events.push(press(Key::Home));
                raw.events.push(press(Key::ArrowRight));
                raw.events.push(press(Key::ArrowRight));
            }
            20 => raw.events.push(Event::Text("삽입".into())),
            23 => super::interaction::pointer(raw, 82., 276., true),
            24 => raw.events.push(Event::PointerMoved(pos2(82., 334.))),
            27 => raw.events.push(Event::PointerMoved(pos2(82., 454.))),
            28 => super::interaction::pointer(raw, 82., 454., false),
            _ => return,
        }
        self.stage += 1;
    }
    fn fields_log(&self, name: &str, payload: Value) {
        let _ = std::fs::write(self.folder.join(format!("fields-{name}.json")), payload.to_string());
    }
}
impl Editor {
    pub(super) fn qa_fields(&mut self) {
        let mut qa = self.qa.take().unwrap();
        qa.frames += 1;
        let ready = self.worker.ready == self.epoch && self.worker.page_drawn(self.page);
        match qa.stage {
            0 if qa.frames > 3 && ready => {
                self.select(Some(0), true, true);
                self.set_cursor(2..3);
                qa.stage = 1;
            }
            1 if ready && self.cursor == Some(2..3) => {
                qa.fields_log("ready",json!({"id":self.doc.id,"revision":self.doc.project.revision,"question":self.question().unwrap().id}));
                qa.stage = 2;
            }
            2 if ready && self.selected == Some(4) && self.page == 1 => {
                qa.fields_log("moved",json!({"selection":self.selected,"page":self.page,"question":self.question().unwrap().id,"cursor":self.cursor.as_ref().map(|r|[r.start,r.end])}));
                self.open_field(1, "title".into());
                qa.stage = 3;
            }
            3 | 9
                if self.paper_input.is_some()
                    && self.ctx.memory(|m| {
                        m.has_focus(Id::unique(("paper-entry", &self.doc.id, 1usize, "title")).with("input"))
                    }) =>
            {
                qa.stage += 1;
            }
            5 if self.paper_input.is_some() => {
                qa.fields_log(
                    "draft",
                    json!({"revision":self.doc.project.revision,"title":self.doc.project.title()}),
                );
                qa.stage = 6;
            }
            6 if self.doc.project.title().ends_with("서버") => {
                qa.stage = 7;
            }
            8 if ready && !self.dirty && self.paper_input.is_none() => {
                qa.fields_log(
                    "merged",
                    json!({"revision":self.doc.project.revision,"title":self.doc.project.title()}),
                );
                self.open_field(1, "title".into());
                qa.stage = 9;
            }
            11 if self.paper_input.is_some() => {
                qa.fields_log("overlap", json!({"revision":self.doc.project.revision}));
                qa.stage = 12;
            }
            12 if self.modal == Dialog::Conflict => {
                qa.fields_log(
                    "conflict",
                    json!({"current":self.doc.project.title(),"remote":self.remote_revision}),
                );
                qa.stage = 13;
            }
            13 if qa.folder.join("copy-request").exists() => {
                self.act(Self::save_conflict_copy);
                qa.stage = 14;
            }
            14 if ready && self.modal == Dialog::None => {
                qa.fields_log("copy",json!({"id":self.doc.id,"title":self.doc.project.title(),"revision":self.doc.project.revision}));
                qa.stage = 15;
            }
            15 if qa.folder.join("cursor-request").exists() => {
                self.focus_field = Some("@title".into());
                qa.stage = 16;
            }
            16 if self.ctx.memory(|m| m.has_focus(Id::unique(("title", &self.doc.id)))) => {
                qa.stage = 17;
            }
            18 => {
                let range = TextEdit::load_state(&self.ctx, Id::unique(("title", &self.doc.id)))
                    .and_then(|s| s.cursor.char_range());
                qa.fields_log(
                    "cursor",
                    json!({"caret":range.map(|r|r.primary.index.0),"revision":self.doc.project.revision}),
                );
                qa.stage = 19;
            }
            19 if self.doc.project.title().starts_with("MCP ") => {
                let id = Id::unique(("title", &self.doc.id));
                let focus = self.ctx.memory(|m| m.has_focus(id));
                let range = TextEdit::load_state(&self.ctx, id).and_then(|s| s.cursor.char_range());
                qa.fields_log("mapped", json!({"focused":focus,"caret":range.map(|r|r.primary.index.0)}));
                qa.stage = 20;
            }
            21 if ready && !self.dirty => {
                qa.fields_log(
                    "inserted",
                    json!({"title":self.doc.project.title(),"revision":self.doc.project.revision}),
                );
                self.select(None, false, false);
                self.sidebar_tab = 0;
                qa.stage = 22;
            }
            22 if ready => qa.stage = 23,
            25 => {
                qa.fields_log("held", json!({"question":self.dragging,"revision":self.doc.project.revision}));
                qa.stage = 26;
            }
            26 if self.dragging.as_ref().is_some_and(|id| self.doc.project.regions[1].id == *id) => {
                qa.stage = 27;
            }
            29 if ready && !self.dirty => {
                let order: Vec<_> = self.doc.project.regions.iter().map(|r| &r.id).collect();
                qa.fields_log(
                    "released",
                    json!({"order":order,"revision":self.doc.project.revision,"selected":self.selected}),
                );
                qa.stage = 30;
            }
            _ => {}
        }
        if let Some(problem) = &self.error {
            qa.fields_log("error", json!({"problem":problem}));
        }
        self.qa = Some(qa);
    }
}
