pub mod math;
mod world;
pub use world::{Files, font};
mod chrome;
pub use chrome::FieldHit;
pub mod layout;
mod question;
pub(crate) use question::restore_math_lines;

use crate::{media::Assets, model::Project};
use anyhow::{Context, Result, ensure};
use chrome::Chrome;
use image::RgbaImage;
use layout::{Sheet, Slot, X, Y};
use question::Composed;
use serde_json::json;
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};
use typst::{
    layout::{Abs, Frame, FrameItem, Point},
    model::DocumentInfo,
    utils::Scalar,
};
use typst_layout::PagedDocument;
use typst_pdf::{PdfOptions, PdfStandard, PdfStandards};

#[derive(Clone, Debug)]
pub struct Problem {
    pub page: usize,
    pub index: usize,
    pub message: String,
}
pub struct Book {
    pub doc: PagedDocument,
    pub sheets: Vec<Sheet>,
    pub fields: Vec<Vec<chrome::FieldHit>>,
    pub issues: Vec<Problem>,
    pub heights: Vec<f64>,
    pub hashes: Vec<u64>,
    region_ids: Vec<String>,
}
impl Book {
    pub fn check(&self, p: &Project) -> Result<()> {
        p.validate_output()?;
        ensure!(self.sheets.len() <= 300, "인쇄는 최대 300쪽까지 지원합니다.");
        if let Some(issue) = self.issues.first() {
            anyhow::bail!("{}쪽 · {}번 문항 · {}", issue.page + 1, issue.index + 1, issue.message);
        }
        Ok(())
    }
    pub fn pdf(&self, p: &Project) -> Result<Vec<u8>> {
        self.check(p)?;
        let options = PdfOptions {
            tagged: false,
            standards: PdfStandards::new(&[PdfStandard::V_1_7]).unwrap(),
            creator: typst::foundations::Smart::Custom(Some("ARBOR Native".into())),
            ..Default::default()
        };
        let data =
            typst_pdf::pdf(&self.doc, &options).map_err(|e| anyhow::anyhow!("PDF 출력 실패 · {e:?}"))?;
        ensure!(data.len() as u64 <= crate::archive::MAX_PDF, "PDF가 256 MiB를 넘습니다.");
        Ok(data)
    }
    pub fn raster(&self, page: usize, width: u32) -> Result<RgbaImage> {
        let target = self.doc.pages().get(page).context("쪽 번호가 잘못되었습니다.")?;
        let opts = typst_render::RenderOptions {
            pixel_per_pt: Scalar::new(width.clamp(48, 4200) as f64 / layout::PW),
            ..Default::default()
        };
        let pix = typst_render::render(target, &opts);
        RgbaImage::from_raw(pix.width(), pix.height(), pix.take()).context("페이지 이미지 생성 오류")
    }
    pub fn locate(&self, i: usize) -> Option<(usize, &Slot)> {
        self.sheets
            .iter()
            .enumerate()
            .find_map(|(n, pg)| pg.slots.iter().find(|s| s.index == i).map(|s| (n, s)))
    }
    /// Displayed slots can briefly belong to the previous layout after a
    /// live reorder. Never apply a click to a different question at that index.
    pub fn index_in(&self, project: &Project, slot: &Slot) -> Option<usize> {
        let key = self.region_ids.get(slot.index)?;
        if project.regions.get(slot.index).is_some_and(|q| &q.id == key) {
            Some(slot.index)
        } else {
            project.question(key).ok()
        }
    }
    pub fn locate_id(&self, key: &str) -> Option<(usize, &Slot)> {
        self.locate(self.region_ids.iter().position(|id| id == key)?)
    }
}
#[derive(Default)]
pub struct Engine {
    bodies: HashMap<String, (u64, Composed)>,
    masters: HashMap<usize, (u64, Chrome)>,
    active: String,
}
fn key(v: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}
fn width_used(frame: &Frame) -> f64 {
    frame
        .items()
        .map(|(pos, item)| {
            let w = match item {
                FrameItem::Group(g) => width_used(&g.frame) * g.transform.sx.get() + g.transform.tx.to_pt(),
                FrameItem::Text(t) => t.width().to_pt(),
                FrameItem::Image(_, s, _) => s.x.to_pt(),
                _ => 0.,
            };
            pos.x.to_pt() + w
        })
        .fold(0., f64::max)
}
impl Engine {
    pub fn compose(&mut self, p: &Project, assets: &Assets) -> Result<Book> {
        if self.active != p.id {
            self.bodies.clear();
            self.masters.clear();
            self.active = p.id.clone();
        }
        let mut heights = vec![0.; p.regions.len()];
        let mut issues = vec![];
        let mut initial = layout::arrange(p, &[]);
        // Header edits do not change question typography or figure layout.
        let preset = p.settings.preset.as_ref().map(|d| (&d.accent, d.numbers));
        let context = key(&(
            assets.identity(),
            json!([
                p.template_id(),
                p.settings.style,
                p.settings.native_size,
                preset,
                p.options.exclude_subtitles
            ]),
        ));
        let mut used = std::collections::HashSet::new();
        for slot in initial.iter().flat_map(|s| &s.slots) {
            let q = &p.regions[slot.index];
            used.insert(q.id.clone());
            let source = if q.text.trim().is_empty() || q.text.contains("![") {
                Some((
                    &q.page_id,
                    q.xyxy.map(f64::to_bits),
                    q.ocr().get("crop"),
                    q.figures(),
                    q.extra.get("ocr_stale"),
                ))
            } else {
                None
            };
            let size = if q.text.trim().is_empty() { slot.h.to_bits() } else { 0 };
            let token = key(&(
                context,
                slot.w.to_bits(),
                slot.number,
                size,
                &q.id,
                source,
                &q.text,
                json!([q.info.style, q.info.score, q.box_structure]),
            ));
            let found = self.bodies.get(&q.id).is_some_and(|(k, _)| *k == token);
            if !found {
                let composed = question::question(p, assets, slot)
                    .or_else(|e| question::error_frame(slot, &q.text, &format!("{e:#}")))?;
                self.bodies.insert(q.id.clone(), (token, composed));
            }
            heights[slot.index] = self.bodies[&q.id].1.frame.height().to_pt() / Y;
        }
        self.bodies.retain(|id, _| used.contains(id));
        if p.settings.preset.is_some() || p.native().is_some_and(|t| t["pagination"] == "source_pages") {
            initial = layout::arrange(p, &heights);
        }
        let mut pages = typst::ecow::EcoVec::new();
        let mut fields = vec![];
        let mut hashes = vec![];
        let master_key = key(&json!([
            p.title(),
            p.template_id(),
            p.fields,
            p.settings.subject,
            p.settings.subtitle,
            p.settings.footer,
            p.settings.preset,
            p.options.watermark,
            initial.len()
        ]));
        self.masters.retain(|idx, _| *idx < initial.len());
        let mut placed = vec![false; p.regions.len()];
        for (idx, sheet) in initial.iter().enumerate() {
            let numbers = sheet
                .slots
                .iter()
                .map(|s| {
                    (
                        s.number,
                        s.col,
                        p.regions[s.index].xyxy[0].to_bits(),
                        p.regions[s.index].xyxy[2].to_bits(),
                    )
                })
                .collect::<Vec<_>>();
            // Keep the note grid clear of long questions and invalidate it when text reflows.
            let note_bounds = match (p.template_id(), sheet.kind.as_str()) {
                ("anchor2", "green" | "red") => Some((548, 838, 32.)),
                ("just2", "body") if !crate::templates::just_two_up(p) => Some((405, 794, 42.)),
                _ => None,
            };
            let note_y = note_bounds.and_then(|(min, max, gap)| {
                let s = sheet.slots.first()?;
                let y = ((s.y + heights[s.index]) * 997. / layout::HEIGHT + gap).ceil() as u16;
                (y <= max).then_some(y.max(min))
            });
            let token = key(&(master_key, &sheet.kind, &sheet.section, sheet.body, idx, numbers, note_y));
            if self.masters.get(&idx).is_none_or(|(k, _)| *k != token) {
                let header = chrome::compose(p, sheet, idx + 1, initial.len(), note_y)
                    .with_context(|| format!("{}쪽 머리말 조판", idx + 1))?;
                self.masters.insert(idx, (token, header));
            }
            let master = &self.masters[&idx].1;
            let mut page = master.page.clone();
            let mut hasher = DefaultHasher::new();
            (assets.identity(), token).hash(&mut hasher);
            for slot in &sheet.slots {
                ensure!(!placed[slot.index], "문항 중복 배치 오류");
                placed[slot.index] = true;
                let q = &p.regions[slot.index];
                let (cache_id, composed) = &self.bodies[&q.id];
                (cache_id, slot.x.to_bits(), slot.y.to_bits()).hash(&mut hasher);
                let mut add = |message: &str| {
                    issues.push(Problem { page: idx, index: slot.index, message: message.to_owned() })
                };
                for issue in &composed.errors {
                    add(issue);
                }
                if heights[slot.index] > slot.h + 3. {
                    add("문항이 아래 여백을 넘습니다. 글자 크기나 문항 수를 조정하세요.");
                }
                if width_used(&composed.frame) > slot.w * X + 2.0 {
                    add("문항이 단 너비를 넘습니다. 수식 또는 그림을 확인하세요.");
                }
                page.frame
                    .push_frame(Point::new(Abs::pt(slot.x * X), Abs::pt(slot.y * Y)), composed.frame.clone());
            }
            fields.push(master.fields.clone());
            pages.push(page);
            hashes.push(hasher.finish());
        }
        ensure!(placed.iter().all(|x| *x), "배치되지 않은 문항이 있습니다.");
        let info = DocumentInfo { title: Some(p.title().into()), ..Default::default() };
        let doc = PagedDocument::new(pages, info);
        typst::comemo::evict(3);
        let region_ids = p.regions.iter().map(|q| q.id.clone()).collect();
        Ok(Book { doc, sheets: initial, fields, issues, heights, hashes, region_ids })
    }
}

pub fn graphic(g: crate::media::Graphic) -> Result<image::DynamicImage> {
    use image::DynamicImage;
    use typst::foundations::Bytes;
    if g.ext != "svg" {
        return Ok(crate::media::image(&g.data)?.thumbnail(1800, 2000));
    }
    let mut files = Files::default();
    let key = files.add(g.ext, Bytes::new(g.data));
    let scale = (1200. / g.width).min(1600. / g.height);
    let (w, h) = (g.width * scale, g.height * scale);
    ensure!(w >= 1. && h >= 1. && w <= 1201. && h <= 1601., "그림 비율을 확인하세요.");
    let doc = files.compile(format!("#set page(width:{w:.4}pt,height:{h:.4}pt,margin:0pt)\n#place(top+left)[#image({key},width:{w:.4}pt,height:{h:.4}pt,fit:\"contain\")]"))?;
    let page = doc.pages().first().context("그림 미리보기를 만들 수 없습니다.")?;
    let pix = typst_render::render(
        page,
        &typst_render::RenderOptions { pixel_per_pt: Scalar::new(1.), ..Default::default() },
    );
    Ok(DynamicImage::ImageRgba8(
        RgbaImage::from_raw(pix.width(), pix.height(), pix.take()).context("그림 변환 오류")?,
    ))
}
