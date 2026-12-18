//! All layout coordinates use the original 2480 × 3508 reference grid.
use crate::model::{Fields, Preset, Project};
use regex::Regex;
use serde_json::Value;
use std::{collections::HashMap, sync::LazyLock};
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
pub fn arrange(p: &Project, heights: &[f64]) -> Vec<Sheet> {
    let order = order(p);
    if let Some(d) = p.settings.preset.as_ref() {
        return worksheet(d, &order, heights);
    }
    let Some(t) = p.native() else {
        return vec![Sheet::default()];
    };
    let patterns = t["pages"].as_array().unwrap();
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
fn worksheet(d: &Preset, order: &[usize], heights: &[f64]) -> Vec<Sheet> {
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
                let min = heights.get(index).copied().unwrap_or(0.).ceil() + 8.;
                if !stack.is_empty() && used + min > available {
                    break;
                }
                stack.push((index, next + 1, min));
                used += min + spacing;
                next += 1;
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

fn source_pages(p: &Project, t: &'static Value, order: &[usize], heights: &[f64]) -> Vec<Sheet> {
    let pats = t["pages"].as_array().unwrap();
    let gap = num(&t["source_layout"], "row_gap_px");
    let mut groups: HashMap<&str, Vec<usize>> = HashMap::new();
    for (idx, q) in p.regions.iter().enumerate() {
        groups.entry(&q.page_id).or_default().push(idx);
    }
    let mut rank = vec![0; order.len()];
    for (i, &index) in order.iter().enumerate() {
        rank[index] = i;
    }
    let mut sources: Vec<_> = p.pages.iter().filter_map(|pg| groups.get(pg.id.as_str())).collect();
    let sorted = p.options.sort_by_number == Some(true);
    if sorted {
        sources.sort_by_key(|g| g.iter().map(|&i| rank[i]).min());
    }
    let mut pages = vec![];
    let mut next = 0;
    let height = |i: usize| heights.get(i).copied().unwrap_or(0.).ceil() + 4.;
    for (source_index, entries) in sources.iter().enumerate() {
        let pat = &pats[source_index.min(pats.len() - 1)];
        let columns = pat["slots"].as_array().unwrap();
        let top = columns.iter().map(|s| num(s, "y")).fold(0., f64::max);
        let bottom = columns.iter().map(|s| num(s, "y") + num(s, "height")).fold(HEIGHT, f64::min);
        let origin = entries.iter().map(|&i| p.regions[i].xyxy[1]).fold(top, f64::min);
        let mut pending = vec![];
        for &index in entries.iter() {
            let [x, y, right, _] = p.regions[index].xyxy;
            let col = usize::from((x + right) >= WIDTH);
            let mut s = Slot::from(&columns[col], index, rank[index] + 1);
            s.col = col;
            s.y = top + (y - origin) * (bottom - top) / (HEIGHT - origin);
            pending.push(s);
        }
        pending.sort_by(|a, b| {
            a.col.cmp(&b.col).then_with(|| if sorted { a.number.cmp(&b.number) } else { a.y.total_cmp(&b.y) })
        });
        if sorted || p.settings.manual_order {
            for slot in &mut pending {
                slot.index = order[next];
                slot.number = next + 1;
                next += 1;
            }
        }
        let mut continuation = false;
        while !pending.is_empty() {
            let pattern = &pats[pages.len().min(pats.len() - 1)];
            let mut page = Sheet::from(pattern);
            for col in 0..2 {
                let bounds = &pattern["slots"][col];
                let start = num(bounds, "y");
                let capacity = num(bounds, "height");
                let end = start + capacity;
                let mut selected = vec![];
                let mut used = 0.;
                let mut rest_left = false;
                for s in pending.iter().filter(|s| s.col == col) {
                    let need = height(s.index) + if selected.is_empty() { 0. } else { gap };
                    if used + need > capacity && !selected.is_empty() {
                        rest_left = true;
                        break;
                    }
                    selected.push(s.clone());
                    used += need;
                }
                let mut cursor = start;
                let len = selected.len();
                let mut remaining = used;
                let anchors = pattern["row_anchors"][col].as_array();
                for (row, mut s) in selected.into_iter().enumerate() {
                    let preferred = if let Some(a) = anchors
                        && len <= a.len()
                    {
                        a[row].as_f64().unwrap_or(start)
                    } else if continuation || anchors.is_some() {
                        start + capacity * row as f64 / len as f64
                    } else if row == 0 {
                        start
                    } else {
                        s.y
                    };
                    s.y = cursor.max(preferred.min(end - remaining));
                    s.x = num(bounds, "x");
                    s.w = num(bounds, "width");
                    s.h = (end - s.y).max(1.);
                    cursor = s.y + height(s.index) + gap;
                    remaining -= height(s.index) + gap;
                    if let Some(prev) = page.slots.last_mut()
                        && prev.col == col
                    {
                        prev.h = (s.y - prev.y - gap).max(1.);
                    }
                    page.slots.push(s);
                }
                if rest_left {
                    break;
                }
            }
            let placed = page.slots.len();
            debug_assert!(placed > 0);
            pending.drain(..placed);
            pages.push(page);
            continuation = true;
        }
    }
    pages
}
