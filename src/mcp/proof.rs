//! Proofs use the same page composition and embedded fonts as native print.
use super::*;
use crate::{
    boxes,
    library::OpenDocument,
    media,
    model::Project,
    render::{
        Book, Engine,
        layout::{HEIGHT, Slot, WIDTH},
    },
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::DynamicImage;

pub(super) fn response(mut info: Value, image: Option<DynamicImage>) -> Result<Value> {
    let mut blocks = vec![];
    if let Some(img) = image {
        info["image_pixels"] = json!([img.width(), img.height()]);
        let png = media::png(&img)?;
        let (mime, bytes) = if png.len() > 4 * 1024 * 1024 {
            let mut jpeg = vec![];
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 92).encode_image(&img.to_rgb8())?;
            ("image/jpeg", jpeg)
        } else {
            ("image/png", png)
        };
        blocks.push(json!({"type":"image","mimeType":mime,"data":STANDARD.encode(bytes)}));
    }
    let text = serde_json::to_string(&info)?;
    blocks.insert(0, json!({"type":"text","text":text}));
    let result = json!({"content":blocks,"isError":false});
    ensure!(
        serde_json::to_vec(&result)?.len() < MAX_LINE - 512,
        "응답이 너무 큽니다. 이미지 크기 또는 조회 범위를 줄이세요."
    );
    Ok(result)
}
fn slot_info(p: &Project, b: &Book, s: &Slot) -> Value {
    json!({"question_id":p.regions[s.index].id,"number":s.index+1,"print_number":s.number,"column":s.col+1,
        "rect":[s.x,s.y,s.w,s.h],"content_height":b.heights[s.index]})
}
fn layout(p: &Project, b: &Book) -> Value {
    json!({"grid":[WIDTH,HEIGHT],"pages":b.sheets.iter().enumerate().map(|(i,s)|json!({
        "page":i+1,"kind":s.kind,"section":s.section,"slots":s.slots.iter().map(|slot|slot_info(p,b,slot)).collect::<Vec<_>>()
    })).collect::<Vec<_>>()})
}
fn unmatched_math(raw: &str) -> bool {
    let mut start = 0;
    for end in
        boxes::equations(raw).iter().map(|s| s.bytes.clone()).chain(std::iter::once(raw.len()..raw.len()))
    {
        let mut chars = raw[start..end.start].chars();
        while let Some(ch) = chars.next() {
            if ch == '$' || ch == '\\' && matches!(chars.next(), Some('[' | ']' | '(' | ')')) {
                return true;
            }
        }
        start = end.end;
    }
    false
}
fn diagnostics(p: &Project, b: &Book) -> Value {
    let mut issues = vec![];
    let mut add = |kind: &str, level: &str, index: Option<usize>, msg: &str| {
        issues.push(
            json!({"kind":kind,"severity":level,"message":msg,"question_id":index.map(|i|&p.regions[i].id),
            "number":index.map(|i|i+1),"page":index.and_then(|i|b.locate(i)).map(|(page,_)|page+1)}),
        );
    };
    if let Err(e) = p.validate_output() {
        add("output", "error", None, &format!("{e:#}"));
    }
    if b.sheets.len() > 300 {
        add("page_limit", "error", None, "인쇄는 최대 300쪽까지 지원합니다.");
    }
    for problem in &b.issues {
        let m = &problem.message;
        let kind = if m.contains("넘습니다") {
            "overflow"
        } else if m.contains("그림") {
            "figure"
        } else if m.contains("조건 박스") {
            "condition"
        } else if m.contains("수식") {
            "math"
        } else {
            "typeset"
        };
        add(kind, "error", Some(problem.index), m);
    }
    for (i, q) in p.regions.iter().enumerate() {
        if unmatched_math(&q.text) {
            add("math_delimiter", "warning", Some(i), "수식의 시작과 끝 표시를 확인하세요.");
        }
        if q.extra.get("ocr_stale") == Some(&Value::Bool(true)) {
            add("ocr_stale", "warning", Some(i), "원본 영역이 OCR 이후 바뀌었습니다.");
        }
        for name in media::edits::unlinked(q) {
            add("unlinked_figure", "warning", Some(i), &format!("본문에 연결되지 않은 원본 그림 · {name}"));
        }
        for marker in media::MARKDOWN.captures_iter(&q.text) {
            if q.figures()["items"][&marker[2]]["status"] == "error" {
                add("vector_fallback", "warning", Some(i), &format!("벡터 변환 실패 · {}", &marker[2]));
            }
        }
    }
    let errors = issues.iter().filter(|x| x["severity"] == "error").count();
    json!({"printable":errors==0,"errors":errors,"warnings":issues.len()-errors,"issues":issues})
}
pub(super) fn render(d: &OpenDocument, name: &str, args: &Value, changes: Value) -> Result<Value> {
    let p = &d.project;
    let mut info = json!({"document_id":d.id,"revision":p.revision,"preview":name=="preview_edit"});
    if !changes.is_null() {
        info["changes"] = changes;
    }
    let book = match Engine::default().compose(p, &d.assets) {
        Ok(b) => b,
        Err(e) if name == "validate_document" || name == "preview_edit" => {
            info["validation"] = json!({"printable":false,"errors":1,"warnings":0,"issues":[{"kind":"compose","severity":"error","message":format!("{e:#}")}]});
            return response(info, None);
        }
        Err(e) => return Err(e),
    };
    info["page_count"] = json!(book.sheets.len());
    if name == "get_layout" {
        info["layout"] = layout(p, &book);
        return response(info, None);
    }
    info["validation"] = diagnostics(p, &book);
    if name == "validate_document" || book.sheets.is_empty() {
        return response(info, None);
    }
    let width = operations::integer(args, "width", 1800)?;
    ensure!((480..=3000).contains(&width), "너비는 480~3000픽셀입니다.");
    ensure!(
        args.get("question_id").is_none() || args.get("page").is_none(),
        "문항과 쪽 중 하나를 선택하세요."
    );
    let (page, slot) = if args.get("question_id").is_some() {
        let i = p.question(operations::string(args, "question_id")?)?;
        let (page, s) = book.locate(i).context("문항이 배치되지 않았습니다.")?;
        info["question"] = slot_info(p, &book, s);
        (page, Some(s))
    } else {
        let page = operations::integer(args, "page", 1)?.checked_sub(1).context("쪽은 1부터 시작합니다.")?;
        (page, None)
    };
    info["page"] = json!(page + 1);
    let mut image = DynamicImage::ImageRgba8(book.raster(page, width as u32)?);
    if let Some(s) = slot {
        let (kx, ky) = (image.width() as f64 / WIDTH, image.height() as f64 / HEIGHT);
        let x = (s.x * kx).floor() as u32;
        let y = (s.y * ky).floor() as u32;
        let right = (((s.x + s.w) * kx).ceil() as u32).min(image.width());
        let h = book.heights[s.index].max(60.).min(s.h);
        let bottom = (((s.y + h + 6.) * ky).ceil() as u32).min(image.height());
        ensure!(x < right && y < bottom, "문항 위치가 인쇄 영역을 벗어납니다.");
        image = image.crop_imm(x, y, right - x, bottom - y);
    } else {
        info["slots"] =
            json!(book.sheets[page].slots.iter().map(|s| slot_info(p, &book, s)).collect::<Vec<_>>());
    }
    response(info, Some(image))
}
