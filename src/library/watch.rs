//! An open WAL reader observes commits from other connections, including the
//! separate stdio process. Idle checks read SQLite's data_version, not a document.
use super::*;

pub struct Watch {
    db: Connection,
    version: u64,
}
impl Library {
    pub fn watch(&self) -> Result<Watch> {
        let db = self.db()?;
        db.execute_batch("PRAGMA query_only=ON;")?;
        let version = db.pragma_query_value(None, "data_version", |r| r.get(0))?;
        Ok(Watch { db, version })
    }
    pub fn edit_live(&self, id: &str, revision: u64, edit: &Edit, actor: &str) -> Result<(Project, bool)> {
        self.transaction(true, |db| {
            let previous = state(db, id, None)?;
            let changed = previous.revision != revision;
            let base = if changed { state(db, id, Some(revision))? } else { previous.clone() };
            let mut next = edit.apply(&base, &presets(db, false)?)?;
            if changed {
                next = crate::sync::rebase(&base, &next, &previous).with_context(|| {
                    format!(
                        "버전 {}에 겹치는 변경이 있습니다. 문서를 다시 읽고 변경 부분을 확인하세요.",
                        previous.revision
                    )
                })?;
            }
            Ok((commit(db, id, &previous, next, actor, None)?, changed))
        })
    }
}
impl Watch {
    pub fn changed(&mut self) -> Result<bool> {
        let v = self.db.pragma_query_value(None, "data_version", |r| r.get(0))?;
        Ok(std::mem::replace(&mut self.version, v) != v)
    }
    pub fn revision(&self, id: &str) -> Result<u64> {
        current(&self.db, id)
    }
    pub fn catalog(&self) -> Result<Vec<(String, u64)>> {
        let mut q =
            self.db.prepare_cached("SELECT id,revision FROM documents WHERE archived=0 ORDER BY id")?;
        Ok(q.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}
