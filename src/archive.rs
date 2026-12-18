//! Streaming ZIP validation and atomic publication. Archive paths are never extracted.
use crate::{container, library::portable, media, model::Project, now, page_source, uid};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    io::{self, BufReader, Cursor, Read, Seek, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

pub const MIB: u64 = 1024 * 1024;
pub const MAX_TOTAL: u64 = 2048 * MIB;
pub const MAX_PDF: u64 = 256 * MIB;
pub const SAMPLE: &[u8] = include_bytes!("../assets/sample.arbor");
pub type Hashes = BTreeMap<String, String>;
pub type FileZip = ZipArchive<BufReader<File>>;
pub struct Checked {
    pub project: Project,
    pub events: Vec<Value>,
    pub hashes: Hashes,
}
pub struct Imported {
    pub checked: Checked,
    pub digest: String,
    pub kind: &'static str,
}
pub fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub fn sha_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}
fn reserved(x: &str) -> bool {
    let name = x.split('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(name.as_str(), "con" | "prn" | "nul" | "aux")
        || (name.len() == 4
            && (name.starts_with("com") || name.starts_with("lpt"))
            && name.as_bytes()[3].is_ascii_digit())
}
pub fn safe_path(name: &str) -> bool {
    name.chars().count() <= 1024
        && !name.chars().any(|c| c.is_control() || "\\:*?\"<>|".contains(c))
        && name.split('/').all(|p| !p.is_empty() && !p.ends_with([' ', '.']) && !reserved(p))
}
pub fn filename(name: &str, suffix: &str) -> String {
    let mut stem: String = name
        .chars()
        .take(110)
        .map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    stem = stem.trim_matches([' ', '.']).to_owned();
    if stem.is_empty() || reserved(&stem) {
        stem.insert_str(0, "문서_");
    }
    stem + suffix
}
pub fn member<R: Read + Seek>(z: &mut ZipArchive<R>, key: &str, max: u64) -> Result<Vec<u8>> {
    ensure!(safe_path(key), "허용되지 않는 내부 경로입니다.");
    let mut f = z.by_name(key).with_context(|| format!("ARBOR 내부 파일이 없습니다. {key}"))?;
    let n = f.size();
    ensure!(n <= max, "{key} 파일이 너무 큽니다.");
    let mut out = Vec::with_capacity(n.min(MIB) as usize);
    (&mut f).take(n + 1).read_to_end(&mut out)?;
    ensure!(out.len() as u64 == n, "압축 해제 크기가 다릅니다. {key}");
    Ok(out)
}
pub fn open_zip(path: &Path) -> Result<FileZip> {
    let f = File::open(path)?;
    ensure!(f.metadata()?.len() <= MAX_TOTAL, "ARBOR 파일이 2 GiB를 넘습니다.");
    Ok(ZipArchive::new(BufReader::new(f))?)
}
pub fn verify<R: Read + Seek>(z: &mut ZipArchive<R>) -> Result<Checked> {
    ensure!(
        (2..=20000).contains(&z.len()) && !z.has_duplicate_names(),
        "내부 파일 수가 잘못되었거나 경로가 중복됩니다."
    );
    let mut seen = HashSet::new();
    let mut total = 0;
    for i in 0..z.len() {
        let f = z.by_index_data(i)?;
        let name = f.name()?;
        ensure!(
            f.is_file()
                && !f.encrypted()
                && !f.name_raw().contains(&0)
                && safe_path(&name)
                && seen.insert(name.to_lowercase()),
            "잘못되었거나 중복된 ARBOR 경로입니다. {name}"
        );
        ensure!(
            f.size() <= MAX_TOTAL - total && f.size() <= f.compressed_size().saturating_mul(3000),
            "압축 크기 제한을 넘었습니다."
        );
        total += f.size();
    }
    ensure!(!z.has_overlapping_entries()?, "내부 파일 영역이 서로 겹칩니다.");
    z.validate_header_consistency()?;
    let mut manifest: Value = serde_json::from_slice(&member(z, "manifest.json", 16 * MIB)?)?;
    ensure!(
        manifest["format"] == "ARBOR" && matches!(manifest["schema_version"].as_u64(), Some(1..=3)),
        "지원하지 않는 매니페스트입니다."
    );
    let hashes: Hashes = serde_json::from_value(manifest["sha256"].take())?;
    ensure!(
        hashes.len() == z.len() - 1
            && !hashes.contains_key("manifest.json")
            && hashes.contains_key("project.json"),
        "내부 파일 목록이 다릅니다."
    );
    let mut data = Vec::new();
    for (name, expected) in &hashes {
        let mut f = z.by_name(name).with_context(|| format!("누락된 파일입니다. {name}"))?;
        let size = f.size();
        let mut hash = Sha256::new();
        if name == "project.json" {
            ensure!(size <= 64 * MIB, "프로젝트가 64 MiB를 넘습니다.");
            (&mut f).take(size + 1).read_to_end(&mut data)?;
            ensure!(data.len() as u64 == size, "프로젝트 크기가 다릅니다.");
            hash.update(&data);
        } else if let Some(key) =
            name.strip_prefix("editor/media/").filter(|s| s.ends_with(".svg") && media::MEDIA.is_match(s))
        {
            // History-only vectors must also be safe to load after a restore.
            ensure!(size <= 2 * MIB, "SVG가 2 MiB보다 큽니다.");
            let mut svg = Vec::with_capacity(size as usize);
            (&mut f).take(size + 1).read_to_end(&mut svg)?;
            ensure!(svg.len() as u64 == size, "{name} 크기가 다릅니다.");
            media::check_insert(key, &svg)?;
            hash.update(&svg);
        } else {
            ensure!(io::copy(&mut (&mut f).take(size + 1), &mut hash)? == size, "{name} 크기가 다릅니다.");
        }
        ensure!(format!("{:x}", hash.finalize()) == *expected, "내부 파일 SHA-256 불일치. {name}");
    }
    let (project, events) = Project::read(serde_json::from_slice(&data)?)?;
    ensure!(manifest["schema_version"] == project.schema_version, "매니페스트와 프로젝트 버전이 다릅니다.");
    let omitted = if project.schema_version >= 2 {
        let sources = page_source::sources(&project);
        ensure!(project.schema_version == 3 || !sources.is_empty(), "복원할 페이지 정보가 없습니다.");
        for (image, source) in &sources {
            let hash = hashes
                .get(source.path)
                .with_context(|| format!("페이지 원본이 없습니다. {}", source.path))?;
            ensure!(
                !seen.contains(*image) && source.sha256.is_none_or(|v| v == hash),
                "중복된 페이지 이미지 또는 잘못된 원본 해시입니다. {image}"
            );
        }
        sources
    } else {
        Default::default()
    };
    let required = |name: &str| -> Result<()> {
        ensure!(safe_path(name) && hashes.contains_key(name), "필수 자산이 없습니다. {name}");
        Ok(())
    };
    for p in project.pages.iter() {
        if !omitted.contains_key(p.image.as_str()) {
            required(&p.image)?;
        }
        required(&p.thumbnail)?;
    }
    for o in project.originals.iter() {
        required(o["path"].as_str().context("원본 경로가 없습니다.")?)?;
    }
    for r in project.regions.iter().chain(project.deleted_regions.iter()) {
        verify_region(z, &hashes, r)?;
    }
    Ok(Checked { project, events, hashes })
}
pub(crate) fn verify_region<R: Read + Seek>(
    z: &mut ZipArchive<R>,
    hashes: &Hashes,
    r: &crate::model::Region,
) -> Result<()> {
    let required = |name: &str| -> Result<()> {
        ensure!(safe_path(name) && hashes.contains_key(name), "필수 자산이 없습니다. {name}");
        Ok(())
    };
    let o = r.ocr();
    if !o.is_null() {
        ensure!(
            o.is_object()
                && (o["layout"].is_null() || o["layout"].is_object())
                && ["markdown", "raw_text"].iter().all(|&k| o[k].is_null() || o[k].is_string()),
            "OCR 원문 또는 배치 오류"
        );
        for k in ["crop", "raw_path", "markdown_path", "layout_path"] {
            required(o[k].as_str().context("OCR 파일 경로가 없습니다.")?)?;
        }
        let dir = o["asset_dir"].as_str().context("OCR 자산 경로가 없습니다.")?;
        let prefix = format!("{dir}/");
        ensure!(
            safe_path(dir)
                && hashes.range(prefix.clone()..).next().is_some_and(|(k, _)| k.starts_with(&prefix)),
            "OCR 자산 폴더가 없습니다."
        );
    }
    if let Some(b) = &r.box_structure {
        for item in &b.boxes {
            if let Some(path) = item.extra.get("crop_path").and_then(Value::as_str).filter(|s| !s.is_empty())
            {
                required(path)?;
            }
            if let Some(path) =
                item.extra.get("auxiliary_path").and_then(Value::as_str).filter(|s| !s.is_empty())
            {
                ensure!(safe_path(path), "잘못된 박스 보조 경로입니다.");
            }
        }
    }
    if !r.figures().is_null() {
        media::verify_vectors(z, hashes, r)?;
    }
    Ok(())
}
pub fn read_path(path: &Path) -> Result<Checked> {
    let mut f = File::open(path)?;
    let mut header = [0; 5];
    f.read_exact(&mut header)?;
    if &header == b"%PDF-" {
        return Ok(container::extract(path)?.1);
    }
    ensure!(&header[..4] == b"PK\x03\x04", "ZIP 또는 PDF형 ARBOR 파일을 선택하세요.");
    verify(&mut open_zip(path)?)
}
pub fn import(path: &Path, sources: &Path) -> Result<Imported> {
    let mut f = File::open(path)?;
    ensure!(f.metadata()?.len() <= MAX_TOTAL, "2 GiB 이하의 파일을 선택하세요.");
    let mut header = [0; 5];
    f.read_exact(&mut header)?;
    f.rewind()?;
    let mut temp = NamedTempFile::new_in(sources)?;
    let (checked, kind) = if &header == b"%PDF-" {
        let (raw, checked) = container::extract(path)?;
        temp.write_all(&raw)?;
        (checked, "PDF v2")
    } else {
        ensure!(&header[..4] == b"PK\x03\x04", "ARBOR 문서 형식이 아닙니다.");
        ensure!(io::copy(&mut f.take(MAX_TOTAL + 1), &mut temp)? <= MAX_TOTAL, "파일 크기가 바뀌었습니다.");
        let checked = verify(&mut open_zip(temp.path())?)?;
        let kind = match checked.project.schema_version {
            3 => "ZIP v3",
            2 => "ZIP v2",
            _ => "ZIP v1",
        };
        (checked, kind)
    };
    temp.as_file().sync_all()?;
    let digest = sha_file(temp.path())?;
    let dest = sources.join(format!("{digest}.zip"));
    if !dest.exists() || sha_file(&dest)? != digest {
        temp.persist(&dest)?;
    }
    Ok(Imported { checked, digest, kind })
}
pub fn atomic<F>(dest: &Path, expected: Option<&str>, write: F) -> Result<()>
where
    F: FnOnce(&mut File) -> Result<()>,
{
    let folder = dest.parent().filter(|s| !s.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut temp = NamedTempFile::new_in(folder).context("대상 폴더에 임시 파일을 만들 수 없습니다.")?;
    write(temp.as_file_mut())?;
    temp.as_file_mut().sync_all()?;
    if let Some(sha) = expected {
        ensure!(
            dest.exists() && sha_file(dest)? == sha,
            "다른 프로그램이 이 파일을 변경했습니다. 다른 이름으로 저장하세요."
        );
    }
    temp.persist(dest).context("파일을 교체할 수 없습니다. 열려 있는 파일인지 확인하세요.")?;
    Ok(())
}

pub fn add_member<W: Write + Seek>(out: &mut ZipWriter<W>, name: &str, bytes: &[u8]) -> Result<()> {
    add_compressed(out, name, bytes, 3)
}
fn add_compressed<W: Write + Seek>(
    out: &mut ZipWriter<W>,
    name: &str,
    bytes: &[u8],
    level: i64,
) -> Result<()> {
    out.start_file(
        name,
        SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(level)),
    )?;
    out.write_all(bytes)?;
    Ok(())
}
fn finish<W: Write + Seek>(mut out: ZipWriter<W>, hashes: Hashes, schema: u32) -> Result<W> {
    let m = json!({"format":"ARBOR","schema_version":schema,"created_at":now(),"project":"project.json","sha256":hashes});
    add_member(&mut out, "manifest.json", &serde_json::to_vec(&m)?)?;
    Ok(out.finish()?)
}
pub struct Snapshot {
    pub project: Project,
    pub events: Vec<Value>,
    pub source: PathBuf,
    pub source_digest: String,
    pub media: Vec<(String, Vec<u8>)>,
    pub history: Option<crate::library::PortableHistory>,
}
impl Snapshot {
    pub fn write_zip<W: Write + Seek>(&self, w: W, pdf: Option<&[u8]>) -> Result<W> {
        self.project.validate()?;
        ensure!(sha_file(&self.source)? == self.source_digest, "문서함 원본 파일의 체크섬이 달라졌습니다.");
        let mut src = open_zip(&self.source)?;
        let manifest: Value = serde_json::from_slice(&member(&mut src, "manifest.json", 16 * MIB)?)?;
        let previous: Hashes = serde_json::from_value(manifest["sha256"].clone())?;
        let omitted = page_source::sources(&self.project);
        let schema = crate::model::SCHEMA_VERSION;
        let mut upgraded;
        let project = if self.project.schema_version < schema {
            upgraded = self.project.clone();
            let processed = self
                .events
                .iter()
                .filter(|e| e["type"] == "ocr_math_breaks")
                .filter_map(|e| e["region_id"].as_str())
                .collect();
            crate::render::restore_math_lines(&mut upgraded, &processed);
            upgraded.schema_version = schema;
            upgraded.validate()?;
            &upgraded
        } else {
            &self.project
        };
        let mut p = serde_json::to_value(project)?;
        p["schema_version"] = json!(schema);
        p["job"] = Value::Null;
        p["exports"] = if pdf.is_some() {
            json!({"id":uid(),"pdf":"final.pdf","revision":self.project.revision})
        } else {
            Value::Null
        };
        let (raw, history) = if let Some(history) = &self.history {
            let (raw, data) = history.for_archive(p, &self.events)?;
            (raw, Some(data))
        } else {
            p["events"] = Value::Array(self.events.clone());
            (serde_json::to_vec(&p)?, None)
        };
        ensure!(raw.len() as u64 <= 64 * MIB, "이력을 포함한 프로젝트가 64 MiB를 초과합니다.");
        let mut out = ZipWriter::new(w);
        let mut hashes = Hashes::new();
        add_member(&mut out, "project.json", &raw)?;
        hashes.insert("project.json".into(), digest(&raw));
        if let Some(data) = &history {
            add_compressed(&mut out, portable::PATH, data, 9)?;
            hashes.insert(portable::PATH.into(), digest(data));
        }
        for (name, hash) in previous {
            if name == "project.json"
                || (name == portable::PATH && history.is_some())
                || name == "final.pdf"
                || name.starts_with("exports/")
                || omitted.contains_key(name.as_str())
            {
                continue;
            }
            out.raw_copy_file(src.by_name(&name)?)?;
            hashes.insert(name, hash);
        }
        let text = std::str::from_utf8(&raw)?;
        for (name, data) in &self.media {
            let key = format!("editor/media/{name}");
            if !hashes.contains_key(&key)
                && (text.contains(name) || self.history.as_ref().is_some_and(|h| h.media.contains(name)))
            {
                media::check_insert(name, data)?;
                add_member(&mut out, &key, data)?;
                hashes.insert(key, digest(data));
            }
        }
        if let Some(bytes) = pdf {
            add_member(&mut out, "final.pdf", bytes)?;
            hashes.insert("final.pdf".into(), digest(bytes));
        }
        finish(out, hashes, schema)
    }
    pub fn publish_zip(&self, dest: &Path, expected: Option<&str>) -> Result<()> {
        atomic(dest, expected, |f| {
            let f = self.write_zip(f, None)?;
            f.rewind()?;
            verify(&mut ZipArchive::new(BufReader::new(f))?)?;
            Ok(())
        })
    }
    pub fn publish_container(&self, pdf: &[u8], dest: &Path, expected: Option<&str>) -> Result<()> {
        let payload = self.write_zip(Cursor::new(Vec::new()), Some(pdf))?.into_inner();
        let raw = container::build(pdf, payload)?;
        atomic(dest, expected, |f| {
            f.write_all(&raw)?;
            Ok(())
        })
    }
}
pub fn blank(title: &str) -> Result<Vec<u8>> {
    ensure!(crate::model::single_line(title, 55), "문서 제목은 1~55자로 입력하세요.");
    let mut src = ZipArchive::new(Cursor::new(SAMPLE))?;
    let mut p: Value = serde_json::from_slice(&member(&mut src, "project.json", 64 * MIB)?)?;
    p["schema_version"] = json!(crate::model::SCHEMA_VERSION);
    p["pages"].as_array_mut().unwrap().truncate(1);
    p["pages"][0]["id"] = json!(uid());
    p["pages"][0]["source_name"] = json!(title);
    p["regions"] = json!([crate::model::Region::new(p["pages"][0]["id"].as_str().unwrap(), 0, "".into())]);
    p["id"] = json!(uid());
    p["name"] = json!(title);
    p["fields"]["title"] = json!(title);
    p["arbor_editor"]["subject"] = json!("수학");
    p["arbor_editor"]["subtitle"] = json!("");
    p["created_at"] = json!(now());
    p["updated_at"] = p["created_at"].clone();
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    let mut hashes = Hashes::new();
    for name in ["project.json", "pages/blank/page.png", "pages/blank/thumb.png"] {
        let raw =
            if name == "project.json" { serde_json::to_vec(&p)? } else { member(&mut src, name, 4 * MIB)? };
        add_member(&mut out, name, &raw)?;
        hashes.insert(name.into(), digest(&raw));
    }
    Ok(finish(out, hashes, crate::model::SCHEMA_VERSION)?.into_inner())
}
pub fn file_size(path: &Path) -> Result<u64> {
    Ok(fs::metadata(path)?.len())
}
