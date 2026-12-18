//! Desktop file connections. CLI/MCP imports remain independent library documents.
use super::*;

pub(super) fn binding(db: &Connection, id: &str) -> Result<Option<Binding>> {
    Ok(db
        .query_row(
            "SELECT b.path,b.digest,b.revision,b.pdf,w.saved_at FROM bindings b
         LEFT JOIN working_copies w ON w.doc=b.doc WHERE b.doc=?",
            [id],
            |row| {
                Ok(Binding {
                    path: PathBuf::from(row.get::<_, String>(0)?),
                    digest: row.get(1)?,
                    revision: row.get(2)?,
                    pdf: row.get(3)?,
                    saved_at: row.get(4)?,
                })
            },
        )
        .optional()?)
}

impl Library {
    pub fn mark_opened(&self, id: &str) -> Result<()> {
        self.transaction(true, |db| {
            db.execute("DELETE FROM preferences WHERE name='reopen_after_discard'", [])?;
            db.execute("UPDATE working_copies SET opened=? WHERE doc=?", params![now(), id])?;
            db.execute("INSERT OR REPLACE INTO preferences VALUES('last',?)", [id])?;
            Ok(())
        })
    }

    /// Reuse a recovery copy only when it belongs to this exact on-disk version.
    pub fn open_file(&self, path: &Path) -> Result<OpenDocument> {
        let path = std::path::absolute(path)?;
        ensure!(fs::metadata(&path)?.len() <= archive::MAX_TOTAL, "2 GiB 이하의 파일을 선택하세요.");
        let digest = archive::sha_file(&path)?;
        let known: Option<String> = self
            .db()?
            .query_row(
                "SELECT b.doc FROM bindings b JOIN documents d ON d.id=b.doc
             WHERE b.path=? COLLATE NOCASE AND b.digest=? AND d.archived=0
             ORDER BY d.updated DESC LIMIT 1",
                params![path.to_string_lossy(), digest],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = known {
            let doc = self.load(&id)?;
            if doc.binding.as_ref().is_some_and(|b| b.digest == digest && same_path(&path, &b.path)) {
                return self.prepare_edit(doc);
            }
        }
        let name = path.file_name().context("파일 이름을 확인하세요.")?.to_string_lossy();
        let lower = name.to_ascii_lowercase();
        ensure!(lower.ends_with(".arbor") || lower.ends_with(".arbor.pdf"), "ARBOR 작업 파일을 선택하세요.");
        let imported = archive::import(&path, &self.root.join("sources"))?;
        let kind = imported.kind;
        let pdf = kind.starts_with("PDF");
        ensure!(
            if pdf { archive::sha_file(&path)? == digest } else { imported.digest == digest },
            "여는 동안 파일이 바뀌었습니다. 다시 열어 주세요."
        );
        // Opening alone must not mark the document edited or write to its source.
        let mut doc = self.prepare_edit(self.register(imported, &name, kind)?)?;
        doc.binding = Some(self.connect(&doc.id, doc.project.revision, &path, pdf, digest)?);
        Ok(doc)
    }

    pub(super) fn resume_file(&self, mut doc: OpenDocument) -> Result<OpenDocument> {
        let Some(b) = &doc.binding else { return Ok(doc) };
        match archive::sha_file(&b.path) {
            Ok(hash) if hash == b.digest => {}
            Ok(_) if !doc.unsaved() => match self.open_file(&b.path) {
                Ok(fresh) => return Ok(fresh),
                Err(e) => doc.file_issue = Some(format!("파일을 다시 열 수 없습니다. {e}")),
            },
            Ok(_) => doc.file_issue = Some("외부에서 파일이 변경됐습니다.".into()),
            Err(_) => doc.file_issue = Some("연결된 파일을 찾거나 읽을 수 없습니다.".into()),
        }
        Ok(doc)
    }

    pub fn bind(&self, id: &str, revision: u64, path: &Path, pdf: bool) -> Result<Binding> {
        self.connect(id, revision, &std::path::absolute(path)?, pdf, archive::sha_file(path)?)
    }

    fn connect(&self, id: &str, revision: u64, path: &Path, pdf: bool, digest: String) -> Result<Binding> {
        let saved_at = fs::metadata(path)?
            .modified()
            .ok()
            .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());
        let name = path.file_name().context("파일 이름을 확인하세요.")?.to_string_lossy();
        self.transaction(true, |db| {
            db.execute(
                "INSERT OR REPLACE INTO bindings VALUES(?,?,?,?,?)",
                params![id, path.to_string_lossy(), digest, revision, pdf],
            )?;
            db.execute("UPDATE documents SET filename=? WHERE id=?", params![name, id])?;
            db.execute("UPDATE working_copies SET saved_at=? WHERE doc=?", params![saved_at, id])?;
            // A replaced file can have old clean entries. Never hide unsaved work.
            db.execute(
                "UPDATE documents SET archived=1 WHERE id<>? AND EXISTS (
                SELECT 1 FROM bindings b WHERE b.doc=documents.id AND b.path=? COLLATE NOCASE
                AND b.revision=documents.revision)",
                params![id, path.to_string_lossy()],
            )?;
            Ok(())
        })?;
        Ok(Binding { path: path.to_owned(), digest, revision, pdf, saved_at })
    }

    /// Never export discarded edits in the next file's portable history.
    /// Keep a private archived copy, then start again from the actual file.
    pub fn discard(&self, doc: &OpenDocument) -> Result<()> {
        self.transaction(true, |db| {
            check(current(db, &doc.id)?, doc.project.revision)?;
            ensure!(
                binding(db, &doc.id)? == doc.binding,
                "다른 창에서 저장 경로가 변경됐습니다. 문서를 다시 열어 주세요."
            );
            if doc.binding.is_none()
                && let Some(base) = doc.local_base
            {
                // Legacy library documents have no external file to fall back to.
                if base != doc.project.revision {
                    let old = state(db, &doc.id, None)?;
                    let mut original = state(db, &doc.id, Some(base))?;
                    original.schema_version = old.schema_version;
                    let restored =
                        commit(db, &doc.id, &old, original, "편집기", Some("저장 전 상태로 복귀"))?;
                    db.execute(
                        "UPDATE working_copies SET base=? WHERE doc=?",
                        params![restored.revision, doc.id],
                    )?;
                }
            } else {
                db.execute("UPDATE documents SET archived=1 WHERE id=?", [&doc.id])?;
                if let Some(b) = &doc.binding {
                    db.execute(
                        "INSERT OR REPLACE INTO preferences VALUES('reopen_after_discard',?)",
                        [b.path.to_string_lossy().as_ref()],
                    )?;
                }
            }
            Ok(())
        })
    }
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    a == b
        || (cfg!(windows) && a.as_os_str().eq_ignore_ascii_case(b.as_os_str()))
        || matches!((fs::canonicalize(a),fs::canonicalize(b)),(Ok(x),Ok(y)) if x == y)
}
