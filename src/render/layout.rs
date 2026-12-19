//! All layout coordinates use the original 2480 × 3508 reference grid.
use crate::model::{Fields, Preset, Project};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;
pub const WIDTH: f64 = 2480.;
pub const HEIGHT: f64 = 3508.;
pub const PW: f64 = 210. * 72. / 25.4;
pub const PH: f64 = 297. * 72. / 25.4;
pub const X: f64 = PW / WIDTH;
pub const Y: f64 = PH / HEIGHT;

#[derive(Clone, Debug, Default)]
pub struct Slot {
    pub index: usize,
    pub number: usize,
    pub col: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub kind: String,
    pub section: String,
    pub slots: Vec<Slot>,
    pub pattern: Option<&'static Value>,
    pub body: usize,
}
impl Slot {
    fn from(v: &Value, index: usize, number: usize) -> Self {
        let x = num(v, "x");
        Self {
            index,
            number,
            col: usize::from(x > 1200.),
            x,
            y: num(v, "y"),
            w: num(v, "width"),
            h: num(v, "height"),
        }
    }
}
impl Sheet {
    fn from(v: &'static Value) -> Self {
        Self {
            kind: v["kind"].as_str().unwrap_or("content").into(),
            section: v["section"].as_str().unwrap_or("").into(),
            slots: vec![],
            pattern: Some(v),
            body: 0,
        }
    }
}
fn num(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(0.)
}
fn order(p: &Project) -> Vec<usize> {
    let mut v: Vec<_> = (0..p.regions.len()).collect();
    if p.options.sort_by_number == Some(true) {
        static PREFIX: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^\s*(?:#{1,6}\s*)?(?:\*\*)?(\d{1,3})(?:\s*[.)．]|\s+[\[가-힣])").unwrap()
        });
        let groups = p.native().and_then(|t| t["sort_groups"].as_array());
        v.sort_by_cached_key(|&i| {
            let group = groups
                .and_then(|a| {
                    a.iter().position(|g| i >= num(g, "start") as usize && i < (num(g, "end") as usize))
                })
                .unwrap_or(0);
            let n = PREFIX
                .captures(&p.regions[i].text)
                .and_then(|c| c[1].parse::<usize>().ok())
                .unwrap_or(usize::MAX);
            (group, n, i)
        });
    }
    v
}
pub fn supports_full_column(p: &Project) -> bool {
    if let Some(d) = &p.settings.preset {
        return d.columns == 2 && d.rows == 2;
    }
    matches!(
        p.template_id(),
        "node_bridge_test" | "prop_axis" | "survival_factum" | "survival_just_core_final"
    )
}

pub fn arrange(p: &Project, heights: &[f64]) -> Vec<Sheet> {
    let order = order(p);
    if let Some(d) = p.settings.preset.as_ref() {
        return worksheet(p, d, &order, heights);
    }
    let Some(t) = p.native() else {
        return vec![Sheet::default()];
    };
    let patterns =
        if crate::templates::just_two_up(p) { &t["two_up_pages"] } else { &t["pages"] }.as_array().unwrap();
    if p.regions.is_empty() {
        return vec![Sheet::from(&patterns[0])];
    }
    match t["pagination"].as_str() {
        Some("source_pages") => source_pages(p, t, &order, heights),
        Some("anchor_stages") => anchor(p, patterns, &order),
        Some("repeat_last_page") => {
            let mut sheets: Vec<Sheet> =
                t["front_matter"].as_array().into_iter().flatten().map(Sheet::from).collect();
            let (mut n, mut i) = (0, 0);
            while n < order.len() {
                let pat = &patterns[i.min(patterns.len() - 1)];
                let mut sheet = Sheet::from(pat);
                i += 1;
                sheet.body = i;
                for s in pat["slots"].as_array().unwrap() {
                    if n >= order.len() {
                        break;
                    }
                    sheet.slots.push(Slot::from(s, order[n], n + 1));
                    n += 1;
                }
                sheets.push(sheet);
            }
            sheets
        }
        _ => {
            let mut pages = vec![];
            for pat in patterns {
                let mut page = Sheet::from(pat);
                for s in pat["slots"].as_array().unwrap() {
                    if let Some(&i) = order.get(num(s, "index") as usize) {
                        page.slots.push(Slot::from(s, i, num(s, "number") as usize));
                    }
                }
                pages.push(page);
            }
            if supports_full_column(p) && p.regions.iter().any(|q| q.full_column()) {
                pages = exam_columns(p, pages);
            }
            // Preserve visibility of extra regions from incomplete legacy editing sessions.
            let placed = pages.iter().map(|pg| pg.slots.len()).sum::<usize>();
            if placed < order.len() {
                for (i, &index) in order[placed..].iter().enumerate() {
                    pages.push(Sheet {
                        kind: "overflow".into(),
                        slots: vec![Slot {
                            index,
                            number: placed + i + 1,
                            x: 180.,
                            y: 400.,
                            w: 2120.,
                            h: 2800.,
                            col: 0,
                        }],
                        ..Default::default()
                    });
                }
            }
            pages
        }
    }
}
// Keep printed section headings with their original questions. Carry displaced
// questions forward only as far as the next cover or question-type heading.
fn exam_columns(p: &Project, pages: Vec<Sheet>) -> Vec<Sheet> {
    use std::collections::VecDeque;
    let mut result = vec![];
    let mut pending = VecDeque::new();
    let top = pages.iter().flat_map(|s| &s.slots).map(|s| s.y).fold(HEIGHT, f64::min);
    for (i, original) in pages.iter().enumerate() {
        pending.extend(original.slots.iter().map(|s| (s.index, s.number)));
        let boundary = pages
            .get(i + 1)
            .is_none_or(|next| next.kind == "cover" || next.pattern.is_some_and(|v| v["labels"].is_array()));
        // In a partially edited exam, vacant slots still contribute their
        // height and can receive questions displaced from the previous page.
        let pattern = original.pattern.expect("fixed exam page");
        let mut page = Sheet::from(pattern);
        let mut bounds: Vec<_> =
            pattern["slots"].as_array().unwrap().iter().map(|v| Slot::from(v, 0, 0)).collect();
        loop {
            for column in bounds.chunk_by(|a, b| a.col == b.col) {
                for (row, slot) in column.iter().enumerate() {
                    let Some(&(index, number)) = pending.front() else { break };
                    let full = p.regions[index].full_column();
                    if full && row > 0 {
                        break;
                    }
                    pending.pop_front();
                    let mut placed = Slot { index, number, ..slot.clone() };
                    if full || pending.front().is_some_and(|&(j, _)| p.regions[j].full_column()) {
                        let last = column.last().unwrap();
                        placed.h = last.y + last.h - placed.y;
                    }
                    page.slots.push(placed);
                    if full {
                        break;
                    }
                }
            }
            result.push(page);
            if !boundary || pending.is_empty() {
                break;
            }
            // Plain continuation page without the preceding title or labels.
            page = Sheet { kind: "content".into(), section: original.section.clone(), ..Default::default() };
            for column in bounds.chunk_by_mut(|a, b| a.col == b.col) {
                column[0].h += column[0].y - top;
                column[0].y = top;
            }
        }
    }
    result
}

fn worksheet(p: &Project, d: &Preset, order: &[usize], heights: &[f64]) -> Vec<Sheet> {
    let margin = (d.margin as f64 * WIDTH / 210.).round();
    let (gap, top, bottom, spacing) = (144., 580., HEIGHT - 256., 58.);
    let width = (WIDTH - 2. * margin - gap * (d.columns - 1) as f64) / d.columns as f64;
    let available = bottom - top;
    let mut next = 0;
    let mut pages = vec![];
    loop {
        let mut sheet = Sheet { kind: "worksheet".into(), ..Default::default() };
        for col in 0..d.columns {
            let mut stack = vec![];
            let mut used = 0.;
            while stack.len() < d.rows && next < order.len() {
                let index = order[next];
                let full = supports_full_column(p) && p.regions[index].full_column();
                if full && !stack.is_empty() {
                    break;
                }
                let min = heights.get(index).copied().unwrap_or(0.).ceil() + 8.;
                if !stack.is_empty() && used + min > available {
                    break;
                }
                stack.push((index, next + 1, min));
                used += min + spacing;
                next += 1;
                if full {
                    break;
                }
            }
            let mut y = top;
            for (row, &(index, number, min)) in stack.iter().enumerate() {
                let rest = stack[row + 1..].iter().map(|x| x.2 + spacing).sum::<f64>();
                let target = top + (row + 1) as f64 * available / d.rows as f64;
                let end = if row + 1 == stack.len() {
                    bottom
                } else {
                    (bottom - rest).min(target.max(y + min + spacing))
                };
                let h = (end - y - if rest > 0. { spacing } else { 0. }).max(1.);
                sheet.slots.push(Slot {
                    index,
                    number,
                    col,
                    x: margin + col as f64 * (width + gap),
                    y,
                    w: width,
                    h,
                });
                y = end;
            }
        }
        pages.push(sheet);
        if next >= order.len() {
            break;
        }
    }
    pages
}

pub fn anchor_sections(p: &Project) -> Fields {
    if let Some(s) = &p.options.anchor_sections {
        return s.clone();
    }
    let mut result = Fields::new();
    let mut prev: Option<(usize, &Value, u64)> = None;
    for (n, pg) in p.pages.iter().enumerate() {
        let Some(q) = p.regions.iter().find(|q| q.page_id == pg.id) else {
            continue;
        };
        let file =
            pg.extra.get("original_id").or_else(|| pg.extra.get("source_name")).unwrap_or(&Value::Null);
        let no = pg.extra.get("source_page").and_then(Value::as_u64).unwrap_or(0);
        if let Some((index, from, number)) = prev
            && file == from
            && (n > index + 1 || no > number.saturating_add(1))
        {
            result.insert(if result.is_empty() { "green".into() } else { "red".into() }, q.id.clone());
            if result.len() == 2 {
                break;
            }
        }
        prev = Some((n, file, no));
    }
    result
}
fn anchor(p: &Project, patterns: &'static [Value], order: &[usize]) -> Vec<Sheet> {
    let sections = anchor_sections(p);
    let first = |s: &str| sections.get(s).and_then(|k| p.question(k).ok()).unwrap_or(usize::MAX);
    let (g, r) = (first("green"), first("red"));
    let mut body = 0;
    let mut pages = vec![];
    for (level, pattern) in patterns.iter().enumerate() {
        let list: Vec<_> =
            order.iter().copied().filter(|&i| usize::from(i >= g) + usize::from(i >= r) == level).collect();
        if list.is_empty() {
            continue;
        }
        let mut divider = Sheet::from(pattern);
        divider.kind = format!("divider_{}", divider.kind);
        pages.push(divider);
        let slots = pattern["slots"].as_array().unwrap();
        for (n, chunk) in list.chunks(slots.len()).enumerate() {
            let mut page = Sheet::from(pattern);
            body += 1;
            page.body = body;
            for (i, &index) in chunk.iter().enumerate() {
                page.slots.push(Slot::from(&slots[i], index, n * slots.len() + i + 1));
            }
            pages.push(page);
        }
    }
    pages
}

fn axis_essay_start(p: &Project, items: &[(usize, usize)]) -> usize {
    let start = p.field("essay_start").parse::<usize>().unwrap_or(0);
    static LABEL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[\s#*]*(?:\d{1,3}\s*[.)．]?\s*)?[\s*\[【(<〈]*서\s*술\s*형(?:$|[^가-힣]|문항)").unwrap()
    });
    items
        .iter()
        .position(
            |&(number, index)| {
                if start > 0 { number + 1 == start } else { LABEL.is_match(&p.regions[index].text) }
            },
        )
        .unwrap_or(items.len())
}

fn source_items(p: &Project, order: &[usize]) -> Vec<(usize, usize)> {
    // The original pages determine reading order, never output page breaks.
    let mut items: Vec<_> = order.iter().copied().enumerate().collect();
    if p.options.sort_by_number != Some(true) && !p.settings.manual_order {
        let sources: std::collections::HashMap<_, _> =
            p.pages.iter().enumerate().map(|(i, pg)| (&pg.id, i)).collect();
        items.sort_by(|&(_, i), &(_, j)| {
            let a = &p.regions[i];
            let b = &p.regions[j];
            let col = |r: &crate::model::Region| r.xyxy[0] + r.xyxy[2] >= WIDTH;
            sources
                .get(&a.page_id)
                .cmp(&sources.get(&b.page_id))
                .then_with(|| col(a).cmp(&col(b)))
                .then_with(|| a.xyxy[1].total_cmp(&b.xyxy[1]))
        });
    }
    items
}

fn column_default(p: &Project, pos: usize, essay: usize) -> bool {
    p.template_id() == "prop_axis" && pos >= p.regions.len().saturating_sub(6).min(essay)
}

pub fn full_column_default(p: &Project, index: usize) -> bool {
    if p.template_id() != "prop_axis" {
        return false;
    }
    let items = source_items(p, &order(p));
    items
        .iter()
        .position(|&(_, i)| i == index)
        .is_some_and(|pos| column_default(p, pos, axis_essay_start(p, &items)))
}

fn source_pages(p: &Project, t: &'static Value, order: &[usize], heights: &[f64]) -> Vec<Sheet> {
    let pats = t["pages"].as_array().unwrap();
    let gap = num(&t["source_layout"], "row_gap_px");
    let items = source_items(p, order);
    let essay = if p.template_id() == "prop_axis" { axis_essay_start(p, &items) } else { items.len() };
    let full_column = |pos: usize| {
        p.regions[items[pos].1].full_column_override().unwrap_or_else(|| column_default(p, pos, essay))
    };
    let need = |i: usize| heights.get(i).copied().unwrap_or(0.).ceil() + 4.;
    let mut pages = vec![];
    let mut pos = 0;
    let mut carry_full = false;
    while pos < order.len() {
        let pattern = &pats[pages.len().min(pats.len() - 1)];
        let mut page = Sheet::from(pattern);
        let end = if pos < essay { essay } else { items.len() };
        let section = &items[..end];
        if pos == essay {
            page.section = "서술형 문항".into();
            carry_full = false;
        }
        for (col, bounds) in pattern["slots"].as_array().unwrap().iter().enumerate() {
            let Some(&(number, index)) = section.get(pos) else { break };
            let mut top = Slot::from(bounds, index, number + 1);
            // The AXIS cover capsule ends at pixel 777 on the 3508px master.
            if p.template_id() == "prop_axis" && page.kind == "cover" && col == 0 {
                let inset = (777. + gap - top.y).max(0.);
                top.y += inset;
                top.h -= inset;
            }
            if pos == essay && page.kind != "cover" {
                top.y += 106.;
                top.h -= 106.;
            }
            let bottom = top.y + top.h;
            let anchor = pattern["row_anchors"][col][1].as_f64();
            let full =
                carry_full || full_column(pos) || anchor.is_some_and(|y| top.y + need(index) + gap > y);
            carry_full = false;
            pos += 1;
            if !full
                && let Some(&(next_number, next)) = section.get(pos)
                && !full_column(pos)
            {
                let y = anchor.unwrap_or_else(|| {
                    (top.y + need(index) + gap).max((top.y + top.h / 2.).min(bottom - need(next)))
                });
                if y + need(next) <= bottom {
                    top.h = y - top.y - gap;
                    page.slots.push(top);
                    let mut lower = Slot::from(bounds, next, next_number + 1);
                    lower.y = y;
                    lower.h = bottom - y;
                    page.slots.push(lower);
                    pos += 1;
                    continue;
                }
                carry_full = anchor.is_some();
            }
            page.slots.push(top);
        }
        pages.push(page);
    }
    pages
}
