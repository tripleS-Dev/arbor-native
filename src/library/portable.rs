//! Portable history v1. One JSON line per committed revision, DEFLATE across
//! revisions. Reuse page/OCR data and large text already in project.json. Never
//! serialize a database, a file binding, a local undo token or another document.
use super::*;
use crate::{
    boxes::BoxStructure,
    model::{Options, QuestionInfo, Region, Settings},
};
use std::collections::HashMap;

pub(crate) const PATH: &str = "editor/history-v1.jsonl";
const MAX_RAW: u64 = 128 * MIB;
const MAX_REVISIONS: usize = 100_000;
// DEFLATE cannot refer to data further than 32 KiB back. Intern long
// replacements so repeated pastes and undo/redo do not pay that cost again.
const WINDOW: usize = 32 * 1024;

pub struct PortableHistory {
    pub(crate) data: Vec<u8>,
    pub(crate) prior: usize,
    pub(crate) media: HashSet<String>,
}
pub(super) fn summarize(events: &mut [Value]) {
    for event in events {
        if let Some(changes) = event["changes"].as_array_mut() {
            for item in changes {
                if let Some(change) = item.as_object_mut() {
                    change.remove("before");
                    change.remove("after");
                }
            }
        }
    }
}
#[derive(Serialize, Deserialize)]
struct Header {
    project: String,
    head: u64,
    prior: usize,
    mirror: usize,
}
#[derive(Serialize, Deserialize)]
struct Frame {
    event: Value,
    updated: String,
    ops: Vec<Op>,
}
#[derive(Serialize, Deserialize)]
enum Op {
    Name(String),
    Fields(Fields),
    Settings(Box<Settings>),
    Options(Options),
    Template(Option<Arc<Value>>),
    Order(usize, Vec<String>),
    Put(Box<Region>),
    Text(String, usize, usize, Insert),
    Info(String, QuestionInfo),
    Boxes(String, Option<BoxStructure>),
}
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Insert {
    Literal(String),
    Shared { sha256: String },
}
fn intern(ops: &mut [Op], known: &mut HashSet<String>) {
    for op in ops {
        if let Op::Text(_, _, _, insert) = op
            && let Insert::Literal(s) = insert
            && s.len() >= WINDOW
        {
            let sha256 = archive::digest(s.as_bytes());
            if !known.insert(sha256.clone()) {
                *insert = Insert::Shared { sha256 };
            }
        }
    }
}
fn regions(p: &Project) -> impl Iterator<Item = &Region> {
    p.regions.iter().chain(p.deleted_regions.iter())
}
fn seed(head: &Project) -> Project {
    let mut p = head.clone();
    for q in p.regions.iter_mut().chain(Arc::make_mut(&mut p.deleted_regions).iter_mut()) {
        q.text.clear();
        q.info = QuestionInfo::default();
        q.box_structure = None;
    }
    p
}
fn splice(id: &str, a: &str, b: &str) -> Op {
    // Offsets are UTF-8 bytes at scalar boundaries, never UTF-16 code units.
    let mut start = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    while !a.is_char_boundary(start) {
        start -= 1;
    }
    let mut tail = a[start..].bytes().rev().zip(b[start..].bytes().rev()).take_while(|(x, y)| x == y).count();
    while !a.is_char_boundary(a.len() - tail) {
        tail -= 1;
    }
    Op::Text(id.into(), start, a.len() - tail, Insert::Literal(b[start..b.len() - tail].into()))
}
fn delta(old: &Project, p: &Project, first: bool) -> Vec<Op> {
    let mut ops = vec![];
    if first || old.name != p.name {
        ops.push(Op::Name(p.name.clone()));
    }
    if first || old.fields != p.fields {
        ops.push(Op::Fields(p.fields.clone()));
    }
    if first || old.settings != p.settings {
        ops.push(Op::Settings(Box::new(p.settings.clone())));
    }
    if first || old.options != p.options {
        ops.push(Op::Options(p.options.clone()));
    }
    if first || old.template != p.template {
        ops.push(Op::Template(p.template.clone()));
    }
    let before: HashMap<_, _> = regions(old).map(|q| (&q.id, q)).collect();
    if first
        || old.regions.len() != p.regions.len()
        || !regions(old).map(|q| &q.id).eq(regions(p).map(|q| &q.id))
    {
        ops.push(Op::Order(p.regions.len(), regions(p).map(|q| q.id.clone()).collect()));
    }
    for q in regions(p) {
        let Some(r) =
            before.get(&q.id).filter(|r| r.extra == q.extra && r.page_id == q.page_id && r.xyxy == q.xyxy)
        else {
            let mut added = q.clone();
            if added.text.len() >= WINDOW {
                added.text.clear();
                if let Some(b) = &mut added.box_structure {
                    b.text.clear();
                }
            }
            ops.push(Op::Put(Box::new(added)));
            if q.text.len() >= WINDOW {
                ops.push(splice(&q.id, "", &q.text));
            }
            continue;
        };
        if r.text != q.text {
            ops.push(splice(&q.id, &r.text, &q.text));
        }
        if r.info != q.info {
            ops.push(Op::Info(q.id.clone(), q.info.clone()));
        }
        // The box model repeats the entire text, but validate() requires it to
        // equal the question body. Store only the ranges and their metadata.
        fn shape(b: &BoxStructure) -> (u32, &[crate::boxes::Condition], &crate::model::Extra) {
            (b.version, &b.boxes, &b.extra)
        }
        if r.box_structure.as_ref().map(shape) != q.box_structure.as_ref().map(shape) {
            let mut boxes = q.box_structure.clone();
            if let Some(b) = &mut boxes {
                b.text.clear();
            }
            ops.push(Op::Boxes(q.id.clone(), boxes));
        }
    }
    ops
}
fn line(data: &mut Vec<u8>, item: &impl Serialize) -> Result<()> {
    serde_json::to_writer(&mut *data, item)?;
    data.push(b'\n');
    ensure!(data.len() as u64 <= MAX_RAW, "복원 기록이 압축 전 안전 한도를 초과합니다.");
    Ok(())
}
pub(super) fn pack(
    db: &Connection,
    id: &str,
    head: &Project,
    prior: usize,
    mirror: usize,
) -> Result<PortableHistory> {
    let mut data = Vec::new();
    line(&mut data, &Header { project: head.id.clone(), head: head.revision, prior, mirror })?;
    let mut previous = seed(head);
    let mut count = 0;
    let mut media = HashSet::new();
    let mut known: HashSet<_> = regions(head)
        .filter(|q| q.text.len() >= WINDOW)
        .map(|q| archive::digest(q.text.as_bytes()))
        .collect();
    versions::scan(db, id, head.revision, |p, mut event| {
        ensure!(count < MAX_REVISIONS, "복원할 버전 수가 안전 한도를 초과합니다.");
        event.as_object_mut().context("잘못된 이력")?.remove("changes");
        for q in regions(p).filter(|q| q.text.contains("editor-")) {
            for image in crate::media::MARKDOWN.captures_iter(&q.text) {
                if image[2].starts_with("editor-") {
                    media.insert(image[2].to_string());
                }
            }
        }
        let mut ops = delta(&previous, p, count == 0);
        intern(&mut ops, &mut known);
        line(&mut data, &Frame { event, updated: p.updated_at.clone(), ops })?;
        previous = p.clone();
        count += 1;
        Ok(())
    })?;
    ensure!(count > 0 && previous == *head, "마지막 저장 버전이 다릅니다.");
    Ok(PortableHistory { data, prior, media })
}

fn apply(
    p: &mut Project,
    frame: Frame,
    z: &mut archive::FileZip,
    hashes: &archive::Hashes,
    known: &mut HashMap<String, String>,
) -> Result<Value> {
    let event = frame.event;
    p.revision = event["revision"].as_u64().context("기록의 버전 번호 누락")?;
    p.updated_at = frame.updated;
    let default_order = (p.regions.len(), regions(p).map(|q| q.id.clone()).collect());
    let mut order = None;
    let mut inserted = 0usize;
    let mut rows: HashMap<_, _> = std::mem::take(&mut p.regions)
        .into_iter()
        .chain(std::mem::take(&mut p.deleted_regions).as_ref().iter().cloned())
        .map(|q| (q.id.clone(), q))
        .collect();
    let get = |id: &str| format!("복원할 문항이 없습니다. {id}");
    for op in frame.ops {
        match op {
            Op::Name(name) => p.name = name,
            Op::Fields(fields) => p.fields = fields,
            Op::Settings(settings) => p.settings = *settings,
            Op::Options(options) => p.options = options,
            Op::Template(template) => p.template = template,
            Op::Order(active, ids) => {
                ensure!(active <= ids.len() && order.is_none(), "잘못된 문항 순서입니다.");
                order = Some((active, ids));
            }
            Op::Put(q) => {
                archive::verify_region(z, hashes, &q)?;
                rows.insert(q.id.clone(), *q);
            }
            Op::Info(id, info) => rows.get_mut(&id).with_context(|| get(&id))?.info = info,
            Op::Text(id, start, end, insert) => {
                let q = rows.get_mut(&id).with_context(|| get(&id))?;
                ensure!(q.text.get(start..end).is_some(), "복원할 본문 범위가 잘못되었습니다.");
                let text = match &insert {
                    Insert::Literal(s) => {
                        if s.len() >= WINDOW {
                            known.insert(archive::digest(s.as_bytes()), s.clone());
                        }
                        s
                    }
                    Insert::Shared { sha256 } => known.get(sha256).context("공유 본문 누락")?,
                };
                inserted += text.len();
                ensure!(
                    inserted <= 64 * MIB as usize
                        && q.text.len() - (end - start) + text.len() <= 4 * crate::model::MAX_TEXT,
                    "복원할 문항이 너무 깁니다."
                );
                q.text.replace_range(start..end, text);
                if let Some(b) = &mut q.box_structure {
                    b.text.clone_from(&q.text);
                }
            }
            Op::Boxes(id, boxes) => {
                let q = rows.get_mut(&id).with_context(|| get(&id))?;
                q.box_structure = boxes;
                if let Some(b) = &mut q.box_structure {
                    b.text.clone_from(&q.text);
                }
                archive::verify_region(z, hashes, q)?;
            }
        }
    }
    let (active, ids) = order.unwrap_or(default_order);
    let mut all =
        ids.into_iter().map(|id| rows.remove(&id).with_context(|| get(&id))).collect::<Result<Vec<_>>>()?;
    p.deleted_regions = Arc::new(all.split_off(active));
    p.regions = all;
    p.validate()?;
    Ok(event)
}

/// Restore into the same transaction as the new library document. A prior
/// editor can copy the member and append its own events. Preserve that tail
/// and never substitute an older snapshot for its current project.
pub(super) fn unpack(
    db: &Connection,
    id: &str,
    head: &Project,
    path: &Path,
    hashes: &archive::Hashes,
    events: &mut Vec<Value>,
) -> Result<bool> {
    if !hashes.contains_key(PATH) {
        return Ok(false);
    }
    let mut z = archive::open_zip(path)?;
    let data = archive::member(&mut z, PATH, MAX_RAW)?;
    ensure!(archive::digest(&data) == hashes[PATH], "버전 기록의 체크섬이 다릅니다.");
    let mut lines = data.split(|&b| b == b'\n');
    let header: Header = serde_json::from_slice(lines.next().context("복원 기록 누락")?)?;
    // The OCR workspace assigns a fresh project ID on import and records
    // the parent in an appended import event. Only follow explicit lineage.
    let end = header.prior.checked_add(header.mirror).context("기록 범위 오류")?;
    let renamed = header.project != head.id;
    let linked = events.get(end..).is_some_and(|tail| {
        tail.iter().any(|e| e["type"] == "import" && e["source_project_id"] == header.project)
    });
    if (renamed && !linked) || header.head > head.revision {
        return Ok(false);
    }
    ensure!(end <= events.len(), "복원 기록과 변경 목록의 길이가 다릅니다.");
    let mut known = HashMap::new();
    // An older editor may have replaced a referenced body since our export.
    // Its public change log retains the previous text.
    for s in regions(head)
        .map(|q| q.text.as_str())
        .chain(
            events[end..]
                .iter()
                .flat_map(|e| e["changes"].as_array().into_iter().flatten())
                .filter_map(|c| c["before"].as_str()),
        )
        .filter(|s| s.len() >= WINDOW)
    {
        known.insert(archive::digest(s.as_bytes()), s.to_string());
    }
    let mut previous = seed(head);
    let mut last_event = Value::Null;
    let mut count = 0;
    let mut mirrored = header.prior;
    let mut bytes_used = 0u64;
    let mut lines = lines.peekable();
    while let Some(line) = lines.next() {
        if line.is_empty() && lines.peek().is_none() {
            break;
        }
        ensure!(count < MAX_REVISIONS, "복원할 버전 수가 안전 한도를 초과합니다.");
        let frame: Frame = serde_json::from_slice(line)?;
        let mut next = previous.clone();
        let mut event = apply(&mut next, frame, &mut z, hashes, &mut known)?;
        let n = next.revision;
        if renamed && n == head.revision {
            next.updated_at.clone_from(&head.updated_at);
        }
        let open = event["type"] == "editor_open";
        ensure!(
            n <= header.head
                && (count == 0 || n > previous.revision)
                && (open || (count != 0 && event["type"] == "editor_changed" && n == previous.revision + 1))
                && event["actor"].is_string()
                && event["label"].is_string()
                && event["at"].is_string()
                && event.get("_input").is_none(),
            "복원할 버전 정보가 올바르지 않습니다."
        );
        let mut changes = if open { vec![] } else { differences(&previous, &next) };
        if let Some(first) = event.get("first_revision") {
            let first = first.as_u64().context("입력 시작 번호 누락")?;
            ensure!(!open && first <= n, "입력 시작 번호 오류");
            if first < n {
                ensure!(last_event["first_revision"] == first, "연속 입력 버전 오류");
                versions::combine(&mut last_event, &mut changes)?;
            }
        }
        event["changes"] = Value::Array(changes);
        if mirrored < end && events[mirrored]["revision"] == n {
            ensure!(events[mirrored]["type"] == event["type"], "기록의 종류가 다릅니다.");
            mirrored += 1;
        }
        // A tiny delta can expand into a large checkpoint or event. Bound
        // the actual database writes as well as the ZIP and JSON sizes.
        bytes_used += if open {
            insert_version(db, id, &next, &event)?
        } else {
            versions::write(db, id, &previous, &next, &event)?
        };
        ensure!(bytes_used <= archive::MAX_TOTAL, "복원할 문서함 기록이 2 GiB를 넘습니다.");
        previous = next;
        last_event = event;
        count += 1;
    }
    ensure!(count > 0 && previous.revision == header.head && mirrored == end, "복원 기록이 불완전합니다.");
    let current = header.head == head.revision;
    if current {
        ensure!(&previous == head, "복원 기록의 최종 문서가 현재 내용과 다릅니다.");
    }
    events.drain(header.prior..end);
    Ok(current)
}

// Same DEFLATE implementation and levels as archive::write_zip. Measure the
// added bytes against the same project with only its pre-existing legacy events.
// Soft target for the redundant legacy mirror only. The complete native log
// travels with the file even when it alone exceeds the target.
const HISTORY_TARGET: u64 = 10_000_000;
fn compressed(data: &[u8], level: u32) -> Result<u64> {
    let mut stream = flate2::write::DeflateEncoder::new(std::io::sink(), Compression::new(level));
    stream.write_all(data)?;
    stream.try_finish()?;
    Ok(stream.total_out())
}
impl PortableHistory {
    pub(crate) fn for_archive<'a>(
        &'a self,
        mut p: Value,
        events: &[Value],
    ) -> Result<(Vec<u8>, std::borrow::Cow<'a, [u8]>)> {
        use std::borrow::Cow;
        let size = compressed(&self.data, 9)?;
        ensure!(self.prior <= events.len(), "이전 작업 목록이 일치하지 않습니다.");
        p["events"] = Value::Array(events[..self.prior].to_vec());
        let baseline = serde_json::to_vec(&p)?;
        let target = HISTORY_TARGET + compressed(&baseline, 3)?;
        p["events"].as_array_mut().unwrap().extend_from_slice(&events[self.prior..]);
        for pass in 0..2 {
            if pass == 1 {
                summarize(&mut p["events"].as_array_mut().unwrap()[self.prior..]);
            }
            let raw = serde_json::to_vec(&p)?;
            if raw.len() as u64 <= 64 * MIB && (pass == 1 || compressed(&raw, 3)? + size <= target) {
                return Ok((raw, Cow::Borrowed(&self.data)));
            }
        }
        // Even a summary can be too large. The native log is lossless without
        // the redundant mirror. Never truncate older events or a revision.
        let at = self.data.iter().position(|b| *b == b'\n').context("기록 헤더 누락")?;
        let mut header: Header = serde_json::from_slice(&self.data[..at])?;
        header.mirror = 0;
        let mut data = serde_json::to_vec(&header)?;
        data.extend_from_slice(&self.data[at..]);
        Ok((baseline, Cow::Owned(data)))
    }
}
