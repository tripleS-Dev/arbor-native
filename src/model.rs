//! Typed editable fields. Immutable OCR provenance stays in the original namespace.
use crate::{boxes::BoxStructure, templates, uid, valid_id};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
};

pub type Extra = Arc<Map<String, Value>>;
pub type Fields = BTreeMap<String, String>;
pub const MAX_QUESTIONS: usize = 2_000;
pub const SCHEMA_VERSION: u32 = 3;
pub const MAX_TEXT: usize = 100_000;

/// Imported point sizes and typed edits share the same precision. Keep invalid
/// values out of range so truncation cannot turn them into valid input.
pub fn font_size_pt(size: f64) -> f64 {
    if (7.0..=36.).contains(&size) { (size * 10.).floor() / 10. } else { size }
}

fn read_size<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    f64::deserialize(d).map(font_size_pt)
}

pub(crate) fn normalize_style(style: &mut Map<String, Value>) {
    if let Some(size) = style.get("size").and_then(Value::as_f64)
        && font_size_pt(size) != size
    {
        style.insert("size".into(), json!(font_size_pt(size)));
    }
}

fn read_style<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Map<String, Value>, D::Error> {
    let mut style = Map::deserialize(d)?;
    normalize_style(&mut style);
    Ok(style)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Style {
    pub font: String,
    #[serde(deserialize_with = "read_size")]
    pub size: f64,
    pub line: f64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub align: String,
    pub color: String,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            font: "serif".into(),
            size: 11.,
            line: 1.7,
            bold: false,
            italic: false,
            underline: false,
            align: "left".into(),
            color: "#20262B".into(),
        }
    }
}
pub fn color_ok(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|c| c.is_ascii_hexdigit())
}
pub fn single_line(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}
impl Style {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            matches!(self.font.as_str(), "serif" | "sans" | "dotum" | "malgun"),
            "지원하지 않는 글꼴입니다."
        );
        ensure!(
            (7.0..=36.).contains(&self.size) && (self.size * 10.).fract() == 0.,
            "글자 크기는 7~36pt 사이에서 0.1pt 단위로 정해 주세요."
        );
        ensure!((1.1..=2.5).contains(&self.line), "줄 간격은 1.1~2.5 사이로 지정하세요.");
        ensure!(
            matches!(self.align.as_str(), "left" | "center" | "right" | "justify") && color_ok(&self.color),
            "글자 정렬 또는 색상이 올바르지 않습니다."
        );
        Ok(())
    }
    pub fn with(&self, changes: &Map<String, Value>) -> Result<Self> {
        if changes.is_empty() {
            return Ok(self.clone());
        }
        let mut v = serde_json::to_value(self)?;
        v.as_object_mut().unwrap().extend(changes.clone());
        let style: Self = serde_json::from_value(v)?;
        style.validate()?;
        Ok(style)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub header: String,
    pub accent: String,
    pub columns: usize,
    pub rows: usize,
    pub margin: usize,
    pub names: bool,
    pub numbers: bool,
    pub divider: bool,
    pub font: String,
    #[serde(deserialize_with = "read_size")]
    pub size: f64,
}
impl Default for Preset {
    fn default() -> Self {
        Self {
            id: "classic".into(),
            name: "클래식".into(),
            header: "rule".into(),
            accent: "#126850".into(),
            columns: 2,
            rows: 2,
            margin: 15,
            names: true,
            numbers: true,
            divider: true,
            font: "serif".into(),
            size: 11.,
        }
    }
}
impl Preset {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            matches!(self.id.as_str(), "classic" | "minimal" | "modern")
                || self.id.strip_prefix("custom_").is_some_and(valid_id),
            "학습지 양식 ID가 올바르지 않습니다."
        );
        ensure!(single_line(&self.name, 32), "양식 이름은 1~32자로 입력하세요.");
        ensure!(
            (1..=2).contains(&self.columns)
                && (1..=5).contains(&self.rows)
                && (8..=30).contains(&self.margin),
            "단 수, 문항 수 또는 여백이 허용 범위를 벗어났습니다."
        );
        ensure!(
            matches!(self.header.as_str(), "rule" | "frame" | "band" | "plain") && color_ok(&self.accent),
            "머리말 모양 또는 색상을 확인해 주세요."
        );
        self.style().validate()
    }
    pub fn style(&self) -> Style {
        Style { font: self.font.clone(), size: self.size, ..Style::default() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub subject: String,
    pub subtitle: String,
    pub footer: String,
    pub preset: Option<Preset>,
    pub style: Style,
    pub native_size: bool,
    pub manual_order: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            subject: "수학".into(),
            subtitle: String::new(),
            footer: String::new(),
            preset: None,
            style: Style::default(),
            native_size: false,
            manual_order: false,
        }
    }
}
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct QuestionInfo {
    #[serde(deserialize_with = "read_style")]
    pub style: Map<String, Value>,
    pub reviewed: bool,
    pub note: String,
    pub score: Option<u8>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub id: String,
    pub page_id: String,
    pub xyxy: [f64; 4],
    #[serde(default)]
    pub text: String,
    #[serde(default, rename = "arbor_editor")]
    pub info: QuestionInfo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub box_structure: Option<BoxStructure>,
    #[serde(flatten)]
    pub extra: Extra,
}
impl Region {
    pub fn full_column(&self) -> bool {
        self.full_column_override().unwrap_or(false)
    }
    pub fn full_column_override(&self) -> Option<bool> {
        self.extra.get("arbor_full_column").and_then(Value::as_bool)
    }
    pub fn set_full_column(&mut self, enabled: bool) {
        self.set_full_column_override(enabled.then_some(true));
    }
    pub fn set_full_column_override(&mut self, value: Option<bool>) {
        let extra = Arc::make_mut(&mut self.extra);
        if let Some(enabled) = value {
            extra.insert("arbor_full_column".into(), Value::Bool(enabled));
        } else {
            extra.remove("arbor_full_column");
        }
    }
    pub fn has_source(&self) -> bool {
        self.extra.get("ocr").is_some_and(|v| v.is_object())
            || (self.extra.get("editor_created") != Some(&Value::Bool(true))
                && self.extra.get("origin").and_then(Value::as_str) != Some("editor"))
    }
    pub fn ocr(&self) -> &Value {
        self.extra.get("ocr").unwrap_or(&Value::Null)
    }
    pub fn figures(&self) -> &Value {
        self.extra.get("figure_assets").unwrap_or(&Value::Null)
    }
    pub fn set_text(&mut self, text: String) {
        if self.text == text {
            return;
        }
        if let Some(b) = &mut self.box_structure {
            b.rebase(&self.text, &text);
        }
        // A manual edit supersedes the OCR producer's one-time break pass.
        if self.ocr().get("math_breaks_pending").is_some()
            && let Some(ocr) = Arc::make_mut(&mut self.extra).get_mut("ocr").and_then(Value::as_object_mut)
        {
            ocr.remove("math_breaks_pending");
        }
        self.text = text;
        self.info.reviewed = false;
    }
    pub fn new(page_id: &str, index: usize, text: String) -> Self {
        let x = (150 + index / 2 % 2 * 1140) as f64;
        let y = (700 + index % 2 * 1250) as f64;
        Self {
            id: uid(),
            page_id: page_id.into(),
            xyxy: [x, y, x + 1000., y + 1050.],
            text,
            info: QuestionInfo::default(),
            box_structure: None,
            extra: Arc::new(
                json!({"origin":"manual","editor_created":true,"ocr":null,"ocr_stale":false})
                    .as_object()
                    .unwrap()
                    .clone(),
            ),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub id: String,
    pub image: String,
    pub thumbnail: String,
    pub width: u32,
    pub height: u32,
    #[serde(flatten)]
    pub extra: Extra,
}
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Options {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclude_subtitles: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_by_number: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watermark: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_sections: Option<Fields>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub format: String,
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub revision: u64,
    pub pages: Arc<Vec<Page>>,
    pub originals: Arc<Vec<Value>>,
    pub ocr_runs: Arc<Vec<Value>>,
    pub regions: Vec<Region>,
    pub deleted_regions: Arc<Vec<Region>>,
    pub template: Option<Arc<Value>>,
    pub fields: Fields,
    #[serde(default, rename = "arbor_editor")]
    pub settings: Settings,
    #[serde(default, rename = "output_options")]
    pub options: Options,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub job: Option<Value>,
    #[serde(default)]
    pub exports: Option<Value>,
    #[serde(flatten)]
    pub extra: Extra,
}
impl Project {
    pub fn read(mut v: Value) -> Result<(Self, Vec<Value>)> {
        let has_settings = v.get("arbor_editor").is_some();
        let events: Vec<Value> = serde_json::from_value(
            v.as_object_mut()
                .context("프로젝트가 객체가 아닙니다.")?
                .remove("events")
                .context("작업 이력이 누락되었습니다.")?,
        )?;
        ensure!(events.iter().all(Value::is_object), "작업 이력이 올바르지 않습니다.");
        let mut p: Self = serde_json::from_value(v).context("ARBOR 작업 정보가 올바르지 않습니다.")?;
        if let Some(t) = &p.template {
            let native = templates::trusted(t)?;
            // The first JUST edition only supported the two-column layout.
            if t["id"] == "just2" && t["version"] == 1 {
                p.fields.entry("per_page".to_owned()).or_insert_with(|| "2문항".into());
            }
            if !has_settings {
                p.settings.style = templates::style(native);
                p.settings.native_size = true;
            }
        } else if p.settings.preset.is_none() {
            p.settings.preset = Some(Preset::default());
        }
        p.validate()?;
        Ok((p, events))
    }
    pub fn title(&self) -> &str {
        self.fields.get("title").map(|s| s.trim()).filter(|s| !s.is_empty()).unwrap_or_else(|| {
            if self.name.trim().is_empty() { "제목 없는 문서" } else { self.name.trim() }
        })
    }
    pub fn set_title(&mut self, title: &str) {
        self.name = title.to_owned();
        self.fields.insert("title".into(), title.to_owned());
    }
    pub fn native(&self) -> Option<&'static Value> {
        if self.settings.preset.is_some() {
            return None;
        }
        self.template.as_ref().and_then(|t| templates::find(t["id"].as_str()?))
    }
    pub fn template_name(&self) -> &str {
        self.settings
            .preset
            .as_ref()
            .map(|d| d.name.as_str())
            .or_else(|| self.native()?.get("name")?.as_str())
            .unwrap_or("학습지")
    }
    pub fn template_id(&self) -> &str {
        self.settings
            .preset
            .as_ref()
            .map(|d| d.id.as_str())
            .or_else(|| self.native()?.get("id")?.as_str())
            .unwrap_or("classic")
    }
    pub fn field(&self, k: &str) -> &str {
        self.fields
            .get(k)
            .map(String::as_str)
            .or_else(|| {
                self.native()?["fields"].as_array()?.iter().find(|f| f["key"] == k)?["default"].as_str()
            })
            .unwrap_or("")
    }
    pub fn question(&self, id: &str) -> Result<usize> {
        self.regions.iter().position(|r| r.id == id).context("해당 문항을 찾을 수 없습니다.")
    }
    pub fn validate_sections(&self) -> Result<()> {
        if let Some(s) = &self.options.anchor_sections {
            ensure!(
                s.keys().all(|k| matches!(k.as_str(), "green" | "red")),
                "간지 종류가 올바르지 않습니다."
            );
            let index = |key: &str| s.get(key).map(|id| self.question(id)).transpose();
            let (green, red) = (index("green")?, index("red")?);
            ensure!(
                green != Some(0) && red.is_none_or(|r| green.is_some_and(|g| g < r)),
                "간지는 BLUE, GREEN, RED 순서로 시작 문항을 선택하세요."
            );
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.format == "ARBOR"
                && matches!(self.schema_version, 1..=SCHEMA_VERSION)
                && valid_id(&self.id)
                && self.revision < 1 << 50,
            "지원하지 않는 ARBOR 작업 버전 또는 문서 ID입니다."
        );
        ensure!(
            (1..=300).contains(&self.pages.len())
                && self.originals.len() <= 100
                && self.regions.len() <= MAX_QUESTIONS,
            "원본, 페이지 또는 문항 수가 허용 한도를 벗어났습니다."
        );
        let mut pages = HashSet::new();
        for page in self.pages.iter() {
            ensure!(
                valid_id(&page.id) && pages.insert(&page.id) && (page.width, page.height) == (2480, 3508),
                "원본 페이지 정보가 올바르지 않습니다."
            );
        }
        let m = &self.settings;
        ensure!(
            m.subject.chars().count() <= 32
                && m.subtitle.chars().count() <= 50
                && m.footer.chars().count() <= 60,
            "과목은 32자, 부제는 50자, 꼬리말은 60자까지 입력하세요."
        );
        if let Some(p) = &m.preset {
            p.validate()?;
        }
        m.style.validate()?;
        let mut seen = HashSet::new();
        for (n, r) in self.regions.iter().chain(self.deleted_regions.iter()).enumerate() {
            let [x, y, right, bottom] = r.xyxy;
            ensure!(
                valid_id(&r.id) && seen.insert(&r.id) && pages.contains(&r.page_id),
                "{}번 문항 ID 또는 페이지 참조 오류",
                n + 1
            );
            ensure!(
                0. <= x && x < right && right <= 2480. && 0. <= y && y < bottom && bottom <= 3508.,
                "{}번 문항 좌표 오류",
                n + 1
            );
            ensure!(
                r.text.chars().count() <= MAX_TEXT
                    && r.info.note.chars().count() <= 4000
                    && r.info.score.is_none_or(|s| s <= 100),
                "{}번 문항의 본문, 검수 메모 또는 배점을 확인하세요.",
                n + 1
            );
            let style = m.style.with(&r.info.style)?;
            if let Some(size) = r.info.style.get("size") {
                ensure!(size.as_f64() == Some(style.size), "문항 글자 크기는 0.1pt 단위로 저장하세요.");
            }
            if let Some(b) = &r.box_structure {
                b.validate(&r.text).with_context(|| format!("{}번 문항의 조건 박스", n + 1))?;
            }
        }
        self.validate_sections()?;
        if let Some(t) = &self.template {
            templates::check_fields(templates::trusted(t)?, &self.fields)?;
        }
        Ok(())
    }
    pub fn validate_output(&self) -> Result<()> {
        self.validate()?;
        ensure!(!self.regions.is_empty(), "먼저 문항을 추가하세요.");
        if let Some(t) = self.native() {
            templates::check_count(t, self.regions.len())?;
        }
        for (i, r) in self.regions.iter().enumerate() {
            ensure!(r.has_source() || !r.text.trim().is_empty(), "{}번 문항이 비어 있습니다.", i + 1);
        }
        Ok(())
    }
}
