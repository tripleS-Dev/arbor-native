use super::*;
use crate::{
    archive,
    edit::Edit,
    library::Batch,
    media,
    model::{Preset, Project},
    render::Engine,
    templates,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};

fn summary(id: &str, p: &Project) -> Value {
    json!({"id":id,"title":p.title(),"schema_version":p.schema_version,"revision":p.revision,"template":p.template_name(),"questions":p.regions.len(),"uri":uri(id)})
}
pub(super) fn document(lib: &Library, id: &str, offset: usize, limit: usize) -> Result<Value> {
    let p = lib.project(id, None)?;
    let mut v = summary(id, &p);
    v["template_id"] = json!(p.template_id());
    v["fields"] = json!(p.fields);
    v["page"] = json!(p.settings);
    v["options"] = json!(p.options);
    let items: Vec<_> = p
        .regions
        .iter()
        .enumerate()
        .skip(offset)
        .take(limit)
        .map(|(i, q)| {
            let mut r = json!(q.info);
            r["id"] = json!(q.id);
            r["number"] = json!(i + 1);
            r["text"] = json!(q.text);
            r["ocr_stale"] = json!(q.extra.get("ocr_stale"));
            r["has_source"] = json!(q.has_source());
            r["boxes"] = q.box_structure.as_ref().map_or_else(|| json!([]), |b| json!(b.boxes));
            r
        })
        .collect();
    let end = offset.saturating_add(items.len());
    v["items"] = Value::Array(items);
    v["offset"] = json!(offset);
    v["more"] = json!(end < p.regions.len());
    Ok(v)
}
pub(super) fn string<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str().with_context(|| format!("{k} 문자열을 확인하세요."))
}
fn number(v: &Value, k: &str) -> Result<u64> {
    v[k].as_u64().with_context(|| format!("{k} 값을 확인하세요."))
}
pub(super) fn integer(v: &Value, k: &str, default: usize) -> Result<usize> {
    if v.get(k).is_none() {
        return Ok(default);
    }
    Ok(usize::try_from(number(v, k)?)?)
}
fn boolean(v: &Value, k: &str, default: bool) -> Result<bool> {
    if v.get(k).is_none() {
        return Ok(default);
    }
    v[k].as_bool().with_context(|| format!("{k} 항목은 true 또는 false입니다."))
}
fn export(lib: &Library, id: &str, rev: u64, format: &str) -> Result<Value> {
    let suffix = match format {
        "arbor" => ".ARBOR",
        "pdf" => ".pdf",
        "hybrid" => ".arbor.pdf",
        _ => bail!("출력 형식을 확인하세요."),
    };
    let d = lib.load(id)?;
    ensure!(d.project.revision == rev, crate::library::RevisionConflict { latest: d.project.revision });
    let name = archive::filename(d.project.title(), suffix);
    let target = lib.root.join("outbox").join(format!("{}_{}", &crate::uid()[..12], name));
    ensure!(!target.exists(), "이미 이름이 같은 파일이 있습니다.");
    if format == "arbor" {
        lib.snapshot(id, rev)?.publish_zip(&target, None)?;
    } else {
        let pdf = Engine::default().compose(&d.project, &d.assets)?.pdf(&d.project)?;
        if format == "pdf" {
            archive::atomic(&target, None, |out| {
                out.write_all(&pdf)?;
                Ok(())
            })?;
        } else {
            lib.snapshot(id, rev)?.publish_container(&pdf, &target, None)?;
        }
    }
    Ok(json!({"path":target,"sha256":archive::sha_file(&target)?,"revision":rev,"format":format}))
}
pub(super) fn catalog(lib: &Library) -> Result<Value> {
    let mut items: Vec<_> =
        templates::builtin().into_iter().chain(lib.presets(false)?).map(|x| json!(x)).collect();
    for t in templates::current() {
        items.push(json!({"id":t["id"],"name":t["name"],"native":true,"count":templates::count(t),"description":t["description"],"fields":t["fields"],"default_size":templates::style(t).size}));
    }
    Ok(Value::Array(items))
}
pub(super) fn call(server: &Server, params: &Value) -> Result<Value> {
    let lib = &server.lib;
    let name = string(params, "name")?;
    let mut args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let spec = server
        .specs
        .iter()
        .find(|v| v["name"] == name)
        .context("지원하지 않거나 읽기 전용 연결에서 사용할 수 없는 도구입니다.")?;
    let schema = &spec["inputSchema"];
    for k in args.as_object().context("도구 인수가 올바르지 않습니다.")?.keys() {
        ensure!(schema["properties"].get(k).is_some(), "지원하지 않는 도구 항목입니다. {k}");
    }
    for k in schema["required"].as_array().unwrap() {
        ensure!(args.get(k.as_str().unwrap()).is_some(), "필수 항목이 빠졌습니다. {k}");
    }
    let id = args["document_id"].as_str().unwrap_or("").to_owned();
    if args.get("document_id").is_some() {
        ensure!(crate::valid_id(&id), "문서 ID를 확인하세요.");
    }
    let rev = if args.get("revision").is_some() { number(&args, "revision")? } else { 0 };
    let data = match name {
        "get_editor_state" => lib.editor_state(args["document_id"].as_str())?,
        "render_question" | "render_page" | "get_layout" | "validate_document" | "get_figure"
        | "list_figures" | "get_ocr_data" | "preview_edit" | "insert_figure" | "edit_figure"
        | "delete_figure" | "set_figure_layout" => return visual(lib, name, &id, args),
        "edit_document" if args.get("figures").is_some() => return visual(lib, name, &id, args),
        "list_documents" => json!(lib.list(false)?),
        "get_document" => {
            let limit = integer(&args, "limit", 20)?;
            ensure!((1..=100).contains(&limit), "limit 범위는 1~100입니다.");
            document(lib, &id, integer(&args, "offset", 0)?, limit)?
        }
        "get_question_source" => {
            let d = lib.load(&id)?;
            let q = &d.project.regions[d.project.question(string(&args, "question_id")?)?];
            let image = d.assets.source(&d.project, q)?.thumbnail(1600, 2000);
            let png = media::png(&image)?;
            let (mime, bytes) = if png.len() > 4 * 1024 * 1024 {
                let mut jpeg = vec![];
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 92)
                    .encode_image(&image.to_rgb8())?;
                ("image/jpeg", jpeg)
            } else {
                ("image/png", png)
            };
            return Ok(
                json!({"content":[{"type":"image","data":STANDARD.encode(&bytes),"mimeType":mime}],"isError":false}),
            );
        }
        "list_templates" => catalog(lib)?,
        "create_document" => {
            let title = string(&args, "title")?;
            ensure!(crate::model::single_line(title, 55), "제목은 한 줄로 1~55자를 입력하세요.");
            let d = lib.create(title, false)?;
            summary(&d.id, &d.project)
        }
        "edit_document" => {
            let merge = boolean(&args, "merge", true)?;
            let a = args.as_object_mut().unwrap();
            for k in ["document_id", "revision", "merge"] {
                a.remove(k);
            }
            let edit: Edit = serde_json::from_value(args)?;
            let (p, rebased) = if merge {
                lib.edit_live(&id, rev, &edit, "MCP")?
            } else {
                (lib.edit(&id, rev, &edit, "MCP")?, false)
            };
            let mut result = summary(&id, &p);
            result["merged"] = json!(rebased);
            result
        }
        "create_template" => {
            let mut d = json!(Preset::default());
            let fields = args["design"].as_object().context("양식 설정을 확인하세요.")?;
            ensure!(
                fields.contains_key("name") && !fields.contains_key("id"),
                "새 양식의 이름을 입력하세요."
            );
            d.as_object_mut().unwrap().extend(fields.clone());
            json!(lib.put_preset(serde_json::from_value(d)?, None)?)
        }
        "batch_edit" => {
            let preview = boolean(&args, "preview", true)?;
            args.as_object_mut().unwrap().remove("preview");
            let b: Batch = serde_json::from_value(args)?;
            json!(lib.batch(&b, preview, "MCP")?)
        }
        "undo_batch" => json!(lib.undo_batch(string(&args, "batch_id")?, "MCP")?),
        "review_history" => {
            if let Some(key) = args["event_id"].as_str() {
                lib.event(&id, key)?
            } else {
                lib.history(&id, integer(&args, "offset", 0)?, args["region_id"].as_str())?
            }
        }
        "restore_revision" => summary(&id, &lib.restore(&id, rev, number(&args, "target")?, "MCP")?),
        "export_document" => export(lib, &id, rev, args["format"].as_str().unwrap_or("arbor"))?,
        _ => bail!("요청한 도구가 없습니다."),
    };
    let text = serde_json::to_string(&data)?;
    ensure!(text.len() <= MAX_LINE, "응답이 너무 큽니다. limit으로 문항 수를 줄여 보세요.");
    Ok(json!({"content":[{"type":"text","text":text}],"isError":false}))
}

fn visual(lib: &Library, name: &str, id: &str, mut args: Value) -> Result<Value> {
    // Load an independent asset set. It is safe to stage a preview here, never
    // in the UI cache. The writer rechecks this exact revision under its lock.
    let mut d = lib.load(id)?;
    if args.get("revision").is_some() {
        ensure!(
            number(&args, "revision")? == d.project.revision,
            crate::library::RevisionConflict { latest: d.project.revision }
        );
    }
    match name {
        "render_question" | "render_page" | "get_layout" | "validate_document" => {
            return proof::render(&d, name, &args, Value::Null);
        }
        "get_figure" => return figures::get(&d, &args),
        "list_figures" => return proof::response(figures::list(&d, &args)?, None),
        "get_ocr_data" => {
            let index = d.project.question(string(&args, "question_id")?)?;
            let q = &d.project.regions[index];
            let mut ocr = q.ocr().clone();
            if ocr.is_object() {
                for (key, path) in
                    [("raw_text", "raw_path"), ("markdown", "markdown_path"), ("layout", "layout_path")]
                {
                    if ocr[key].is_null()
                        && let Some(path) = ocr[path].as_str()
                    {
                        let bytes = d.assets.get(path)?;
                        ensure!(bytes.len() <= MAX_LINE, "OCR 원문이 응답 한도를 초과합니다.");
                        ocr[key] = if key == "layout" {
                            serde_json::from_slice(&bytes)?
                        } else {
                            json!(String::from_utf8(bytes)?)
                        };
                    }
                }
            }
            return proof::response(
                json!({"document_id":id,"revision":d.project.revision,"question_id":q.id,
                "number":index+1,"page_id":q.page_id,"xyxy":q.xyxy,"ocr_stale":q.extra.get("ocr_stale"),
                "ocr":ocr,"figure_assets":q.figures(),"box_structure":q.box_structure}),
                None,
            );
        }
        _ => {}
    }
    let preview = name == "preview_edit";
    let mut edit = if preview {
        args["edit"].take()
    } else {
        let mut fields = args.clone();
        let map = fields.as_object_mut().unwrap();
        for key in ["document_id", "revision", "merge"] {
            map.remove(key);
        }
        if name == "edit_document" {
            fields
        } else {
            let action = match name {
                "edit_figure" => "edit",
                "insert_figure" => "insert",
                "delete_figure" => "delete",
                "set_figure_layout" => "layout",
                _ => bail!("잘못된 편집 작업"),
            };
            fields["action"] = json!(action);
            json!({"figures":[fields]})
        }
    };
    let changes: Vec<media::edits::Change> =
        match edit.as_object_mut().context("edit 객체가 필요합니다.")?.remove("figures") {
            Some(items) => serde_json::from_value(items)?,
            None => vec![],
        };
    ensure!(changes.len() <= 32, "그림은 한 번에 32회까지 수정할 수 있습니다.");
    let edit: Edit = serde_json::from_value(edit)?;
    d.project = edit.apply(&d.project, &lib.presets(false)?)?;
    let mut inserts = vec![];
    let mut results = vec![];
    for change in changes {
        let index = d.project.question(&change.question_id)?;
        let previous = inserts.len();
        results.push(change.apply(&mut d.project.regions[index], &d.assets, &mut inserts)?);
        for (name, bytes) in &inserts[previous..] {
            d.assets.insert(name.clone(), bytes.clone());
        }
    }
    d.project.validate()?;
    if preview {
        return proof::render(&d, name, &args, json!(results));
    }
    let p = lib.save_figures(id, d.project, &inserts)?;
    let mut result = summary(id, &p);
    result["figures"] = json!(results);
    result["merged"] = json!(false);
    proof::response(result, None)
}
