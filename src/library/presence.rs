//! Local window state. Never put drafts, selection contents, or UI sessions in
//! the document, the portable history, or the library's revision stream.
use super::*;
use std::{
    ops::Range,
    time::{Instant, SystemTime},
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct View {
    pub document_id: String,
    pub revision: u64,
    pub page: usize,
    pub question_id: Option<String>,
    pub selection: Option<Range<usize>>,
    pub focused: bool,
    pub preview: bool,
    pub dirty: bool,
    pub mode: String,
}

pub struct Presence {
    path: PathBuf,
    last: Option<View>,
    activated: i64,
    written: Option<Instant>,
}
impl Presence {
    pub fn new(lib: &Library) -> Self {
        Self {
            path: lib.root.join("tmp").join(format!("window-{}.json", uid())),
            last: None,
            activated: 0,
            written: None,
        }
    }
    pub fn update(&mut self, view: View) {
        if self.last.as_ref() != Some(&view) {
            if self.last.is_none() || view.focused {
                self.activated = chrono::Utc::now().timestamp_micros();
            }
            self.last = Some(view);
            self.written = None;
        }
    }
    pub fn flush(&mut self) -> Result<()> {
        let Some(view) = &self.last else { return Ok(()) };
        if self.written.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            return Ok(());
        }
        let mut file = NamedTempFile::new_in(self.path.parent().unwrap())?;
        serde_json::to_writer(&mut file, &(self.activated, view))?;
        file.persist(&self.path)?;
        self.written = Some(Instant::now());
        Ok(())
    }
}
impl Drop for Presence {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

impl Library {
    pub(crate) fn editor_state(&self, document: Option<&str>) -> Result<Value> {
        let mut windows = vec![];
        for item in fs::read_dir(self.root.join("tmp"))?.flatten() {
            let name = item.file_name();
            let Some(session) = name
                .to_str()
                .and_then(|s| s.strip_prefix("window-"))
                .and_then(|s| s.strip_suffix(".json"))
                .filter(|s| valid_id(s))
            else {
                continue;
            };
            let Ok(meta) = item.metadata() else { continue };
            if !meta.is_file()
                || meta.len() > 4096
                || !meta
                    .modified()
                    .is_ok_and(|m| SystemTime::now().duration_since(m).unwrap_or_default().as_secs() < 10)
            {
                continue;
            }
            let Ok(bytes) = fs::read(item.path()) else { continue };
            let Ok((at, view)) = serde_json::from_slice::<(i64, View)>(&bytes) else { continue };
            if document.is_some_and(|id| id != view.document_id) {
                continue;
            }
            let mut v = json!(view);
            v["session"] = json!(session);
            windows.push(((view.focused, at), v));
        }
        windows.sort_by_key(|w| std::cmp::Reverse(w.0));
        let mut windows: Vec<_> = windows.into_iter().map(|(_, v)| v).collect();
        if let Some(v) = windows.first_mut() {
            let p = self.project(v["document_id"].as_str().unwrap(), None)?;
            v["title"] = json!(p.title());
            v["committed_revision"] = json!(p.revision);
            v["stale"] = json!(v["revision"] != p.revision || v["dirty"] == true);
            if v["stale"] == false
                && let Some(index) = v["question_id"].as_str().and_then(|id| p.question(id).ok())
            {
                v["number"] = json!(index + 1);
                let q = &p.regions[index];
                if let Ok(range) = serde_json::from_value::<Range<usize>>(v["selection"].clone())
                    && range.start <= range.end
                    && range.end <= q.text.chars().count()
                {
                    if let Some(link) = crate::media::edits::links(&q.text).iter().find(|l| l.chars == range)
                    {
                        v["selected_figure"] =
                            json!({"source":link.src,"occurrence":link.occurrence,"layout":link.placement});
                    }
                    v["selected_text"] = json!(crate::boxes::slice(&q.text, range));
                }
            }
        }
        Ok(json!({"active":windows.first(),"windows":windows}))
    }
}
