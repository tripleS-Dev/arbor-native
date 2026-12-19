//! An archive may select a known layout, but never provide executable layout instructions.
use crate::model::{Fields, Preset, Project, Style, color_ok, single_line};
use anyhow::{Context, Result, ensure};
use include_dir::{Dir, include_dir};
use serde_json::Value;
use std::sync::{Arc, LazyLock};

static ASSETS: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/assets/templates");
pub const IDS: [&str; 10] = [
    "node_bridge_test",
    "node_bridge",
    "survival_factum",
    "survival_just_core_final",
    "prop_axis",
    "workbook_justn",
    "arbor_press",
    "anchor",
    "anchor2",
    "just2",
];
static CURRENT: LazyLock<Vec<Value>> = LazyLock::new(|| {
    IDS.iter()
        .map(|id| serde_json::from_slice(asset(&format!("{id}/template.json")).unwrap()).unwrap())
        .collect()
});
static LEGACY: LazyLock<Vec<Value>> = LazyLock::new(|| {
    IDS.iter()
        .filter_map(|id| ASSETS.get_dir(format!("{id}/versions")))
        .flat_map(|d| d.files())
        .map(|file| serde_json::from_slice(file.contents()).unwrap())
        .collect()
});

pub fn asset(key: &str) -> Option<&'static [u8]> {
    ASSETS.get_file(key).map(|f| f.contents())
}
pub fn current() -> &'static [Value] {
    &CURRENT
}
pub fn find(id: &str) -> Option<&'static Value> {
    CURRENT.iter().find(|t| t["id"] == id)
}
pub fn trusted(archive: &Value) -> Result<&'static Value> {
    let id = archive["id"].as_str().context("양식 ID가 없습니다.")?;
    let t = find(id).with_context(|| format!("알 수 없는 ARBOR 양식입니다. {id}"))?;
    ensure!(
        archive == t || LEGACY.contains(archive),
        "지원하지 않는 {id} 양식 버전입니다. 원본 양식 정의를 확인하세요."
    );
    Ok(t)
}
pub fn builtin() -> [Preset; 3] {
    [
        Preset::default(),
        Preset {
            id: "modern".into(),
            name: "모던".into(),
            header: "band".into(),
            accent: "#315A99".into(),
            ..Preset::default()
        },
        Preset {
            id: "minimal".into(),
            name: "미니멀".into(),
            header: "plain".into(),
            accent: "#413D49".into(),
            columns: 1,
            rows: 3,
            divider: false,
            ..Preset::default()
        },
    ]
}
pub(crate) fn question_size(t: &Value) -> f64 {
    let px = t["typography"]["question_font_px"].as_f64().unwrap_or(39.77);
    crate::model::font_size_pt(px * 0.24)
}
pub fn style(t: &Value) -> Style {
    Style {
        size: question_size(t),
        line: if t["chrome"] == "anchor" { 1.58 } else { 1.8 },
        color: if matches!(t["id"].as_str(), Some("anchor2" | "just2")) { "#151B24" } else { "#111111" }
            .into(),
        ..Style::default()
    }
}
pub fn count(t: &Value) -> Option<usize> {
    if !t["pagination"].is_null() {
        return None;
    }
    Some(t["pages"].as_array()?.iter().filter_map(|p| p["slots"].as_array()).map(Vec::len).sum())
}
pub fn check_count(t: &Value, n: usize) -> Result<()> {
    if let Some(expected) = count(t) {
        ensure!(
            expected == n,
            "{} 양식은 {expected}문항 전용입니다. 현재 {n}문항입니다.",
            t["name"].as_str().unwrap_or("")
        );
    } else {
        ensure!(n > 0, "이 양식에는 문항이 하나 이상 필요합니다.");
    }
    Ok(())
}
pub fn defaults(t: &Value) -> Fields {
    t["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["key"].as_str().unwrap().to_owned(), f["default"].as_str().unwrap_or("").to_owned()))
        .collect()
}
/// AXIS archives keep the year and exam in a single portable title.
pub fn axis_title_parts(title: &str) -> (&str, &str) {
    let title = title.trim();
    if let Some((year, exam)) = title.split_once("학년도") {
        let year = year.trim();
        if year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()) {
            return (year, exam.trim());
        }
    }
    ("", title)
}

pub fn just_two_up(p: &Project) -> bool {
    p.template_id() == "just2" && p.field("per_page").trim() == "2문항"
}

pub fn check_fields(t: &Value, values: &Fields) -> Result<()> {
    for f in t["fields"].as_array().unwrap() {
        let key = f["key"].as_str().unwrap();
        let s =
            values.get(key).map(String::as_str).unwrap_or_else(|| f["default"].as_str().unwrap_or("")).trim();
        let max = f["max_length"].as_u64().unwrap_or(60) as usize;
        let name = f["label"].as_str().unwrap_or(key);
        ensure!(!s.is_empty() && s.chars().count() <= max, "{name} 항목은 1~{max}자로 입력하세요.");
        let ok = match f["type"].as_str().unwrap_or("") {
            "select" => f["options"].as_array().is_some_and(|items| items.iter().any(|v| v == s)),
            "checkbox" => matches!(s, "true" | "false"),
            "integer" | "range" => {
                s.bytes().all(|c| c.is_ascii_digit())
                    && s.parse::<i64>().is_ok_and(|n| {
                        n >= f["min"].as_i64().unwrap_or(0) && n <= f["max"].as_i64().unwrap_or(99)
                    })
            }
            "textarea" => {
                let lines: Vec<_> = s.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
                !lines.is_empty()
                    && lines.len() <= f["max_items"].as_u64().unwrap_or(6) as usize
                    && lines
                        .iter()
                        .all(|l| l.chars().count() <= f["item_max_length"].as_u64().unwrap_or(60) as usize)
            }
            "color" => color_ok(s),
            _ => single_line(s, max),
        };
        ensure!(ok, "{name} 항목의 형식을 확인하세요.");
    }
    Ok(())
}
pub fn apply(p: &mut Project, id: &str, preset: Option<Preset>) -> Result<()> {
    if let Some(d) = &preset {
        d.validate()?;
        ensure!(d.id == id, "요청한 양식이 아닙니다.");
    }
    let t =
        find(if preset.is_some() { "node_bridge_test" } else { id }).context("사용할 수 없는 양식입니다.")?;
    if preset.is_none() {
        check_count(t, p.regions.len())?;
    }
    let title = p.title().to_owned();
    let mut fields = defaults(t);
    if p.template.as_ref().is_some_and(|old| {
        old["id"] == t["id"] || (old["pagination"] == "anchor_stages" && t["pagination"] == "anchor_stages")
    }) {
        fields.extend(p.fields.clone());
    } else if (id == "just2" || (p.template_id() == "just2" && t["pagination"] == "anchor_stages"))
        && let Ok(n @ 1..=99) = p.field("chapter_number").parse::<u8>()
    {
        fields.insert("chapter_number".into(), format!("{n:02}"));
        if (1..=20).contains(&p.field("subject").trim().chars().count()) {
            fields.insert("subject".into(), p.field("subject").to_owned());
        }
    } else if t["pagination"] == "anchor_stages" {
        fields.insert(
            "subject".into(),
            if p.settings.subject.trim().is_empty() { "수학".into() } else { p.settings.subject.clone() },
        );
        fields.insert("chapter_number".into(), "01".into());
    }
    // Keep AXIS-specific inputs separate from other templates' fields (e.g. series).
    for key in ["code", "series", "essay_start"] {
        let saved = format!("prop_axis.{key}");
        let source = if p.template_id() == "prop_axis" { key } else { &saved };
        if let Some(value) = p.fields.get(source) {
            let dest = if id == "prop_axis" { key.to_owned() } else { saved };
            fields.insert(dest, value.clone());
        }
    }
    fields.insert("title".into(), title);
    check_fields(t, &fields)?;
    p.template = Some(Arc::new(t.clone()));
    p.fields = fields;
    p.settings.style = preset.as_ref().map(Preset::style).unwrap_or_else(|| style(t));
    p.settings.native_size = preset.is_none();
    p.settings.preset = preset;
    p.options.watermark = None;
    Ok(())
}

#[test]
fn all_builtin_question_fonts_default_to_serif() {
    for preset in builtin() {
        assert_eq!(preset.style().font, "serif", "{}", preset.id);
    }
    for template in current() {
        assert_eq!(style(template).font, "serif", "{}", template["id"]);
    }
}
