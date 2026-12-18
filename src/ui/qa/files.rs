//! Native file flow with a private directory. Supply only the destination
//! normally returned by the system file picker. The save workers, editor,
//! keyboard shortcuts, drag & drop and document library are the production ones.
use super::*;
use serde_json::json;
use std::{fs, io::Write, path::Path};

const ORIGINAL: &str = "원본 시험지.ARBOR";
const WORKING: &str = "편집 결과.ARBOR";
const HYBRID: &str = "편집 가능한 PDF.arbor.pdf";
const STUDENT: &str = "학생 배포용.pdf";
const TITLE: &str = "새로운 본문 ";
const OUTSIDE: &[u8] = b"changed by another program";

#[derive(Debug)]
struct FileDrop(PathBuf);
impl egui::DroppedFile for FileDrop {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> std::result::Result<Vec<u8>, String> {
        fs::read(&self.0).map_err(|e| e.to_string())
    }
}

impl Qa {
    fn output_dir(&self) -> PathBuf {
        self.folder.join("저장 테스트")
    }
    pub(super) fn inject_files(&mut self, raw: &mut RawInput) {
        match self.stage {
            1 | 16 | 21 => {
                let path = self.output_dir().join(if self.stage == 16 { WORKING } else { ORIGINAL });
                raw.dropped_files.push(Arc::new(FileDrop(path)));
            }
            4 => raw.events.push(Event::Text(TITLE.into())),
            7 => raw.events.push(Event::PasteImage(Arc::new(ColorImage::filled(
                [88, 34],
                Color32::from_rgb(26, 105, 83),
            )))),
            9 | 14 | 19 | 23 => {
                let modifiers = Modifiers::CTRL | Modifiers::COMMAND;
                for pressed in [true, false] {
                    raw.events.push(Event::Key {
                        key: Key::S,
                        physical_key: Some(Key::S),
                        pressed,
                        repeat: false,
                        modifiers,
                    });
                }
            }
            _ => return,
        }
        self.stage += 1;
    }
}
impl Editor {
    pub(super) fn qa_files(&mut self) {
        let mut qa = self.qa.take().unwrap();
        qa.frames += 1;
        if let Err(e) = self.file_step(&mut qa) {
            let _ = fs::write(qa.folder.join("gui.log"), format!("file step {}: {e:#}", qa.stage));
            qa.stage = 25;
        }
        self.qa = Some(qa);
    }
    fn file_step(&mut self, qa: &mut Qa) -> Result<()> {
        if self.task.is_some() {
            return Ok(());
        }
        if let Some(message) = &self.error
            && qa.stage != 15
        {
            bail!("{message}");
        }
        let dir = qa.output_dir();
        let zip = dir.join(WORKING);
        let hybrid = dir.join(HYBRID);
        let ready = self.worker.ready == self.epoch && self.worker.page_drawn(0);
        match qa.stage {
            0 if qa.frames > 3 && ready => {
                fs::create_dir(&dir)?;
                fs::File::create_new(dir.join(ORIGINAL))?.write_all(archive::SAMPLE)?;
                qa.stage = 1;
            }
            2 if ready => {
                ensure!(
                    self.lib.list(false)?.len() == 2
                        && self.doc.binding.as_ref().is_some_and(|b| b.path == dir.join(ORIGINAL)),
                    "dropped file was not connected"
                );
                ensure!(!self.file_changed() && self.modal == Dialog::None, "unexpected prompt on open");
                self.select(Some(0), false, true);
                self.set_cursor(0..0);
                qa.stage = 3;
            }
            3 if self.ctx.memory(|m| m.has_focus(self.body_id())) => qa.stage = 4,
            5 => {
                ensure!(self.question().is_some_and(|q| q.text.starts_with(TITLE)), "text not edited");
                self.flush()?;
                ensure!(self.file_changed(), "autosave incorrectly marked file saved");
                ensure!(
                    self.write_output(Output::Copy, Format::Arbor, dir.join(ORIGINAL), None).is_err(),
                    "copy overwrites source"
                );
                self.write_output(Output::SaveAs, Format::Arbor, zip, None)?;
                qa.stage = 6;
            }
            6 => {
                let saved = archive::read_path(&zip)?;
                ensure!(saved.project.regions[0].text == self.doc.project.regions[0].text, "first save");
                ensure!(self.doc.binding.as_ref().is_some_and(|b| b.path == zip && !b.pdf), "ZIP binding");
                self.set_cursor(TITLE.chars().count()..TITLE.chars().count());
                qa.stage = 7;
            }
            8 => {
                ensure!(self.doc.project.regions[0].text.contains("![그림](editor-"), "paste");
                qa.stage = 9;
            }
            10 if ready => {
                let saved = archive::read_path(&zip)?;
                ensure!(
                    saved.project.regions[0].text == self.doc.project.regions[0].text,
                    "Ctrl+S clipboard image"
                );
                ensure!(
                    saved.hashes.keys().any(|n| n.starts_with("editor/media/editor-") && n.ends_with(".png")),
                    "missing PNG"
                );
                self.flush()?;
                self.write_output(Output::SaveAs, Format::Hybrid, hybrid, None)?;
                qa.stage = 11;
            }
            11 => {
                ensure!(self.doc.binding.as_ref().is_some_and(|b| b.path == hybrid && b.pdf), "v2 binding");
                let saved = archive::read_path(&hybrid)?;
                ensure!(
                    saved.project.regions[0].text == self.doc.project.regions[0].text
                        && saved.hashes.contains_key("final.pdf"),
                    "hybrid round trip"
                );
                self.flush()?;
                self.write_output(Output::Pdf, Format::PlainPdf, dir.join(STUDENT), None)?;
                qa.stage = 12;
            }
            12 => {
                let output = lopdf::Document::load(dir.join(STUDENT))?;
                ensure!(output.get_pages().len() == self.total, "student PDF page count");
                ensure!(
                    self.doc.binding.as_ref().is_some_and(|b| b.path == hybrid && b.pdf),
                    "distribution PDF must not change the binding"
                );
                // Simulate another program replacing the bound file. Preserve
                // the valid v2 document next to the test marker.
                fs::copy(&hybrid, dir.join("검증용 사본.arbor.pdf"))?;
                fs::write(&hybrid, OUTSIDE)?;
                self.update("", true, |p| p.set_title("파일 외부 변경 뒤의 작업"));
                qa.stage = 13;
            }
            13 if !self.dirty => qa.stage = 14,
            15 => {
                ensure!(
                    self.error.take().is_some_and(|m| m.contains("다른 프로그램")),
                    "missing conflict warning"
                );
                ensure!(fs::read(&hybrid)? == OUTSIDE, "overwrote external edit");
                ensure!(
                    self.lib.load(&self.doc.id)?.project.title() == "파일 외부 변경 뒤의 작업",
                    "local work not protected"
                );
                ensure!(fs::read(dir.join(ORIGINAL))? == archive::SAMPLE, "source changed");
                qa.stage = 16;
            }
            17 if ready => {
                ensure!(
                    self.lib.list(false)?.len() == 3
                        && self.doc.binding.as_ref().is_some_and(|b| b.path == zip),
                    "reopen failed"
                );
                ensure!(self.doc.project.regions[0].text.contains("![그림](editor-"), "saved image lost");
                let n = self.doc.project.revision;
                let prior = self.lib.project(&self.doc.id, Some(n - 1))?;
                ensure!(
                    prior.regions[0].text.starts_with(TITLE)
                        && !prior.regions[0].text.contains("![그림](editor-"),
                    "missing pre-paste version"
                );
                self.worker.book.as_ref().unwrap().check(&self.doc.project)?;
                self.update("", true, |p| p.set_title("다시 연 파일 저장"));
                self.flush()?;
                self.write_output(Output::Copy, Format::Arbor, dir.join("사본.ARBOR"), None)?;
                qa.stage = 18;
            }
            18 => {
                ensure!(
                    self.file_changed() && self.doc.binding.as_ref().is_some_and(|b| b.path == zip),
                    "copy changed current file"
                );
                ensure!(
                    archive::read_path(&dir.join("사본.ARBOR"))?.project.title() == "다시 연 파일 저장",
                    "copy content"
                );
                ensure!(
                    archive::read_path(&zip)?.project.title() != "다시 연 파일 저장",
                    "copy modified original"
                );
                qa.stage = 19;
            }
            20 => {
                ensure!(
                    !self.file_changed() && archive::read_path(&zip)?.project.title() == "다시 연 파일 저장",
                    "Ctrl+S after reopening"
                );
                qa.stage = 21;
            }
            22 if ready => {
                ensure!(fs::read(dir.join(ORIGINAL))? == archive::SAMPLE, "opening changed original");
                ensure!(
                    !self.file_changed() && self.modal == Dialog::None,
                    "automatic conversion interrupted open"
                );
                self.update("", true, |p| p.set_title("이전 양식 저장"));
                qa.stage = 23;
            }
            24 => {
                let saved = archive::read_path(&dir.join(ORIGINAL))?;
                ensure!(
                    self.modal == Dialog::None
                        && !self.file_changed()
                        && saved.project.schema_version == 3
                        && saved.project.title() == "이전 양식 저장",
                    "legacy Ctrl+S should silently write v3"
                );
                fs::write(qa.folder.join("files-ok.json"),json!({"silent_upgrade":true,"copy_preserves_binding":true,"save_reopened":true,"original_unchanged_until_save":true,"bound_save":true,"clipboard_image":true,"reopen":true,"hybrid":true,"pdf_pages":self.total,"external_changes_protected":true}).to_string())?;
                qa.stage = 25;
            }
            _ => {}
        }
        Ok(())
    }
}
