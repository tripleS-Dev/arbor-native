use anyhow::Result;
use arbor_native::{archive, library::Library, media, render::Engine};
use serde_json::{Value, json};
use std::{collections::BTreeMap, io::Cursor, sync::Arc};
use zip::{ZipArchive, ZipWriter};

const ORIGINAL: &str = "originals/upload.PNG";
const THUMB: &str = "pages/blank/thumb.png";

fn fixture() -> Result<(Value, BTreeMap<String, Vec<u8>>)> {
    let mut seed = ZipArchive::new(Cursor::new(archive::blank("혼합 문서")?))?;
    let mut p: Value = serde_json::from_slice(&archive::member(&mut seed, "project.json", archive::MIB)?)?;
    let mut pixels = image::RgbaImage::new(2, 2);
    pixels.put_pixel(0, 0, image::Rgba([255, 0, 0, 128]));
    let png = media::png(&pixels.into())?;
    p["schema_version"] = json!(2);
    p["originals"] = json!([{"id":"scan","path":ORIGINAL,"sha256":archive::digest(&png),
        "page_count":1,"selected_pages":[1]}]);
    let page = &mut p["pages"][0];
    page["image"] = json!(format!("pages/{}/page.png", page["id"].as_str().unwrap()));
    page["original_id"] = json!("scan");
    page["transform"] = json!({"mode":"contain_white_padding","original_size":[2,2],"content_width":2,"content_height":2,"pad_x":1239,"pad_y":1753});
    page["custom"] = json!("preserve");
    let mut corrected = page.clone();
    let id = arbor_native::uid();
    let image = format!("pages/{id}/page.png");
    corrected["id"] = json!(id);
    corrected["image"] = json!(image);
    corrected["transform"]["preprocessing"] = json!({"applied":true});
    p["pages"].as_array_mut().unwrap().push(corrected);
    p["regions"][0]["editor_created"] = json!(false);
    p["regions"][0]["xyxy"] = json!([1239.1, 1753.2, 1240.5, 1754.8]);
    let files = BTreeMap::from([
        (ORIGINAL.into(), png),
        (THUMB.into(), archive::member(&mut seed, THUMB, archive::MIB)?),
        (image, archive::member(&mut seed, "pages/blank/page.png", archive::MIB)?),
    ]);
    Ok((p, files))
}

fn pack(p: &Value, files: &BTreeMap<String, Vec<u8>>, schema: u32) -> Result<Vec<u8>> {
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    let project = serde_json::to_vec(p)?;
    archive::add_member(&mut out, "project.json", &project)?;
    let mut hashes = json!({"project.json":archive::digest(&project)});
    for (path, data) in files {
        archive::add_member(&mut out, path, data)?;
        hashes[path] = json!(archive::digest(data));
    }
    let manifest = json!({"format":"ARBOR","schema_version":schema,"sha256":hashes});
    archive::add_member(&mut out, "manifest.json", &serde_json::to_vec(&manifest)?)?;
    Ok(out.finish()?.into_inner())
}

#[test]
fn mixed_pages_and_transparent_original() -> Result<()> {
    let (mut p, mut files) = fixture()?;
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("입력.ARBOR");
    let out = temp.path().join("작업.ARBOR");
    let omitted = p["pages"][0]["image"].as_str().unwrap().to_owned();
    let kept = p["pages"][1]["image"].as_str().unwrap().to_owned();
    // Begin with a complete v1 ZIP, then open the compact copy.
    p["schema_version"] = json!(1);
    files.insert(omitted.clone(), files[&kept].clone());
    std::fs::write(&path, pack(&p, &files, 1)?)?;
    let lib = Library::open(temp.path())?;
    let old = lib.import(&path)?;
    let mut edited = old.project.clone();
    edited.set_title("경량 변환 전 수정");
    let saved = lib.save(&old.id, &edited, "편집기", None)?;
    lib.snapshot(&old.id, saved.revision)?.publish_zip(&out, None)?;
    let doc = lib.import(&out)?;
    assert_eq!(doc.project.schema_version, 3);
    let initial = lib.project(&doc.id, Some(old.project.revision))?;
    assert_eq!(initial.title(), old.project.title());
    assert_eq!(initial.schema_version, 3);
    assert_eq!(doc.assets.source(&initial, &initial.regions[0])?.to_rgb8().dimensions(), (2, 2));
    assert_eq!(doc.project.pages[0].extra["custom"], "preserve");
    let q = &doc.project.regions[0];
    let crop = doc.assets.source(&doc.project, q)?.into_rgb8();
    assert_eq!(crop.dimensions(), (2, 2));
    assert_eq!(crop.get_pixel(0, 0).0, [255, 127, 127]);
    assert_eq!(crop.get_pixel(1, 1).0, [255; 3]);
    let mut second = q.clone();
    second.page_id = doc.project.pages[1].id.clone();
    assert_eq!(doc.assets.source(&doc.project, &second)?.into_rgb8().get_pixel(0, 0).0, [255; 3]);
    lib.snapshot(&doc.id, doc.project.revision)?.publish_zip(&out, None)?;
    let checked = archive::read_path(&out)?;
    assert!(!checked.hashes.contains_key(&omitted));
    for path in [ORIGINAL, THUMB, &kept] {
        assert_eq!(checked.hashes[path], archive::digest(&files[path]));
    }
    Ok(())
}

#[test]
fn reject_inconsistent_compact_assets() -> Result<()> {
    let (p, files) = fixture()?;
    let check = |p: &Value, files: &BTreeMap<String, Vec<u8>>, schema| {
        archive::verify(&mut ZipArchive::new(Cursor::new(pack(p, files, schema)?))?)
    };
    check(&p, &files, 2)?;
    assert!(check(&p, &files, 1).is_err());
    let mut old = p.clone();
    old["schema_version"] = json!(1);
    assert!(check(&old, &files, 1).is_err());
    for (pointer, val) in [
        ("/schema_version", json!(2.0)),
        ("/originals/0/sha256", json!("wrong")),
        ("/originals/0/selected_pages", json!([2])),
        ("/pages/0/source_page", json!(0)),
        ("/pages/0/source_page", json!(1.0)),
        ("/pages/0/source_page", json!(2)),
        ("/pages/0/transform/mode", json!("stretch")),
    ] {
        let mut bad = p.clone();
        *bad.pointer_mut(pointer).unwrap() = val;
        assert!(check(&bad, &files, 2).is_err(), "{pointer}");
    }
    for key in [THUMB, ORIGINAL, p["pages"][1]["image"].as_str().unwrap()] {
        let mut missing = files.clone();
        missing.remove(key);
        assert!(check(&p, &missing, 2).is_err(), "{key}");
    }
    let omitted = p["pages"][0]["image"].as_str().unwrap();
    for key in [omitted.to_owned(), omitted.to_ascii_uppercase()] {
        let mut extra = files.clone();
        extra.insert(key, files[THUMB].clone());
        assert!(check(&p, &extra, 2).is_err());
    }
    Ok(())
}

#[test]
#[ignore = "set ARBOR_V2_CORPUS to the folder with the migration guide's PDF samples"]
fn compact_pdf_samples() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let lib = Library::open(temp.path())?;
    let mut count = 0;
    for item in std::fs::read_dir(std::env::var("ARBOR_V2_CORPUS")?)? {
        let path = item?.path();
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("arbor")) {
            continue;
        }
        let mut doc = lib.import(&path)?;
        let p = &mut doc.project;
        assert_eq!(p.schema_version, 3);
        let mut q = p.regions[0].clone();
        let ocr = doc.assets.source(p, &q)?.into_luma8();
        Arc::make_mut(&mut q.extra).insert("ocr_stale".into(), json!(true));
        let restored = doc.assets.source(p, &q)?.into_luma8();
        assert_eq!(ocr.dimensions(), restored.dimensions());
        // Compare downsampled ink patterns, allowing for renderer antialiasing.
        let small = |img: &image::GrayImage| image::imageops::thumbnail(img, 64, 32);
        let a = small(&ocr);
        let b = small(&restored);
        let ink: u64 = a.iter().map(|x| (255 - x) as u64).sum();
        let diff: u64 = a.iter().zip(b.iter()).map(|(x, y)| x.abs_diff(*y) as u64).sum();
        println!(
            "{} pages, {} questions, first crop {:?}, ink difference {diff}/{ink}",
            p.pages.len(),
            p.regions.len(),
            ocr.dimensions()
        );
        assert!(diff * 2 < ink);
        Arc::make_mut(&mut q.extra).remove("ocr");
        assert_eq!(doc.assets.source(p, &q)?.into_luma8(), restored);

        p.set_title("경량 문서 편집 확인");
        let edited = lib.save(&doc.id, p, "편집기", None)?;
        let snap = lib.snapshot(&doc.id, edited.revision)?;
        let zip = temp.path().join("작업.ARBOR");
        snap.publish_zip(&zip, None)?;
        let checked = archive::read_path(&zip)?;
        assert_eq!(checked.project.schema_version, 3);
        assert_eq!(checked.project.regions, edited.regions);
        assert_eq!(checked.project.originals, edited.originals);
        assert_eq!(checked.events, snap.events);
        let book = Engine::default().compose(&edited, &doc.assets)?;
        let pdf = book.pdf(&edited)?;
        let wrapper = temp.path().join("최종.ARBOR");
        snap.publish_container(&pdf, &wrapper, None)?;
        let final_doc = archive::read_path(&wrapper)?;
        assert_eq!(final_doc.project.title(), edited.title());
        assert_eq!(final_doc.project.schema_version, 3);
        let other = Library::open(temp.path().join("second-pc"))?;
        let copy = other.import(&wrapper)?;
        let restored = other.restore(&copy.id, edited.revision, edited.revision - 1, "편집기")?;
        assert_eq!(restored.title(), archive::read_path(&path)?.project.title());
        assert_eq!(copy.assets.source(&restored, &restored.regions[0])?.to_luma8(), ocr);
        for (key, hash) in checked.hashes {
            if key != "project.json" {
                assert_eq!(final_doc.hashes.get(&key), Some(&hash));
            }
        }
        count += 1;
    }
    assert!(count > 0);
    Ok(())
}

#[test]
fn edited_math_survives_arbor_roundtrip_without_rearming_ocr() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let lib = Library::open(folder.path())?;
    let (mut p, mut files) = fixture()?;
    let original = "함수\n$$f(x)=x^3+ax^2+bx+c+d+e$$\n의 값을 구하시오.";
    files.insert("ocr/crop.png".into(), files[ORIGINAL].clone());
    files.insert("ocr/raw.txt".into(), original.as_bytes().to_vec());
    files.insert("ocr/source.md".into(), original.as_bytes().to_vec());
    files.insert("ocr/layout.json".into(), b"{}".to_vec());
    let ocr = json!({"raw_text":original,"crop":"ocr/crop.png","asset_dir":"ocr",
        "raw_path":"ocr/raw.txt","markdown_path":"ocr/source.md","layout_path":"ocr/layout.json"});
    p["regions"][0]["text"] = json!(original);
    p["regions"][0]["ocr"] = ocr.clone();
    p["regions"][0]["ocr"]["math_breaks_pending"] = json!(true);
    let input = folder.path().join("new.arbor");
    std::fs::write(&input, pack(&p, &files, 2)?)?;
    let doc = lib.import(&input)?;
    assert_eq!(doc.project.schema_version, 3);
    assert_eq!(doc.project.regions[0].ocr(), &ocr);
    let pending = doc.project.clone();
    let mut saved = pending.clone();
    let inline = original.replace("\n$$", " $$").replace("$$\n", "$$");
    saved.regions[0].set_text(inline.clone());
    let edited = lib.save_input(&doc.id, &saved, None)?;
    let path = folder.path().join("edited.arbor");
    lib.snapshot(&doc.id, edited.revision)?.publish_zip(&path, None)?;
    let reopened = lib.import(&path)?;
    let q = &reopened.project.regions[0];
    assert_eq!(q.text, inline);
    assert_eq!(q.ocr(), &ocr);
    assert_eq!(lib.project(&reopened.id, Some(pending.revision))?, pending);
    Ok(())
}

#[test]
fn legacy_math_is_migrated_once() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let lib = Library::open(folder.path())?;
    let (mut p, mut files) = fixture()?;
    let raw = "함수🎋 $$x$$의 값\n긴 식 $a+b+c+d+e+f+g+h+i+j+k+l+m+n$의 값\n(가) $$a$$의 값\n$x$, $y$";
    files.insert("ocr/crop.png".into(), files[ORIGINAL].clone());
    files.insert("ocr/raw.txt".into(), raw.as_bytes().to_vec());
    files.insert("ocr/source.md".into(), raw.as_bytes().to_vec());
    files.insert("ocr/layout.json".into(), b"{}".to_vec());
    p["regions"][0]["text"] = json!(raw);
    p["regions"][0]["ocr"] = json!({"raw_text":raw,"crop":"ocr/crop.png","asset_dir":"ocr",
        "raw_path":"ocr/raw.txt","markdown_path":"ocr/source.md","layout_path":"ocr/layout.json"});
    let input = folder.path().join("legacy.arbor");
    let bytes = pack(&p, &files, 2)?;
    std::fs::write(&input, &bytes)?;
    let doc = lib.import(&input)?;
    assert_eq!(std::fs::read(&input)?, bytes);
    let mut saved = doc.project;
    assert_eq!(
        saved.regions[0].text,
        "함수🎋 \n$$x$$\n의 값\n긴 식 \n$a+b+c+d+e+f+g+h+i+j+k+l+m+n$\n의 값\n(가) $$a$$의 값\n$x$, $y$"
    );
    assert_eq!(saved.regions[0].ocr()["raw_text"], raw);
    assert_eq!(lib.project(&doc.id, Some(saved.revision - 1))?.regions[0].text, raw);
    saved.regions[0].set_text(raw.into());
    let edited = lib.save_input(&doc.id, &saved, None)?;
    assert_eq!(lib.open_for_editing(&doc.id)?.project, edited);
    let path = folder.path().join("converted.arbor");
    lib.snapshot(&doc.id, edited.revision)?.publish_zip(&path, None)?;
    assert_eq!(lib.import(&path)?.project.regions[0].text, raw);
    Ok(())
}

#[test]
fn v3_preserves_inline_source_in_zip_and_pdf() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let lib = Library::open(folder.path())?;
    let mut blank = ZipArchive::new(Cursor::new(archive::blank("v3")?))?;
    let mut p: Value = serde_json::from_slice(&archive::member(&mut blank, "project.json", archive::MIB)?)?;
    assert_eq!(p["schema_version"], 3);
    let files = BTreeMap::from([
        (THUMB.into(), archive::member(&mut blank, THUMB, archive::MIB)?),
        ("pages/blank/page.png".into(), archive::member(&mut blank, "pages/blank/page.png", archive::MIB)?),
    ]);
    let raw = r"함수 $$x$$와 \[y\]의 값";
    p["regions"][0]["text"] = json!(raw);
    let path = folder.path().join("new.arbor");
    std::fs::write(&path, pack(&p, &files, 3)?)?;
    let d = lib.import(&path)?;
    assert_eq!(d.project.regions[0].text, raw);
    assert_eq!(d.project.revision, p["revision"].as_u64().unwrap());
    let pdf = Engine::default().compose(&d.project, &d.assets)?.pdf(&d.project)?;
    let hybrid = folder.path().join("new.arbor.pdf");
    lib.snapshot(&d.id, d.project.revision)?.publish_container(&pdf, &hybrid, None)?;
    let copy = lib.import(&hybrid)?;
    assert_eq!(copy.project, d.project);
    p["schema_version"] = json!(1);
    std::fs::write(&path, pack(&p, &files, 1)?)?;
    let old = lib.import(&path)?;
    assert_eq!(old.project.schema_version, 3);
    assert_eq!(old.project.regions[0].text, "함수 \n$$x$$\n와 \n\\[y\\]\n의 값");
    assert_eq!(lib.project(&old.id, Some(old.project.revision - 1))?.schema_version, 1);
    Ok(())
}

#[test]
fn cli_checks_original_schema_and_upgrades_imports_and_exports() -> Result<()> {
    use std::process::Command;
    let temp = tempfile::tempdir()?;
    let cli = |op: &str, paths: &[&std::path::Path]| -> Result<Value> {
        let out = Command::new(env!("CARGO_BIN_EXE_arbor-cli"))
            .env("ARBOR_NATIVE_DATA", temp.path().join("library"))
            .arg(op)
            .args(paths)
            .output()?;
        anyhow::ensure!(out.status.success(), "{op}: {}", String::from_utf8_lossy(&out.stderr));
        Ok(serde_json::from_slice(&out.stdout)?)
    };
    let (mut p, files) = fixture()?;
    p["regions"][0]["text"] = json!("함수 $$x$$의 값");
    let compact = temp.path().join("경량.arbor");
    std::fs::write(&compact, pack(&p, &files, 2)?)?;
    for (version, path) in [
        (1, std::path::Path::new("assets/sample.arbor")),
        (2, compact.as_path()),
        (3, std::path::Path::new("examples/math-v3.arbor")),
    ] {
        let hash = archive::sha_file(path)?;
        assert_eq!(cli("check", &[path])?["schema_version"], version);
        assert_eq!(cli("import", &[path])?["schema_version"], 3);
        for suffix in ["arbor", "arbor.pdf"] {
            let target = temp.path().join(format!("from-{version}.{suffix}"));
            let report = cli("export", &[path, &target])?;
            assert_eq!(report["sha256"], archive::sha_file(&target)?);
            assert_eq!(cli("check", &[&target])?["schema_version"], 3);
            let after = archive::read_path(&target)?.project;
            if version == 2 {
                assert_eq!(after.regions[0].text, "함수 \n$$x$$\n의 값");
            }
            if version == 3 {
                assert_eq!(after.regions, archive::read_path(path)?.project.regions);
            }
        }
        assert_eq!(archive::sha_file(path)?, hash);
    }
    Ok(())
}
