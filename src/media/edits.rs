//! Resolve logical OCR sources separately from their current immutable media.
//! All targeting is scoped to one question, even when bytes are shared.
use crate::{
    boxes,
    media::{self, Placement},
    model::Region,
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

pub struct Link<'a> {
    pub src: &'a str,
    pub label: &'a str,
    pub placement: Placement,
    pub bytes: Range<usize>,
    pub chars: Range<usize>,
    pub occurrence: usize,
}
pub fn links(text: &str) -> Vec<Link<'_>> {
    let mut seen = BTreeMap::new();
    let (mut at, mut count) = (0, 0);
    let mut math = boxes::equations(text).into_iter().peekable();
    let mut out = vec![];
    for capture in media::MARKDOWN.captures_iter(text) {
        let m = capture.get(0).unwrap();
        while math.peek().is_some_and(|s| s.bytes.end <= m.start()) {
            math.next();
        }
        if math.peek().is_some_and(|s| s.bytes.start < m.end()) {
            continue;
        }
        let src = capture.get(2).unwrap().as_str();
        let (label, placement) = Placement::parse(capture.get(1).unwrap().as_str());
        let start = count + text[at..m.start()].chars().count();
        count = start + m.as_str().chars().count();
        at = m.end();
        let n = seen.entry(src).or_insert(0);
        *n += 1;
        out.push(Link { src, label, placement, bytes: m.range(), chars: start..count, occurrence: *n });
    }
    out
}
pub(crate) fn known(q: &Region) -> BTreeSet<&str> {
    let mut names = BTreeSet::new();
    if let Some(items) = q.figures()["items"].as_object() {
        names.extend(items.keys().map(String::as_str));
    }
    for region in q.ocr()["layout"]["regions"].as_array().into_iter().flatten() {
        if let Some(name) = region["asset"].as_str().filter(|s| media::FIGURE.is_match(s)) {
            names.insert(name);
        }
    }
    for m in media::MARKDOWN.captures_iter(q.ocr()["markdown"].as_str().unwrap_or("")) {
        let name = m.get(2).unwrap().as_str();
        if media::FIGURE.is_match(name) {
            names.insert(name);
        }
    }
    names
}
pub fn unlinked(q: &Region) -> Vec<&str> {
    let mut names = known(q);
    for link in links(&q.text) {
        names.remove(link.src);
        if let Some(name) = &link.placement.original {
            names.remove(name.as_str());
        }
    }
    names.into_iter().collect()
}
pub(crate) fn target<'a, 'b>(
    links: &'a [Link<'b>],
    src: &str,
    occurrence: Option<usize>,
) -> Result<&'a Link<'b>> {
    let mut matches = links.iter().filter(|l| l.src == src && occurrence.is_none_or(|n| l.occurrence == n));
    let first =
        matches.next().context("그림 참조가 없습니다. list_figures에서 본문 연결과 순번을 확인하세요.")?;
    ensure!(matches.next().is_none(), "같은 그림이 여러 번 나옵니다. occurrence를 지정하세요.");
    Ok(first)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Replacement {
    find: String,
    replace: String,
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub action: String,
    pub question_id: String,
    pub source: Option<String>,
    pub occurrence: Option<usize>,
    pub svg: Option<String>,
    pub replacements: Option<Vec<Replacement>>,
    pub caption: Option<String>,
    pub at: Option<usize>,
    pub width_percent: Option<u8>,
    pub align: Option<String>,
}
fn insert_at(text: &str, at: usize, markdown: &str) -> Result<String> {
    ensure!(at <= text.chars().count(), "그림 위치가 본문 범위를 벗어납니다.");
    let pos = boxes::byte(text, at);
    let cuts = |r: Range<usize>| r.start < pos && pos < r.end;
    ensure!(
        !boxes::equations(text).iter().any(|s| cuts(s.bytes.clone()))
            && !media::MARKDOWN.find_iter(text).any(|m| cuts(m.range())),
        "수식이나 다른 그림 내부에는 삽입할 수 없습니다."
    );
    let (a, b) = text.split_at(pos);
    let before = if a.is_empty() || a.ends_with('\n') { "" } else { "\n" };
    let after = if b.is_empty() || b.starts_with('\n') { "" } else { "\n" };
    Ok(format!("{a}{before}{markdown}{after}{b}"))
}

impl Change {
    pub fn apply(
        self,
        q: &mut Region,
        assets: &media::Assets,
        inserts: &mut Vec<(String, Vec<u8>)>,
    ) -> Result<Value> {
        ensure!(q.id == self.question_id, "문항 ID가 바뀌었습니다.");
        let links = links(&q.text);
        let inserting = self.action == "insert";
        let editing = self.action == "edit";
        let deleting = self.action == "delete";
        ensure!(
            inserting || editing || deleting || self.action == "layout",
            "지원하지 않는 그림 작업입니다."
        );
        ensure!(self.svg.is_none() || editing || inserting, "이 작업에서는 SVG를 받지 않습니다.");
        ensure!(self.replacements.is_none() || editing, "SVG 부분 변경은 edit에서만 지원합니다.");
        ensure!(
            !editing || self.svg.is_some() != self.replacements.is_some(),
            "svg와 replacements 중 하나를 지정하세요."
        );
        ensure!(
            !inserting || (self.source.is_some() != self.svg.is_some() && self.occurrence.is_none()),
            "새 SVG 또는 기존 source 중 하나를 지정하세요."
        );
        ensure!(
            !deleting
                || (self.caption.is_none()
                    && self.at.is_none()
                    && self.width_percent.is_none()
                    && self.align.is_none()),
            "삭제와 배치 변경을 분리하세요."
        );
        let current = if inserting {
            None
        } else {
            Some(target(&links, self.source.as_deref().context("그림 source 누락")?, self.occurrence)?)
        };
        if deleting {
            let mut text = q.text.clone();
            text.replace_range(current.unwrap().bytes.clone(), "");
            q.set_text(text);
            return Ok(
                json!({"question_id":self.question_id,"removed":self.source,"uses_source_fallback":q.text.trim().is_empty() && q.has_source()}),
            );
        }
        let mut placement = current.map(|l| l.placement.clone()).unwrap_or_default();
        let label = self.caption.as_deref().or_else(|| current.map(|l| l.label)).unwrap_or("그림");
        if self.caption.is_some() {
            ensure!(
                label.chars().count() <= 160
                    && !label.contains(['[', ']', '\n', '\r', '$', '\\'])
                    && !label.contains("|arbor:"),
                "그림 설명은 수식이나 괄호 표시 없이 한 줄로 작성하세요."
            );
        }
        let svg = if let Some(changes) = self.replacements {
            ensure!((1..=64).contains(&changes.len()), "한 번에 1~64개 구간을 변경하세요.");
            let g = assets.figure(q, current.context("그림을 선택하세요.")?.src)?;
            ensure!(g.ext == "svg", "SVG에서만 부분 변경이 가능합니다.");
            let mut code = String::from_utf8(g.data)?;
            for (index, op) in changes.into_iter().enumerate() {
                let mut hits = code.match_indices(&op.find);
                let (start, _) =
                    hits.next().with_context(|| format!("{}번째 변경 대상이 없습니다.", index + 1))?;
                ensure!(
                    !op.find.is_empty() && hits.next().is_none(),
                    "{}번째 변경 대상을 하나로 특정하세요.",
                    index + 1
                );
                ensure!(
                    code.len() - op.find.len() + op.replace.len() <= 2 * 1024 * 1024,
                    "SVG가 2 MiB보다 큽니다."
                );
                code.replace_range(start..start + op.find.len(), &op.replace);
            }
            Some(code)
        } else {
            self.svg
        };
        let source = if let Some(svg) = svg {
            let (name, bytes) = media::prepared_svg(svg.into_bytes())?;
            if let Some(l) = current
                && media::FIGURE.is_match(l.src)
            {
                placement.original = Some(l.src.into());
            }
            inserts.push((name.clone(), bytes));
            name
        } else {
            let name = self.source.context("그림 이름 누락")?;
            if inserting {
                ensure!(
                    known(q).contains(name.as_str())
                        || links.iter().any(|l| l.src == name)
                        || media::MEDIA.is_match(&name),
                    "이 문항의 원본 그림 또는 문서에 저장된 그림만 연결할 수 있습니다."
                );
            }
            assets.figure(q, &name)?;
            name
        };
        placement.update(self.width_percent, self.align.as_deref())?;
        let markdown = placement.markdown(label, &source);
        let mut text = q.text.clone();
        if let Some(l) = current {
            let own_line = self.align.is_some()
                && (!text[..l.bytes.start].rsplit('\n').next().unwrap().trim().is_empty()
                    || !text[l.bytes.end..].split('\n').next().unwrap().trim().is_empty());
            if self.at.is_some() || own_line {
                text.replace_range(l.bytes.clone(), "");
                text = insert_at(&text, self.at.unwrap_or(l.chars.start), &markdown)?;
            } else {
                text.replace_range(l.bytes.clone(), &markdown);
            }
        } else {
            text = insert_at(&text, self.at.unwrap_or_else(|| text.chars().count()), &markdown)?;
        }
        q.set_text(text);
        Ok(json!({"question_id":self.question_id,"source":source,"layout":placement}))
    }
}
