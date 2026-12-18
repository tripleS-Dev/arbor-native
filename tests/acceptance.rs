use anyhow::Result;
use arbor_native::{
    archive::{self, Snapshot},
    boxes::BoxStructure,
    model::Project,
};
use std::{
    io::{Cursor, Write},
    path::Path,
};
use zip::ZipArchive;

const V1: &[u8] = include_bytes!("../assets/sample.arbor");
const V2: &[u8] = include_bytes!("sample-v2.arbor");
fn sample() -> Project {
    archive::verify(&mut ZipArchive::new(Cursor::new(V1)).unwrap()).unwrap().project
}

#[test]
fn imported_and_edited_sizes_are_stored_in_tenths() -> Result<()> {
    use arbor_native::{edit::Edit, model::font_size_pt};
    use serde_json::json;
    for tenth in 70..=360 {
        let size = f64::from(tenth) / 10.;
        assert_eq!(font_size_pt(size), size);
    }
    let mut raw = serde_json::to_value(sample())?;
    raw["events"] = json!([]);
    raw["arbor_editor"]["style"]["size"] = json!(11.99);
    raw["arbor_editor"]["preset"]["size"] = json!(9.999);
    raw["regions"][0]["arbor_editor"]["style"]["size"] = json!(8.54);
    let (p, _) = Project::read(raw)?;
    assert_eq!(p.settings.style.size, 11.9);
    assert_eq!(p.settings.preset.as_ref().unwrap().size, 9.9);
    assert_eq!(p.regions[0].info.style["size"], 8.5);
    let edit: Edit = serde_json::from_value(json!({
        "style":{"size":10.89},
        "questions":[{"id":p.regions[1].id,"style":{"size":7.099}}]
    }))?;
    let updated = edit.apply(&p, &[])?;
    let saved = serde_json::to_value(&updated)?;
    assert_eq!(saved["arbor_editor"]["style"]["size"], 10.8);
    assert_eq!(saved["regions"][0]["arbor_editor"]["style"]["size"], 8.5);
    assert_eq!(saved["regions"][1]["arbor_editor"]["style"]["size"], 7.0);
    assert_eq!(serde_json::from_value::<Project>(saved)?, updated);
    for bad in [json!(36.01), json!(6.999), json!("8.54")] {
        let edit: Edit = serde_json::from_value(json!({"style":{"size":bad}}))?;
        assert!(edit.apply(&p, &[]).is_err());
    }
    Ok(())
}

#[test]
fn svg_paint_order_preserves_the_security_boundary() {
    use arbor_native::media::prepared_svg;
    let svg = |attrs: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50"><text {attrs}>A</text></svg>"#
        )
        .into_bytes()
    };
    for order in ["stroke", "stroke fill", "normal", "fill markers stroke"] {
        let bytes = svg(&format!(r#"paint-order="{order}""#));
        assert_eq!(prepared_svg(bytes.clone()).unwrap().1, bytes);
    }
    for attrs in [
        r#"paint-order="stroke stroke""#,
        r#"paint-order="url(https://invalid.example/)""#,
        r#"paint-order="url(#local)""#,
        r#"paint-order="stroke" onload="run()""#,
        r#"paint-order="fill" style="fill:red""#,
        r#"paint-order="fill" href="file:///private""#,
        r#"paint-order="stroke" fill="url(//invalid.example)""#,
    ] {
        assert!(prepared_svg(svg(attrs)).is_err(), "{attrs}");
    }
}

#[test]
fn import_export_legacy() -> Result<()> {
    let v1 = sample();
    assert_eq!(v1.title(), "지수와 로그 단원평가");
    assert_eq!(v1.regions.len(), 12);
    let (data, old) = arbor_native::container::decode(V2)?;
    assert_eq!(old.project.regions.len(), 12);
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("첨부.zip");
    std::fs::write(&path, &data)?;
    let mut snapshot = Snapshot {
        project: old.project,
        events: old.events,
        source: path,
        source_digest: archive::digest(&data),
        media: vec![],
        history: None,
    };
    let mut z = ZipArchive::new(Cursor::new(data))?;
    let pdf = archive::member(&mut z, "final.pdf", archive::MAX_PDF)?;
    let wrapper = tmp.path().join("PDF형.ARBOR");
    snapshot.publish_container(&pdf, &wrapper, None)?;
    assert_eq!(archive::read_path(&wrapper)?.project.regions.len(), 12);
    snapshot.project.regions[0].set_text("한글 😀 $x^2$".into());
    let dest = tmp.path().join("작업.ARBOR");
    snapshot.publish_zip(&dest, None)?;
    let again = archive::read_path(&dest)?;
    assert_eq!(again.project.regions[0].text, "한글 😀 $x^2$");
    for (name, hash) in &old.hashes {
        if name != "project.json" && name != "final.pdf" {
            assert_eq!(again.hashes.get(name), Some(hash));
        }
    }
    assert!(!again.hashes.contains_key("final.pdf"));
    let mut changed = std::fs::OpenOptions::new().append(true).open(&dest)?;
    changed.write_all(b"outside")?;
    drop(changed);
    let before = std::fs::read(&dest)?;
    assert!(snapshot.publish_zip(&dest, Some("old")).is_err());
    assert_eq!(before, std::fs::read(&dest)?);
    Ok(())
}
#[test]
fn new_project_and_paths() -> Result<()> {
    let seed = archive::blank("새 시험지")?;
    let doc = archive::verify(&mut ZipArchive::new(Cursor::new(seed))?)?;
    assert_eq!(doc.project.title(), "새 시험지");
    assert_eq!(doc.project.regions.len(), 1);
    assert!(doc.project.validate_output().is_err());
    assert!(!doc.hashes.keys().any(|n| n.starts_with("editor/media/")));
    for bad in [
        "", ".", "../a", "a/../b", "/root", "a//b", "a\\b", "C:1.png", "nul.txt", "com3.txt", "a.", "aux ",
        "a/\0",
    ] {
        assert!(!archive::safe_path(bad), "{bad}");
    }
    assert!(archive::safe_path("ocr/2026/수학 1.png"));
    Ok(())
}
#[test]
fn unicode_box_offsets() -> Result<()> {
    let mut b = BoxStructure::new("가😀 나다 $x^2$");
    b.change(None, Some(3..5))?;
    assert!(b.change(None, Some(7..9)).is_err());
    assert!(b.change(None, Some(4..6)).is_err());
    b.rebase("가😀 나다 $x^2$", "앞가😀 나다 $x^2$");
    assert_eq!(b.active().as_slice(), std::slice::from_ref(&(4..6)));
    b.rebase("앞가😀 나다 $x^2$", "앞가😀 나라마다 $x^2$");
    assert_eq!(b.active().as_slice(), std::slice::from_ref(&(4..8)));
    b.rebase("앞가😀 나라마다 $x^2$", "앞가😀 $x^2$");
    assert!(b.active().is_empty());
    Ok(())
}

#[test]
#[ignore = "set ARBOR_CORPUS to a local directory of ARBOR samples for read-only compatibility checks"]
fn corpus() -> Result<()> {
    fn collect(d: &Path, out: &mut Vec<std::path::PathBuf>) -> Result<()> {
        for entry in std::fs::read_dir(d)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                collect(&entry.path(), out)?;
            } else if entry.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("arbor")) {
                out.push(entry.path());
            }
        }
        Ok(())
    }
    let mut files = vec![];
    collect(Path::new(&std::env::var("ARBOR_CORPUS")?), &mut files)?;
    assert!(!files.is_empty());
    files.sort();
    let (mut ok, mut questions) = (0, 0);
    for (i, path) in files.iter().enumerate() {
        match archive::read_path(path) {
            Ok(c) => {
                ok += 1;
                questions += c.project.regions.len();
            }
            Err(e) => eprintln!("#{} {e:#}", i + 1),
        }
    }
    println!("Validated {ok}/{} archives, {questions} regions", files.len());
    assert_eq!(ok, files.len());
    Ok(())
}
