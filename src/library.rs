//! Per-user SQLite library. UI and stdio MCP share immutable sources and optimistic revisions.
use crate::{
    archive::{self, Imported, MIB, Snapshot},
    edit::{Edit, differences},
    media::Assets,
    model::{Fields, Preset, Project},
    now, templates, uid, valid_id,
};
use anyhow::{Context, Result, ensure};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use regex::Regex;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tempfile::NamedTempFile;
pub(crate) mod portable;
pub use portable::PortableHistory;
mod files;
mod presence;
mod versions;
mod watch;
pub use files::same_path;
pub use presence::{Presence, View};
pub use watch::Watch;

/// Shared by the on-screen preview, atomic batch writes and MCP.
/// Only the original pattern is interpreted. Braces in a filename stay literal.
pub fn batch_title(rule: &str, title: &str, filename: &str, ordinal: usize) -> String {
    use std::sync::LazyLock;
    static FIELDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{(title|n|nn|file)\}").unwrap());
    static EXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\.arbor(?:\.pdf)?$").unwrap());
    FIELDS
        .replace_all(rule, |c: &regex::Captures<'_>| match &c[1] {
            "title" => title.to_owned(),
            "n" => ordinal.to_string(),
            "nn" => format!("{ordinal:02}"),
            _ => EXT.replace(filename, "").into_owned(),
        })
        .into_owned()
}

#[derive(Clone, Debug)]
pub struct Library {
    pub root: PathBuf,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Summary {
    pub id: String,
    pub title: String,
    pub filename: String,
    pub template_name: String,
    pub kind: String,
    pub question_count: usize,
    pub revision: u64,
    pub updated: String,
    pub archived: bool,
    #[serde(skip)]
    pub path: Option<PathBuf>,
    #[serde(skip)]
    pub unsaved: bool,
    #[serde(skip)]
    pub opened: Option<String>,
}
#[derive(Clone)]
pub struct OpenDocument {
    pub id: String,
    pub project: Project,
    pub assets: Arc<Assets>,
    pub binding: Option<Binding>,
    pub local_base: Option<u64>,
    pub recovered_at: String,
    pub file_issue: Option<String>,
}
impl OpenDocument {
    pub fn unsaved(&self) -> bool {
        self.binding.as_ref().map(|b| b.revision).or(self.local_base) != Some(self.project.revision)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Binding {
    pub path: PathBuf,
    pub digest: String,
    pub revision: u64,
    pub pdf: bool,
    pub saved_at: Option<String>,
}
#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub revision: u64,
    pub title: Option<String>,
}
#[derive(Debug, Default, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Batch {
    pub targets: Vec<Target>,
    pub pattern: Option<String>,
    pub template_id: Option<String>,
    pub style: Option<Map<String, Value>>,
    pub fields: Option<Fields>,
}
#[derive(Debug, Serialize, Clone)]
pub struct BatchRow {
    pub id: String,
    pub previous: String,
    pub title: String,
    pub template: String,
    pub revision: u64,
    pub changed: bool,
    pub batch_id: Option<String>,
}
#[derive(Debug)]
pub struct RevisionConflict {
    pub latest: u64,
}
impl std::fmt::Display for RevisionConflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "다른 창 또는 MCP가 이미 버전 {}을 저장했습니다. 최신 내용을 확인하세요.", self.latest)
    }
}
impl std::error::Error for RevisionConflict {}
fn check(actual: u64, expected: u64) -> Result<()> {
    if actual != expected {
        return Err(RevisionConflict { latest: actual }.into());
    }
    Ok(())
}
fn encode<T: Serialize + ?Sized>(v: &T) -> Result<Vec<u8>> {
    let data = serde_json::to_vec(v)?;
    ensure!(data.len() as u64 <= 64 * MIB, "작업 데이터가 64 MiB를 초과합니다.");
    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
    z.write_all(&data)?;
    Ok(z.finish()?)
}
fn decode<T: DeserializeOwned>(data: &[u8]) -> Result<T> {
    let mut raw = vec![];
    ZlibDecoder::new(data).take(64 * MIB + 1).read_to_end(&mut raw)?;
    ensure!(raw.len() as u64 <= 64 * MIB, "문서함 데이터 손상");
    Ok(serde_json::from_slice(&raw)?)
}
fn current(db: &Connection, id: &str) -> Result<u64> {
    ensure!(valid_id(id), "문서 ID가 올바르지 않습니다.");
    db.query_row("SELECT revision FROM documents WHERE id=?", [id], |r| r.get(0))
        .optional()?
        .context("문서를 찾지 못했습니다.")
}
fn state(db: &Connection, id: &str, rev: Option<u64>) -> Result<Project> {
    let n = match rev {
        Some(n) => n,
        None => current(db, id)?,
    };
    versions::read(db, id, n)
}
fn media(db: &Connection, id: &str) -> Result<Vec<(String, Vec<u8>)>> {
    let mut stmt = db.prepare("SELECT name,content FROM media WHERE doc=? ORDER BY name")?;
    Ok(stmt.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
}
fn source(db: &Connection, id: &str) -> Result<String> {
    let digest: String = db.query_row("SELECT source FROM documents WHERE id=?", [id], |r| r.get(0))?;
    ensure!(
        digest.len() == 64 && digest.bytes().all(|c| c.is_ascii_hexdigit()),
        "잘못된 문서함 자산 ID입니다."
    );
    Ok(digest)
}
fn presets(db: &Connection, hidden: bool) -> Result<Vec<Preset>> {
    let mut stmt = db.prepare("SELECT data FROM designs WHERE hidden=? ORDER BY updated DESC")?;
    let values = stmt.query_map([hidden], |r| r.get::<_, Vec<u8>>(0))?;
    values.map(|v| decode(&v?)).collect()
}
fn insert_version(db: &Connection, id: &str, p: &Project, event: &Value) -> Result<u64> {
    store_version(db, id, p.revision, encode(p)?, event)
}
fn store_version(db: &Connection, id: &str, revision: u64, state: Vec<u8>, event: &Value) -> Result<u64> {
    let data = encode(event)?;
    db.execute(
        "INSERT INTO versions(doc,revision,state,event) VALUES(?,?,?,?)",
        params![id, revision, state, data],
    )?;
    Ok((state.len() + data.len()) as u64)
}
fn commit(
    db: &Connection,
    id: &str,
    old: &Project,
    next: Project,
    actor: &str,
    label: Option<&str>,
) -> Result<Project> {
    commit_input(db, id, old, next, actor, label, None)
}
fn commit_input(
    db: &Connection,
    id: &str,
    old: &Project,
    mut next: Project,
    actor: &str,
    label: Option<&str>,
    input: Option<&str>,
) -> Result<Project> {
    check(current(db, id)?, old.revision)?;
    ensure!(old.id == next.id, "다른 프로젝트의 내용을 현재 문서에 쓸 수 없습니다.");
    next.validate()?;
    let mut changes = differences(old, &next);
    if changes.is_empty() && label.is_none() {
        return Ok(old.clone());
    }
    let mut first = old.revision + 1;
    if let Some(token) = input {
        first = versions::typing(db, id, old, token, &mut changes)?;
    }
    let description = label.map(str::to_owned).unwrap_or_else(|| {
        if changes.is_empty() {
            return "입력 취소".to_owned();
        }
        let first = changes[0]["field"].as_str().unwrap_or("문서");
        let extra = if changes.len() > 1 { format!(" 외 {}건", changes.len() - 1) } else { String::new() };
        format!("{first} 변경{extra}")
    });
    next.revision = old.revision + 1;
    next.updated_at = now();
    next.job = None;
    next.exports = None;
    let mut event = json!({"at":next.updated_at,"type":"editor_changed","revision":next.revision,"actor":actor,"label":description,"changes":changes});
    if let Some(token) = input {
        event["_input"] = json!(token);
        event["first_revision"] = json!(first);
    }
    versions::write(db, id, old, &next, &event)?;
    db.execute(
        "UPDATE documents SET title=?,template_name=?,question_count=?,revision=?,updated=? WHERE id=?",
        params![next.title(), next.template_name(), next.regions.len(), next.revision, next.updated_at, id],
    )?;
    Ok(next)
}
impl Library {
    pub fn local() -> Result<Self> {
        let path = if let Some(root) = std::env::var_os("ARBOR_NATIVE_DATA") {
            PathBuf::from(root)
        } else {
            #[cfg(target_os = "macos")]
            let data = std::env::home_dir()
                .context("홈 폴더를 찾을 수 없습니다.")?
                .join("Library/Application Support");
            #[cfg(not(target_os = "macos"))]
            let data = std::env::var_os("LOCALAPPDATA")
                .or_else(|| std::env::var_os("HOME"))
                .map(PathBuf::from)
                .context("문서함 위치를 확인할 수 없습니다.")?;
            data.join("ARBOR").join("NativeEditor")
        };
        Self::open(path)
    }
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let lib = Self { root: root.into() };
        for d in ["sources", "outbox", "tmp"] {
            let path = lib.root.join(d);
            fs::create_dir_all(&path)
                .with_context(|| format!("문서함 폴더를 만들 수 없습니다. {}", path.display()))?;
        }
        let c = lib.db()?;
        c.execute_batch("PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS documents(
                id TEXT PRIMARY KEY, source TEXT NOT NULL, filename TEXT NOT NULL,
                kind TEXT NOT NULL,title TEXT NOT NULL,template_name TEXT NOT NULL,
                question_count INTEGER NOT NULL,revision INTEGER NOT NULL,updated TEXT NOT NULL,
                archived INTEGER NOT NULL DEFAULT 0, imported BLOB NOT NULL);
            CREATE TABLE IF NOT EXISTS versions(
                doc TEXT REFERENCES documents(id),revision INTEGER NOT NULL,state BLOB NOT NULL,
                event BLOB NOT NULL,PRIMARY KEY(doc,revision));
            CREATE TABLE IF NOT EXISTS media(
                doc TEXT REFERENCES documents(id),name TEXT NOT NULL,content BLOB NOT NULL,PRIMARY KEY(doc,name));
            CREATE TABLE IF NOT EXISTS designs(
                id TEXT PRIMARY KEY,name TEXT NOT NULL UNIQUE COLLATE NOCASE,data BLOB NOT NULL,
                updated TEXT NOT NULL,hidden INTEGER NOT NULL DEFAULT 0);
            CREATE TABLE IF NOT EXISTS batches(
                group_id TEXT NOT NULL,doc TEXT NOT NULL,revision INTEGER NOT NULL,
                PRIMARY KEY(group_id,doc),FOREIGN KEY(doc,revision) REFERENCES versions(doc,revision));
            CREATE TABLE IF NOT EXISTS bindings(
                doc TEXT PRIMARY KEY REFERENCES documents(id),path TEXT NOT NULL,digest TEXT NOT NULL,
                revision INTEGER NOT NULL,pdf INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS working_copies(
                doc TEXT PRIMARY KEY REFERENCES documents(id),base INTEGER,opened TEXT,saved_at TEXT);
            INSERT OR IGNORE INTO working_copies(doc,base) SELECT id,revision FROM documents;
            CREATE INDEX IF NOT EXISTS binding_paths ON bindings(path COLLATE NOCASE);
            CREATE TABLE IF NOT EXISTS preferences(name TEXT PRIMARY KEY,value TEXT NOT NULL);")?;
        Ok(lib)
    }
    fn db(&self) -> Result<Connection> {
        let c = Connection::open(self.root.join("arbor.sqlite3"))?;
        c.busy_timeout(Duration::from_secs(5))?;
        c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")?;
        Ok(c)
    }
    fn transaction<T>(&self, write: bool, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let mut c = self.db()?;
        let tx = c.transaction_with_behavior(if write {
            TransactionBehavior::Immediate
        } else {
            TransactionBehavior::Deferred
        })?;
        let v = f(&tx)?;
        tx.commit()?;
        Ok(v)
    }
    pub fn pref(&self, name: &str) -> Option<String> {
        self.db().ok()?.query_row("SELECT value FROM preferences WHERE name=?", [name], |r| r.get(0)).ok()
    }
    pub fn set_pref(&self, name: &str, value: &str) -> Result<()> {
        self.db()?.execute("INSERT OR REPLACE INTO preferences VALUES(?,?)", params![name, value])?;
        Ok(())
    }
    pub fn list(&self, archived: bool) -> Result<Vec<Summary>> {
        let c = self.db()?;
        let mut q = c.prepare(
            "SELECT d.id,d.title,d.filename,d.template_name,d.kind,d.question_count,d.revision,d.updated,
            b.path,COALESCE(b.revision,w.base) IS NOT d.revision,w.opened
            FROM documents d LEFT JOIN bindings b ON b.doc=d.id LEFT JOIN working_copies w ON w.doc=d.id
            WHERE d.archived=? ORDER BY d.updated DESC,d.rowid DESC",
        )?;
        Ok(q.query_map([archived], |r| {
            Ok(Summary {
                id: r.get(0)?,
                title: r.get(1)?,
                filename: r.get(2)?,
                template_name: r.get(3)?,
                kind: r.get(4)?,
                question_count: r.get(5)?,
                revision: r.get(6)?,
                updated: r.get(7)?,
                archived,
                path: r.get::<_, Option<String>>(8)?.map(PathBuf::from),
                unsaved: r.get(9)?,
                opened: r.get(10)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
    }
    pub fn archive(&self, id: &str, revision: u64, archived: bool) -> Result<()> {
        self.transaction(true, |db| {
            check(current(db, id)?, revision)?;
            db.execute("UPDATE documents SET archived=? WHERE id=?", params![archived, id])?;
            Ok(())
        })
    }
    pub fn revision(&self, id: &str) -> Result<u64> {
        current(&self.db()?, id)
    }
    pub fn project(&self, id: &str, rev: Option<u64>) -> Result<Project> {
        state(&self.db()?, id, rev)
    }
    fn register(&self, i: Imported, filename: &str, kind: &str) -> Result<OpenDocument> {
        let mut p = i.checked.project;
        p.job = None;
        p.exports = None;
        let id = uid();
        let at = now();
        let label = match kind {
            "예제" => "예제 열기",
            "새 문서" => "새 문서",
            _ => "파일 가져오기",
        };
        let event = json!({"type":"editor_open","at":at,"label":label,"actor":"ARBOR Native","revision":p.revision,"source_project_id":p.id,"changes":[]});
        let mut events = i.checked.events;
        let path = self.root.join("sources").join(format!("{}.zip", i.digest));
        self.transaction(true,|db|{
            db.execute("INSERT INTO documents(id,source,filename,kind,title,template_name,question_count,revision,updated,imported) VALUES(?,?,?,?,?,?,?,?,?,?)",
                params![id,i.digest,filename,kind,p.title(),p.template_name(),p.regions.len(),p.revision,at,Vec::<u8>::new()])?;
            db.execute("INSERT INTO working_copies(doc,base) VALUES(?,?)",params![id,p.revision])?;
            let saved = portable::unpack(db, &id, &p, &path, &i.checked.hashes, &mut events)
                .context("ARBOR 버전 기록을 복원하지 못했습니다.")?;
            db.execute("UPDATE documents SET imported=? WHERE id=?", params![encode(&events)?,id])?;
            if !saved {
                insert_version(db,&id,&p,&event)?;
            }
            Ok(())
        })?;
        self.load(&id)
    }
    pub fn import(&self, path: &Path) -> Result<OpenDocument> {
        let name = path.file_name().context("파일 이름을 확인하세요.")?.to_string_lossy();
        let low = name.to_ascii_lowercase();
        ensure!(
            low.ends_with(".arbor") || low.ends_with(".arbor.pdf"),
            ".ARBOR 또는 .arbor.pdf 파일을 선택하세요."
        );
        let i = archive::import(path, &self.root.join("sources"))?;
        let kind = i.kind;
        let d = self.register(i, &name, kind)?;
        self.prepare_edit(d)
    }
    pub fn create(&self, title: &str, sample: bool) -> Result<OpenDocument> {
        let mut temp = NamedTempFile::new_in(self.root.join("tmp"))?;
        if sample {
            temp.write_all(archive::SAMPLE)?;
        } else {
            temp.write_all(&archive::blank(title.trim())?)?;
        }
        temp.flush()?;
        let i = archive::import(temp.path(), &self.root.join("sources"))?;
        let name = archive::filename(i.checked.project.title(), ".ARBOR");
        let mut doc =
            self.prepare_edit(self.register(i, &name, if sample { "예제" } else { "새 문서" })?)?;
        doc.local_base = sample.then_some(doc.project.revision);
        self.db()?
            .execute("UPDATE working_copies SET base=? WHERE doc=?", params![doc.local_base, doc.id])?;
        Ok(doc)
    }
    pub fn startup(&self) -> Result<OpenDocument> {
        if let Some(path) = self.pref("reopen_after_discard").filter(|p| !p.is_empty()) {
            self.set_pref("reopen_after_discard", "")?;
            if let Ok(doc) = self.open_file(Path::new(&path)) {
                return Ok(doc);
            }
        }
        let list = self.list(false)?;
        if let Some(d) = list.first() {
            let pref = self.pref("last");
            return self
                .open_for_editing(&list.iter().find(|v| Some(&v.id) == pref.as_ref()).unwrap_or(d).id);
        }
        self.create("지수와 로그 단원평가", true)
    }
    pub fn open_for_editing(&self, id: &str) -> Result<OpenDocument> {
        let doc = self.prepare_edit(self.load(id)?)?;
        self.resume_file(doc)
    }
    fn prepare_edit(&self, mut doc: OpenDocument) -> Result<OpenDocument> {
        if doc.project.schema_version == crate::model::SCHEMA_VERSION {
            return Ok(doc);
        }
        // Transitional exports already record the OCR pass in the event log.
        let events = imported(&self.db()?, &doc.id)?;
        let processed: HashSet<_> = events
            .iter()
            .filter(|e| e["type"] == "ocr_math_breaks")
            .filter_map(|e| e["region_id"].as_str())
            .collect();
        let mut next = doc.project.clone();
        let count = crate::render::restore_math_lines(&mut next, &processed);
        next.schema_version = crate::model::SCHEMA_VERSION;
        doc.project = self.save(
            &doc.id,
            &next,
            "ARBOR",
            Some(&format!("ARBOR v3 변환 · 수식 줄바꿈 복원 {count}문항")),
        )?;
        Ok(doc)
    }
    pub fn load(&self, id: &str) -> Result<OpenDocument> {
        self.load_with_assets(id, None)
    }
    /// A document's source ZIP never changes. Reuse the open archive, and
    /// only read new content-addressed images when another window adds one.
    pub fn refresh(&self, id: &str, assets: &Arc<Assets>) -> Result<OpenDocument> {
        self.load_with_assets(id, Some(assets))
    }
    fn load_with_assets(&self, id: &str, existing: Option<&Arc<Assets>>) -> Result<OpenDocument> {
        self.transaction(false, |db| {
            let p = state(db, id, None)?;
            p.validate()?;
            let path = self.root.join("sources").join(format!("{}.zip", source(db, id)?));
            let assets = if let Some(assets) = existing.filter(|a| a.identity() == path) {
                let mut query = db.prepare("SELECT name FROM media WHERE doc=?")?;
                for row in query.query_map([id], |row| row.get::<_, String>(0))? {
                    let name = row?;
                    if !assets.contains_insert(&name) {
                        let image: Vec<u8> = db.query_row(
                            "SELECT content FROM media WHERE doc=? AND name=?",
                            params![id, name],
                            |row| row.get(0),
                        )?;
                        crate::media::check_insert(&name, &image)?;
                        assets.insert(name, image);
                    }
                }
                assets.clone()
            } else {
                Arc::new(Assets::open(&path, media(db, id)?)?)
            };
            let binding = files::binding(db,id)?;
            let (local_base,recovered_at) = db.query_row(
                "SELECT w.base,d.updated FROM documents d LEFT JOIN working_copies w ON w.doc=d.id WHERE d.id=?",
                [id], |r| Ok((r.get(0)?,r.get(1)?)))?;
            Ok(OpenDocument { id: id.to_owned(), project: p, assets, binding, local_base, recovered_at, file_issue: None })
        })
    }
    pub fn add_media(&self, id: &str, name: &str, bytes: &[u8]) -> Result<()> {
        crate::media::check_insert(name, bytes)?;
        self.db()?.execute("INSERT OR IGNORE INTO media VALUES(?,?,?)", params![id, name, bytes])?;
        Ok(())
    }
    pub fn add_media_batch(&self, id: &str, images: &[(String, Vec<u8>)]) -> Result<()> {
        for (name, bytes) in images {
            crate::media::check_insert(name, bytes)?;
        }
        self.transaction(true, |db| {
            for (name, bytes) in images {
                db.execute("INSERT OR IGNORE INTO media VALUES(?,?,?)", params![id, name, bytes])?;
            }
            Ok(())
        })
    }
    /// The bytes and the body referencing them become visible in the same revision.
    pub(crate) fn save_figures(
        &self,
        id: &str,
        p: Project,
        inserts: &[(String, Vec<u8>)],
    ) -> Result<Project> {
        for (name, bytes) in inserts {
            crate::media::check_insert(name, bytes)?;
        }
        self.transaction(true, |db| {
            let old = state(db, id, None)?;
            check(old.revision, p.revision)?;
            let next = commit(db, id, &old, p, "MCP", None)?;
            if next.revision != old.revision {
                for (name, bytes) in inserts {
                    if next.regions.iter().any(|q| q.text.contains(name)) {
                        db.execute("INSERT OR IGNORE INTO media VALUES(?,?,?)", params![id, name, bytes])?;
                    }
                }
            }
            Ok(next)
        })
    }
    pub fn save(&self, id: &str, p: &Project, actor: &str, label: Option<&str>) -> Result<Project> {
        self.transaction(true, |db| {
            let old = state(db, id, None)?;
            check(old.revision, p.revision)?;
            commit(db, id, &old, p.clone(), actor, label)
        })
    }
    /// A UI undo group shares a history entry. Its individual revisions are
    /// still immutable and addressable by MCP, restore and three-way merge.
    pub fn save_input(&self, id: &str, p: &Project, group: Option<&str>) -> Result<Project> {
        self.transaction(true, |db| {
            let old = state(db, id, None)?;
            check(old.revision, p.revision)?;
            commit_input(db, id, &old, p.clone(), "편집기", None, group)
        })
    }
    pub fn edit(&self, id: &str, revision: u64, edit: &Edit, actor: &str) -> Result<Project> {
        self.transaction(true, |db| {
            let old = state(db, id, None)?;
            check(old.revision, revision)?;
            let next = edit.apply(&old, &presets(db, false)?)?;
            commit(db, id, &old, next, actor, None)
        })
    }
    pub fn restore(&self, id: &str, revision: u64, target: u64, actor: &str) -> Result<Project> {
        self.transaction(true, |db| {
            let old = state(db, id, None)?;
            check(old.revision, revision)?;
            let mut next = state(db, id, Some(target))?;
            next.schema_version = old.schema_version;
            commit(db, id, &old, next, actor, Some(&format!("버전 {target} 복원")))
        })
    }
    pub fn fork(&self, id: &str, p: &Project) -> Result<OpenDocument> {
        let fork = uid();
        self.transaction(true,|db|{
            let base=state(db,id,Some(p.revision))?;
            let name=archive::filename(p.title()," (사본).ARBOR");
            db.execute("INSERT INTO documents(id,source,filename,kind,title,template_name,question_count,revision,updated,imported)
               SELECT ?,source,?,'사본',title,template_name,question_count,?,?,imported FROM documents WHERE id=?",params![fork,name,p.revision,now(),id])?;
            db.execute("INSERT INTO working_copies(doc) VALUES(?)",[&fork])?;
            db.execute("INSERT INTO versions SELECT ?,revision,state,event FROM versions WHERE doc=? AND revision<=?",params![fork,id,p.revision])?;
            db.execute("INSERT INTO media SELECT ?,name,content FROM media WHERE doc=?",params![fork,id])?;
            commit(db,&fork,&base,p.clone(),"편집기",Some("사본 만들기"))?;
            Ok(())
        })?;
        self.load(&fork)
    }
    pub fn presets(&self, hidden: bool) -> Result<Vec<Preset>> {
        presets(&self.db()?, hidden)
    }
    pub fn put_preset(&self, mut next: Preset, previous: Option<&Preset>) -> Result<Preset> {
        next.name = next.name.trim().to_owned();
        if let Some(prev) = previous {
            next.id = prev.id.clone();
        } else {
            next.id = format!("custom_{}", uid());
        }
        next.validate()?;
        ensure!(next.id.starts_with("custom_"), "직접 만든 양식만 수정할 수 있습니다.");
        ensure!(
            !templates::builtin().iter().any(|p| p.name.eq_ignore_ascii_case(&next.name))
                && !templates::current()
                    .iter()
                    .any(|t| t["name"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(&next.name))),
            "기본 양식과 다른 이름을 입력하세요."
        );
        self.transaction(true, |db| {
            if let Some(prev) = previous {
                let data: Vec<u8> =
                    db.query_row("SELECT data FROM designs WHERE id=?", [&next.id], |r| r.get(0))?;
                ensure!(decode::<Preset>(&data)? == *prev, "다른 창에서 양식을 변경했습니다.");
            }
            db.execute(
                "INSERT INTO designs(id,name,data,updated) VALUES(?,?,?,?)
                ON CONFLICT(id) DO UPDATE SET name=excluded.name,data=excluded.data,updated=excluded.updated",
                params![next.id, next.name, encode(&next)?, now()],
            )
            .context("이미 사용 중인 양식 이름인지 확인하세요.")?;
            Ok(next)
        })
    }
    pub fn hide_preset(&self, id: &str, hidden: bool) -> Result<()> {
        ensure!(
            self.db()?.execute("UPDATE designs SET hidden=? WHERE id=?", params![hidden, id])? == 1,
            "해당 양식을 찾을 수 없습니다."
        );
        Ok(())
    }
    pub fn snapshot(&self, id: &str, revision: u64) -> Result<Snapshot> {
        self.transaction(false, |db| {
            let p = state(db, id, None)?;
            check(p.revision, revision)?;
            let mut events = imported(db, id)?;
            let imported = events.len();
            let mut event_bytes = 0usize;
            versions::visit(db, id, revision, |_, mut event| {
                if event_bytes <= 64 * MIB as usize {
                    event_bytes += serde_json::to_vec(&event)?.len();
                    if event_bytes > 64 * MIB as usize {
                        portable::summarize(&mut events[imported..]);
                    }
                }
                if event_bytes > 64 * MIB as usize {
                    portable::summarize(std::slice::from_mut(&mut event));
                }
                events.push(event);
                Ok(false)
            })?;
            events[imported..].reverse();
            let history = portable::pack(db, id, &p, imported, events.len() - imported)?;
            let digest = source(db, id)?;
            let path = self.root.join("sources").join(format!("{digest}.zip"));
            Ok(Snapshot {
                project: p,
                events,
                source: path,
                source_digest: digest,
                media: media(db, id)?,
                history: Some(history),
            })
        })
    }
    pub fn history(&self, id: &str, offset: usize, region: Option<&str>) -> Result<Value> {
        self.transaction(false,|db|{
            let revision=current(db,id)?;
            let mut out=vec![];let mut skip=offset;
            let mut add=|key:String,e:Value,rev:Option<u64>|->bool{
                let changes=e["changes"].as_array().map(Vec::as_slice).unwrap_or_default();
                if region.is_some_and(|rid|!changes.iter().any(|c|c["region_id"]==rid)){return false;}
                if skip>0{skip-=1;return false;}
                out.push(json!({"id":key,"label":e["label"],"actor":e["actor"],"at":e["at"],"revision":rev,"count":changes.len(),"fields":changes.iter().take(4).map(|c|&c["field"]).collect::<Vec<_>>()}));
                out.len()>40
            };
            let full=versions::visit(db,id,revision,|rev,event|Ok(add(format!("v{rev}"),event,Some(rev))))?;
            if !full{
                for (idx,e) in imported(db,id)?.iter().enumerate().rev(){
                    if add(format!("i{idx}"),prior_event(e),None){break;}
                }
            }
            let more=out.len()>40;out.truncate(40);
            Ok(json!({"items":out,"more":more,"revision":revision}))
        })
    }
    pub fn event(&self, id: &str, key: &str) -> Result<Value> {
        let db = self.db()?;
        if let Some(n) = key.strip_prefix('v') {
            let data: Vec<u8> = db.query_row(
                "SELECT event FROM versions WHERE doc=? AND revision=?",
                params![id, n.parse::<u64>()?],
                |r| r.get(0),
            )?;
            return versions::event(&data);
        }
        let i = key.strip_prefix('i').context("알 수 없는 이력 번호입니다.")?.parse::<usize>()?;
        Ok(prior_event(imported(&db, id)?.get(i).context("해당 이력이 없습니다.")?))
    }
    pub fn batch(&self, b: &Batch, preview: bool, actor: &str) -> Result<Vec<BatchRow>> {
        ensure!((1..=100).contains(&b.targets.len()), "1~100개 문서를 선택하세요.");
        ensure!(
            b.pattern.is_some()
                || b.template_id.is_some()
                || b.style.is_some()
                || b.fields.is_some()
                || b.targets.iter().any(|t| t.title.is_some()),
            "변경할 항목을 선택하세요."
        );
        let mut seen = HashSet::new();
        ensure!(b.targets.iter().all(|t| seen.insert(&t.id)), "같은 문서가 중복되었습니다.");
        let group = uid();
        self.transaction(!preview, |db| {
            let presets = presets(db, false)?;
            let mut out = vec![];
            for (i, t) in b.targets.iter().enumerate() {
                let old = state(db, &t.id, None)?;
                check(old.revision, t.revision)?;
                let filename: String =
                    db.query_row("SELECT filename FROM documents WHERE id=?", [&t.id], |r| r.get(0))?;
                let title = t.title.clone().or_else(|| {
                    b.pattern.as_ref().map(|rule| batch_title(rule, old.title(), &filename, i + 1))
                });
                let edit = Edit {
                    title,
                    template_id: b.template_id.clone(),
                    style: b.style.clone(),
                    fields: b.fields.clone(),
                    ..Default::default()
                };
                let mut next = edit
                    .apply(&old, &presets)
                    .with_context(|| format!("{}번째 문서 ‘{}’", i + 1, old.title()))?;
                let changed = !differences(&old, &next).is_empty();
                if changed && !preview {
                    next = commit(db, &t.id, &old, next, actor, Some("일괄 편집"))?;
                    db.execute("INSERT INTO batches VALUES(?,?,?)", params![group, t.id, next.revision])?;
                }
                out.push(BatchRow {
                    id: t.id.clone(),
                    previous: old.title().into(),
                    title: next.title().into(),
                    template: next.template_name().into(),
                    revision: next.revision,
                    changed,
                    batch_id: (changed && !preview).then(|| group.clone()),
                });
            }
            Ok(out)
        })
    }
    pub fn undo_batch(&self, group: &str, actor: &str) -> Result<Vec<Value>> {
        ensure!(valid_id(group), "일괄 기록 번호를 확인하세요.");
        self.transaction(true, |db| {
            let mut stmt = db.prepare("SELECT doc,revision FROM batches WHERE group_id=?")?;
            let rows = stmt
                .query_map([group], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u64>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            ensure!(!rows.is_empty(), "취소할 일괄 편집이 없습니다.");
            let mut out = vec![];
            for (id, n) in rows {
                let old = state(db, &id, None)?;
                ensure!(
                    old.revision == n,
                    "‘{}’에 추가 변경이 있어서 전체 취소를 중단했습니다.",
                    old.title()
                );
                let next = state(db, &id, Some(n - 1))?;
                let new = commit(db, &id, &old, next, actor, Some("일괄 편집 실행 취소"))?;
                out.push(json!({"id":id,"revision":new.revision,"title":new.title()}));
            }
            Ok(out)
        })
    }
}
fn imported(db: &Connection, id: &str) -> Result<Vec<Value>> {
    let bytes: Vec<u8> = db.query_row("SELECT imported FROM documents WHERE id=?", [id], |r| r.get(0))?;
    decode(&bytes)
}
fn prior_event(e: &Value) -> Value {
    let kind = e["type"].as_str().unwrap_or("");
    let label = match kind {
        "text_changed" => "문항 수정",
        "created" => "문서 생성",
        "import" => "가져오기",
        "export" => "내보내기",
        "regions_changed" => "원본 영역 변경",
        "ocr_started" => "OCR 시작",
        "ocr_completed" => "OCR 완료",
        "spelling_changed" => "맞춤법 교정",
        "template_selected" => "양식 선택",
        "ocr_ai_corrected" => "AI 교정",
        "ocr_replaced" => "OCR 다시 인식",
        "boxes_changed" => "조건 박스 변경",
        "output_options_changed" => "출력 설정",
        "" => "이전 작업",
        _ => kind,
    };
    let mut changes = vec![];
    if kind == "editor_changed" {
        if let Some(items) = e["changes"].as_array() {
            for v in items.iter().filter(|item| item.is_object()) {
                changes.push(json!({"key":v["key"],"field":v["field"],"region_id":v["region_id"],"before":v["before"],"after":v["after"]}));
            }
        }
    } else if matches!(kind, "text_changed" | "spelling_changed" | "ocr_ai_corrected" | "ocr_replaced") {
        changes.push(json!({"key":"text","field":"문항 본문","region_id":e["region_id"],"before":e.get("before_text").or_else(||e.get("previous_text")).unwrap_or(&e["before"]),"after":e.get("after_text").unwrap_or(&e["after"])}));
    } else if matches!(kind, "output_options_changed" | "boxes_changed" | "figure_svg_updated") {
        changes.push(json!({"key":"settings","field":label,"region_id":e["region_id"],"before":e["before"],"after":e["after"]}));
    } else if kind == "template_selected" {
        changes.push(json!({"key":"template","field":"양식","after":e["template_id"]}));
    }
    json!({"label":e["label"].as_str().unwrap_or(label),"type":kind,"actor":"가져온 기록","at":e["at"],"changes":changes})
}
