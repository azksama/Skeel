//! Derived, disposable index. Only the skill tree is authoritative.
use crate::{
    discovery,
    models::{AppError, AppResult, SkillMeta},
    store::{parse_frontmatter, SkillStore},
};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use rusqlite::{params, Connection, ErrorCode, OptionalExtension, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime},
};

const SCHEMA: &str = "
 CREATE TABLE IF NOT EXISTS summary(singleton INTEGER PRIMARY KEY CHECK(singleton=1),
   revision INTEGER NOT NULL, total INTEGER NOT NULL, count INTEGER NOT NULL, encoder BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS docs(id INTEGER PRIMARY KEY, slug TEXT UNIQUE NOT NULL, title TEXT NOT NULL,
   meta TEXT NOT NULL CHECK(json_valid(meta)), blob TEXT NOT NULL, manifest BLOB NOT NULL, fingerprint BLOB NOT NULL,
   tokens INTEGER NOT NULL, vector TEXT NOT NULL CHECK(json_valid(vector)));
 CREATE INDEX IF NOT EXISTS by_title ON docs(title);
 CREATE VIRTUAL TABLE IF NOT EXISTS terms USING fts5(slug,title,tags,description,body,refs,
   tokenize='unicode61 remove_diacritics 2');
 CREATE VIRTUAL TABLE IF NOT EXISTS labels USING fts5(label,tokenize='trigram');
 CREATE TABLE IF NOT EXISTS selections(project BLOB NOT NULL, slug TEXT NOT NULL, uses INTEGER NOT NULL,
   last INTEGER NOT NULL, PRIMARY KEY(project,slug));
 CREATE TABLE IF NOT EXISTS vectors(dim TEXT NOT NULL,weight REAL NOT NULL,doc INTEGER NOT NULL REFERENCES docs(id) ON DELETE CASCADE);
 CREATE INDEX IF NOT EXISTS by_dim ON vectors(dim,weight DESC,doc);
 CREATE INDEX IF NOT EXISTS by_doc ON vectors(doc);
 CREATE TRIGGER IF NOT EXISTS inserted AFTER INSERT ON docs BEGIN
   UPDATE summary SET count=count+1, total=total+new.tokens, revision=revision+1;
 END;
 CREATE TRIGGER IF NOT EXISTS removed AFTER DELETE ON docs BEGIN
   DELETE FROM terms WHERE rowid=old.id;
   DELETE FROM labels WHERE rowid=old.id;
   UPDATE summary SET count=count-1, total=total-old.tokens, revision=revision+1;
 END;
";

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Stats {
    pub count: usize,
    pub total: u64,
    pub revision: u64,
}

#[derive(Default)]
struct Changes {
    dirty: BTreeSet<String>,
    rescan: bool,
}

struct Live {
    db: Connection,
    watcher: Option<RecommendedWatcher>,
    root_time: Option<SystemTime>,
    checked: Instant,
    generation: Option<SystemTime>,
}

#[derive(Default)]
pub(crate) struct Index {
    changes: Arc<Mutex<Changes>>,
    live: Mutex<Option<Live>>,
    reads: AtomicU64,
}

impl std::fmt::Debug for Index {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Index").finish_non_exhaustive()
    }
}

fn watched(root: &Path, changes: Arc<Mutex<Changes>>) -> Option<RecommendedWatcher> {
    let dir = root.to_path_buf();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let mut changes = changes.lock().unwrap_or_else(|e| e.into_inner());
        match res {
            Ok(event) if !event.need_rescan() => {
                if event.kind.is_access() {
                    return;
                }
                for path in event.paths {
                    let Some(name) = path
                        .strip_prefix(&dir)
                        .ok()
                        .and_then(|p| p.iter().next())
                        .and_then(|s| s.to_str())
                    else {
                        changes.rescan = true;
                        continue;
                    };
                    if !name.starts_with('.') {
                        changes.dirty.insert(name.to_owned());
                    }
                }
            }
            _ => changes.rescan = true,
        }
    })
    .ok()?;
    watcher.watch(root, RecursiveMode::Recursive).ok()?;
    Some(watcher)
}

pub(crate) fn path(store: &SkillStore) -> PathBuf {
    let root = store.root();
    if root.file_name().is_some_and(|s| s == "skills") {
        root.parent().unwrap_or(root).join("search-v1.sqlite3")
    } else {
        root.join(".skeel-search-v1.sqlite3")
    }
}

fn modified(file: &Path) -> Option<SystemTime> {
    file.metadata().and_then(|m| m.modified()).ok()
}

fn corrupted(e: &AppError) -> bool {
    matches!(e,AppError::Index(err) if matches!(err.sqlite_error_code(),
        Some(ErrorCode::DatabaseCorrupt|ErrorCode::NotADatabase)))
        || matches!(e,AppError::Internal(s) if s=="index integrity")
}

fn open(file: &Path) -> AppResult<Connection> {
    let db = Connection::open(file)?;
    db.busy_timeout(Duration::from_secs(60))?;
    db.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;
      PRAGMA foreign_keys=ON; PRAGMA temp_store=MEMORY; PRAGMA cache_size=-4096;",
    )?;
    if db.query_row("PRAGMA quick_check(1)", [], |r| r.get::<_, String>(0))? != "ok" {
        return Err(AppError::internal("index integrity"));
    }
    db.execute_batch(SCHEMA)?;
    // quick_check covers SQLite pages, not FTS5's own posting lists.
    db.execute_batch(
        "INSERT INTO terms(terms) VALUES('integrity-check');
                      INSERT INTO labels(labels) VALUES('integrity-check');",
    )?;
    let encoder = Sha256::digest(
        [
            include_bytes!("../data/topics.tsv").as_slice(),
            include_bytes!("../data/training.tsv"),
            include_bytes!("../data/concepts.tsv"),
            b"v1",
        ]
        .concat(),
    );
    db.execute(
        "INSERT OR IGNORE INTO summary VALUES(1,0,0,0,?1)",
        [&encoder[..]],
    )?;
    if !db.query_row(
        "SELECT count=(SELECT count(*) FROM docs)
       AND total=(SELECT coalesce(sum(tokens),0) FROM docs)
       AND count=(SELECT count(*) FROM terms) AND count=(SELECT count(*) FROM labels)
       FROM summary WHERE singleton=1",
        [],
        |r| r.get::<_, bool>(0),
    )? {
        return Err(AppError::internal("index integrity"));
    }
    db.execute(
        "UPDATE docs SET manifest=x'' WHERE (SELECT encoder FROM summary)<>?1",
        [&encoder[..]],
    )?;
    db.execute(
        "UPDATE summary SET encoder=?1 WHERE encoder<>?1",
        [&encoder[..]],
    )?;
    Ok(db)
}

impl Index {
    pub(crate) fn record_read(&self) {
        self.reads.fetch_add(1, Ordering::Relaxed);
    }
    pub(crate) fn reads(&self) -> u64 {
        self.reads.load(Ordering::Relaxed)
    }

    pub(crate) fn changed(&self, store: &SkillStore, slug: &str) {
        self.changes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .dirty
            .insert(slug.to_owned());
        // Make an in-app commit visible to other open connections even if
        // their platform event arrives late. A failure never undoes the install.
        if path(store).is_file() {
            if let Err(e) = self.stats(store) {
                eprintln!("Index: {e}");
            }
        }
    }

    fn start(&self, store: &SkillStore, file: &Path, guard: &Path) -> AppResult<Live> {
        if file.is_symlink() || guard.is_symlink() {
            return Err(AppError::Forbidden("Index lié".into()));
        }
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(guard)?;
        lock.lock()?;
        let watcher = watched(store.root(), self.changes.clone());
        let db = match open(file) {
            Err(e) if corrupted(&e) => {
                // Quarantine just the derived files. No reset of the user's data.
                let stamp = chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default();
                for suffix in ["-wal", "-shm", "", "-journal"] {
                    let name = file.with_extension(format!("sqlite3{suffix}"));
                    if name.try_exists()? {
                        fs::rename(&name, file.with_extension(format!("bad-{stamp}{suffix}")))?;
                    }
                }
                lock.set_modified(SystemTime::now())?;
                open(file)?
            }
            other => other?,
        };
        Ok(Live {
            db,
            watcher,
            root_time: None,
            checked: Instant::now(),
            generation: modified(guard),
        })
    }

    pub(crate) fn with<T>(
        &self,
        store: &SkillStore,
        read: impl Fn(&Connection) -> AppResult<T>,
    ) -> AppResult<T> {
        let mut slot = self.live.lock().unwrap_or_else(|e| e.into_inner());
        let file = path(store);
        let guard = file.with_extension("lock");
        if slot
            .as_ref()
            .is_some_and(|s| s.generation != modified(&guard) || !file.is_file())
        {
            *slot = None;
        }
        for attempt in 0..2 {
            let initial = slot.is_none();
            if initial {
                *slot = Some(self.start(store, &file, &guard)?);
            }
            let live = slot.as_mut().unwrap();
            let root_time = modified(store.root());
            let changes =
                std::mem::take(&mut *self.changes.lock().unwrap_or_else(|e| e.into_inner()));
            let full = initial
                || changes.rescan
                || (live.watcher.is_none() && live.checked.elapsed() >= Duration::from_secs(2));
            // A watcher can deliver only the first few events in a burst. If
            // the directory changed, reconcile membership too, or a late second
            // identity could make an ambiguous title look unique on this call.
            // Existing directories still use their cached manifest.
            let names = live.root_time != root_time;
            let result = (|| {
                if full || names || !changes.dirty.is_empty() {
                    reconcile(store, &mut live.db, full, names, changes.dirty)?;
                    live.root_time = root_time;
                    if full {
                        live.checked = Instant::now();
                    }
                }
                // Ranking and exact resolution must see one revision.
                let tx = live.db.transaction()?;
                let value = read(&tx)?;
                tx.commit()?;
                Ok(value)
            })();
            if let Err(e) = &result {
                *slot = None;
                if attempt == 0 && corrupted(e) {
                    continue;
                }
            }
            return result;
        }
        unreachable!()
    }

    pub(crate) fn stats(&self, store: &SkillStore) -> AppResult<Stats> {
        self.with(store, |db| {
            Ok(db.query_row(
                "SELECT count,total,revision FROM summary WHERE singleton=1",
                [],
                |r| {
                    Ok(Stats {
                        count: r.get::<_, i64>(0)? as usize,
                        total: r.get::<_, i64>(1)? as u64,
                        revision: r.get::<_, i64>(2)? as u64,
                    })
                },
            )?)
        })
    }

    pub(crate) fn sources(
        &self,
        store: &SkillStore,
    ) -> AppResult<Vec<(String, Option<String>, String)>> {
        self.with(store, |db| {
            let mut stmt = db.prepare_cached(
                "SELECT slug,json_extract(meta,'$.source'),blob FROM docs ORDER BY slug",
            )?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    pub(crate) fn list(&self, store: &SkillStore) -> AppResult<Vec<SkillMeta>> {
        self.with(store, |db| {
            let mut stmt = db.prepare_cached("SELECT meta FROM docs ORDER BY slug")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
        })
    }
}

// Names, lengths and timestamps detect changes while Skeel was offline.
// The second digest covers actual indexed bytes. Windows can send extra
// attribute notifications while opening a file. Don't re-parse such files.
pub(crate) fn manifest(dir: &Path) -> AppResult<Vec<u8>> {
    let mut digest = Sha256::new();
    for entry in walkdir::WalkDir::new(dir)
        .follow_root_links(false)
        .sort_by_file_name()
    {
        let entry = entry.map_err(std::io::Error::from)?;
        if !entry.file_type().is_file() {
            continue;
        }
        let m = entry.metadata().map_err(std::io::Error::from)?;
        digest.update(entry.path().as_os_str().as_encoded_bytes());
        digest.update(m.len().to_le_bytes());
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            digest.update(m.ctime().to_le_bytes());
            digest.update(m.ctime_nsec().to_le_bytes());
            digest.update(m.ino().to_le_bytes());
        }
        for stamp in [m.modified(), m.created()] {
            digest.update(
                stamp
                    .ok()
                    .and_then(|v| v.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .unwrap_or_default()
                    .as_nanos()
                    .to_le_bytes(),
            );
        }
    }
    Ok(digest.finalize().to_vec())
}

fn reconcile(
    store: &SkillStore,
    db: &mut Connection,
    full: bool,
    names: bool,
    mut dirty: BTreeSet<String>,
) -> AppResult<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut previous = BTreeMap::new();
    if full || names {
        let mut stmt = tx.prepare_cached("SELECT slug,manifest FROM docs")?;
        for row in stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
        })? {
            let (slug, hash) = row?;
            previous.insert(slug, hash);
        }
        let mut current = BTreeSet::new();
        for entry in fs::read_dir(store.root())? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let key = entry.file_name().to_string_lossy().to_string();
            if store.skill_dir(&key).is_ok() {
                current.insert(key);
            }
        }
        for slug in previous.keys().filter(|s| !current.contains(*s)) {
            dirty.insert(slug.to_string());
        }
        for key in current {
            if full || !previous.contains_key(&key) {
                dirty.insert(key);
            }
        }
    }
    if !full && !names {
        let mut stmt = tx.prepare_cached("SELECT manifest FROM docs WHERE slug=?")?;
        for slug in &dirty {
            if let Some(value) = stmt
                .query_row([slug], |r| r.get::<_, Vec<u8>>(0))
                .optional()?
            {
                previous.insert(slug.clone(), value);
            }
        }
    }
    let slugs = dirty.into_iter().collect::<Vec<_>>();
    let prepare = |slug: &String| prepare_change(store, slug, previous.get(slug));
    let apply = |slug: &String, change| commit_change(&tx, slug, change, full);
    if slugs.len() < 32 {
        for slug in &slugs {
            apply(slug, prepare(slug)?)?;
        }
    } else {
        // Bounded channels keep the whole corpus out of RAM. A single
        // SQLite writer consumes results in slug order, independent of IO scheduling.
        let workers = std::thread::available_parallelism()
            .map_or(2, usize::from)
            .min(6);
        std::thread::scope(|scope| -> AppResult<()> {
            let mut queues = Vec::new();
            for worker in 0..workers {
                let (send, recv) = std::sync::mpsc::sync_channel(1);
                queues.push(recv);
                let items = slugs.iter().skip(worker).step_by(workers);
                std::thread::Builder::new().spawn_scoped(scope, move || {
                    for slug in items {
                        if send.send(prepare(slug)).is_err() {
                            break;
                        }
                    }
                })?;
            }
            for (i, slug) in slugs.iter().enumerate() {
                let item = queues[i % workers]
                    .recv()
                    .map_err(|e| AppError::internal(e.to_string()))??;
                apply(slug, item)?;
            }
            Ok(())
        })?;
    }
    tx.commit()?;
    Ok(())
}

enum Change {
    Unchanged,
    Deleted,
    Upsert(Box<Document>),
}

struct Document {
    stamp: Vec<u8>,
    digest: Vec<u8>,
    blob: String,
    meta: SkillMeta,
    json: String,
    body: String,
    tags: String,
    refs: String,
    vector: BTreeMap<String, f32>,
}

fn prepare_change(store: &SkillStore, slug: &str, prior: Option<&Vec<u8>>) -> AppResult<Change> {
    let Ok(dir) = store.skill_dir(slug) else {
        return Ok(Change::Unchanged);
    };
    if !dir.try_exists()? || dir.is_symlink() || !dir.is_dir() {
        return Ok(Change::Deleted);
    }
    let stamp = manifest(&dir)?;
    if prior == Some(&stamp) {
        return Ok(Change::Unchanged);
    }
    let (meta, raw) = match store.inspect(slug) {
        Ok(data) => data,
        Err(AppError::SkillNotFound(_)) => return Ok(Change::Deleted),
        Err(e) => return Err(e),
    };
    let mut refs = meta.files.join("\n");
    // Never follow links, index arbitrary binary attachments or execute scripts.
    let mut remaining = 128 * 1024;
    for rel in meta
        .files
        .iter()
        .filter(|p| {
            p.starts_with("references/")
                && matches!(p.rsplit('.').next(), Some("md" | "txt" | "rst" | "mdx"))
        })
        .take(32)
    {
        if remaining == 0 {
            break;
        }
        let file = dir.join(rel);
        if file.metadata()?.len() > remaining as u64 {
            continue;
        }
        if let Ok(doc) = store.read_file(slug, Some(rel)) {
            if doc.content.len() <= remaining {
                refs.push('\n');
                refs.push_str(&doc.content);
                remaining -= doc.content.len();
            }
        }
    }
    let json = serde_json::to_string(&meta)?;
    let mut hash = Sha256::new();
    for text in [&raw, &json, &refs] {
        hash.update(text.len().to_le_bytes());
        hash.update(text.as_bytes());
    }
    let digest = hash.finalize().to_vec();

    let blob = crate::github::source_hash(raw.as_bytes());
    let body = parse_frontmatter(&raw).body;
    let tags = meta.tags.join(" ");
    let vector = discovery::embedding(&format!(
        "{} {} {}\n{}",
        slug, meta.name, tags, meta.description
    ));
    Ok(Change::Upsert(Box::new(Document {
        stamp,
        digest,
        blob,
        meta,
        json,
        body,
        tags,
        refs,
        vector,
    })))
}

fn commit_change(tx: &Connection, slug: &str, change: Change, rebuild: bool) -> AppResult<()> {
    let delete = || -> AppResult<()> {
        tx.prepare_cached("DELETE FROM docs WHERE slug=?")?
            .execute([slug])?;
        Ok(())
    };
    let data = match change {
        Change::Unchanged => return Ok(()),
        Change::Deleted => return delete(),
        Change::Upsert(doc) => doc,
    };
    let Document {
        stamp,
        digest,
        blob,
        meta,
        json,
        body,
        tags,
        refs,
        vector,
    } = *data;
    let prior: Option<Vec<u8>> = tx
        .prepare_cached("SELECT fingerprint FROM docs WHERE slug=?")?
        .query_row([slug], |r| r.get(0))
        .optional()?;
    if !rebuild && prior.as_ref() == Some(&digest) {
        tx.prepare_cached("UPDATE docs SET manifest=? WHERE slug=? AND manifest<>?")?
            .execute(params![stamp, slug, stamp])?;
        return Ok(());
    }
    if prior.is_some() {
        delete()?;
    }
    tx.prepare_cached(
        "INSERT INTO docs(slug,title,meta,blob,manifest,fingerprint,tokens,vector)
            VALUES(?,?,?,?,?,?,?,?)",
    )?
    .execute(params![
        slug,
        meta.name.trim().to_lowercase(),
        json,
        blob,
        stamp,
        digest,
        meta.estimated_tokens as i64,
        serde_json::to_string(&vector)?
    ])?;
    let id = tx.last_insert_rowid();
    tx.prepare_cached(
        "INSERT INTO terms(rowid,slug,title,tags,description,body,refs) VALUES(?,?,?,?,?,?,?)",
    )?
    .execute(params![
        id,
        slug,
        meta.name,
        tags,
        meta.description,
        body,
        refs
    ])?;
    tx.prepare_cached("INSERT INTO labels(rowid,label) VALUES(?,?)")?
        .execute(params![id, format!("{} {}", slug, meta.name)])?;
    let mut insert = tx.prepare_cached("INSERT INTO vectors VALUES(?,?,?)")?;
    for (dim, w) in vector {
        insert.execute(params![dim, w, id])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::estimate_tokens;
    fn add(store: &SkillStore, slug: &str, text: &str) {
        let dir = store.skill_dir(slug).unwrap();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), text).unwrap();
    }
    fn eventually(mut ready: impl FnMut() -> bool) {
        let started = Instant::now();
        while !ready() {
            assert!(
                started.elapsed() < Duration::from_secs(8),
                "watcher did not reconcile"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn partial_watcher_batch_cannot_hide_a_second_exact_identity() {
        let home = tempfile::tempdir().unwrap();
        let s = SkillStore::new(home.path().join("skills")).unwrap();
        add(&s, "original", "---\nname: Workshop\n---\n# Original");
        add(&s, "removed", "# Obsolete");
        assert_eq!(s.index.stats(&s).unwrap().count, 2);
        // Freeze event delivery halfway through a batch, even on a fast machine.
        {
            let mut slot = s.index.live.lock().unwrap();
            let live = slot.as_mut().unwrap();
            live.watcher = None;
            live.root_time = None;
            live.checked = Instant::now();
        }
        add(&s, "first", "# First");
        add(&s, "other", "---\nname: Workshop\n---\n# Other");
        fs::remove_dir_all(s.skill_dir("removed").unwrap()).unwrap();
        s.index.changes.lock().unwrap().dirty.insert("first".into());
        let matched = discovery::search(&s, "Workshop", None, None, None, true).unwrap();
        assert!(matched.exact);
        assert_eq!(matched.hits.len(), 2);
        assert_eq!(s.index.stats(&s).unwrap().count, 3);
        assert_eq!(s.index.reads(), 4);
    }

    #[test]
    fn revisions_survive_restart_and_track_external_edits_and_references() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("skills");
        let s = SkillStore::new(root.clone()).unwrap();
        add(&s, "letter", "# Alpha\n\n📦");
        add(&s, "word", "Trusted");
        let initial = s.index.stats(&s).unwrap();
        assert_eq!(initial.total, estimate_tokens("# Alpha\n\n📦") + 2);
        assert_eq!(s.index.reads(), 2);
        drop(s);
        let s = SkillStore::new(root.clone()).unwrap();
        assert_eq!(s.index.stats(&s).unwrap(), initial);
        assert_eq!(s.index.reads(), 0);
        let peer = SkillStore::new(root.clone()).unwrap();
        assert_eq!(peer.index.stats(&peer).unwrap(), initial);
        add(&s, "letter", "# Beta\n\nDetails and feedback");
        eventually(|| s.list_skills().unwrap().iter().any(|m| m.name == "Beta"));
        let changed = s.index.stats(&s).unwrap();
        assert!(changed.revision > initial.revision);
        assert_eq!(peer.index.stats(&peer).unwrap(), changed);
        let refs = root.join("letter/references");
        fs::create_dir(&refs).unwrap();
        fs::write(refs.join("guide.md"), "orichalcum").unwrap();
        eventually(|| !s.search("orichalcum", None, None).unwrap().is_empty());
        assert_eq!(s.index.stats(&s).unwrap().total, changed.total);
        fs::write(refs.join("guide.md"), "adamantium").unwrap();
        eventually(|| !s.search("adamantium", None, None).unwrap().is_empty());
        assert!(s.search("orichalcum", None, None).unwrap().is_empty());
        s.uninstall("letter").unwrap();
        assert_eq!(peer.index.stats(&peer).unwrap().count, 1);
        assert_eq!(s.index.stats(&s).unwrap().total, 2);
        add(&peer, "letter", "# Restored");
        eventually(|| s.index.stats(&s).unwrap().count == 2);
        assert_eq!(
            s.index.stats(&s).unwrap().total,
            2 + estimate_tokens("# Restored")
        );
    }

    #[test]
    fn corrupted_database_is_quarantined_without_changing_user_files() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("skills");
        let s = SkillStore::new(root.clone()).unwrap();
        let raw = "---\r\nname: 标题\r\n---\r\n⚡\r\n";
        add(&s, "original", raw);
        let path = path(&s);
        assert_eq!(s.list_skills().unwrap().len(), 1);
        drop(s);
        fs::write(&path, b"broken cache, not sqlite").unwrap();
        let s = SkillStore::new(root.clone()).unwrap();
        assert_eq!(s.list_skills().unwrap()[0].name, "标题");
        assert_eq!(s.read_file("original", None).unwrap().content, raw);
        assert!(fs::read_dir(home.path()).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains(".bad-")));
    }

    #[test]
    fn simultaneous_first_open_and_cross_process_updates() {
        let home = tempfile::tempdir().unwrap();
        let s = SkillStore::new(home.path().join("skills")).unwrap();
        add(&s, "shared", "# Shared");
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    let peer = SkillStore::new(s.root().into()).unwrap();
                    assert_eq!(peer.index.stats(&peer).unwrap().total, 2);
                    assert_eq!(peer.search("shared", None, None).unwrap().len(), 1);
                });
            }
        });
        assert_eq!(s.index.stats(&s).unwrap().count, 1);
    }
}
