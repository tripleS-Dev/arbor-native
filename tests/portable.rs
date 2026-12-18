use anyhow::Result;
use arbor_native::{
    archive,
    boxes::BoxStructure,
    edit::{Edit, Structure},
    library::Library,
    media, uid,
};
use serde_json::{Value, json};
use std::{fs, io::Cursor};
use zip::{ZipArchive, ZipWriter};

const LOG: &str = "editor/history-v1.jsonl";

#[test]
fn both_containers_restore_deleted_questions_assets_and_metadata_without_original_library() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let zip = folder.path().join("편집.ARBOR");
    let pdf = folder.path().join("편집.arbor.pdf");
    let (name, image) = media::prepared(image::DynamicImage::new_rgba8(8, 5))?;
    let (unused, other) = media::prepared(image::DynamicImage::new_rgba8(7, 3))?;
    let mut expected = vec![];
    {
        let pc = tempfile::tempdir()?;
        let lib = Library::open(pc.path())?;
        let doc = lib.create("첫 문서", false)?;
        let mut p = doc.project.clone();
        expected.push(p.clone());
        lib.add_media(&doc.id, &name, &image)?;
        lib.add_media(&doc.id, &unused, &other)?;
        // Insert then remove a picture inside one typing group. Neither the
        // final document nor the public, coalesced event mentions the image.
        let token = uid();
        p.regions[0].set_text(format!("![그림]({name})"));
        p = lib.save_input(&doc.id, &p, Some(&token))?;
        expected.push(p.clone());
        p.regions[0].set_text("가😀 나다".into());
        p = lib.save_input(&doc.id, &p, Some(&token))?;
        expected.push(p.clone());
        let mut b = BoxStructure::new(&p.regions[0].text);
        b.change(None, Some(3..5))?;
        let q = &mut p.regions[0];
        q.box_structure = Some(b);
        q.info.score = Some(8);
        q.info.reviewed = true;
        q.info.note = "지도용 메모".into();
        q.info.style.insert("bold".into(), json!(true));
        q.info.style.insert("size".into(), json!(11.3));
        p.set_title("중간 버전");
        p.settings.footer = "학습지".into();
        p.options.watermark = Some(true);
        p = lib.save(&doc.id, &p, "MCP", None)?;
        expected.push(p.clone());
        p.regions[0].set_text("각😃 나다".into());
        p = lib.save(&doc.id, &p, "편집기", None)?;
        expected.push(p.clone());
        let key = p.regions[0].id.clone();
        for action in ["duplicate", "move", "delete"] {
            let op = Structure::new(action, Some(key.clone()), Some(2));
            p =
                lib.edit(&doc.id, p.revision, &Edit { structure: Some(op), ..Default::default() }, "편집기")?;
            expected.push(p.clone());
        }
        p = lib.edit(
            &doc.id,
            p.revision,
            &Edit { template_id: Some("modern".into()), ..Default::default() },
            "MCP",
        )?;
        expected.push(p.clone());
        p = lib.restore(&doc.id, p.revision, expected[2].revision, "편집기")?;
        expected.push(p.clone());
        let snapshot = lib.snapshot(&doc.id, p.revision)?;
        assert!(!serde_json::to_string(&snapshot.events)?.contains(&name));
        snapshot.publish_zip(&zip, None)?;
        let (bytes, _) = arbor_native::container::decode(include_bytes!("sample-v2.arbor"))?;
        let view = archive::member(&mut ZipArchive::new(Cursor::new(bytes))?, "final.pdf", archive::MAX_PDF)?;
        snapshot.publish_container(&view, &pdf, None)?;
    }
    for (i, path) in [zip, pdf].iter().enumerate() {
        let lib = Library::open(folder.path().join(format!("pc-{i}")))?;
        let doc = lib.import(path)?;
        for p in &expected {
            assert_eq!(&lib.project(&doc.id, Some(p.revision))?, p);
        }
        let versions = lib.history(&doc.id, 0, None)?;
        assert_eq!(versions["items"][0]["revision"], doc.project.revision);
        let restored = lib.restore(&doc.id, doc.project.revision, expected[1].revision, "편집기")?;
        assert_eq!(doc.assets.figure(&restored.regions[0], &name)?.data, image);
        assert!(doc.assets.get(&format!("editor/media/{unused}")).is_err());
        let again = folder.path().join(format!("again-{i}.ARBOR"));
        lib.snapshot(&doc.id, restored.revision)?.publish_zip(&again, None)?;
        let copy = lib.import(&again)?;
        assert_eq!(copy.project, restored);
        assert_eq!(lib.project(&copy.id, Some(expected[7].revision))?, expected[7]);
        assert_eq!(copy.assets.figure(&restored.regions[0], &name)?.data, image);
    }
    Ok(())
}

fn pseudo_random(len: usize, mut seed: u64) -> String {
    (0..len)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (b'!' + (seed % 90) as u8) as char
        })
        .collect()
}

#[test]
fn large_repeated_text_uses_compact_history_and_does_not_stack_on_reexport() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let lib = Library::open(tmp.path().join("a"))?;
    let doc = lib.create("긴 본문", false)?;
    let mut p = doc.project;
    let first = p.revision;
    let text = pseudo_random(95_000, 444);
    for i in 0..80 {
        p.regions[0].set_text(format!("{text}{i}"));
        p = lib.save(&doc.id, &p, "MCP", None)?;
    }
    let mut snapshot = lib.snapshot(&doc.id, p.revision)?;
    let plain = tmp.path().join("base.ARBOR");
    let data = tmp.path().join("data.ARBOR");
    snapshot.publish_zip(&data, None)?;
    snapshot.history = None;
    snapshot.events.retain(|e| e["type"] != "editor_changed");
    snapshot.publish_zip(&plain, None)?;
    let growth = fs::metadata(&data)?.len() - fs::metadata(&plain)?.len();
    println!("80 edits to 95k text: {growth} bytes of additional history");
    assert!(growth < 250_000);
    let other = Library::open(tmp.path().join("b"))?;
    let loaded = other.import(&data)?;
    let saved = other.snapshot(&loaded.id, p.revision)?;
    assert_eq!(saved.events, lib.snapshot(&doc.id, p.revision)?.events);
    let again = tmp.path().join("again.ARBOR");
    saved.publish_zip(&again, None)?;
    assert!(fs::metadata(&data)?.len().abs_diff(fs::metadata(&again)?.len()) < 100);
    let prev = other.restore(&loaded.id, p.revision, first + 41, "편집기")?;
    assert_eq!(prev.regions[0].text, format!("{text}40"));
    Ok(())
}

#[test]
fn invalid_delta_with_recomputed_manifest_does_not_commit_partial_history() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let lib = Library::open(tmp.path())?;
    let mut d = lib.create("손상 검사", false)?;
    d.project.regions[0].set_text("원문".into());
    let p = lib.save(&d.id, &d.project, "MCP", None)?;
    let path = tmp.path().join("작업.ARBOR");
    lib.snapshot(&d.id, p.revision)?.publish_zip(&path, None)?;
    let mut src = archive::open_zip(&path)?;
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    let mut manifest: Value =
        serde_json::from_slice(&archive::member(&mut src, "manifest.json", archive::MIB)?)?;
    let raw = String::from_utf8(archive::member(&mut src, LOG, archive::MIB)?)?;
    assert!(raw.contains(",0,0,\"원문\""));
    let broken = raw.replace(",0,0,\"원문\"", ",1,999,\"원문\"");
    for i in 0..src.len() {
        let f = src.by_index(i)?;
        if !matches!(f.name()?.as_ref(), LOG | "manifest.json") {
            out.raw_copy_file(f)?;
        }
    }
    archive::add_member(&mut out, LOG, broken.as_bytes())?;
    manifest["sha256"][LOG] = json!(archive::digest(broken.as_bytes()));
    archive::add_member(&mut out, "manifest.json", &serde_json::to_vec(&manifest)?)?;
    let bad = tmp.path().join("broken.ARBOR");
    fs::write(&bad, out.finish()?.into_inner())?;
    assert!(lib.import(&bad).is_err());
    assert_eq!(lib.list(false)?.len(), 1);
    assert_eq!(lib.project(&d.id, None)?, p);
    Ok(())
}

#[test]
fn over_ten_mb_preserves_every_revision_in_both_containers() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let lib = Library::open(tmp.path())?;
    let d = lib.create("용량 검사", false)?;
    let mut p = d.project;
    let path = tmp.path().join("보호.ARBOR");
    lib.snapshot(&d.id, p.revision)?.publish_zip(&path, None)?;
    let sha = archive::sha_file(&path)?;
    let first = p.revision;
    for seed in 1..=135 {
        p.regions[0].set_text(pseudo_random(99_000, seed));
        p = lib.save(&d.id, &p, "편집기", None)?;
    }
    let snap = lib.snapshot(&d.id, p.revision)?;
    snap.publish_zip(&path, Some(&sha))?;
    let bytes = archive::open_zip(&path)?.by_name(LOG)?.compressed_size();
    println!("Compressed native log: {bytes} bytes");
    assert!(bytes > 10 * archive::MIB);
    let pdf = tmp.path().join("대용량.arbor.pdf");
    let (payload, _) = arbor_native::container::decode(include_bytes!("sample-v2.arbor"))?;
    let view = archive::member(&mut ZipArchive::new(Cursor::new(payload))?, "final.pdf", archive::MAX_PDF)?;
    snap.publish_container(&view, &pdf, None)?;
    for (i, file) in [path, pdf].iter().enumerate() {
        let other = Library::open(tmp.path().join(format!("other-{i}")))?;
        let doc = other.import(file)?;
        assert_eq!(doc.project, p);
        for rev in first..=p.revision {
            assert_eq!(other.project(&doc.id, Some(rev))?, lib.project(&d.id, Some(rev))?);
            let key = format!("v{rev}");
            assert_eq!(other.event(&doc.id, &key)?, lib.event(&d.id, &key)?);
        }
        let back = other.restore(&doc.id, p.revision, first + 12, "편집기")?;
        assert_eq!(back.regions[0].text, pseudo_random(99_000, 12));
    }
    Ok(())
}

#[test]
fn long_pastes_and_repeated_restores_share_the_same_text() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let lib = Library::open(tmp.path().join("pc1"))?;
    let d = lib.create("되돌리기 반복", false)?;
    let mut p = d.project;
    let first = p.revision;
    let texts = [pseudo_random(90_000, 555), pseudo_random(90_000, 777)];
    for text in &texts {
        p.regions[0].set_text(text.clone());
        p = lib.save(&d.id, &p, "편집기", None)?;
    }
    for i in 0..8 {
        p = lib.restore(&d.id, p.revision, first + 1 + i % 2, "편집기")?;
    }
    let path = tmp.path().join("반복.ARBOR");
    lib.snapshot(&d.id, p.revision)?.publish_zip(&path, None)?;
    let mut z = archive::open_zip(&path)?;
    assert!(z.by_name(LOG)?.compressed_size() < 100_000);
    let other = Library::open(tmp.path().join("pc2"))?;
    let copy = other.import(&path)?;
    for n in first..=p.revision {
        assert_eq!(other.project(&copy.id, Some(n))?, lib.project(&d.id, Some(n))?);
    }
    Ok(())
}
