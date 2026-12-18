use super::*;
use crate::{
    archive,
    library::OpenDocument,
    media::{
        self,
        edits::{Link, known, links, target, unlinked},
    },
};
pub(super) fn list(d: &OpenDocument, args: &Value) -> Result<Value> {
    let mut items = vec![];
    let question = args
        .get("question_id")
        .map(|k| d.project.question(k.as_str().context("문항 ID 오류")?))
        .transpose()?;
    let mut total = 0;
    let offset = operations::integer(args, "offset", 0)?;
    let limit = operations::integer(args, "limit", 100)?;
    ensure!((1..=200).contains(&limit), "limit은 1~200입니다.");
    for (index, q) in d.project.regions.iter().enumerate().filter(|(i, _)| question.is_none_or(|n| n == *i)) {
        let mut add = |src: &str, link: Option<&Link<'_>>| {
            total += 1;
            if total <= offset || items.len() >= limit {
                return;
            }
            let origin = link.and_then(|l| l.placement.original.as_deref()).unwrap_or(src);
            let item = &q.figures()["items"][origin];
            let mut v = json!({"number":index+1,"question_id":q.id,"source":src,"linked":link.is_some(),
                "ocr_source":media::FIGURE.is_match(origin).then_some(origin),
                "vector_status":item["status"],"bbox":item["bbox"],"has_original":item["original"].is_string()});
            if let Some(l) = link {
                v["occurrence"] = json!(l.occurrence);
                v["range"] = json!(l.chars);
                v["caption"] = json!(l.label);
                v["layout"] = json!(l.placement);
            }
            match d.assets.figure(q, src) {
                Ok(g) => {
                    v["format"] = json!(g.ext);
                    v["size"] = json!([g.width, g.height]);
                    v["sha256"] = json!(archive::digest(&g.data));
                    v["auto_width_ratio"] = json!(
                        link.map(|l| &l.placement).unwrap_or(&media::Placement::default()).auto_ratio(q, &g)
                    );
                }
                Err(e) => v["error"] = json!(format!("{e:#}")),
            }
            items.push(v);
        };
        for l in links(&q.text) {
            add(l.src, Some(&l));
        }
        for name in unlinked(q) {
            add(name, None);
        }
    }
    Ok(
        json!({"document_id":d.id,"revision":d.project.revision,"total":total,"offset":offset,"more":offset.saturating_add(items.len())<total,"items":items}),
    )
}
pub(super) fn get(d: &OpenDocument, args: &Value) -> Result<Value> {
    let q = &d.project.regions[d.project.question(operations::string(args, "question_id")?)?];
    let src = operations::string(args, "source")?;
    let links = links(&q.text);
    let link = if links.iter().any(|l| l.src == src) {
        Some(target(
            &links,
            src,
            args.get("occurrence").map(|_| operations::integer(args, "occurrence", 1)).transpose()?,
        )?)
    } else {
        ensure!(
            known(q).contains(src) || links.iter().any(|l| l.placement.original.as_deref() == Some(src)),
            "이 문항에 등록된 그림이 아닙니다."
        );
        None
    };
    let mode = args.get("view").map_or(Ok("both"), |_| operations::string(args, "view"))?;
    ensure!(matches!(mode, "both" | "code" | "image" | "original"), "그림 보기 방식을 확인하세요.");
    let origin = link.and_then(|l| l.placement.original.as_deref()).unwrap_or(src);
    let mut info = json!({"document_id":d.id,"revision":d.project.revision,"question_id":q.id,
        "source":src,"linked":link.is_some(),"layout":link.map(|l| &l.placement),"view":mode});
    if mode == "original" {
        let item = &q.figures()["items"][origin];
        let data = if let Some(path) = item["original"].as_str() {
            let dir = q.ocr()["asset_dir"].as_str().context("원본 폴더 누락")?;
            let bytes = d.assets.get(&format!("{dir}/{path}"))?;
            ensure!(item["original_sha256"] == archive::digest(&bytes), "원본 그림 해시 오류");
            bytes
        } else {
            let g = d.assets.figure(q, origin)?;
            ensure!(g.ext == "png", "이 그림에는 별도의 원본 이미지가 없습니다.");
            g.data
        };
        let image = media::image(&data)?;
        info["size"] = json!([image.width(), image.height()]);
        return super::proof::response(info, Some(image.thumbnail(1800, 2000)));
    }
    let g = d.assets.figure(q, src)?;
    info["format"] = json!(g.ext);
    info["sha256"] = json!(archive::digest(&g.data));
    info["size"] = json!([g.width, g.height]);
    if g.ext == "svg" && mode != "image" {
        let code = std::str::from_utf8(&g.data)?;
        let total = code.chars().count();
        let offset = operations::integer(args, "offset", 0)?;
        let limit = operations::integer(args, "limit", total)?;
        ensure!(offset <= total && limit > 0, "SVG 조회 범위를 확인하세요.");
        let end = offset.saturating_add(limit).min(total);
        info["svg"] = json!(crate::boxes::slice(code, offset..end));
        info["code_range"] = json!({"start":offset,"end":end,"total":total,"more":end<total});
    }
    let image = (mode != "code").then(|| crate::render::graphic(g)).transpose()?;
    super::proof::response(info, image)
}
