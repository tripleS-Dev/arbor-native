//! Three-way merge against a stored immutable revision. All text coordinates are
//! Unicode scalar offsets, shared with TextEdit, MCP and ARBOR condition ranges.
use crate::{
    boxes::{BoxStructure, slice},
    model::{Project, Region},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    ops::Range,
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq)]
struct Span {
    start: usize,
    end: usize,
    insert: String,
}
impl Span {
    fn before(&self, other: &Self) -> bool {
        self.end < other.start
            || (self.end == other.start && (self.start != self.end || other.start != other.end))
    }
    fn diff(&self) -> isize {
        self.insert.chars().count() as isize - (self.end - self.start) as isize
    }
}
fn edits(old: &str, new: &str) -> Vec<Span> {
    if old == new {
        return vec![];
    }
    let x: Vec<char> = old.chars().collect();
    let y: Vec<char> = new.chars().collect();
    let start = x.iter().zip(&y).take_while(|(a, b)| a == b).count();
    let tail = x
        .iter()
        .rev()
        .zip(y.iter().rev())
        .take(x.len().min(y.len()) - start)
        .take_while(|(a, b)| a == b)
        .count();
    let a = &x[start..x.len() - tail];
    let b = &y[start..y.len() - tail];
    let (h, w) = (a.len(), b.len());
    // Bound work even for a 100k character paste. Ambiguous large replacements
    // remain a single hunk, so conflicting changes never silently win.
    let single = || vec![Span { start, end: start + h, insert: b.iter().collect() }];
    if h == 0 || w == 0 || h.saturating_mul(w) > 350_000 {
        return single();
    }
    let stride = w + 1;
    let mut table = vec![0u32; (h + 1) * stride];
    for i in (0..h).rev() {
        for j in (0..w).rev() {
            let k = i * stride + j;
            table[k] =
                if a[i] == b[j] { 1 + table[k + stride + 1] } else { table[k + stride].max(table[k + 1]) };
        }
    }
    let mut result = vec![];
    let (mut i, mut j) = (0, 0);
    while i < h || j < w {
        if i < h && j < w && a[i] == b[j] {
            i += 1;
            j += 1;
            continue;
        }
        let (s, t) = (i, j);
        while i < h || j < w {
            if i < h && j < w && a[i] == b[j] {
                break;
            }
            let k = i * stride + j;
            if i < h && (j == w || table[k + stride] >= table[k + 1]) {
                i += 1;
            } else {
                j += 1;
            }
        }
        result.push(Span { start: start + s, end: start + i, insert: b[t..j].iter().collect() });
        if result.len() > 256 {
            return single();
        }
    }
    result
}
/// Byte ranges for rich-text highlights. The merge layer itself works with
/// Unicode scalar offsets, while egui LayoutJob slices UTF-8 strings.
pub fn highlight_spans(old: &str, new: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let mut removed = vec![];
    let mut added = vec![];
    let mut offset = 0isize;
    let bounds = old.char_indices().map(|(i, _)| i).chain([old.len()]).collect::<Vec<_>>();
    for change in edits(old, new) {
        let start = bounds[change.start];
        let end = bounds[change.end];
        let new_start = start.saturating_add_signed(offset);
        if start < end {
            removed.push(start..end);
        }
        if !change.insert.is_empty() {
            added.push(new_start..new_start + change.insert.len());
        }
        offset += change.insert.len() as isize - (end - start) as isize;
    }
    (removed, added)
}
pub fn map_selection(old: &str, new: &str, r: Range<usize>) -> Range<usize> {
    let edits = edits(old, new);
    let shift = |p: usize, right: bool| {
        let mut delta = 0;
        for e in &edits {
            if p < e.start || (p == e.start && !right) {
                break;
            }
            if p < e.end {
                return e.start.saturating_add_signed(delta)
                    + if right { e.insert.chars().count() } else { 0 };
            }
            delta += e.diff();
        }
        p.saturating_add_signed(delta).min(new.chars().count())
    };
    let start = shift(r.start, true);
    let end = if r.is_empty() { start } else { shift(r.end, false) };
    start.min(end)..start.max(end)
}
pub fn merge_text(base: &str, ours: &str, theirs: &str) -> Result<String> {
    if ours == base || ours == theirs {
        return Ok(theirs.into());
    }
    if theirs == base {
        return Ok(ours.into());
    }
    let mut changes = edits(base, ours);
    for b in edits(base, theirs) {
        if changes.contains(&b) {
            continue;
        }
        ensure!(
            changes.iter().all(|a| a.before(&b) || b.before(a)),
            "같은 글자 범위가 양쪽에서 바뀌었습니다."
        );
        changes.push(b);
    }
    changes.sort_by_key(|e| (e.start, e.end));
    let mut out = String::new();
    let mut last = 0;
    for e in changes {
        out.push_str(slice(base, last..e.start));
        out.push_str(&e.insert);
        last = e.end;
    }
    out.push_str(slice(base, last..base.chars().count()));
    Ok(out)
}
fn choose<T: PartialEq + Clone>(base: &T, a: &T, b: &T) -> Result<T> {
    if a == base || a == b {
        Ok(b.clone())
    } else if b == base {
        Ok(a.clone())
    } else {
        bail!("같은 항목이 양쪽에서 변경됐습니다.")
    }
}
fn fields(base: Option<&Value>, a: Option<&Value>, b: Option<&Value>, key: &str) -> Result<Option<Value>> {
    if let Ok(v) = choose(&base, &a, &b) {
        return Ok(v.cloned());
    }
    match (base, a, b) {
        (Some(Value::Object(x)), Some(Value::Object(y)), Some(Value::Object(z))) => {
            let mut result = Map::new();
            for k in x.keys().chain(y.keys()).chain(z.keys()).collect::<BTreeSet<_>>() {
                if let Some(v) = fields(x.get(k), y.get(k), z.get(k), k).with_context(|| k.clone())? {
                    result.insert(k.clone(), v);
                }
            }
            Ok(Some(Value::Object(result)))
        }
        (Some(Value::String(x)), Some(Value::String(y)), Some(Value::String(z)))
            if matches!(key, "subject" | "title" | "note" | "subtitle" | "footer") =>
        {
            Ok(Some(Value::String(merge_text(x, y, z)?)))
        }
        _ => bail!("같은 설정에 다른 값이 입력됐습니다."),
    }
}
fn object<T: PartialEq + Clone + Serialize + DeserializeOwned>(base: &T, a: &T, b: &T) -> Result<T> {
    if let Ok(v) = choose(base, a, b) {
        return Ok(v);
    }
    let value = fields(
        Some(&serde_json::to_value(base)?),
        Some(&serde_json::to_value(a)?),
        Some(&serde_json::to_value(b)?),
        "",
    )?
    .context("변경 항목이 없습니다.")?;
    Ok(serde_json::from_value(value)?)
}
fn boxes_in(q: &Region, text: &str) -> Option<BoxStructure> {
    let mut boxes = q.box_structure.clone();
    if q.text != text
        && let Some(ref mut b) = boxes
    {
        b.rebase(&q.text, text);
    }
    boxes
}
fn region(base: &Region, a: &Region, b: &Region) -> Result<Region> {
    if let Ok(v) = choose(base, a, b) {
        return Ok(v);
    }
    let mut out = b.clone();
    out.text = merge_text(&base.text, &a.text, &b.text)?;
    out.info = object(&base.info, &a.info, &b.info)?;
    if a.full_column_override() != base.full_column_override() {
        out.set_full_column_override(a.full_column_override());
    }
    let manual_a = boxes_in(base, &a.text) != a.box_structure;
    let manual_b = boxes_in(base, &b.text) != b.box_structure;
    out.box_structure = match (manual_a, manual_b) {
        (true, true) => choose(&boxes_in(base, &out.text), &boxes_in(a, &out.text), &boxes_in(b, &out.text))
            .context("조건 박스")?,
        (true, false) => boxes_in(a, &out.text),
        (false, true) => boxes_in(b, &out.text),
        _ => boxes_in(base, &out.text),
    };
    if (out.text != a.text && a.info.reviewed) || (out.text != b.text && b.info.reviewed) {
        out.info.reviewed = false;
    }
    Ok(out)
}

fn regions(base: &Project, a: &Project, b: &Project) -> Result<Vec<Region>> {
    let index =
        |p: &Project| p.regions.iter().enumerate().map(|(i, r)| (r.id.clone(), i)).collect::<HashMap<_, _>>();
    let old = index(base);
    let ours = index(a);
    let theirs = index(b);
    let mut merged = HashMap::new();
    for (n, q) in base.regions.iter().enumerate() {
        let left = ours.get(&q.id).map(|&i| &a.regions[i]);
        let right = theirs.get(&q.id).map(|&i| &b.regions[i]);
        match (left, right) {
            (Some(l), Some(r)) => {
                merged.insert(q.id.clone(), region(q, l, r).with_context(|| format!("{}번 문항", n + 1))?);
            }
            (Some(x), None) | (None, Some(x)) => {
                ensure!(x == q, "{}번 문항이 한쪽에서 삭제되고 다른 쪽에서 수정됐습니다.", n + 1)
            }
            _ => {}
        }
    }
    let order = |p: &Project| {
        p.regions.iter().filter(|r| merged.contains_key(&r.id)).map(|r| r.id.clone()).collect::<Vec<_>>()
    };
    let ids = choose(&order(base), &order(a), &order(b)).context("문항 순서")?;
    // New ids are pinned to their next surviving neighbour, even after a move.
    let mut inserted: HashMap<Option<String>, Vec<Region>> = HashMap::new();
    let mut seen = HashSet::new();
    for p in [b, a] {
        let mut anchor = None;
        for q in p.regions.iter().rev() {
            if merged.contains_key(&q.id) {
                anchor = Some(q.id.clone());
            } else if !old.contains_key(&q.id) && seen.insert(q.id.clone()) {
                inserted.entry(anchor.clone()).or_default().push(q.clone());
            }
        }
    }
    let mut out = vec![];
    for id in ids.into_iter().map(Some).chain([None]) {
        if let Some(extra) = inserted.remove(&id) {
            out.extend(extra.into_iter().rev());
        }
        if let Some(key) = id {
            out.push(merged.remove(&key).unwrap());
        }
    }
    Ok(out)
}
pub fn rebase(base: &Project, ours: &Project, theirs: &Project) -> Result<Project> {
    ensure!(base.id == ours.id && ours.id == theirs.id, "다른 문서끼리 합칠 수 없습니다.");
    let mut next = theirs.clone();
    next.name = merge_text(&base.name, &ours.name, &theirs.name).context("문서 제목")?;
    next.settings = object(&base.settings, &ours.settings, &theirs.settings).context("문서 설정")?;
    next.fields = object(&base.fields, &ours.fields, &theirs.fields).context("양식 입력값")?;
    next.options = object(&base.options, &ours.options, &theirs.options).context("출력 설정")?;
    next.template = choose(&base.template, &ours.template, &theirs.template).context("템플릿")?;
    next.regions = regions(base, ours, theirs)?;
    let mut deleted = HashSet::new();
    let visible: HashSet<_> = next.regions.iter().map(|q| &q.id).collect();
    next.deleted_regions = Arc::new(
        theirs
            .deleted_regions
            .iter()
            .chain(ours.deleted_regions.iter())
            .filter(|q| !visible.contains(&q.id) && deleted.insert(q.id.clone()))
            .cloned()
            .collect(),
    );
    next.validate().context("합친 문서 확인")?;
    if let Some(t) = next.native()
        && (base.regions.len() != next.regions.len() || base.template_id() != next.template_id())
    {
        crate::templates::check_count(t, next.regions.len())?;
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_column_merges_with_independent_text_edits() -> Result<()> {
        for enabled in [true, false] {
            let mut base = Region::new("page", 0, "원문".into());
            base.set_full_column(!enabled);
            let mut layout = base.clone();
            layout.set_full_column(enabled);
            let mut edited = base.clone();
            edited.set_text("수정".into());
            for (a, b) in [(&layout, &edited), (&edited, &layout)] {
                let merged = region(&base, a, b)?;
                assert_eq!(merged.full_column(), enabled);
                assert_eq!(merged.text, edited.text);
            }
        }
        Ok(())
    }
    #[test]
    fn highlights_use_utf8_byte_boundaries() {
        let a = "(가)💡 두 수를 더하시오.";
        let b = "예시 (가) 두 수를 곱하시오!";
        let (minus, plus) = highlight_spans(a, b);
        assert_eq!(minus.into_iter().map(|r| &a[r]).collect::<Vec<_>>(), ["💡", "더", "."]);
        assert_eq!(plus.into_iter().map(|r| &b[r]).collect::<Vec<_>>(), ["예시 ", "곱", "!"]);
        assert_eq!(highlight_spans("일치", "일치"), (vec![], vec![]));
        assert_eq!(highlight_spans("", "\u{1f64c}").1.first().cloned(), Some(0..4));
    }
    #[test]
    fn independent_ranges() {
        assert_eq!(merge_text("가나다 라마바", "가1다 라마바", "가나다 라2바").unwrap(), "가1다 라2바");
        assert_eq!(merge_text("abcxyz", "XbcxyZ", "abcWyz").unwrap(), "XbcWyZ");
        assert_eq!(merge_text("123", "0123", "1234").unwrap(), "01234");
        assert_eq!(merge_text("123", "A123", "A123").unwrap(), "A123");
        assert!(merge_text("123", "1a3", "1b3").is_err());
        assert!(merge_text("123", "1a23", "1b23").is_err());
        assert_eq!(map_selection("김🎋수학", "새 김🎋수학", 2..4), 4..6);
    }
}
