//! Revision notifications and writes never block the UI while typing. The
//! foreground joins the outstanding write only for explicit save/open/close.
use super::*;
use arbor_native::library::{Presence, View};
use arbor_native::sync::{map_selection, rebase};
use std::sync::{
    Mutex,
    mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
};

/// TextEdit includes the IME candidate in its editable buffer. Only commit the
/// resulting string to the shared library once the composition settles. A
/// remote edit can still be rebased in the middle of a Korean syllable.
#[derive(Default)]
pub(super) struct Composition {
    owner: Option<Id>,
    completing: bool,
    checkpoint: Option<String>,
}
impl Composition {
    pub(super) fn input(&mut self, ctx: &egui::Context, events: &[Event]) {
        let focus = ctx.memory(|m| m.focused());
        if self.owner != focus {
            *self = Self::default();
        }
        for event in events {
            match event {
                Event::Ime(ImeEvent::Preedit { text, .. }) if !text.is_empty() => {
                    self.owner = focus;
                    self.completing = false;
                }
                Event::Ime(ImeEvent::Preedit { .. } | ImeEvent::Commit(_))
                | Event::WindowFocused(false)
                | Event::Text(_)
                | Event::Paste(_) => {
                    self.completing = true;
                }
                _ => {}
            }
        }
    }
    pub(super) fn continue_group(&mut self, group: &str) -> bool {
        if self.owner.is_none() || group.is_empty() {
            return false;
        }
        if self.checkpoint.as_deref() == Some(group) {
            return true;
        }
        self.checkpoint = Some(group.to_owned());
        false
    }
    fn pending(&mut self, ctx: &egui::Context) -> bool {
        if self.completing || self.owner.is_some_and(|id| !ctx.memory(|m| m.has_focus(id))) {
            *self = Self::default();
        }
        self.owner.is_some()
    }
}
enum Request {
    View(View),
    Track(String, u64, Arc<media::Assets>),
    Save(String, Box<Project>, Option<String>, Sender<Result<Project>>),
}
struct Pending {
    generation: u64,
    reply: Receiver<Result<Project>>,
}
struct Remote {
    id: String,
    revision: u64,
    data: Result<OpenDocument>,
}
pub(super) struct Live {
    view: Option<View>,
    tx: Sender<Request>,
    // A single latest snapshot, even if the window is temporarily minimized
    // or blocked by a native file dialog during many incoming edits.
    latest: Arc<Mutex<Option<Remote>>>,
    pending: Option<Pending>,
}
impl Live {
    pub(super) fn new(ctx: &egui::Context, lib: &Library, doc: &OpenDocument) -> Self {
        let (tx, rx) = mpsc::channel::<Request>();
        let latest = Arc::new(Mutex::new(None));
        let changed = latest.clone();
        let ui = ctx.clone();
        let library = lib.clone();
        let mut assets = doc.assets.clone();
        let (mut id, mut seen) = (doc.id.clone(), doc.project.revision);
        std::thread::Builder::new()
            .name("arbor-sync".into())
            .spawn(move || {
                let mut watcher = library.watch().ok();
                let mut presence = Presence::new(&library);
                let mut inspect = true;
                let mut retry = None;
                loop {
                    match rx.recv_timeout(Duration::from_millis(32)) {
                        Ok(Request::View(view)) => presence.update(view),
                        Ok(Request::Track(new, rev, source)) => {
                            id = new;
                            seen = rev;
                            assets = source;
                            inspect = true;
                            retry = None;
                        }
                        Ok(Request::Save(key, snapshot, group, reply)) => {
                            let result = library.save_input(&key, &snapshot, group.as_deref());
                            if let Ok(saved) = &result
                                && key == id
                            {
                                seen = saved.revision;
                            }
                            let _ = reply.send(result);
                            ui.request_repaint();
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                    let _ = presence.flush();
                    if let Some(until) = retry {
                        if Instant::now() < until {
                            continue;
                        }
                        retry = None;
                        inspect = true;
                    }
                    if watcher.is_none() {
                        watcher = library.watch().ok();
                        inspect = true;
                    }
                    if let Some(w) = watcher.as_mut()
                        && (inspect || w.changed().unwrap_or(true))
                    {
                        inspect = false;
                        match w.revision(&id) {
                            Ok(n) if n > seen => {
                                let data = library.refresh(&id, &assets);
                                if let Ok(next) = &data {
                                    seen = next.project.revision;
                                } else {
                                    retry = Some(Instant::now() + Duration::from_secs(1));
                                }
                                *changed.lock().unwrap_or_else(|e| e.into_inner()) =
                                    Some(Remote { id: id.clone(), revision: n.max(seen), data });
                                ui.request_repaint();
                            }
                            Err(_) => {
                                watcher = None;
                            }
                            _ => {}
                        }
                    }
                }
            })
            .expect("sync worker");
        Self { tx, latest, pending: None, view: None }
    }
    pub(super) fn track(&mut self, doc: &OpenDocument) {
        let _ = self.tx.send(Request::Track(doc.id.clone(), doc.project.revision, doc.assets.clone()));
    }
}
impl Editor {
    pub(super) fn share_view(&mut self) {
        let equation = self.modal == Dialog::Equation;
        let dirty = self.dirty
            || self.live.pending.is_some()
            || self.remote_revision.is_some()
            || self.ime.owner.is_some()
            || self.paper_input.is_some();
        let view = View {
            document_id: self.doc.id.clone(),
            revision: self.doc.project.revision,
            page: self.page + 1,
            question_id: self.question().map(|q| q.id.clone()),
            selection: if dirty || self.selected.is_none() {
                None
            } else if equation {
                Some(self.eq.span.clone())
            } else {
                self.cursor.clone()
            },
            focused: self.ctx.input(|i| i.focused),
            preview: self.preview,
            dirty,
            mode: if equation {
                "equation"
            } else if self.modal == Dialog::Figure {
                "figure"
            } else if self.modal == Dialog::Source {
                "source"
            } else if self.paper_input.is_some() {
                "field"
            } else if self.selected.is_some() {
                "question"
            } else {
                "document"
            }
            .into(),
        };
        if self.live.view.as_ref() != Some(&view) {
            self.live.view = Some(view.clone());
            let _ = self.live.tx.send(Request::View(view));
        }
    }
    pub(super) fn publish(&mut self) {
        if self.ime.pending(&self.ctx)
            || !self.dirty
            || self.live.pending.is_some()
            || self.save_error.is_some()
            || self.remote_revision.is_some()
        {
            return;
        }
        let (tx, reply) = mpsc::channel();
        if self
            .live
            .tx
            .send(Request::Save(
                self.doc.id.clone(),
                Box::new(self.doc.project.clone()),
                self.group.as_ref().map(|g| g.2.clone()),
                tx,
            ))
            .is_ok()
        {
            self.live.pending = Some(Pending { generation: self.generation, reply });
        } else {
            self.save_error = Some(format!("문서 동기화 작업이 종료됐습니다. {CMD}+S로 다시 시도하세요."));
        }
    }
    fn acknowledge(&mut self, wait: bool) -> Result<()> {
        let Some(pending) = self.live.pending.as_ref() else {
            return Ok(());
        };
        let result = if wait {
            pending.reply.recv().map_err(|_| TryRecvError::Disconnected)
        } else {
            pending.reply.try_recv()
        };
        if matches!(result, Err(TryRecvError::Empty)) {
            return Ok(());
        }
        let settled = self.generation == pending.generation;
        self.live.pending = None;
        match result.context("자동 저장 연결이 끊겼습니다.")? {
            Ok(p) => {
                self.doc.project.revision = p.revision;
                self.doc.recovered_at = p.updated_at.clone();
                self.doc.project.updated_at = p.updated_at.clone();
                self.base = p;
                if settled {
                    self.dirty = false;
                    self.save_error = None;
                    self.title();
                }
                Ok(())
            }
            Err(e) if e.is::<RevisionConflict>() => self.pull(),
            Err(e) if settled => Err(e),
            Err(_) => Ok(()),
        }
    }
    pub(super) fn synchronize(&mut self) {
        if let Err(e) = self.acknowledge(false) {
            self.save_error = Some(format!("{e:#}"));
        }
        if self.live.pending.is_some() || self.remote_revision.is_some() {
            return;
        }
        let incoming = self.live.latest.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(msg) = incoming
            && msg.id == self.doc.id
            && msg.revision > self.doc.project.revision
            && let Err(e) = msg.data.and_then(|other| self.apply_remote(other))
        {
            self.save_error = Some(format!("{e:#}"));
        }
    }
    pub(super) fn flush(&mut self) -> Result<()> {
        self.acknowledge(true)?;
        if !self.dirty {
            return Ok(());
        }
        for _ in 0..4 {
            match self.lib.save_input(
                &self.doc.id,
                &self.doc.project,
                self.group.as_ref().map(|g| g.2.as_str()),
            ) {
                Ok(saved) => {
                    self.doc.project.revision = saved.revision;
                    self.doc.recovered_at = saved.updated_at.clone();
                    self.doc.project.updated_at = saved.updated_at.clone();
                    self.base = saved;
                    self.live.track(&self.doc);
                    self.dirty = false;
                    self.save_error = None;
                    self.remote_revision = None;
                    self.title();
                    return Ok(());
                }
                Err(e) if e.is::<RevisionConflict>() => self.pull()?,
                Err(e) => {
                    self.save_error = Some(format!("{e:#}"));
                    return Err(e);
                }
            }
        }
        bail!("동시에 여러 번 수정됐습니다. 잠시 후 다시 저장하세요.")
    }
    fn pull(&mut self) -> Result<()> {
        let other = self.lib.refresh(&self.doc.id, &self.doc.assets)?;
        self.apply_remote(other)
    }
    fn apply_remote(&mut self, other: OpenDocument) -> Result<()> {
        if other.project.revision <= self.base.revision {
            return Ok(());
        }
        self.prepare_shared_field(&other.project);
        let mut after = other.project.clone();
        if self.dirty {
            match rebase(&self.base, &self.doc.project, &other.project) {
                Ok(combined) => after = combined,
                Err(e) => {
                    self.remote_revision = Some(other.project.revision);
                    self.show(Dialog::Conflict);
                    let error = e.context("동일한 부분이 동시에 수정되어 자동으로 합치지 못했습니다.");
                    self.save_error = Some(format!("{error:#}"));
                    return Err(error);
                }
            }
        }
        let old = &self.doc.project;
        let selected = self.selected.and_then(|i| old.regions.get(i));
        let next = selected.and_then(|q| after.question(&q.id).ok());
        self.selection.remap(old, &after, next);
        let mut cursor = None;
        if let (Some(before), Some(new_i)) = (selected, next) {
            let a = &before.text;
            let b = &after.regions[new_i].text;
            if a != b {
                cursor = self.cursor.clone().map(|r| map_selection(a, b, r));
                if self.modal == Dialog::Equation {
                    let span = map_selection(a, b, self.eq.span.clone());
                    if arbor_native::boxes::slice(a, self.eq.span.clone())
                        != arbor_native::boxes::slice(b, span.clone())
                    {
                        self.eq.stale = true;
                    }
                    self.eq.span = span;
                }
            }
        } else if selected.is_some() {
            self.inline = false;
            self.cursor = None;
            if matches!(self.modal, Dialog::Equation | Dialog::Source | Dialog::Delete | Dialog::Figure) {
                self.close_dialog();
            }
        }
        // Rebase local undo checkpoints too. Undo must never erase a remote edit.
        for stack in [&mut self.undo, &mut self.redo] {
            for i in (0..stack.len()).rev() {
                let selection =
                    stack[i].selected.and_then(|n| stack[i].project.regions.get(n)).map(|q| q.id.clone());
                match rebase(&self.doc.project, &stack[i].project, &after) {
                    Ok(p) => {
                        stack[i].selected = selection.and_then(|k| p.question(&k).ok());
                        stack[i].project = p;
                    }
                    Err(_) => {
                        stack.drain(..=i);
                        break;
                    }
                }
            }
        }
        let follow = self.selected != next && !self.preview && self.paper_input.is_none();
        self.selected = next;
        if follow {
            self.go_question = next;
            self.scroll_list = true;
        }
        self.base = other.project;
        self.doc.project = after;
        self.doc.assets = other.assets;
        self.doc.recovered_at = other.recovered_at;
        self.doc.local_base = other.local_base;
        self.doc.binding = other.binding;
        self.epoch += 1;
        self.worker.layout(self.epoch, &self.doc.project, self.doc.assets.clone());
        self.remote_revision = None;
        self.save_error = None;
        self.group = None;
        if let Some(range) = cursor {
            let (want, panel) = (self.focus_body, self.inspector);
            self.set_cursor(range);
            self.focus_body = want;
            self.inspector = panel;
        }
        self.title();
        self.notify("다른 창의 변경 사항을 복구본에 반영했습니다.");
        Ok(())
    }
}
