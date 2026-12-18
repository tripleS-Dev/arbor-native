//! Materialize the former OCR display layout once, before editing.
use super::*;
use crate::boxes::{MathSpan, math_separator};

// Normalize to 10 pt per em. Both viewers use 1.07em for inline math.
fn width_em(raw: &str, group: &[MathSpan]) -> Option<f64> {
    let mut src = String::from("#set page(width:auto,height:auto,margin:0pt)\n#set text(size:10pt)\n");
    let mut cursor = group[0].bytes.start;
    for m in group {
        if m.bytes.start > cursor {
            write!(src, "#text({})", text(&raw[cursor..m.bytes.start])).ok()?;
        }
        let converted = math::display(&raw[m.inner.clone()]).ok()?;
        write!(src, "#text(size:1.07em)[{converted}]").ok()?;
        cursor = m.bytes.end;
    }
    let doc = Files::default().compile(src).ok()?;
    Some(doc.pages().first()?.frame.width().to_pt() / 10.)
}

fn cuts(raw: &str, limit: f64) -> Vec<usize> {
    let mut cuts = vec![];
    let spans = equations(raw);
    let mut i = 0;
    let mut fence = None;
    let mut line_start = 0;
    for line in raw.split_inclusive('\n') {
        let start = line_start;
        line_start += line.len();
        let l = line.trim_start();
        let marker = ["~~~", "```"].into_iter().find(|s| l.starts_with(s));
        if let Some(open) = fence {
            if marker == Some(open) {
                fence = None;
            }
            continue;
        }
        if marker.is_some() {
            fence = marker;
            continue;
        }
        if CONDITION.is_match(l)
            || l.starts_with('|')
            || l.split('|').count() >= 3
            || l.contains('`')
            || l.contains(['①', '②', '③', '④', '⑤'])
            || line.starts_with("    ")
        {
            continue;
        }
        while i < spans.len() && spans[i].bytes.start < start {
            i += 1;
        }
        while i < spans.len() && spans[i].bytes.start < line_start {
            let first = i;
            i += 1;
            while i < spans.len() {
                let gap = &raw[spans[i - 1].bytes.end..spans[i].bytes.start];
                if gap.contains('\n') || !gap.chars().all(math_separator) {
                    break;
                }
                i += 1;
            }
            let group = &spans[first..i];
            let a = group[0].bytes.start;
            let b = spans[i - 1].bytes.end;
            if group[0].block {
                continue;
            }
            let explicit = group
                .iter()
                .any(|m| raw[m.bytes.clone()].starts_with("$$") || raw[m.bytes.clone()].starts_with(r"\["));
            if !explicit && (!limit.is_finite() || !width_em(raw, group).is_some_and(|w| w > limit)) {
                continue;
            }
            if !raw[start..a].trim().is_empty() {
                cuts.push(a);
            }
            if !raw[b..].split('\n').next().unwrap().trim().is_empty() {
                cuts.push(b);
            }
        }
    }
    cuts
}

pub(crate) fn restore_math_lines(p: &mut Project, processed: &std::collections::HashSet<&str>) -> usize {
    if p.schema_version >= crate::model::SCHEMA_VERSION {
        return 0;
    }
    for q in &mut p.regions {
        if q.ocr().get("math_breaks_pending").is_some()
            && let Some(ocr) =
                std::sync::Arc::make_mut(&mut q.extra).get_mut("ocr").and_then(|v| v.as_object_mut())
        {
            ocr.remove("math_breaks_pending");
        }
    }
    if p.extra.contains_key("math_breaks_version") {
        return 0;
    }
    let mut changed = 0;
    for slot in crate::render::layout::arrange(p, &[]).into_iter().flat_map(|s| s.slots) {
        let q = &p.regions[slot.index];
        if processed.contains(q.id.as_str())
            || q.extra.contains_key("math_breaks_version")
            || q.ocr().get("math_breaks_version").is_some()
            || q.extra.get("ocr_stale").and_then(|v| v.as_bool()) == Some(true)
            || !q.text.contains(['$', '\\'])
        {
            continue;
        }
        let Ok((style, _, indent)) = metrics(p, &slot) else {
            continue;
        };
        let limit = if q.ocr().is_object() {
            ((slot.w * X - indent) * 0.62 / style.size).min(12.)
        } else {
            f64::INFINITY
        };
        let q = &mut p.regions[slot.index];
        let offsets = cuts(&q.text, limit);
        if offsets.is_empty() {
            continue;
        }
        let newline = if q.text.contains("\r\n") { "\r\n" } else { "\n" };
        if q.text.chars().count() + offsets.len() * newline.len() > crate::model::MAX_TEXT {
            continue;
        }
        let mut output = String::new();
        let mut cursor = 0;
        for &at in &offsets {
            output.push_str(&q.text[cursor..at]);
            output.push_str(newline);
            cursor = at;
        }
        output.push_str(&q.text[cursor..]);
        // Translate scalar offsets exactly, including repeated box text.
        if let Some(boxes) = &mut q.box_structure {
            for item in &mut boxes.boxes {
                if let Some(r) = item.range() {
                    let a = crate::boxes::byte(&q.text, r.start);
                    let b = crate::boxes::byte(&q.text, r.end);
                    item.start = Some(r.start + offsets.partition_point(|&x| x <= a) * newline.len());
                    item.end = Some(r.end + offsets.partition_point(|&x| x < b) * newline.len());
                }
            }
            boxes.text = output.clone();
        }
        q.text = output;

        changed += 1;
    }
    changed
}
