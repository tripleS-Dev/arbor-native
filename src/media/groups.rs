//! Reconstruct neighbouring pieces of a single OCR diagram in the print view.
//! Do not infer grouping based on the source filenames or change stored markup.
use super::{FIGURE, MARKDOWN};
use crate::model::Region;
use serde_json::Value;
use std::{borrow::Cow, collections::HashMap, ops::Range};

#[derive(Clone, Copy)]
struct Bounds(f64, f64, f64, f64);
impl Bounds {
    fn read(v: &Value, w: f64, h: f64) -> Option<Self> {
        let [x, y, r, b]: [f64; 4] = serde_json::from_value(v.clone()).ok()?;
        (x >= 0. && y >= 0. && r > x && b > y && r <= w && b <= h).then_some(Self(x, y, r, b))
    }
    fn beside(self, other: Self) -> bool {
        let (w, h) = ((self.2 - self.0).min(other.2 - other.0), (self.3 - self.1).min(other.3 - other.1));
        let vertical = self.3.min(other.3) - self.1.max(other.1);
        let horizontal = self.2.min(other.2) - self.0.max(other.0);
        (vertical >= h * 0.45 && -horizontal <= (w * 0.5).max(24.))
            || (horizontal >= w * 0.45 && -vertical <= (h * 0.5).max(24.))
    }
    fn union(self, other: Self) -> Self {
        Self(self.0.min(other.0), self.1.min(other.1), self.2.max(other.2), self.3.max(other.3))
    }
    fn reference(self) -> String {
        let (x, y) = (self.0.floor() as u32, self.1.floor() as u32);
        format!(
            "![원본 그림](source.png#crop={x},{y},{},{})",
            self.2.ceil() as u32 - x,
            self.3.ceil() as u32 - y
        )
    }
}
fn size(value: &Value) -> Option<(f64, f64)> {
    let [w, h]: [f64; 2] = serde_json::from_value(value.clone()).ok()?;
    (w > 0. && h > 0. && w <= 50_000. && h <= 50_000.).then_some((w, h))
}
pub fn group_source_figures<'s>(raw: &'s str, q: &Region) -> Cow<'s, str> {
    if raw.match_indices("](figure_").nth(1).is_none() {
        return Cow::Borrowed(raw);
    }
    let layout = &q.ocr()["layout"];
    let Some((w, h)) = size(&layout["size"]).or_else(|| size(&q.figures()["source_size"])) else {
        return Cow::Borrowed(raw);
    };
    let mut boxes = HashMap::new();
    for item in layout["regions"].as_array().into_iter().flatten() {
        if let Some(id) = item["asset"].as_str()
            && let Some(bb) =
                Bounds::read(item.get("crop_bbox").filter(|v| !v.is_null()).unwrap_or(&item["bbox"]), w, h)
        {
            boxes.entry(id).or_insert(bb);
        }
    }
    let mut group = Vec::<(Range<usize>, Bounds)>::new();
    let mut out = String::new();
    let mut cursor = 0;
    let mut emit = |g: &mut Vec<(Range<usize>, Bounds)>| {
        if g.len() > 1 {
            let combined = g.iter().map(|x| x.1).reduce(Bounds::union).unwrap();
            out.push_str(&raw[cursor..g[0].0.start]);
            out.push_str(&combined.reference());
            cursor = g.last().unwrap().0.end;
        }
        g.clear();
    };
    for c in MARKDOWN.captures_iter(raw) {
        let name = &c[2];
        // Never flatten a vector or an explicitly placed figure into a bitmap crop.
        if q.figures()["items"][name]["status"] == "ready" || super::Placement::parse(&c[1]).0 != &c[1] {
            emit(&mut group);
            continue;
        }
        let Some(&rect) = boxes.get(name).filter(|_| name.starts_with("figure_") && FIGURE.is_match(name))
        else {
            emit(&mut group);
            continue;
        };
        let full = c.get(0).unwrap().range();
        if let Some((last, _)) = group.last()
            && (!raw[last.end..full.start].trim().is_empty() || !group.iter().any(|(_, b)| b.beside(rect)))
        {
            emit(&mut group);
        }
        group.push((full, rect));
    }
    emit(&mut group);
    if cursor == 0 {
        return Cow::Borrowed(raw);
    }
    out.push_str(&raw[cursor..]);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Arc;
    #[test]
    fn render_only_layout_grouping() {
        let mut q = Region::new("page", 0, "".to_owned());
        let ocr = json!({"layout":{"size":[500,450],"regions":[
            {"asset":"figure_2.png","bbox":[32.4,76,130.2,145]},
            {"asset":"figure_9.png","bbox":[138,70.1,228.8,147.8]},
            {"asset":"figure_5.png","bbox":[100,311,125,319]},
            {"asset":"figure_3.png","bbox":[-30,91,304,154]}
        ]}});
        Arc::make_mut(&mut q.extra).insert("ocr".into(), ocr);
        let text = "가\n![왼쪽](figure_2.png)\n\n![오른쪽](figure_9.png)\n![멀리](figure_5.png) 나";
        assert_eq!(
            group_source_figures(text, &q),
            "가\n![원본 그림](source.png#crop=32,70,197,78)\n![멀리](figure_5.png) 나"
        );
        for separate in [
            "![](figure_2.png) 한글 ![](figure_9.png)",
            "![](figure_2.png)![](figure_3.png)",
            "![](figure_9.png)![](figure_5.png)",
        ] {
            assert_eq!(group_source_figures(separate, &q), separate);
        }
    }
}
