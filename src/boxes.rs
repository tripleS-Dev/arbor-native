//! ARBOR offsets are Unicode scalar indices, like Python and egui, not UTF-8 bytes.
use crate::{model::Extra, uid, valid_id};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, ops::Range};

pub fn byte(text: &str, pos: usize) -> usize {
    text.char_indices().nth(pos).map(|p| p.0).unwrap_or(text.len())
}
pub fn slice(text: &str, span: Range<usize>) -> &str {
    &text[byte(text, span.start)..byte(text, span.end)]
}
#[derive(Clone, Debug)]
pub struct MathSpan {
    pub bytes: Range<usize>,
    pub inner: Range<usize>,
    pub block: bool,
}
pub(crate) fn math_separator(c: char) -> bool {
    c.is_whitespace() || ",，;；、".contains(c)
}
pub fn equations(s: &str) -> Vec<MathSpan> {
    let b = s.as_bytes();
    let mut spans = vec![];
    let mut i = 0;
    while i < b.len() {
        let (n, closing): (usize, &[u8]) = if b[i..].starts_with(b"$$") {
            (2, b"$$")
        } else if b[i] == b'$' {
            (1, b"$")
        } else if b[i..].starts_with(br"\[") {
            (2, br"\]")
        } else if b[i..].starts_with(br"\(") {
            (2, br"\)")
        } else {
            i += if b[i] == b'\\' { 2 } else { 1 };
            continue;
        };
        let mut j = i + n;
        while j < b.len() && !(n == 1 && b[j] == b'\n') && !b[j..].starts_with(closing) {
            j += if b[j] == b'\\' { 2 } else { 1 };
        }
        if j < b.len() && j > i + n && b[j..].starts_with(closing) {
            spans.push(MathSpan { bytes: i..j + n, inner: i + n..j, block: false });
            i = j + n;
        } else {
            i = if j >= b.len() && n == 2 { b.len() } else { i + n };
        }
    }
    // Delimiters describe the TeX source. Only the surrounding saved line
    // decides placement. Newlines inside a multiline formula stay opaque.
    let mut first = 0;
    while first < spans.len() {
        let prefix = s[..spans[first].bytes.start].rsplit('\n').next().unwrap();
        let mut display = prefix.chars().all(math_separator);
        let mut end = first;
        loop {
            let next = spans.get(end + 1).map_or(s.len(), |m| m.bytes.start);
            let gap = &s[spans[end].bytes.end..next];
            end += 1;
            display &= gap.split('\n').next().unwrap().chars().all(math_separator);
            if end == spans.len() || gap.contains('\n') {
                break;
            }
        }
        for item in &mut spans[first..end] {
            item.block = display;
        }
        first = end;
    }
    spans
}
fn math_ranges(text: &str) -> Vec<Range<usize>> {
    let (mut offset, mut chars) = (0, 0);
    equations(text)
        .iter()
        .map(|m| {
            let s = chars + text[offset..m.bytes.start].chars().count();
            chars = s + text[m.bytes.clone()].chars().count();
            offset = m.bytes.end;
            s..chars
        })
        .collect()
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Condition {
    pub id: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<usize>,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub bbox: Option<[f64; 4]>,
    #[serde(flatten)]
    pub extra: Extra,
}
impl Condition {
    pub fn range(&self) -> Option<Range<usize>> {
        if matches!(self.status.as_str(), "manual" | "matched") { Some(self.start?..self.end?) } else { None }
    }
    fn review(&mut self) {
        self.status = "review".into();
        self.reason = "텍스트 수정으로 경계가 달라졌습니다. 범위를 다시 선택하세요.".into();
        self.start = None;
        self.end = None;
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoxStructure {
    pub version: u32,
    pub text: String,
    pub boxes: Vec<Condition>,
    #[serde(flatten)]
    pub extra: Extra,
}
impl BoxStructure {
    pub fn new(text: &str) -> Self {
        Self { version: 1, text: text.to_owned(), boxes: vec![], extra: Extra::default() }
    }
    pub fn active(&self) -> Vec<Range<usize>> {
        let mut ranges: Vec<_> = self.boxes.iter().filter_map(Condition::range).collect();
        ranges.sort_by_key(|s| s.start);
        ranges
    }
    pub fn validate(&self, text: &str) -> Result<()> {
        ensure!(self.version == 1 && self.text == text, "박스가 본문과 일치하지 않습니다.");
        ensure!(self.boxes.len() <= 30, "조건 박스는 30개까지 지정할 수 있습니다.");
        let mut seen = HashSet::new();
        let math = math_ranges(text);
        let len = text.chars().count();
        let mut ranges: Vec<Range<usize>> = vec![];
        for b in &self.boxes {
            ensure!(valid_id(&b.id) && seen.insert(&b.id), "중복되거나 올바르지 않은 박스 ID입니다.");
            if let Some([x, y, r, d]) = b.bbox {
                let size = self.extra.get("size").context("원본 박스 크기가 없습니다.")?;
                ensure!(
                    x >= 0.
                        && y >= 0.
                        && x < r
                        && y < d
                        && r <= size[0].as_f64().unwrap_or(0.)
                        && d <= size[1].as_f64().unwrap_or(0.),
                    "박스 좌표가 원본 영역을 벗어났습니다."
                );
            }
            if matches!(b.status.as_str(), "dismissed" | "review") {
                continue;
            }
            let s = b.range().context("박스 상태나 지정 범위가 올바르지 않습니다.")?;
            ensure!(
                s.start < s.end && s.end <= len && !slice(text, s.clone()).trim().is_empty(),
                "박스로 만들 문장을 선택하세요."
            );
            ensure!(
                !math.iter().any(|m| cuts(m, &s)),
                "수식의 일부분만 박스에 넣을 수 없습니다. 수식 전체를 선택하세요."
            );
            ensure!(
                !ranges.iter().any(|other| s.start < other.end && s.end > other.start),
                "기존 조건 박스와 겹칩니다."
            );
            ranges.push(s);
        }
        Ok(())
    }
    pub fn change(&mut self, id: Option<&str>, span: Option<Range<usize>>) -> Result<()> {
        let mut next = self.clone();
        let item = if let Some(id) = id {
            next.boxes.iter_mut().find(|b| b.id == id).context("수정할 박스가 없습니다.")?
        } else {
            ensure!(span.is_some(), "제외할 박스를 선택하세요.");
            next.boxes.push(Condition {
                id: uid(),
                status: "manual".into(),
                start: None,
                end: None,
                reason: String::new(),
                bbox: None,
                extra: Extra::default(),
            });
            next.boxes.last_mut().unwrap()
        };
        if let Some(r) = span {
            item.start = Some(r.start);
            item.end = Some(r.end);
            item.status = "manual".into();
            item.reason.clear();
        } else {
            item.status = "dismissed".into();
        }
        next.validate(&self.text)?;
        *self = next;
        Ok(())
    }
    pub fn rebase(&mut self, old: &str, new: &str) {
        let a = old.chars().zip(new.chars()).take_while(|(x, y)| x == y).count();
        let (old_len, new_len) = (old.chars().count(), new.chars().count());
        let tail = old
            .chars()
            .rev()
            .zip(new.chars().rev())
            .take(old_len.min(new_len) - a)
            .take_while(|(x, y)| x == y)
            .count();
        let b = old_len - tail;
        let delta = new_len as isize - old_len as isize;
        let math = math_ranges(new);
        for item in &mut self.boxes {
            let Some(mut r) = item.range() else {
                continue;
            };
            if b <= r.start && a < r.start {
                r.start = r.start.saturating_add_signed(delta);
                r.end = r.end.saturating_add_signed(delta);
            } else if a >= r.end {
                // Change after this condition.
            } else if a >= r.start && b <= r.end {
                r.end = r.end.saturating_add_signed(delta);
            } else {
                // A multi-location edit can leave the entire box uniquely identifiable.
                let original = slice(old, r.clone());
                let mut hits = new.match_indices(original);
                if let (Some((at, _)), None) = (hits.next(), hits.next()) {
                    let start = new[..at].chars().count();
                    r = start..start + r.len();
                } else {
                    item.review();
                    continue;
                }
            }
            if r.is_empty()
                || r.end > new_len
                || slice(new, r.clone()).trim().is_empty()
                || math.iter().any(|m| cuts(m, &r))
            {
                item.review();
            } else {
                item.start = Some(r.start);
                item.end = Some(r.end);
            }
        }
        self.text = new.to_owned();
        if self.validate(new).is_err() {
            for b in &mut self.boxes {
                if b.range().is_some() {
                    b.review();
                }
            }
        }
    }
}
fn cuts(math: &Range<usize>, s: &Range<usize>) -> bool {
    (math.start < s.start && s.start < math.end) || (math.start < s.end && s.end < math.end)
}
