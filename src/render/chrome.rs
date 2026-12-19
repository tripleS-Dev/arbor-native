//! Native A4 masters built from vector text, rules and bundled background art.
mod anchor2;
mod just2;
use super::{
    layout::{PH, PW, Sheet, X, Y},
    question::FIT,
    world::{Files, font, text},
};
use crate::{
    media,
    model::{Preset, Project},
    templates,
};
use anyhow::{Context, Result, ensure};
use std::{
    collections::HashMap,
    fmt::Write,
    sync::{LazyLock, Mutex},
};

// The same logo is often present on 50+ sheets. Cache decoded alpha variants,
// retaining only the compressed image data and no user document contents.
type WatermarkCache = Mutex<HashMap<(String, u64), Bytes>>;
static WATERMARKS: LazyLock<WatermarkCache> = LazyLock::new(Mutex::default);
use typst::{
    foundations::Bytes,
    layout::{Abs, Frame, FrameItem, Point, Size},
    utils::Scalar,
};
use typst_layout::Page;

#[derive(Clone, Debug, PartialEq)]
pub struct FieldHit {
    pub field: String,
    pub rect: [f64; 4],
    pub align: &'static str,
    pub bold: bool,
    pub color: String,
    pub displayed: String,
    face: &'static str,
}

/// A transparent crop on the same pixel grid as the sheet. Advances are in
/// page points, so the editor can position its caret without shaping twice.
pub struct LabelPreview {
    pub pixels: image::RgbaImage,
    pub advances: Vec<f32>,
    pub offset: [f32; 2],
}

fn advances(frame: &Frame, scale: f64, out: &mut Vec<f32>) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Group(group) => advances(&group.frame, scale * group.transform.sx.get(), out),
            FrameItem::Text(run) => {
                for glyph in &run.glyphs {
                    let count = run.text[glyph.range()].chars().count().max(1);
                    let width = glyph.x_advance.at(run.size).to_pt() * scale;
                    out.extend(std::iter::repeat_n((width / count as f64) as f32, count));
                }
            }
            _ => {}
        }
    }
}

impl FieldHit {
    pub fn preview(&self, value: &str, page_pixels: u32) -> Result<LabelPreview> {
        let [x, y, w, h] = self.rect;
        let (x, y, w, h) = (x * PW, y * PH, w * PW, h * PH);
        let mut paper = Paper::new();
        paper.src.push_str("#set page(fill: none)\n");
        paper.face = self.face;
        paper.label(value, x, y, w, h, self.align, self.bold, &self.color, "");
        let doc = paper.files.compile(paper.src)?;
        let mut page = doc.pages()[0].clone();
        let mut widths = vec![];
        advances(&page.frame, 1., &mut widths);
        let scale = page_pixels.clamp(48, 4200) as f64 / PW;
        let left = (x * scale).floor() - 2.;
        let top = (y * scale).floor() - 2.;
        let pt = |pixels: f64| Abs::pt(pixels / scale);
        page.frame.translate(Point::new(pt(-left), pt(-top)));
        *page.frame.size_mut() = Size::new(pt((w * scale).ceil() + 5.), pt((h * scale).ceil() + 5.));
        let pix = typst_render::render(
            &page,
            &typst_render::RenderOptions { pixel_per_pt: Scalar::new(scale), ..Default::default() },
        );
        Ok(LabelPreview {
            pixels: image::RgbaImage::from_raw(pix.width(), pix.height(), pix.take())
                .context("label raster")?,
            advances: widths,
            offset: [(left - x * scale) as f32, (top - y * scale) as f32],
        })
    }
}
pub struct Chrome {
    pub page: Page,
    pub fields: Vec<FieldHit>,
}
struct Paper {
    src: String,
    files: Files,
    fields: Vec<FieldHit>,
    face: &'static str,
    ink: String,
}
impl Paper {
    fn new() -> Self {
        Self {
            src: format!(
                "#set page(width: 210mm,height: 297mm,margin: 0pt)\n#set text(lang: \"ko\",top-edge: 0.82em, bottom-edge: -0.18em)\n{FIT}\n"
            ),
            files: Files::default(),
            fields: vec![],
            face: "ui",
            ink: "#172F29".into(),
        }
    }
    fn place(&mut self, x: f64, y: f64, body: &str) {
        let _ = writeln!(self.src, "#place(top + left,dx: {x:.4}pt,dy: {y:.4}pt)[{body}]");
    }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: &str) {
        self.place(
            x,
            y,
            &format!("#rect(width: {w:.4}pt,height: {h:.4}pt,fill: rgb({}),stroke:none)", text(color)),
        );
    }
    fn field(&mut self, key: &str, x: f64, y: f64, w: f64, h: f64) {
        if !key.is_empty() {
            self.fields.push(FieldHit {
                field: key.to_owned(),
                rect: [x / PW, y / PH, w / PW, h / PH],
                align: "left",
                bold: false,
                color: self.ink.clone(),
                face: self.face,
                displayed: String::new(),
            });
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn label(
        &mut self,
        value: &str,
        x: f64,
        y: f64,
        w: f64,
        size: f64,
        align: &'static str,
        bold: bool,
        color: &str,
        key: &str,
    ) {
        if !key.is_empty() {
            self.field(key, x, y, w, size);
            let hit = self.fields.last_mut().unwrap();
            hit.displayed = value.to_owned();
            hit.align = align;
            hit.bold = bold;
            if !color.is_empty() {
                hit.color = color.to_owned();
            }
        }
        if value.trim().is_empty() {
            return;
        }
        let color = if color.is_empty() { &self.ink } else { color };
        let style = if self.face == "ui-heavy" {
            format!("font: {},weight: 800,tracking: -0.045em", text(font(self.face)))
        } else {
            format!(
                "font: ({},{}),weight: {}",
                text(font(if self.face == "axis-heading" { "dotum" } else { self.face })),
                text(font("sans")),
                if bold { 700 } else { 400 }
            )
        };
        let style = if self.face == "axis-heading" {
            format!("{style},overhang: false,top-edge: 0.808em")
        } else {
            style
        };
        let body = format!(
            "#box(width: {w:.4}pt)[#align({align})[#fitted({w:.4}pt)[#text({style},size: {size:.4}pt,fill: rgb({}),{})]]]",
            text(color),
            text(value)
        );
        self.place(x, y, &body);
    }
    fn center(&mut self, value: &str, cx: f64, cy: f64, max: f64, size: f64, key: &str) {
        self.label(value, cx - max / 2., cy - size / 2., max, size, "center", true, "", key);
    }
    fn image(&mut self, path: &str, area: [f64; 4], opacity: f64) -> Result<()> {
        let data = templates::asset(path).with_context(|| format!("양식 그림이 없습니다. {path}"))?;
        let bytes = if opacity < 0.999 {
            let key = (path.to_owned(), opacity.to_bits());
            let cached = WATERMARKS.lock().ok().and_then(|m| m.get(&key).cloned());
            if let Some(bytes) = cached {
                bytes
            } else {
                let mut rgba = media::image(data)?.into_rgba8();
                for pix in rgba.pixels_mut() {
                    pix.0[3] = (f64::from(pix.0[3]) * opacity.clamp(0., 1.)).round() as u8;
                }
                let bytes = Bytes::new(media::png(&image::DynamicImage::ImageRgba8(rgba))?);
                if let Ok(mut cache) = WATERMARKS.lock() {
                    if cache.len() >= 12 {
                        cache.clear();
                    }
                    cache.insert(key, bytes.clone());
                }
                bytes
            }
        } else {
            Bytes::new(data)
        };
        let file = self.files.add("png", bytes);
        let [x, y, w, h] = area;
        self.place(x, y, &format!("#image({file},width:{w:.4}pt,height:{h:.4}pt,fit:\"stretch\")"));
        Ok(())
    }
    fn title_px(&self, p: &Project, width: f64) -> f64 {
        let units = p.title().chars().map(|ch| if ch.is_ascii() { 0.64 } else { 1. }).sum::<f64>().max(1.);
        (width / X / units).floor().clamp(28., 102.)
    }
    fn worksheet(&mut self, p: &Project, d: &Preset, number: usize, total: usize) {
        let m = (d.margin as f64 * 2480. / 210.).round() * X;
        let w = PW - m * 2.;
        let accent = &d.accent;
        let band = d.header == "band";
        let frame = d.header == "frame";
        let plain = d.header == "plain";
        let edge = if band {
            60. * X
        } else if frame {
            59. * X
        } else {
            0.
        };
        let x = m + edge;
        let right = PW - x;
        let inner = right - x;
        let fg = if band { "#FFFFFF" } else { "#192522" };
        let subtle = if band { "#FFFFFF" } else { "#59645F" };
        if band {
            self.place(
                m,
                157. * Y,
                &format!(
                    "#rect(width:{w:.3}pt,height:{:.3}pt,radius:{:.3}pt,stroke:none,fill:rgb({}))",
                    313. * Y,
                    8. * Y,
                    text(accent)
                ),
            );
            self.field("accent", m, 157. * Y, w, 313. * Y);
        } else if frame {
            self.place(
                m,
                157. * Y,
                &format!(
                    "#rect(width:{w:.3}pt,height:{:.3}pt,stroke: 1.2pt + rgb({}))",
                    313. * Y,
                    text(accent)
                ),
            );
            self.field("accent", m, 445. * Y, w, 45. * Y);
        } else {
            let a = if plain { 3. } else { 7. };
            self.rect(m, (470. - a) * Y, w, a * Y, if plain { "#A8A8AD" } else { accent });
            self.field("accent", m, 445. * Y, w, 45. * Y);
        }
        let subject_width = if p.settings.subject.is_empty() {
            0.
        } else {
            (p.settings
                .subject
                .chars()
                .map(|c| {
                    if matches!(c, 'Ⅰ' | 'I' | 'i' | 'l' | ' ') {
                        10.5
                    } else if c.is_ascii() {
                        23.
                    } else {
                        38.
                    }
                })
                .sum::<f64>()
                + if plain { 30. } else { 62. })
            .min(inner * 0.44 / X)
                * X
        };
        let course_y = if band || frame { 207. * Y } else { 171. * Y };
        if subject_width > 0. {
            if !plain {
                let bg =
                    if band { "white".to_owned() } else { format!("rgb({}).lighten(91%)", text(accent)) };
                self.place(
                    x,
                    course_y,
                    &format!(
                        "#rect(width:{subject_width:.3}pt,height:19.35pt,radius:3.36pt,fill:{bg},stroke:none)"
                    ),
                );
            }
            self.label(
                &p.settings.subject,
                x,
                course_y + 19. * Y,
                subject_width,
                43. * Y,
                if plain { "left" } else { "center" },
                true,
                accent,
                "subject",
            );
        }
        let left = x + if subject_width > 0. { subject_width + 35. * X } else { 0. };
        let reserve = if d.names { (694. + 38.) * X } else { 0. };
        let names_above = plain || (d.names && self.title_px(p, inner - reserve) < 65.);
        self.label(
            &p.settings.subtitle,
            left,
            course_y + 19.5 * Y,
            right - left - if names_above { reserve } else { 0. },
            42. * Y,
            "left",
            false,
            subtle,
            "subtitle",
        );
        let y = if band || frame { 316. } else { 288. };
        let width = inner - if names_above { 0. } else { reserve };
        let size = self.title_px(p, width) * Y;
        let align = if plain { "center" } else { "left" };
        self.face = "ui-heavy";
        self.label(p.title(), x, y * Y, width, size, align, true, fg, "title");
        self.face = "ui";
        if d.names {
            let fg = if band { "#FFFFFF" } else { "#3E4B47" };
            let stroke = if band { "#FFFFFF" } else { "#7F8D8A" };
            let baseline = if names_above { course_y / Y + 60. } else { y + 87. };
            for (caption, start, width) in [("학번", 590., 180.), ("이름", 254., 254.)] {
                self.label(
                    caption,
                    right - (start + 102.) * X,
                    (baseline - 38.) * Y,
                    89. * X,
                    42. * Y,
                    "left",
                    false,
                    fg,
                    "",
                );
                self.rect(right - start * X, baseline * Y, width * X, 2.3 * Y, stroke);
            }
        }
        if d.divider && d.columns == 2 {
            self.rect(PW / 2. - X, 565. * Y, 2.5 * X, 2687. * Y, "#D6DDDB");
        }
        self.rect(m, PH - 230. * Y, w, 2.5 * Y, "#D6DDDB");
        let footer = if p.settings.footer.trim().is_empty() { p.title() } else { &p.settings.footer };
        self.label(footer, m, PH - 193. * Y, w - 68., 36. * Y, "left", false, "#76807B", "footer");
        self.label(
            &format!("{number:02}  /  {total:02}"),
            m + w - 66.,
            PH - 193. * Y,
            66.,
            37. * Y,
            "right",
            true,
            accent,
            "",
        );
    }
    fn node(&mut self, p: &Project, s: &Sheet, n: usize, total: usize) {
        self.ink = "#080A09".into();
        let subject = if s.section.is_empty() {
            p.field("subject").to_owned()
        } else {
            format!("{} ({})", p.field("subject"), s.section)
        };
        if s.kind == "cover" {
            self.face = "dotum";
            self.center(p.title(), 1240. * X, 184. * Y, 1960. * X, 78. * Y, "title");
            self.face = "serif";
            self.center(&subject, 1240. * X, 352. * Y, 1440. * X, 140. * Y, "subject");
            self.center(p.field("period"), 283. * X, 350. * Y, 320. * X, 64. * Y, "period");
            self.face = "dotum";
            self.center(p.field("form"), 2215. * X, 392. * Y, 400. * X, 90. * Y, "form");
            let q = s.pattern.and_then(|v| v["question_type"].as_str());
            self.center(
                q.unwrap_or_else(|| p.field("question_type")),
                313. * X,
                577. * Y,
                355. * X,
                52. * Y,
                if q.is_none() { "question_type" } else { "" },
            );
            self.face = "serif";
            self.center(&n.to_string(), 2314. * X, 187. * Y, 215. * X, 120. * Y, "");
        } else {
            self.face = "serif";
            self.center(&subject, 1240. * X, 190. * Y, 1380. * X, 100. * Y, "subject");
            self.face = "dotum";
            self.center(p.field("form"), 2248. * X, 178. * Y, 354. * X, 64. * Y, "form");
            self.face = "serif";
            self.center(&n.to_string(), 167. * X, 194. * Y, 220. * X, 120. * Y, "");
        }
        if let Some(labels) = s.pattern.and_then(|v| v["labels"].as_array()) {
            for l in labels {
                let f = |k: &str| l[k].as_f64().unwrap_or(0.);
                let (x, y, w, h) = (f("x") * X, f("y") * Y, f("width") * X, f("height") * Y);
                self.place(x, y, &format!("#rect(width:{w}pt,height:{h}pt,stroke:0.8pt,fill:white)"));
                self.face = "dotum";
                self.center(l["text"].as_str().unwrap_or(""), x + w / 2., y + h / 2., w - 4., 52. * Y, "");
            }
        }
        self.face = "serif";
        self.center(&n.to_string(), 286., 815.2, 17., 10.5, "");
        self.center(&total.to_string(), 309., 820.3, 17., 10.5, "");
    }
    fn axis(&mut self, p: &Project, s: &Sheet, n: usize) {
        self.ink = "#111111".into();
        // AxisChrome.jsx uses the top of each line on a 595 × 841 master.
        let mut heading = |value: &str, x, y, width, size, align, key: &'static str| {
            let label = key.is_empty();
            self.face = if label { "serif" } else { "axis-heading" };
            self.label(
                value,
                x * PW / 595.,
                y * PH / 841.,
                width * PW / 595.,
                size * PH / 841.,
                align,
                !label,
                "",
                key,
            );
        };
        let code = format!("- {} -", p.field("code"));
        if s.kind == "cover" {
            heading(p.title(), 80., 34.68, 435., 16.32, "center", "title");
            heading(p.field("series"), 60., 56.36, 475., 26.16, "center", "series");
            heading(&code, 110., 89.88, 375., 16.32, "center", "code");
            heading("성명", 158.68, 119.67, 26.62, 9., "center", "");
            heading("과목코드", 253.54, 119.67, 49.78, 9., "center", "");
            let label = if s.section.is_empty() { "선택형 문항" } else { &s.section };
            heading(label, 104.34, 169.5, 129.65, 10.5, "center", "");
        } else {
            heading(p.field("series"), 43.92, 34.73, 158., 12.24, "left", "series");
            let (_, exam) = templates::axis_title_parts(p.title());
            heading(exam, 212., 33.66, 164., 14.76, "center", "exam_type");
            heading(&code, 389., 34.73, 164.2, 12.24, "right", "code");
            if !s.section.is_empty() {
                heading(&s.section, 104.34, 69., 129.65, 10.5, "center", "");
            }
        }
        self.face = "axis-heading";
        self.label(
            &n.to_string(),
            289.3 * PW / 595.,
            797.6 * PH / 841.,
            15.9 * PW / 595.,
            7.32 * PH / 841.,
            "center",
            true,
            "",
            "",
        );
    }
    fn anchor(&mut self, p: &Project, s: &Sheet) {
        self.face = "dotum";
        self.ink = "#1F3B2E".into();
        if s.kind.starts_with("divider") {
            let ink = s.pattern.and_then(|v| v["color"].as_str()).unwrap_or("#254258");
            self.label(p.title(), 81., 411., 433., 20., "left", true, ink, "title");
            return;
        }
        self.face = "sans";
        self.label(
            &format!("VOL. {:0>2}", p.field("chapter_number")),
            32.,
            70.5,
            370.,
            12.2,
            "left",
            false,
            "#4E5C4D",
            "chapter_number",
        );
        self.face = "dotum";
        self.label(p.title(), 32., 96.5, 382., 23., "left", true, "", "title");
        self.center(p.field("subject"), 496.8, 96., 111., 18.5, "subject");
        for slot in &s.slots {
            self.label(&format!("{:02}", slot.number), slot.x * X, 163., 85., 19., "left", true, "", "");
        }
        self.label(&format!("{:02}", s.body), 540., 801., 26., 12.1, "right", true, "", "");
    }
    fn press(&mut self, p: &Project, s: &Sheet, n: usize, total: usize) {
        self.face = "malgun";
        self.ink = "#214E43".into();
        let (subject, series, season) = (p.field("subject"), p.field("series"), p.field("season"));
        let chapter = format!("{:0>2}", p.field("chapter_number"));
        let muted = "#72867C";
        if s.kind.starts_with("divider") {
            self.label(
                &format!("{series} / {subject} / {season}"),
                45.,
                791.,
                420.,
                8.,
                "left",
                false,
                muted,
                "series",
            );
            self.label(&format!("{n:02}"), 522., 814., 40., 7.5, "left", false, muted, "");
            let sections: Vec<_> =
                p.field("sections").lines().map(str::trim).filter(|l| !l.is_empty()).collect();
            if s.kind == "divider1" {
                self.label(
                    &format!("{series} / {season}"),
                    46.,
                    126.,
                    325.,
                    11.,
                    "left",
                    true,
                    "#28745F",
                    "series",
                );
                self.label(&chapter, 36., 299., 395., 221., "left", true, "", "chapter_number");
                self.label(
                    &format!("CHAPTER {chapter}"),
                    46.,
                    541.,
                    280.,
                    10.,
                    "left",
                    true,
                    "#28745F",
                    "chapter_number",
                );
                self.label(p.title(), 46., 576., 314., 27., "left", true, "#19372F", "title");
                self.label(
                    &format!("{:02} SECTIONS", sections.len()),
                    47.,
                    656.,
                    305.,
                    9.,
                    "left",
                    true,
                    muted,
                    "sections",
                );
            } else {
                self.label(
                    &format!("CHAPTER {chapter}"),
                    46.,
                    137.,
                    280.,
                    11.,
                    "left",
                    true,
                    "#28745F",
                    "chapter_number",
                );
                self.label(p.title(), 46., 178., 494., 30., "left", true, "#19372F", "title");
                for (i, section) in sections.iter().enumerate() {
                    let y = 324. + i as f64 * 78.;
                    self.label(
                        &format!("{:02}", i + 1),
                        48.,
                        y,
                        44.,
                        20.,
                        "left",
                        true,
                        "#28745F",
                        "sections",
                    );
                    self.label(section, 102., y, 436., 17., "left", true, "#19372F", "sections");
                    if i >= 3 {
                        self.rect(46., y + 40., 503., 0.7, "#DDE8E3");
                    }
                }
            }
            return;
        }
        let count = (total - 2).max(1);
        self.rect(0., 0., PW, 13., "#214E43");
        self.label("ARBOR", 34., 32., 75., 14., "left", true, "", "");
        self.label(
            &format!("{subject} / {series} {season}"),
            110.,
            36.,
            410.,
            8.1,
            "left",
            true,
            muted,
            "subject",
        );
        self.label(p.title(), 34., 57., 421., 15.5, "left", true, "#19372F", "title");
        self.label(&format!("UNIT {chapter}"), 473., 67., 84., 9., "left", true, "", "chapter_number");
        self.rect(34., 93., 527., 0.7, "#DDE8E3");
        self.rect(34., 93., 527. * s.body as f64 / count as f64, 2.6, "#6BC9AA");
        self.rect(297.3, 123., 0.8, 666., "#DBE6E1");
        self.rect(34., 801., 527., 0.7, "#DDE8E3");
        self.label(&format!("ARBOR / {series} / {season}"), 34., 815., 410., 8.5, "left", true, "", "season");
        self.label(&format!("{:02} / {count:02}", s.body), 465., 815., 89., 8.7, "left", true, muted, "");
        for slot in &s.slots {
            let x = if slot.col == 0 { 34. } else { 312. };
            let show = p.field("show_original_variant") == "true";
            let [l, _, r, _] = p.regions[slot.index].xyxy;
            let original = l + r < 2480.;
            let color = if original || !show { "#25745A" } else { "#D87560" };
            self.label(&format!("{:02}", slot.number), x + 1., 132., 120., 26., "left", true, color, "");
            self.rect(x, 167., 249., 0.7, "#DDE8E3");
            if show {
                self.rect(x + 183., 130., 65., 23., if original { "#E5F3EC" } else { "#FFF0E9" });
                self.label(
                    if original { "원본" } else { "변형" },
                    x + 183.,
                    137.,
                    65.,
                    9.1,
                    "center",
                    true,
                    color,
                    "show_original_variant",
                );
            }
        }
    }
}
pub fn compose(p: &Project, s: &Sheet, number: usize, total: usize, note_y: Option<u16>) -> Result<Chrome> {
    let mut page = Paper::new();
    if let Some(d) = &p.settings.preset {
        if p.options.watermark == Some(true) {
            page.image("node_bridge/assets/watermark.png", [272. * X, 1456. * Y, 2038. * X, 623. * Y], 0.17)?;
        }
        page.worksheet(p, d, number, total);
    } else if s.kind == "overflow" {
        page.center("양식 문항 수 초과", PW / 2., 46., 400., 16., "");
    } else if let Some(t) = p.native() {
        let id = t["asset_template"].as_str().unwrap_or_else(|| t["id"].as_str().unwrap_or("node_bridge"));
        let name = format!("{id}/assets/{}.png", s.kind);
        if templates::asset(&name).is_some() {
            page.image(&name, [0., 0., PW, PH], 1.)?;
        }
        if t["chrome"] == "anchor2" {
            page.anchor2_background(s, note_y);
        }
        let wm = &t["watermark"];
        if !s.kind.starts_with("divider")
            && !wm.is_null()
            && p.options.watermark.unwrap_or(wm["default_enabled"] == true)
        {
            let val = |k: &str| wm[k].as_f64().unwrap_or(0.);
            let alpha = if t["chrome"] == "arbor_press" {
                1. - p.field("watermark_transparency").parse::<f64>().unwrap_or(20.) / 100.
            } else {
                val("opacity")
            };
            if alpha > 0. {
                page.image(
                    wm["asset"].as_str().context("워터마크 누락")?,
                    [val("x") * X, val("y") * Y, val("width") * X, val("height") * Y],
                    alpha,
                )?;
            }
        }
        match t["chrome"].as_str() {
            Some("justn") => {
                let n = s.slots.first().map_or(1, |q| q.number);
                let x = 70. + n.to_string().len() as f64 * 23.;
                page.face = "dotum";
                page.label(&n.to_string(), 245. * X, 50.5, x - 60., 36., "left", true, "#101010", "");
                page.rect(x, 321. * Y, 2295. * X - x, 11. * Y, p.field("bar_color"));
                page.field("bar_color", x, 321. * Y - 4., 2295. * X - x, 12.);
            }
            Some("prop_axis") => page.axis(p, s, number),
            Some("arbor_press") => page.press(p, s, number, total),
            Some("anchor") => page.anchor(p, s),
            Some("anchor2") => page.anchor2(p, s, note_y),
            Some("just2") => page.just2(p, s, note_y),
            _ => page.node(p, s, number, total),
        }
    }
    let doc = page.files.compile(page.src)?;
    ensure!(doc.pages().len() == 1, "머리말이 용지 범위를 벗어났습니다.");
    let mut finished = doc.pages()[0].clone();
    finished.number = number as u64;
    Ok(Chrome { page: finished, fields: page.fields })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_worksheet_titles_use_the_full_header() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut project = crate::library::Library::open(temp.path())?.startup()?.project;
        project.fields.insert("title".into(), "가".repeat(32));
        for preset in templates::builtin().iter().take(2) {
            let mut paper = Paper::new();
            paper.worksheet(&project, preset, 1, 1);
            let title = paper.fields.iter().find(|hit| hit.field == "title").unwrap();
            assert!(title.rect[2] > 0.80);
            assert!(title.rect[3] * 3508. > 60.);
        }
        Ok(())
    }

    #[test]
    fn draft_uses_print_tracking_and_fit() -> Result<()> {
        for (face, width) in [("ui-heavy", 300.), ("dotum", 75.), ("ui", 180.)] {
            let mut paper = Paper::new();
            paper.face = face;
            let value = "지수와 로그 단원평가";
            paper.label(value, 41.35, 66.5, width, 22., "center", true, "", "title");
            let preview = paper.fields[0].preview(value, 1152)?;
            assert_eq!(preview.advances.len(), value.chars().count(), "{face} {:?}", preview.advances);
            let used = preview.advances.iter().sum::<f32>();
            assert!(used > 50. && used <= width as f32 + 0.1, "{face}: {used}");
            assert!(preview.pixels.pixels().any(|p| p[3] > 150));
            assert_eq!(preview.pixels.get_pixel(0, 0)[3], 0);
            let empty = paper.fields[0].preview("", 1152)?;
            assert!(empty.pixels.pixels().all(|p| p[3] == 0));
        }
        Ok(())
    }

    #[test]
    fn repeated_labels_keep_their_own_text_geometry() {
        let mut paper = Paper::new();
        paper.label("01", 36., 299., 395., 221., "left", true, "", "chapter_number");
        paper.label("CHAPTER 01", 46., 541., 280., 10., "left", true, "#28745F", "chapter_number");
        paper.center("Title", PW / 2., 43., 435., 16.32, "title");
        let hits = &paper.fields;
        assert_eq!(hits[0].field, hits[1].field);
        assert_eq!(hits[0].rect, [36. / PW, 299. / PH, 395. / PW, 221. / PH]);
        assert_eq!(hits[1].rect, [46. / PW, 541. / PH, 280. / PW, 10. / PH]);
        assert_eq!(hits[1].color, "#28745F");
        assert_eq!(hits[2].align, "center");
        assert!(hits[2].bold);
        assert!((hits[2].rect[0] + hits[2].rect[2] / 2. - 0.5).abs() < 1e-9);
    }
}
