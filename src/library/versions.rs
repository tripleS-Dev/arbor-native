//! Full immutable checkpoints plus directly addressable, compressed text overlays.
//! A past revision costs at most two reads, regardless of the number of keystrokes.
use super::*;
use crate::{
    boxes::BoxStructure,
    model::{Options, QuestionInfo, Settings},
};
use std::collections::BTreeMap;
const PREFIX: &[u8] = b"ARD1";

#[derive(Serialize, Deserialize)]
struct Body {
    text: String,
    boxes: Option<BoxStructure>,
    info: QuestionInfo,
}
#[derive(Serialize, Deserialize)]
struct Overlay {
    base: u64,
    updated_at: String,
    name: String,
    fields: Fields,
    settings: Settings,
    options: Options,
    changes: BTreeMap<usize, Body>,
}
fn raw(db: &Connection, id: &str, rev: u64) -> Result<Vec<u8>> {
    db.query_row("SELECT state FROM versions WHERE doc=? AND revision=?", params![id, rev], |r| r.get(0))
        .optional()?
        .context("저장된 버전을 찾지 못했습니다.")
}
pub(super) fn read(db: &Connection, id: &str, rev: u64) -> Result<Project> {
    let bytes = raw(db, id, rev)?;
    let Some(data) = bytes.strip_prefix(PREFIX) else {
        return decode(&bytes);
    };
    let overlay: Overlay = decode(data)?;
    ensure!(overlay.base < rev, "잘못된 기준 버전입니다.");
    let mut p: Project = decode(&raw(db, id, overlay.base)?)?;
    apply(&mut p, rev, overlay)?;
    Ok(p)
}
fn apply(p: &mut Project, rev: u64, overlay: Overlay) -> Result<()> {
    p.name = overlay.name;
    p.fields = overlay.fields;
    p.settings = overlay.settings;
    p.options = overlay.options;
    p.revision = rev;
    p.updated_at = overlay.updated_at;
    p.exports = None;
    p.job = None;
    for (i, body) in overlay.changes {
        let q = p.regions.get_mut(i).context("저장된 문항 번호 오류")?;
        q.text = body.text;
        q.info = body.info;
        q.box_structure = body.boxes;
    }
    Ok(())
}

/// Overlays contain every field touched since the checkpoint. Walking in order
/// avoids decompressing the same OCR checkpoint on every keystroke.
pub(super) fn scan(
    db: &Connection,
    id: &str,
    head: u64,
    mut visit: impl FnMut(&Project, Value) -> Result<()>,
) -> Result<()> {
    let mut stmt = db
        .prepare("SELECT revision,state,event FROM versions WHERE doc=? AND revision<=? ORDER BY revision")?;
    let mut rows = stmt.query(params![id, head])?;
    let mut current = None;
    let mut base = None;
    let mut bytes_used = 0u64;
    while let Some(row) = rows.next()? {
        let rev: u64 = row.get(0)?;
        let bytes = row.get_ref(1)?.as_blob()?;
        let raw_event = row.get_ref(2)?.as_blob()?;
        bytes_used += (bytes.len() + raw_event.len()) as u64;
        ensure!(bytes_used <= archive::MAX_TOTAL, "복원할 문서함 기록이 2 GiB를 넘습니다.");
        if let Some(data) = bytes.strip_prefix(PREFIX) {
            let overlay: Overlay = decode(data)?;
            ensure!(Some(overlay.base) == base, "기록의 기준 버전이 다릅니다.");
            apply(current.as_mut().context("기준 버전 누락")?, rev, overlay)?;
        } else {
            current = Some(decode(bytes)?);
            base = Some(rev);
        }
        let p = current.as_ref().context("편집 기록 누락")?;
        ensure!(p.revision == rev, "기록의 버전 번호가 다릅니다.");
        visit(p, event(raw_event)?)?;
    }
    Ok(())
}
pub(super) fn write(db: &Connection, id: &str, old: &Project, p: &Project, event: &Value) -> Result<u64> {
    if p.schema_version != old.schema_version
        || p.revision.is_multiple_of(128)
        || p.regions.len() != old.regions.len()
        || p.template != old.template
        || p.deleted_regions != old.deleted_regions
        || p.regions
            .iter()
            .zip(&old.regions)
            .any(|(a, b)| a.id != b.id || a.extra != b.extra || a.xyxy != b.xyxy || a.page_id != b.page_id)
    {
        return insert_version(db, id, p, event);
    }
    let prior = raw(db, id, old.revision)?;
    let (base, mut changes) = match prior.strip_prefix(PREFIX) {
        Some(bytes) => {
            let prev: Overlay = decode(bytes)?;
            (prev.base, prev.changes)
        }
        None => (old.revision, BTreeMap::new()),
    };
    for (i, (q, r)) in p.regions.iter().zip(&old.regions).enumerate() {
        if q != r {
            changes.insert(
                i,
                Body { text: q.text.clone(), boxes: q.box_structure.clone(), info: q.info.clone() },
            );
        }
    }
    let overlay = Overlay {
        base,
        changes,
        updated_at: p.updated_at.clone(),
        name: p.name.clone(),
        fields: p.fields.clone(),
        settings: p.settings.clone(),
        options: p.options.clone(),
    };
    let mut buf = PREFIX.to_vec();
    buf.extend_from_slice(&encode(&overlay)?);
    store_version(db, id, p.revision, buf, event)
}

/// Fold only contiguous writes carrying the same random, per-editor undo
/// token. Intervening MCP operations and other windows always break the run.
/// Each event holds the aggregate up to *that* revision, so a fork or an
/// export ending in the middle of a run still has the right before/after pair.
pub(super) fn typing(
    db: &Connection,
    id: &str,
    old: &Project,
    token: &str,
    changes: &mut Vec<Value>,
) -> Result<u64> {
    ensure!(valid_id(token), "입력 그룹이 올바르지 않습니다.");
    let data: Vec<u8> = db.query_row(
        "SELECT event FROM versions WHERE doc=? AND revision=?",
        params![id, old.revision],
        |row| row.get(0),
    )?;
    let mut previous: Value = decode(&data)?;
    if previous["_input"] != token {
        return Ok(old.revision + 1);
    }
    let first = previous["first_revision"].as_u64().context("저장된 이력의 시작 버전 누락")?;
    ensure!(first <= old.revision, "이력 버전이 올바르지 않습니다.");
    combine(&mut previous, changes)?;
    Ok(first)
}
pub(super) fn combine(previous: &mut Value, changes: &mut Vec<Value>) -> Result<()> {
    let mut combined = std::mem::take(previous["changes"].as_array_mut().context("변경 목록 누락")?);
    for updated in changes.drain(..) {
        if let Some(item) =
            combined.iter_mut().find(|c| c["key"] == updated["key"] && c["region_id"] == updated["region_id"])
        {
            item["after"] = updated["after"].clone();
        } else {
            combined.push(updated);
        }
    }
    combined.retain(|c| c["before"] != c["after"]);
    *changes = combined;
    Ok(())
}
pub(super) fn event(data: &[u8]) -> Result<Value> {
    let mut item: Value = decode(data)?;
    item.as_object_mut().context("저장된 변경 기록이 올바르지 않습니다.")?.remove("_input");
    Ok(item)
}
/// Walk backwards using the (doc, revision) primary key. Skip intermediate
/// keystrokes at the SQL level, including for long-running projects.
pub(super) fn visit(
    db: &Connection,
    id: &str,
    mut limit: u64,
    mut consume: impl FnMut(u64, Value) -> Result<bool>,
) -> Result<bool> {
    let mut query = db.prepare_cached(
        "SELECT revision,event FROM versions WHERE doc=? AND revision<=? ORDER BY revision DESC LIMIT 1",
    )?;
    while let Some((rev, raw)) = query
        .query_row(params![id, limit], |row| Ok((row.get::<_, u64>(0)?, row.get::<_, Vec<u8>>(1)?)))
        .optional()?
    {
        let e = event(&raw)?;
        let first = e["first_revision"].as_u64().unwrap_or(rev);
        ensure!(first <= rev, "이력 버전이 올바르지 않습니다.");
        if consume(rev, e)? {
            return Ok(true);
        }
        let Some(prev) = first.checked_sub(1) else {
            break;
        };
        limit = prev;
    }
    Ok(false)
}
