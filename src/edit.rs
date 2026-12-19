//! Shared transactional edits for desktop, batch and MCP clients.
use crate::{
    boxes::BoxStructure,
    model::{Fields, MAX_QUESTIONS, MAX_TEXT, Options, Preset, Project, Region, single_line},
    templates, uid,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Edit {
    pub title: Option<String>,
    pub template_id: Option<String>,
    pub fields: Option<Fields>,
    pub style: Option<Map<String, Value>>,
    pub page: Option<Map<String, Value>>,
    pub design: Option<Map<String, Value>>,
    pub options: Option<Map<String, Value>>,
    pub questions: Vec<QuestionEdit>,
    pub structure: Option<Structure>,
}
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionEdit {
    pub id: String,
    pub text: Option<String>,
    pub style: Option<Map<String, Value>>,
    #[serde(default)]
    pub reset_style: bool,
    pub reviewed: Option<bool>,
    pub note: Option<String>,
    #[serde(default, deserialize_with = "nullable_score")]
    pub score: Option<Option<u8>>,
    pub boxes: Option<Vec<BoxEdit>>,
}
fn nullable_score<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<Option<u8>>, D::Error> {
    Option::<u8>::deserialize(d).map(Some)
}
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BoxEdit {
    pub id: Option<String>,
    pub start: Option<usize>,
    pub end: Option<usize>,
    pub dismiss: bool,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Structure {
    pub action: String,
    pub id: Option<String>,
    pub position: Option<usize>,
    #[serde(default)]
    pub text: String,
    #[serde(default = "one")]
    pub count: usize,
}
fn one() -> usize {
    1
}
impl Structure {
    pub fn new(action: &str, id: Option<String>, position: Option<usize>) -> Self {
        Self { action: action.to_owned(), id, position, text: String::new(), count: 1 }
    }
    pub fn execute(&self, p: &mut Project) -> Result<Option<usize>> {
        let n = p.regions.len();
        let pos = if self.action == "add" {
            0
        } else {
            p.question(self.id.as_deref().context("문항을 선택하세요.")?)?
        };
        let at = self.position.unwrap_or(n + 1).checked_sub(1).context("위치는 1부터 시작합니다.")?;
        ensure!(at <= n, "문항 위치를 확인하세요.");
        let count = match self.action.as_str() {
            "add" => {
                ensure!(
                    (1..=10).contains(&self.count) && self.text.chars().count() <= MAX_TEXT,
                    "한 번에 1~10문항, 각 10만 자까지 추가할 수 있습니다."
                );
                n + self.count
            }
            "duplicate" => n + 1,
            "delete" => n - 1,
            "move" => {
                ensure!(at < n, "이동할 위치를 지정하세요.");
                n
            }
            _ => bail!("지원하지 않는 문항 작업입니다."),
        };
        ensure!(count <= MAX_QUESTIONS, "문서당 2,000문항까지 지원합니다.");
        if let Some(t) = p.native() {
            templates::check_count(t, count)?;
        }
        let focus = match self.action.as_str() {
            "add" => {
                for i in at..at + self.count {
                    let pg = &p.pages[(i / 4).min(p.pages.len() - 1)];
                    p.regions.insert(i, Region::new(&pg.id, i, self.text.clone()));
                }
                at
            }
            "delete" => {
                Arc::make_mut(&mut p.deleted_regions).push(p.regions.remove(pos));
                pos.min(count.saturating_sub(1))
            }
            "duplicate" => {
                let mut q = p.regions[pos].clone();
                q.id = uid();
                q.info.reviewed = false;
                p.regions.insert(pos + 1, q);
                pos + 1
            }
            "move" => {
                let q = p.regions.remove(pos);
                p.regions.insert(at, q);
                p.options.sort_by_number = None;
                p.settings.manual_order = true;
                at
            }
            _ => unreachable!(),
        };
        if p.validate_sections().is_err() {
            p.options.anchor_sections = Some(Fields::new());
        }
        Ok((count > 0).then_some(focus))
    }
}
impl QuestionEdit {
    fn apply(&self, q: &mut Region) -> Result<()> {
        if let Some(t) = &self.text {
            q.set_text(t.clone());
        }
        if let Some(boxes) = &self.boxes {
            ensure!(boxes.len() <= 30, "박스 변경은 최대 30건입니다.");
            for b in boxes {
                let span = if b.dismiss {
                    None
                } else {
                    Some(
                        b.start.context("박스 시작 위치가 없습니다.")?
                            ..b.end.context("박스 끝 위치가 없습니다.")?,
                    )
                };
                q.box_structure
                    .get_or_insert_with(|| BoxStructure::new(&q.text))
                    .change(b.id.as_deref(), span)?;
                q.info.reviewed = false;
            }
        }
        if self.reset_style {
            q.info.style.clear();
        }
        if let Some(style) = &self.style {
            q.info.style.extend(style.clone());
            crate::model::normalize_style(&mut q.info.style);
        }
        if let Some(v) = self.reviewed {
            q.info.reviewed = v;
        }
        if let Some(s) = &self.note {
            q.info.note = s.clone();
        }
        if let Some(s) = self.score {
            q.info.score = s;
        }
        Ok(())
    }
}
impl Edit {
    pub fn apply(&self, old: &Project, presets: &[Preset]) -> Result<Project> {
        let mut p = old.clone();
        if let Some(s) = &self.title {
            ensure!(single_line(s.trim(), 180), "문서 제목은 한 줄로 입력하세요.");
            p.set_title(s.trim());
        }
        if let Some(command) = &self.structure {
            if self.template_id.is_some() {
                p.settings.preset = Some(Preset::default());
            }
            command.execute(&mut p)?;
        }
        if let Some(id) = &self.template_id {
            let preset = templates::builtin()
                .into_iter()
                .chain(presets.iter().cloned())
                .chain(old.settings.preset.clone())
                .find(|d| d.id == *id);
            templates::apply(&mut p, id, preset)?;
        }
        if let Some(fields) = &self.fields {
            let t = p.native().context("학습지에는 별도 시험지 필드가 없습니다.")?;
            let keys = templates::defaults(t);
            for (k, v) in fields {
                ensure!(k != "title" && keys.contains_key(k), "이 양식에 없는 항목입니다. {k}");
                let v = if k == "chapter_number" {
                    format!("{:02}", v.trim().parse::<u32>()?)
                } else {
                    v.trim().to_owned()
                };
                p.fields.insert(k.clone(), v);
            }
        }
        if let Some(page) = &self.page {
            for (k, v) in page {
                let s = v.as_str().context("문서 정보는 문자열로 입력하세요.")?.to_owned();
                match k.as_str() {
                    "subject" => p.settings.subject = s,
                    "subtitle" => p.settings.subtitle = s,
                    "footer" => p.settings.footer = s,
                    _ => bail!("문서 정보 항목을 확인하세요."),
                }
            }
        }
        if let Some(style) = &self.style {
            p.settings.style = p.settings.style.with(style)?;
            if style.contains_key("size") {
                p.settings.native_size = false;
            }
        }
        if let Some(d) = &self.design {
            ensure!(
                d.keys().all(|k| !matches!(k.as_str(), "id" | "name" | "font" | "size")),
                "학습지 설정 항목을 확인하세요."
            );
            let mut v = serde_json::to_value(
                p.settings.preset.as_ref().context("학습지의 배치만 변경할 수 있습니다.")?,
            )?;
            v.as_object_mut().unwrap().extend(d.clone());
            p.settings.preset = Some(serde_json::from_value(v)?);
        }
        if let Some(options) = &self.options {
            let mut v = serde_json::to_value(&p.options)?;
            v.as_object_mut().unwrap().extend(options.clone());
            p.options = serde_json::from_value::<Options>(v)?;
        }
        let mut keys = HashSet::new();
        for q in &self.questions {
            ensure!(keys.insert(&q.id), "한 문항의 수정은 한 번에 요청하세요.");
            let i = p.question(&q.id)?;
            q.apply(&mut p.regions[i])?;
        }
        p.validate()?;
        Ok(p)
    }
}

pub fn differences(a: &Project, b: &Project) -> Vec<Value> {
    let mut changes = vec![];
    let mut record = |key: &str, field: &str, x: Value, y: Value, id: Option<&str>| {
        if x != y {
            changes.push(json!({"key":key,"field":field,"before":x,"after":y,"region_id":id}));
        }
    };
    record("title", "문서 제목", json!(a.title()), json!(b.title()), None);
    record("template", "템플릿", json!(a.template_name()), json!(b.template_name()), None);
    let (ma, mb) = (json!(a.settings), json!(b.settings));
    for (k, label) in [
        ("subject", "과목"),
        ("subtitle", "부제"),
        ("footer", "꼬리말"),
        ("style", "글자 서식"),
        ("preset", "쪽 설정"),
        ("native_size", "양식 글자 크기"),
        ("manual_order", "문항 순서 설정"),
    ] {
        if k == "preset" && a.template_name() != b.template_name() {
            continue;
        }
        record(k, label, ma[k].clone(), mb[k].clone(), None);
    }
    let fields = |p: &Project| {
        let mut f = p.fields.clone();
        f.remove("title");
        json!(f)
    };
    record("fields", "템플릿 입력값", fields(a), fields(b), None);
    record("output_options", "출력 설정", json!(a.options), json!(b.options), None);
    let old: HashMap<_, _> = a.regions.iter().enumerate().map(|(i, r)| (&r.id, (i + 1, r))).collect();
    let current: HashSet<_> = b.regions.iter().map(|r| &r.id).collect();
    if old.len() == current.len() && old.keys().all(|k| current.contains(k)) {
        record(
            "move",
            "문항 순서",
            json!((1..=old.len()).collect::<Vec<_>>()),
            json!(b.regions.iter().map(|q| old[&q.id].0).collect::<Vec<_>>()),
            None,
        );
    }
    for (i, q) in a.regions.iter().enumerate() {
        if !current.contains(&q.id) {
            record("delete", &format!("{}번 문항 삭제", i + 1), json!(q.text), Value::Null, Some(&q.id));
        }
    }
    for (i, q) in b.regions.iter().enumerate() {
        let id = Some(q.id.as_str());
        let n = i + 1;
        let Some((_, r)) = old.get(&q.id) else {
            record("add", &format!("{n}번 문항 추가"), Value::Null, json!(q.text), id);
            continue;
        };
        if q.text != r.text {
            record("text", &format!("{n}번 문항"), json!(r.text), json!(q.text), id);
        } else if r.box_structure != q.box_structure {
            record(
                "boxes",
                &format!("{n}번 조건 박스"),
                json!(r.box_structure.as_ref().map(|b| &b.boxes)),
                json!(q.box_structure.as_ref().map(|b| &b.boxes)),
                id,
            );
        }
        if q.full_column_override() != r.full_column_override() {
            record(
                "full_column",
                &format!("{n}번 한 단 전체 사용"),
                json!(r.full_column_override()),
                json!(q.full_column_override()),
                id,
            );
        }
        if q.info != r.info {
            let (x, y) = (json!(r.info), json!(q.info));
            for (k, label) in
                [("reviewed", "검수"), ("note", "메모"), ("style", "글자 서식"), ("score", "배점")]
            {
                record(k, &format!("{n}번 {label}"), x[k].clone(), y[k].clone(), id);
            }
        }
    }
    changes
}
