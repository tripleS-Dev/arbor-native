use super::*;

#[test]
fn ctrl_toggles_and_shift_keeps_the_anchor() {
    let mut set = Selection::default();
    assert_eq!(set.click(4, Modifiers::NONE, None), Some(4));
    set.click(1, Modifiers::SHIFT, None);
    assert_eq!(set.items, BTreeSet::from([1, 2, 3, 4]));
    set.click(6, Modifiers::SHIFT, None);
    assert_eq!(set.items, BTreeSet::from([4, 5, 6]));
    set.click(5, Modifiers::CTRL, None);
    set.click(0, Modifiers::CTRL, None);
    assert_eq!(set.items, BTreeSet::from([0, 4, 6]));
    set.click(6, Modifiers::SHIFT, Some(&[0, 2, 6, 8]));
    assert_eq!(set.items, BTreeSet::from([0, 2, 6]));
    set.click(1, Modifiers::NONE, None);
    assert_eq!(set.click(1, Modifiers::CTRL, None), None);
    assert!(set.items.is_empty());
}

#[test]
fn independent_document_paste_undo_and_portable_save() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let bytes = {
        let lib = Library::open(dir.path().join("source"))?;
        let mut doc = lib.create("원본", true)?;
        let q = &mut doc.project.regions[0];
        q.set_text("조건 ABC에서 $x^2$ 구하기".into());
        q.info.score = Some(5);
        q.info.note = "검수 메모".into();
        q.info.reviewed = true;
        q.info.style.insert("bold".into(), true.into());
        let mut boxes = BoxStructure::new(&q.text);
        boxes.change(None, Some(0..6))?;
        Arc::make_mut(&mut boxes.boxes[0].extra).insert("crop_path".into(), "ocr/crop.png".into());
        q.box_structure = Some(boxes);
        // The third sample question includes a real embedded SVG.
        let clip = Questions::capture(&doc, &BTreeSet::from([2, 0]))?;
        assert!(!clip.images.is_empty());
        let mut bytes = clip.encode()?;
        bytes.extend([0; 5]);
        bytes
    };
    let lib = Library::open(dir.path().join("target"))?;
    let target = lib.create("대상", false)?;
    let original = target.project.clone();
    let mut editor = Editor::new(&egui::Context::default(), lib, target, None, Default::default());
    editor.paste_questions(Questions::decode(&bytes)?)?;
    let pasted = editor.doc.project.clone();
    assert_eq!(pasted.regions.len(), 2);
    let first = &pasted.regions[0];
    assert_eq!(first.text, "조건 ABC에서 $x^2$ 구하기");
    assert_eq!(first.info.note, "검수 메모");
    assert!(first.info.reviewed && first.info.style["bold"] == true);
    assert_eq!(first.info.score, Some(5));
    assert_eq!(first.box_structure.as_ref().unwrap().active(), vec![0..6]);
    assert_eq!(first.page_id, original.pages[0].id);
    editor.undo(false);
    assert_eq!(editor.doc.project, original);
    editor.undo(true);
    assert_eq!(editor.doc.project, pasted);
    editor.click_question(0, Modifiers::NONE, None);
    editor.paste_questions(Questions::decode(&bytes)?)?;
    let rows = &editor.doc.project.regions;
    assert_eq!(rows.len(), 4);
    assert_ne!(rows[0].id, rows[1].id);
    assert_eq!(rows[0].text, rows[1].text);
    assert_eq!(rows[2].text, rows[3].text);
    editor.flush()?;
    let path = dir.path().join("붙여넣기.arbor");
    editor.lib.snapshot(&editor.doc.id, editor.doc.project.revision)?.publish_zip(&path, None)?;
    let reopened = Library::open(dir.path().join("reopened"))?.import(&path)?;
    let q = &reopened.project.regions[2];
    let link = &media::edits::links(&q.text)[0];
    assert_eq!(reopened.assets.figure(q, link.src)?.ext, "svg");
    Ok(())
}

#[test]
fn missing_or_corrupt_media_does_not_change_document() -> Result<()> {
    let root = tempfile::tempdir()?;
    let lib = Library::open(root.path())?;
    let doc = lib.create("대상", false)?;
    let mut editor = Editor::new(&egui::Context::default(), lib, doc, None, Default::default());
    let before = editor.doc.project.clone();
    let name = format!("editor-{}.png", "0".repeat(64));
    for images in [BTreeMap::new(), BTreeMap::from([(name.clone(), STANDARD.encode(b"invalid"))])] {
        let rows = vec![Row { text: format!("![그림]({name})"), info: Default::default(), boxes: None }];
        assert!(editor.paste_questions(Questions { rows, images }).is_err());
        assert_eq!(editor.doc.project, before);
        assert!(editor.undo.is_empty());
    }
    Ok(())
}
