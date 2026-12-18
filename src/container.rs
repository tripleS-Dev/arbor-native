//! PDF-v2 is a standard PDF with an EmbeddedFiles name tree, never a scanned ZIP trailer.
use crate::{
    archive::{self, Checked, MAX_PDF, MIB, digest},
    now,
};
use anyhow::{Context, Result, bail, ensure};
use lopdf::{Dictionary, Document, IncrementalDocument, LoadOptions, Object, Stream, dictionary};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Cursor, Read},
    path::Path,
};
use zip::ZipArchive;

const META: &str = "arbor-container.json";
const ZIP_V1: &str = "arbor-project-v1.zip";
const ZIP_V3: &str = "arbor-project-v3.zip";
const ZIP_V2: &str = "arbor-project-v2.zip";
fn profile(schema: u32) -> Result<(&'static str, &'static str)> {
    match schema {
        1 => Ok((ZIP_V1, "pdf-zip-v1-compat")),
        2 => Ok((ZIP_V2, "pdf-zip-v2")),
        3 => Ok((ZIP_V3, "pdf-zip-v3")),
        _ => bail!("지원하지 않는 첨부 프로젝트 버전입니다."),
    }
}
const MAX_CONTAINER: u64 = 2 * MAX_PDF + 4 * MIB;
fn parse(bytes: &[u8]) -> Result<Document> {
    ensure!(
        bytes.starts_with(b"%PDF-") && bytes.len() as u64 <= MAX_CONTAINER,
        "잘못된 PDF 헤더 또는 크기입니다."
    );
    let d = Document::load_mem_with_options(bytes, LoadOptions { strict: true, ..Default::default() })
        .context("PDF 구조를 읽을 수 없습니다.")?;
    ensure!(
        d.objects.len() <= 100_000 && !d.is_encrypted() && !d.trailer.has(b"Encrypt"),
        "암호화되었거나 너무 복잡한 PDF입니다."
    );
    Ok(d)
}
fn boxes(doc: &Document, start: &Dictionary, key: &[u8]) -> Result<Option<Vec<f64>>> {
    let mut d = start;
    for _ in 0..32 {
        if let Ok(v) = d.get_deref(key, doc) {
            let v = if key == b"Rotate" {
                vec![v.as_i64()? as f64]
            } else {
                let a = v.as_array()?;
                ensure!(a.len() == 4, "PDF 용지 정보가 올바르지 않습니다.");
                a.iter().map(|x| doc.dereference(x)?.1.as_float_f64()).collect::<lopdf::Result<Vec<_>>>()?
            };
            return Ok(Some(v));
        }
        if !d.has(b"Parent") {
            return Ok(None);
        }
        d = d.get_deref(b"Parent", doc)?.as_dict()?;
    }
    bail!("PDF 페이지 계층을 확인하세요.")
}
fn geometry(doc: &Document) -> Result<Vec<Vec<f64>>> {
    let count = doc.catalog()?.get_deref(b"Pages", doc)?.as_dict()?.get_deref(b"Count", doc)?.as_i64()?;
    ensure!((1..=300).contains(&count), "PDF는 1~300쪽을 지원합니다.");
    let mut pages = vec![];
    for id in doc.page_iter().take(301) {
        let d = doc.get_dictionary(id)?;
        let mut page = boxes(doc, d, b"MediaBox")?.context("용지 크기가 빠져 있습니다.")?;
        let crop = boxes(doc, d, b"CropBox")?.unwrap_or_else(|| page.clone());
        page.extend(crop);
        page.extend(boxes(doc, d, b"Rotate")?.unwrap_or_else(|| vec![0.]));
        pages.push(page);
    }
    ensure!(pages.len() == count as usize, "PDF 쪽 수가 일치하지 않습니다.");
    Ok(pages)
}
fn attachments(doc: &Document) -> Result<BTreeMap<String, &[u8]>> {
    let tree = doc
        .catalog()?
        .get_deref(b"Names", doc)
        .and_then(Object::as_dict)
        .and_then(|d| d.get_deref(b"EmbeddedFiles", doc))
        .context("편집용 ARBOR가 첨부되지 않은 PDF입니다.")?;
    let mut stack = vec![(tree, 0)];
    let mut out = BTreeMap::new();
    let mut visited = 0;
    while let Some((node, depth)) = stack.pop() {
        visited += 1;
        ensure!(visited <= 64 && depth <= 16, "PDF 첨부 목록이 너무 복잡합니다.");
        let node = doc.dereference(node)?.1.as_dict()?;
        if node.has(b"Kids") {
            let children = node.get_deref(b"Kids", doc)?.as_array()?;
            ensure!(children.len() <= 64, "잘못된 PDF 첨부 목록입니다.");
            stack.extend(children.iter().map(|c| (c, depth + 1)));
        }
        if !node.has(b"Names") {
            continue;
        }
        let pairs = node.get_deref(b"Names", doc)?.as_array()?;
        ensure!(pairs.len() % 2 == 0 && pairs.len() <= 32, "PDF 첨부 목록이 잘못되었습니다.");
        for pair in pairs.as_chunks::<2>().0 {
            let name = std::str::from_utf8(doc.dereference(&pair[0])?.1.as_str()?)?;
            let limit = match name {
                META => 64 * 1024,
                ZIP_V1 | ZIP_V2 | ZIP_V3 => MAX_PDF,
                _ => bail!("허용되지 않는 ARBOR 첨부파일입니다."),
            };
            let spec = doc.dereference(&pair[1])?.1.as_dict()?.get_deref(b"EF", doc)?.as_dict()?;
            let stream = spec.get_deref(if spec.has(b"UF") { b"UF" } else { b"F" }, doc)?.as_stream()?;
            ensure!(
                !stream.dict.has(b"Filter")
                    && !stream.content.is_empty()
                    && stream.content.len() as u64 <= limit,
                "재압축되었거나 잘못된 크기의 ARBOR 첨부입니다."
            );
            ensure!(
                out.insert(name.to_owned(), stream.content.as_slice()).is_none(),
                "중복된 ARBOR 첨부입니다."
            );
        }
    }
    ensure!(out.len() == 2, "편집용 ARBOR 첨부가 없습니다.");
    Ok(out)
}
pub fn extract(path: &Path) -> Result<(Vec<u8>, Checked)> {
    let f = File::open(path)?;
    ensure!(f.metadata()?.len() <= MAX_CONTAINER, "PDF형 ARBOR의 용량 제한을 넘었습니다.");
    let mut raw = Vec::new();
    f.take(MAX_CONTAINER + 1).read_to_end(&mut raw)?;
    decode(&raw)
}
pub fn decode(raw: &[u8]) -> Result<(Vec<u8>, Checked)> {
    let doc = parse(raw)?;
    let outer = geometry(&doc)?;
    let files = attachments(&doc)?;
    let meta: Value = serde_json::from_slice(files.get(META).context("ARBOR 첨부 정보가 없습니다.")?)?;
    ensure!(
        meta["format"] == "ARBOR" && meta["container_version"].as_u64() == Some(2),
        "지원하지 않는 PDF형 ARBOR 버전입니다."
    );
    let proto = meta["prototype"] == true;
    let (info, view) = (&meta["payload"], &meta["preview"]);
    let schema = if proto {
        1
    } else {
        serde_json::from_value::<u32>(info["schema_version"].clone()).context("첨부 프로젝트 버전 오류")?
    };
    let (attachment, expected_profile) = profile(schema)?;
    let payload = *files.get(attachment).context("프로젝트 버전에 맞는 ZIP 첨부가 없습니다.")?;
    ensure!(payload.starts_with(b"PK\x03\x04"), "첨부된 작업 파일이 ZIP이 아닙니다.");
    let (hash, preview_hash) = if proto {
        ensure!(info == attachment, "시제품 ZIP 파일 이름이 잘못되었습니다.");
        (&meta["payload_sha256"], &meta["source_final_pdf_sha256"])
    } else {
        ensure!(
            meta["profile"] == expected_profile
                && info["attachment"] == attachment
                && info["media_type"] == "application/zip"
                && info["bytes"] == payload.len()
                && view["state"] == "final"
                && view["source_entry"] == "final.pdf"
                && view["page_count"] == outer.len(),
            "PDF형 ARBOR의 메타데이터가 잘못되었습니다."
        );
        (&info["sha256"], &view["source_pdf_sha256"])
    };
    ensure!(*hash == digest(payload), "첨부 프로젝트 해시가 일치하지 않습니다.");
    let mut z = ZipArchive::new(Cursor::new(payload))?;
    let checked = archive::verify(&mut z)?;
    ensure!(checked.project.schema_version == schema, "PDF 첨부 정보와 프로젝트 버전이 다릅니다.");
    let pdf = archive::member(&mut z, "final.pdf", MAX_PDF)?;
    ensure!(
        *preview_hash == digest(&pdf)
            && (proto
                || (view["project_revision"] == checked.project.revision
                    && view["project_snapshot_sha256"] == checked.hashes["project.json"])),
        "미리보기와 프로젝트 버전이 일치하지 않습니다."
    );
    ensure!(geometry(&parse(&pdf)?)? == outer, "첨부 PDF와 바깥 PDF의 페이지 크기가 다릅니다.");
    Ok((payload.to_vec(), checked))
}
pub fn build(pdf: &[u8], payload: Vec<u8>) -> Result<Vec<u8>> {
    ensure!(
        pdf.len() as u64 <= MAX_PDF && payload.len() as u64 <= MAX_PDF,
        "PDF형은 인쇄 PDF와 작업 ZIP이 각각 256 MiB 이하여야 합니다."
    );
    let doc = parse(pdf)?;
    ensure!(
        pdf.starts_with(b"%PDF-1.") && pdf.get(7).is_some_and(|v| matches!(v, b'0'..=b'7')),
        "PDF 1.7 이하로 출력하세요."
    );
    let count = geometry(&doc)?.len();
    let checked = archive::verify(&mut ZipArchive::new(Cursor::new(&payload))?)?;
    let hash = digest(pdf);
    ensure!(checked.hashes.get("final.pdf") == Some(&hash), "최종 PDF와 첨부본이 다릅니다.");
    let schema = checked.project.schema_version;
    let (attachment, profile) = profile(schema)?;
    let meta = json!({"format":"ARBOR","container_version":2,"profile":profile,"created_at":now(),
        "payload":{"attachment":attachment,"media_type":"application/zip","schema_version":schema,"bytes":payload.len(),"sha256":digest(&payload)},
        "preview":{"state":"final","source_entry":"final.pdf","source_pdf_sha256":hash,"page_count":count,"project_revision":checked.project.revision,"project_snapshot_sha256":checked.hashes["project.json"]},
        "generator":{"app_version":concat!("arbor-native-",env!("CARGO_PKG_VERSION")),"renderer_version":"typst-0.15","pdf_writer_version":"lopdf-0.48"}});
    let root = doc.trailer.get(b"Root")?.as_reference()?;
    let mut names = if let Ok(n) = doc.catalog()?.get_deref(b"Names", &doc) {
        n.as_dict()?.clone()
    } else {
        Dictionary::new()
    };
    ensure!(!names.has(b"EmbeddedFiles"), "인쇄 PDF에 기존 첨부파일이 있습니다.");
    let mut inc = IncrementalDocument::create_from(pdf.to_vec(), doc);
    inc.opt_clone_object_to_new_document(root)?;
    let mut links = vec![];
    let update = &mut inc.new_document;
    for (name, data) in [(META, serde_json::to_vec(&meta)?), (attachment, payload)] {
        let id = update
            .add_object(Stream::new(dictionary! {"Type"=>"EmbeddedFile"}, data).with_compression(false));
        let spec=update.add_object(dictionary!{"Type"=>"Filespec","F"=>Object::string_literal(name),"UF"=>Object::string_literal(name),"EF"=>dictionary!{"F"=>id,"UF"=>id}});
        links.push(Object::string_literal(name));
        links.push(Object::Reference(spec));
    }
    names.set("EmbeddedFiles", dictionary! {"Names"=>Object::Array(links)});
    update.get_dictionary_mut(root)?.set("Names", names);
    let info=update.add_object(dictionary!{"ARBORFormat"=>Object::string_literal("ARBOR"),"ARBORContainerVersion"=>Object::string_literal("2"),"Creator"=>Object::string_literal("ARBOR Native")});
    update.trailer.set("Info", info);
    let mut bytes = Vec::new();
    inc.save_to(&mut bytes)?;
    decode(&bytes).context("PDF형 ARBOR 재검사에 실패했습니다.")?;
    Ok(bytes)
}
