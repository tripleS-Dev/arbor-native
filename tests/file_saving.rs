use anyhow::Result;
use arbor_native::{
    archive,
    library::{Library, OpenDocument},
};
use std::fs;

fn edit(lib: &Library, doc: &mut OpenDocument, title: &str) -> Result<()> {
    doc.project.set_title(title);
    doc.project = lib.save_input(&doc.id, &doc.project, None)?;
    Ok(())
}

#[test]
fn clean_launch_then_reopen_v3_without_a_file_argument() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let lib = Library::open(tmp.path())?;
    let mut doc = lib.startup()?;
    assert_eq!(doc.project.regions.len(), 12);
    assert_eq!(doc.project.schema_version, 3);
    lib.mark_opened(&doc.id)?;
    edit(&lib, &mut doc, "v3 자동 복구 확인")?;
    let reopened = Library::open(tmp.path())?;
    let restored = reopened.startup()?;
    assert_eq!(restored.id, doc.id);
    assert_eq!(restored.project.schema_version, 3);
    assert_eq!(restored.project.title(), "v3 자동 복구 확인");
    assert!(restored.unsaved());
    assert_eq!(reopened.list(false)?.len(), 1);
    Ok(())
}

#[test]
fn recovery_and_discard_are_separate_from_file_saves() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("시험지.arbor");
    let root = tmp.path().join("library");
    fs::write(&path, archive::blank("원본")?)?;
    let lib = Library::open(&root)?;
    let mut doc = lib.open_file(&path)?;
    lib.mark_opened(&doc.id)?;
    assert!(!doc.unsaved());
    assert!(!doc.binding.as_ref().unwrap().pdf);
    edit(&lib, &mut doc, "자동 저장")?;
    assert!(doc.unsaved());
    assert_eq!(archive::read_path(&path)?.project.title(), "원본");
    let lib = Library::open(&root)?;
    let restored = lib.startup()?;
    assert!(restored.unsaved());
    assert_eq!(restored.project.title(), "자동 저장");
    assert_eq!(lib.open_file(&path)?.id, doc.id);
    assert_eq!(lib.list(false)?.len(), 1);
    lib.discard(&restored)?;
    let clean = Library::open(&root)?.startup()?;
    assert!(!clean.unsaved());
    assert_eq!(clean.project.title(), "원본");
    assert_eq!(lib.list(true)?[0].id, doc.id);
    assert_eq!(lib.open_file(&path)?.id, clean.id);
    Ok(())
}

#[test]
fn draft_and_legacy_library_survive_upgrade_and_restart() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let lib = Library::open(tmp.path())?;
    let mut old = lib.create("기존 문서", false)?;
    edit(&lib, &mut old, "기존 작업")?;
    rusqlite::Connection::open(tmp.path().join("arbor.sqlite3"))?
        .execute_batch("DROP TABLE working_copies")?;
    let lib = Library::open(tmp.path())?;
    let mut old = lib.open_for_editing(&old.id)?;
    assert!(old.binding.is_none() && !old.unsaved());
    edit(&lib, &mut old, "버릴 수정")?;
    lib.discard(&old)?;
    let old = lib.load(&old.id)?;
    assert_eq!(old.project.title(), "기존 작업");
    assert!(!old.unsaved());
    let draft = lib.create("신규", false)?;
    lib.mark_opened(&draft.id)?;
    assert!(draft.unsaved() && draft.binding.is_none());
    assert!(Library::open(tmp.path())?.startup()?.unsaved());
    lib.discard(&draft)?;
    assert_eq!(lib.startup()?.id, old.id);
    Ok(())
}

#[test]
fn external_replacement_and_missing_file_preserve_local_edits() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("작업.ARBOR");
    let lib = Library::open(tmp.path().join("db"))?;
    fs::write(&path, archive::blank("이전")?)?;
    let first = lib.open_file(&path)?;
    fs::write(&path, archive::blank("외부 변경")?)?;
    let mut current = lib.open_for_editing(&first.id)?;
    assert_eq!(current.project.title(), "외부 변경");
    assert_eq!(lib.list(false)?.len(), 1);
    edit(&lib, &mut current, "복구할 작업")?;
    fs::write(&path, archive::blank("다른 작업")?)?;
    let recovered = lib.open_for_editing(&current.id)?;
    assert!(recovered.file_issue.is_some());
    assert_eq!(recovered.project.title(), "복구할 작업");
    let disk = lib.open_file(&path)?;
    assert_eq!(disk.project.title(), "다른 작업");
    assert!(lib.list(false)?.iter().any(|d| d.id == current.id && d.unsaved));
    fs::remove_file(&path)?;
    assert!(lib.open_for_editing(&disk.id)?.file_issue.is_some());
    Ok(())
}

#[test]
fn hybrid_binding_protects_container_and_stale_discard_is_rejected() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("pdf형.arbor");
    fs::write(&path, include_bytes!("../examples/math-v3.arbor.pdf"))?;
    let lib = Library::open(tmp.path().join("db"))?;
    let mut doc = lib.open_file(&path)?;
    let b = doc.binding.as_ref().unwrap();
    assert!(b.pdf);
    assert_eq!(b.digest, archive::sha_file(&path)?);
    let stale = doc.clone();
    edit(&lib, &mut doc, "다른 창")?;
    assert!(lib.discard(&stale).is_err());
    assert_eq!(lib.list(false)?.len(), 1);
    assert!(lib.import(&path)?.binding.is_none());
    Ok(())
}

#[test]
fn legacy_opens_clean_and_upgrades_on_save() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("이전 버전.ARBOR");
    fs::write(&path, archive::SAMPLE)?;
    let lib = Library::open(tmp.path().join("db"))?;
    let doc = lib.open_file(&path)?;
    let b = doc.binding.as_ref().unwrap();
    assert!(!doc.unsaved());
    assert_eq!(lib.open_file(&path)?.project.revision, doc.project.revision);
    assert_eq!(fs::read(&path)?, archive::SAMPLE);
    lib.snapshot(&doc.id, doc.project.revision)?.publish_zip(&path, Some(&b.digest))?;
    lib.bind(&doc.id, doc.project.revision, &path, false)?;
    let saved = lib.open_file(&path)?;
    assert!(!saved.unsaved());
    assert_eq!(archive::read_path(&path)?.project.schema_version, 3);
    assert_eq!(saved.project.revision, doc.project.revision);
    assert_eq!(saved.id, doc.id);
    Ok(())
}
