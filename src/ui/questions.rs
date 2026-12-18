//! Whole-question selection and clipboard commands. The inspector still edits one primary question.
use super::*;
use arbor_native::{
    boxes::BoxStructure,
    model::{MAX_QUESTIONS, QuestionInfo},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

pub(super) fn click_modifiers(input: &InputState) -> Modifiers {
    // A modifier can be released later in the same frame as the mouse button.
    input
        .events
        .iter()
        .rev()
        .find_map(|e| match e {
            Event::PointerButton { button: PointerButton::Primary, pressed: false, modifiers, .. } => {
                Some(*modifiers)
            }
            _ => None,
        })
        .unwrap_or(input.modifiers)
}

#[derive(Default)]
pub(super) struct Selection {
    pub(super) items: BTreeSet<usize>,
    anchor: Option<usize>,
}

impl Selection {
    pub(super) fn single(index: Option<usize>) -> Self {
        Self { items: index.into_iter().collect(), anchor: index }
    }

    fn click(&mut self, i: usize, mods: Modifiers, visible: Option<&[usize]>) -> Option<usize> {
        let toggle = mods.command || mods.ctrl;
        if mods.shift
            && let Some(a) = self.anchor
        {
            if !toggle {
                self.items.clear();
            }
            let range = a.min(i)..=a.max(i);
            if let Some(rows) = visible {
                self.items.extend(rows.iter().copied().filter(|n| range.contains(n)));
            } else {
                self.items.extend(range);
            }
        } else if toggle {
            if !self.items.insert(i) {
                self.items.remove(&i);
                self.anchor = self.items.last().copied();
                return self.anchor;
            }
            self.anchor = Some(i);
        } else {
            *self = Self::single(Some(i));
        }
        Some(i)
    }

    pub(super) fn remap(&mut self, old: &Project, new: &Project, primary: Option<usize>) {
        if primary.is_none() || self.items.len() < 2 {
            *self = Self::single(primary);
            return;
        }
        let map = |i: usize| new.question(&old.regions[i].id).ok();
        self.items = self.items.iter().copied().filter_map(map).collect();
        self.anchor = self.anchor.and_then(map).or(primary);
    }
}

impl Editor {
    pub(super) fn click_question(&mut self, i: usize, mods: Modifiers, visible: Option<&[usize]>) {
        let mut selection = std::mem::take(&mut self.selection);
        let primary = selection.click(i, mods, visible);
        self.select(primary, visible.is_some(), primary.is_some() && selection.items.len() == 1);
        self.selection = selection;
        self.cursor = None;
        // Clicking the paper again ends any old text selection in the inspector.
        let id = self.body_id();
        if let Some(mut state) = TextEdit::load_state(&self.ctx, id) {
            state.cursor.set_char_range(None);
            state.store(&self.ctx, id);
        }
    }

    pub(super) fn question_clipboard(&mut self) {
        let ctx = self.ctx.clone();
        let (copy, paste) = ctx.input(|i| {
            (i.events.contains(&Event::Copy), i.events.iter().any(|e| matches!(e, Event::Paste(_))))
        });
        if (!copy && !paste) || self.preview {
            return;
        }
        if let Some(id) = ctx.memory(|m| m.focused())
            && TextEdit::load_state(&ctx, id).is_some()
            && (id != self.body_id() || self.cursor.as_ref().is_some_and(|r| !r.is_empty()))
        {
            return;
        }
        if copy && !self.selection.items.is_empty() {
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Copy)));
            self.act(|s| {
                let clip = Questions::capture(&s.doc, &s.selection.items)?;
                clipboard::write(&ctx, &clip)?;
                s.notify(format!("{}문항을 복사했습니다.", clip.rows.len()));
                Ok(())
            });
        }
        if paste {
            self.act(|s| {
                if let Some(bytes) = clipboard::read(&ctx) {
                    ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Paste(_))));
                    s.paste_questions(Questions::decode(&bytes?)?)?;
                }
                Ok(())
            });
        }
    }

    fn paste_questions(&mut self, clip: Questions) -> Result<()> {
        let count = clip.rows.len();
        let mut next = self.doc.project.clone();
        let at = self.selection.items.last().map_or(next.regions.len(), |i| i + 1);
        let (start, images) = clip.insert(&mut next, at)?;
        if !images.is_empty() {
            self.lib.add_media_batch(&self.doc.id, &images)?;
            for (name, data) in images {
                self.doc.assets.insert(name, data);
            }
        }
        self.update("", true, |p| *p = next);
        self.only_reviewed = false;
        self.only_unreviewed = false;
        self.question_filter.clear();
        self.sidebar_tab = 0;
        self.select(Some(start), true, false);
        self.selection.items.extend(start..start + count);
        self.scroll_list = true;
        self.notify(format!("{count}문항을 붙여넣었습니다. {CMD}+Z로 되돌릴 수 있습니다."));
        Ok(())
    }
}

// Never accept a source document's ids, OCR paths, page coordinates or history on paste.
#[derive(Serialize, Deserialize)]
struct Row {
    text: String,
    info: QuestionInfo,
    boxes: Option<BoxStructure>,
}

impl Row {
    fn detach_boxes(&mut self) {
        // OCR box crops belong to the source ZIP. Keep the editable text ranges only.
        if let Some(boxes) = &mut self.boxes {
            boxes.extra = Default::default();
            for b in &mut boxes.boxes {
                b.extra = Default::default();
                b.bbox = None;
            }
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Questions {
    rows: Vec<Row>,
    images: BTreeMap<String, String>,
}

const MAX_BYTES: usize = 128 * 1024 * 1024;
type Images = Vec<(String, Vec<u8>)>;

impl Questions {
    fn capture(doc: &OpenDocument, indices: &BTreeSet<usize>) -> Result<Self> {
        let mut clip = Self::default();
        let mut size = 0;
        let mut store = |name: &str, bytes: &[u8]| -> Result<()> {
            if !clip.images.contains_key(name) {
                size += bytes.len().div_ceil(3) * 4;
                ensure!(size <= MAX_BYTES, "그림이 많습니다. 문항을 나누어 복사하세요.");
                clip.images.insert(name.into(), STANDARD.encode(bytes));
            }
            Ok(())
        };
        for &i in indices {
            let q = doc.project.regions.get(i).context("문항을 다시 선택하세요.")?;
            let mut row = Row { text: q.text.clone(), info: q.info.clone(), boxes: q.box_structure.clone() };
            row.detach_boxes();
            if q.text.trim().is_empty() && q.has_source() {
                let (name, bytes) = media::prepared(doc.assets.source(&doc.project, q)?)?;
                store(&name, &bytes)?;
                row.text = format!("![원본 문항]({name})");
                row.boxes = None;
            }
            // Resolve relative OCR figures while the source ZIP is open. Reverse order
            // keeps byte offsets valid and lets each edit rebase any condition boxes.
            for link in media::edits::links(&q.text).into_iter().rev() {
                let g = doc.assets.figure(q, link.src).with_context(|| format!("{}번 문항 그림", i + 1))?;
                let name = format!("editor-{}.{}", archive::digest(&g.data), g.ext);
                store(&name, &g.data)?;
                if name == link.src && link.placement.original.is_none() {
                    continue;
                }
                let mut layout = link.placement;
                if layout.width_percent.is_none() {
                    layout.width_percent = Some((layout.auto_ratio(q, &g) * 100.).round() as u8);
                }
                layout.original = None;
                let mut text = row.text.clone();
                text.replace_range(link.bytes, &layout.markdown(link.label, &name));
                if let Some(b) = &mut row.boxes {
                    b.rebase(&row.text, &text);
                }
                row.text = text;
            }
            clip.rows.push(row);
        }
        Ok(clip)
    }

    fn encode(&self) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec(self)?;
        ensure!(bytes.len() <= MAX_BYTES, "문항을 나누어 복사하세요.");
        Ok(bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() <= MAX_BYTES, "복사한 문항이 너무 큽니다.");
        // Windows can round the allocation up and zero-pad the last block.
        let mut stream = serde_json::Deserializer::from_slice(bytes).into_iter::<Self>();
        let data = stream.next().context("클립보드가 비었습니다.")??;
        ensure!(bytes[stream.byte_offset()..].iter().all(|&b| b == 0), "잘못된 문항 데이터입니다.");
        Ok(data)
    }

    fn insert(self, p: &mut Project, at: usize) -> Result<(usize, Images)> {
        // The single untouched starter question should not become an empty first slot.
        let starter = matches!(&p.regions[..], [q] if q.text.is_empty() && !q.has_source()
            && q.info == QuestionInfo::default() && q.box_structure.is_none());
        let start = if starter { 0 } else { at };
        let total = p.regions.len() - usize::from(starter) + self.rows.len();
        ensure!(!self.rows.is_empty() && total <= MAX_QUESTIONS, "문서당 2,000문항까지 지원합니다.");
        if let Some(t) = p.native() {
            templates::check_count(t, total)?;
        }
        let mut rows = Vec::with_capacity(self.rows.len());
        let mut images = BTreeMap::new();
        for (offset, mut row) in self.rows.into_iter().enumerate() {
            row.detach_boxes();
            let i = start + offset;
            let page = &p.pages[(i / 4).min(p.pages.len() - 1)];
            let mut q = Region::new(&page.id, i, row.text);
            q.info = row.info;
            q.box_structure = row.boxes;
            for link in media::edits::links(&q.text) {
                if !images.contains_key(link.src) {
                    let data = self.images.get(link.src).context("복사한 문항의 그림이 누락되었습니다.")?;
                    images.insert(link.src.to_owned(), STANDARD.decode(data)?);
                }
            }
            rows.push(q);
        }
        p.regions.splice(start..start + usize::from(starter), rows);
        if p.native().is_some_and(|t| t["pagination"] == "source_pages") {
            p.settings.manual_order = true;
        }
        p.validate()?;
        Ok((start, images.into_iter().collect()))
    }
}

#[cfg(windows)]
mod clipboard {
    use super::*;
    use clipboard_win::{Clipboard, raw};

    fn format() -> Option<u32> {
        raw::register_format("ARBOR.Questions.v1").map(|n| n.get())
    }

    pub(super) fn write(_: &egui::Context, clip: &Questions) -> Result<()> {
        let format = format().context("문항 클립보드 형식을 등록할 수 없습니다.")?;
        let bytes = clip.encode()?;
        // eframe emits Event::Paste when Unicode text is present. Other programs
        // can also paste the plain body without seeing ARBOR's private data.
        let text = clip.rows.iter().map(|q| q.text.as_str()).collect::<Vec<_>>().join("\r\n\r\n");
        let _lock = Clipboard::new_attempts(10)?;
        raw::set_string(if text.is_empty() { " " } else { &text })?;
        raw::set_without_clear(format, &bytes)?;
        Ok(())
    }

    pub(super) fn read(_: &egui::Context) -> Option<Result<Vec<u8>>> {
        let format = format()?;
        if !raw::is_format_avail(format) {
            return None;
        }
        Some((|| {
            let _lock = Clipboard::new_attempts(10)?;
            ensure!(raw::size(format).is_some_and(|n| n.get() <= MAX_BYTES), "문항을 읽을 수 없습니다.");
            let mut bytes = vec![];
            raw::get_vec(format, &mut bytes)?;
            Ok(bytes)
        })())
    }
}

#[cfg(target_os = "macos")]
mod clipboard {
    use super::*;
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::{NSData, NSString, ns_string};

    fn format() -> &'static NSString {
        ns_string!("kr.arbor.questions.v1")
    }

    pub(super) fn write(_: &egui::Context, clip: &Questions) -> Result<()> {
        let data = NSData::with_bytes(&clip.encode()?);
        let text = clip.rows.iter().map(|q| q.text.as_str()).collect::<Vec<_>>().join("\n\n");
        let text = NSString::from_str(if text.is_empty() { " " } else { &text });
        let board = NSPasteboard::generalPasteboard();
        board.clearContents();
        ensure!(
            board.setString_forType(&text, ns_string!("public.utf8-plain-text"))
                && board.setData_forType(Some(&data), format()),
            "클립보드에 문항을 복사할 수 없습니다."
        );
        Ok(())
    }

    pub(super) fn read(_: &egui::Context) -> Option<Result<Vec<u8>>> {
        let data = NSPasteboard::generalPasteboard().dataForType(format())?;
        if data.len() > MAX_BYTES {
            return Some(Err(anyhow::anyhow!("문항을 읽을 수 없습니다.")));
        }
        Some(Ok(data.to_vec()))
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod clipboard {
    use super::*;
    const PREFIX: &str = "ARBOR.Questions.v1:";
    pub(super) fn write(ctx: &egui::Context, clip: &Questions) -> Result<()> {
        ctx.copy_text(format!("{PREFIX}{}", String::from_utf8(clip.encode()?)?));
        Ok(())
    }
    pub(super) fn read(ctx: &egui::Context) -> Option<Result<Vec<u8>>> {
        ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::Paste(text) => text.strip_prefix(PREFIX).map(|s| Ok(s.as_bytes().to_vec())),
                _ => None,
            })
        })
    }
}
