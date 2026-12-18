//! The Windows GUI and stdio service must agree even when they use different
//! connections, load stale revisions or watch separate local copies.
use anyhow::Result;
use arbor_native::{
    edit::{Edit, QuestionEdit, Structure},
    library::{Batch, Library, RevisionConflict, Target},
    uid,
};
use serde_json::json;
use std::sync::{Arc, Barrier};

#[test]
fn startup_reuses_existing_folders_and_identifies_file_collisions() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("기존 문서함");
    let doc = Library::open(&root)?.startup()?;
    assert_eq!(Library::open(&root)?.startup()?.id, doc.id);

    let blocked = dir.path().join("blocked");
    std::fs::create_dir(&blocked)?;
    let path = blocked.join("sources");
    std::fs::write(&path, b"keep")?;
    let err = Library::open(&blocked).unwrap_err();
    assert!(err.to_string().contains(&path.display().to_string()));
    assert_eq!(std::fs::read(path)?, b"keep");
    Ok(())
}

#[test]
fn grouped_typing_preserves_every_revision_and_mcp_boundary() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let lib = Library::open(dir.path())?;
    let mut d = lib.create("입력 테스트", false)?;
    let first = d.project.revision;
    let key = d.project.regions[0].id.clone();
    let token = uid();
    for i in 1..=154 {
        d.project.regions[0].set_text("나".repeat(i));
        d.project = lib.save_input(&d.id, &d.project, Some(&token))?;
        assert_eq!(d.project.revision, first + i as u64);
    }
    let history = lib.history(&d.id, 0, Some(&key))?;
    assert_eq!(history["items"].as_array().unwrap().len(), 1);
    let event = lib.event(&d.id, history["items"][0]["id"].as_str().unwrap())?;
    assert_eq!(event["first_revision"], first + 1);
    assert_eq!(event["changes"][0]["before"], "");
    assert_eq!(event["changes"][0]["after"], "나".repeat(154));
    assert!(event.get("_input").is_none());
    for n in [0, 1, 2, 31, 125, 126, 127, 128, 129, 140, 154] {
        let p = lib.project(&d.id, Some(first + n))?;
        assert_eq!(p.revision, first + n);
        assert_eq!(p.regions[0].text, "나".repeat(n as usize));
    }
    let stale = lib.project(&d.id, Some(first + 30))?;
    let fork = lib.fork(&d.id, &stale)?;
    let copy = lib.snapshot(&fork.id, fork.project.revision)?;
    assert_eq!(copy.project.regions[0].text, "나".repeat(30));
    assert!(copy.events.iter().any(|e| e["changes"][0]["after"] == "나".repeat(30)));
    let remote = Library::open(dir.path())?;
    let (mut now, merged) = remote.edit_live(
        &d.id,
        stale.revision,
        &Edit {
            questions: vec![QuestionEdit {
                id: key.clone(),
                text: Some(format!("가{}", "나".repeat(30))),
                ..Default::default()
            }],
            ..Default::default()
        },
        "MCP",
    )?;
    assert!(merged);
    assert_eq!(now.regions[0].text, format!("가{}", "나".repeat(154)));
    // Even a delayed UI message carrying its old token cannot subsume an MCP edit.
    let final_text = format!("{}다", now.regions[0].text);
    now.regions[0].set_text(final_text);
    let saved = lib.save_input(&d.id, &now, Some(&token))?;
    let history = lib.history(&d.id, 0, Some(&key))?;
    assert_eq!(history["items"].as_array().unwrap().len(), 3);
    assert_eq!(history["items"][1]["actor"], "MCP");
    let snap = lib.snapshot(&d.id, saved.revision)?;
    assert_eq!(snap.events.iter().filter(|e| e["type"] == "editor_changed").count(), 3);
    assert!(snap.events.iter().all(|e| e.get("_input").is_none()));
    let out = dir.path().join("기록.ARBOR");
    snap.publish_zip(&out, None)?;
    let separate = Library::open(dir.path().join("new-pc"))?;
    let reopened = separate.import(&out)?;
    assert_eq!(reopened.project.regions[0].text, saved.regions[0].text);
    assert_eq!(separate.history(&reopened.id, 0, Some(&key))?, history);
    for n in first..=saved.revision {
        assert_eq!(separate.project(&reopened.id, Some(n))?, lib.project(&d.id, Some(n))?);
        let v = format!("v{n}");
        assert_eq!(separate.event(&reopened.id, &v)?, lib.event(&d.id, &v)?);
    }
    let restored = separate.restore(&reopened.id, saved.revision, first + 131, "편집기")?;
    assert_eq!(restored.regions[0].text, "나".repeat(131));
    assert_eq!(restored.revision, saved.revision + 1);
    let after = dir.path().join("복원 후.ARBOR");
    separate.snapshot(&reopened.id, restored.revision)?.publish_zip(&after, None)?;
    let again = lib.import(&after)?;
    assert_eq!(lib.project(&again.id, Some(saved.revision))?, saved);
    assert_eq!(lib.project(&again.id, Some(first + 130))?.regions[0].text, "나".repeat(130));
    assert_eq!(lib.snapshot(&again.id, restored.revision)?.events.len(), snap.events.len() + 1);
    Ok(())
}

#[test]
fn independent_processes_serialize_and_rebase() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let lib = Library::open(dir.path())?;
    let d = lib.create("두 편집기", true)?;
    let mut watch = lib.watch()?;
    assert!(!watch.changed()?);
    let together = Arc::new(Barrier::new(7));
    let mut handles = vec![];
    for i in 0..6 {
        let db = Library::open(dir.path())?;
        let id = d.id.clone();
        let barrier = together.clone();
        let edit = Edit {
            questions: vec![QuestionEdit {
                id: d.project.regions[i].id.clone(),
                text: Some(format!("작성자 {i}")),
                ..Default::default()
            }],
            ..Default::default()
        };
        let rev = d.project.revision;
        handles.push(std::thread::spawn(move || {
            barrier.wait();
            db.edit_live(&id, rev, &edit, "MCP").map(|(_, merged)| merged)
        }));
    }
    together.wait();
    let mut rebased = 0;
    for h in handles {
        rebased += usize::from(h.join().unwrap()?);
    }
    assert_eq!(rebased, 5);
    assert!(watch.changed()?);
    let p = lib.load(&d.id)?.project;
    for (i, q) in p.regions[..6].iter().enumerate() {
        assert_eq!(q.text, format!("작성자 {i}"));
    }
    assert_eq!(p.revision, d.project.revision + 6);
    assert_eq!(watch.revision(&d.id)?, p.revision);
    let mut local = d.project.clone();
    local.regions[0].set_text("저장되지 않은 초안".into());
    assert!(lib.save(&d.id, &local, "편집기", None).unwrap_err().is::<RevisionConflict>());
    let replacement = Edit {
        questions: vec![QuestionEdit {
            id: p.regions[0].id.clone(),
            text: Some("다른 내용".into()),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(lib.edit_live(&d.id, d.project.revision, &replacement, "MCP").is_err());
    let copy = lib.fork(&d.id, &local)?;
    assert_eq!(copy.project.regions[0].text, "저장되지 않은 초안");
    assert_eq!(lib.project(&d.id, None)?.regions[0].text, "작성자 0");
    assert_ne!(d.id, copy.id);
    Ok(())
}

#[test]
fn all_or_nothing_batch_and_reorder_by_id() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let lib = Library::open(dir.path())?;
    let a = lib.create("첫 문서", false)?;
    let b = lib.create("둘째 문서", false)?;
    let mut batch = Batch {
        pattern: Some("{nn} {title}".into()),
        targets: vec![
            Target { id: a.id.clone(), revision: a.project.revision, title: None },
            Target { id: b.id.clone(), revision: b.project.revision + 1, title: None },
        ],
        ..Default::default()
    };
    assert!(lib.batch(&batch, false, "MCP").is_err());
    assert_eq!(lib.revision(&a.id)?, a.project.revision);
    batch.targets[1].revision -= 1;
    assert_eq!(lib.batch(&batch, true, "MCP")?[1].title, "02 둘째 문서");
    let rows = lib.batch(&batch, false, "MCP")?;
    let id = rows[0].batch_id.as_deref().unwrap();
    let patch = Edit { structure: Some(Structure::new("add", None, Some(1))), ..Default::default() };
    let later = lib.edit(&b.id, rows[1].revision, &patch, "편집기")?;
    assert!(lib.undo_batch(id, "편집기").is_err());
    assert_eq!(lib.project(&a.id, None)?.title(), "01 첫 문서");
    assert_eq!(lib.project(&b.id, None)?.regions.len(), 2);
    let edit: Edit =
        serde_json::from_value(json!({"questions":[{"id":b.project.regions[0].id,"text":"첫 문항"}]}))?;
    let (merged, rebased) = lib.edit_live(&b.id, rows[1].revision, &edit, "MCP")?;
    assert!(rebased);
    assert_eq!(merged.regions[0].id, later.regions[0].id);
    assert_eq!(merged.regions[1].text, "첫 문항");
    assert_eq!(merged.regions[1].id, b.project.regions[0].id);
    Ok(())
}

#[test]
fn refresh_shares_source_and_finds_new_inserted_images() -> Result<()> {
    use arbor_native::media;
    let dir = tempfile::tempdir()?;
    let reader = Library::open(dir.path())?;
    let writer = Library::open(dir.path())?;
    let d = reader.create("그림 동기화", false)?;
    let (name, png) = media::prepared(image::DynamicImage::new_rgba8(8, 4))?;
    let key = format!("editor/media/{name}");
    assert!(d.assets.get(&key).is_err());
    writer.add_media(&d.id, &name, &png)?;
    let mut p = writer.project(&d.id, None)?;
    p.regions[0].set_text(format!("그림입니다.\n![삽입 그림]({name})"));
    let saved = writer.save(&d.id, &p, "편집기", None)?;
    let refreshed = reader.refresh(&d.id, &d.assets)?;
    assert_eq!(refreshed.project.revision, saved.revision);
    assert!(Arc::ptr_eq(&d.assets, &refreshed.assets));
    assert_eq!(refreshed.assets.get(&key)?, png);
    assert_eq!(refreshed.assets.figure(&p.regions[0], &name)?.data, png);
    let independent = reader.create("다른 문서", false)?;
    let switched = reader.refresh(&independent.id, &refreshed.assets)?;
    assert!(!Arc::ptr_eq(&d.assets, &switched.assets));
    assert!(switched.assets.get(&key).is_err());
    Ok(())
}
