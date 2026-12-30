//! Resolve GitHub skills by content. Never search GitHub for a user's private Markdown.
pub mod account;
mod remote;
mod source;
#[cfg(test)]
mod tests;
#[cfg(windows)]
mod vault;

use crate::{
    commands::AppState,
    installer,
    models::*,
    net,
    store::{self, SkillStore},
};
use remote::Snapshot;
use serde::{Deserialize, Serialize};
pub use source::{fingerprint, Source};
pub(crate) use source::{git_blob as source_hash, hex};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};
use tauri::State;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tracking {
    source: Source,
    revision: Option<String>,
    digest: String,
    #[serde(default)]
    automatic: bool,
    #[serde(default)]
    backup: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillVersion {
    pub slug: String,
    pub source: Option<Source>,
    pub kind: String,
    pub state: String,
    pub revision: Option<String>,
    pub latest: Option<String>,
    pub digest: String,
    pub automatic: bool,
    pub backup: Option<String>,
    pub message: Option<String>,
}

fn read_tracking(dir: &Path) -> AppResult<Option<Tracking>> {
    let file = dir.join(store::METADATA_FILE);
    if !file.try_exists()? {
        return Ok(None);
    }
    if file.is_symlink() {
        return Err(AppError::invalid("Métadonnées liées."));
    }
    let raw: serde_json::Value = serde_json::from_slice(&fs::read(file)?)?;
    let Some(value) = raw.get("github") else {
        return Ok(None);
    };
    let meta: Tracking = serde_json::from_value(value.clone())?;
    meta.source.validate()?;
    Ok(Some(meta))
}
fn save_tracking(dir: &Path, t: &Tracking) -> AppResult<()> {
    let file = dir.join(store::METADATA_FILE);
    if file.is_symlink() {
        return Err(AppError::invalid("Métadonnées liées."));
    }
    let mut raw = if file.try_exists()? {
        serde_json::from_slice::<serde_json::Value>(&fs::read(&file)?)?
    } else {
        let (source, installed) = store::read_source_metadata(dir);
        serde_json::json!({"source":source.unwrap_or_default(),"installedAt":installed.unwrap_or_default()})
    };
    if !raw.is_object() {
        return Err(AppError::invalid("Métadonnées invalides."));
    }
    raw["github"] = serde_json::to_value(t)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&mut tmp, &raw)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    tmp.persist(file).map_err(|e| e.error)?;
    Ok(())
}

fn inspect(store: &SkillStore, skill: &SkillMeta) -> AppResult<SkillVersion> {
    let dir = store.skill_dir(&skill.slug)?;
    let fp = fingerprint(&dir)?;
    let mut row = SkillVersion {
        slug: skill.slug.clone(),
        source: None,
        kind: "unknown".into(),
        state: "unlinked".into(),
        revision: None,
        latest: None,
        digest: fp.digest.clone(),
        automatic: false,
        backup: None,
        message: None,
    };
    if let Some(t) = read_tracking(&dir)? {
        row.source = Some(t.source);
        row.kind = "tracked".into();
        row.revision = t.revision;
        row.automatic = t.automatic;
        row.backup = t.backup;
        row.state = if fp.digest != t.digest {
            "modified"
        } else {
            "unchecked"
        }
        .into();
    } else {
        let doc = fs::read_to_string(
            store::find_skill_markdown(&dir).ok_or_else(|| AppError::not_found("SKILL.md"))?,
        )?;
        if let Some((source, kind, rev)) = source::infer(skill, &fp, &doc) {
            row.source = Some(source);
            row.kind = kind.into();
            row.revision = rev;
            row.state = if matches!(kind, "catalog" | "metadata" | "partial" | "git") {
                "candidate"
            } else {
                "unchecked"
            }
            .into();
        }
    }
    Ok(row)
}

fn available(store: &SkillStore) -> AppResult<Vec<SkillVersion>> {
    store
        .list_skills()?
        .iter()
        .map(|skill| {
            Ok(inspect(store, skill).unwrap_or_else(|e| SkillVersion {
                slug: skill.slug.clone(),
                source: None,
                kind: "unknown".into(),
                state: "error".into(),
                revision: None,
                latest: None,
                digest: String::new(),
                automatic: false,
                backup: None,
                message: Some(e.to_string()),
            }))
        })
        .collect()
}

fn check(row: &mut SkillVersion, tree: &Snapshot) -> AppResult<()> {
    let source = row.source.as_ref().unwrap();
    // Never switch an already tracked skill to another folder if its upstream disappears.
    let src = if row.kind == "github" && source.path.is_empty() {
        tree.resolve(source, Some(&row.slug))?
    } else {
        source.clone()
    };
    if !tree.choices(&src).contains(&src) {
        row.state = "removed".into();
        return Ok(());
    }
    let digest = tree.digest(&src)?;
    row.source = Some(src);
    row.latest = Some(tree.sha.clone());
    if digest == row.digest {
        row.state = "current".into();
        if row.revision.is_none() {
            row.revision = Some(tree.sha.clone())
        }
    } else if row.kind == "github" && row.revision.is_none() {
        row.state = "candidate".into();
    } else {
        row.state = "update".into()
    }
    Ok(())
}

pub(crate) fn db_lock(store: &SkillStore) -> AppResult<fs::File> {
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(store.root().join(".versions.lock"))?;
    lock.lock()?;
    Ok(lock)
}
fn expect_same(store: &SkillStore, slug: &str, expected: &str) -> AppResult<PathBuf> {
    let dest = store.skill_dir(slug)?;
    if fingerprint(&dest)?.digest != expected {
        return Err(AppError::Conflict(
            "Le contenu local a changé. Vérifiez à nouveau les versions.".into(),
        ));
    }
    Ok(dest)
}

fn swap(
    store: &SkillStore,
    stage: &Path,
    slug: &str,
    expected: &str,
    transaction: &str,
) -> AppResult<PathBuf> {
    let dest = expect_same(store, slug, expected)?;
    let root = store
        .root()
        .parent()
        .ok_or_else(|| AppError::invalid("Dossier de sauvegarde absent."))?
        .join("backups");
    let folder = root.join(slug);
    if root.is_symlink() || folder.is_symlink() {
        return Err(AppError::Forbidden("Dossier de sauvegarde lié.".into()));
    }
    fs::create_dir_all(&folder)?;
    let old = folder.join(transaction);
    if old.try_exists()? {
        return Err(AppError::Conflict("Sauvegarde déjà présente.".into()));
    }
    fs::rename(&dest, &old)?;
    let result = (|| -> AppResult<()> {
        if fingerprint(&old)?.digest != expected {
            return Err(AppError::Conflict("Les fichiers ont changé.".into()));
        }
        fs::rename(stage, &dest)?;
        Ok(())
    })();
    if let Err(e) = result {
        if let Err(recovery) = fs::rename(&old, &dest) {
            return Err(AppError::internal(format!(
                "{e} · {recovery} · copie conservée dans {}",
                old.display()
            )));
        }
        return Err(e);
    }
    store.changed(slug);
    Ok(old)
}
fn backup_id() -> String {
    chrono::Utc::now().format("%Y%m%d-%H%M%S-%f").to_string()
}

async fn apply(
    store: &SkillStore,
    client: &reqwest::Client,
    tree: &Snapshot,
    row: &SkillVersion,
) -> AppResult<()> {
    let source = row
        .source
        .clone()
        .ok_or_else(|| AppError::invalid("Source absente."))?;
    if row.state != "update" || row.latest.as_ref() != Some(&tree.sha) {
        return Err(AppError::Conflict("Version non validée.".into()));
    }
    let temp = tempfile::Builder::new()
        .prefix(".skeel-check-")
        .tempdir_in(store.root())?;
    tree.download(client, &source, temp.path()).await?;
    let _guard = db_lock(store)?;
    let current = inspect(store, &store.get_skill(&row.slug)?)?;
    if current.source.as_ref() != Some(&source)
        || current.state != "unchecked"
        || row.automatic != current.automatic
    {
        return Err(AppError::Conflict(
            "Source ou préférences modifiées. Relancez la vérification.".into(),
        ));
    }
    // Persist the canonical name only after the original source and digest were rechecked.
    let source = tree.canonical(source);
    let id = backup_id();
    store::write_source_metadata(temp.path(), &source.url())?;
    save_tracking(
        temp.path(),
        &Tracking {
            source: source.clone(),
            revision: Some(tree.sha.clone()),
            digest: tree.digest(&source)?,
            automatic: current.automatic,
            backup: Some(id.clone()),
        },
    )?;
    swap(store, temp.path(), &row.slug, &row.digest, &id)?;
    Ok(())
}

pub async fn install(
    store: &SkillStore,
    source: Source,
    req: &InstallRequest,
    use_account: bool,
) -> AppResult<InstallResult> {
    let client = net::client()?;
    let tree = if use_account {
        Snapshot::browse(&client, &source).await?
    } else {
        // An MCP caller cannot delegate a download using the desktop user's private credentials.
        Arc::new(Snapshot::fetch_with_access(&client, &source, false).await?)
    };
    let chosen = tree.canonical(tree.resolve(&source, None)?);
    let stage = tempfile::Builder::new()
        .prefix(".skeel-github-")
        .tempdir_in(store.root())?;
    tree.download(&client, &chosen, stage.path()).await?;
    let text = fs::read_to_string(stage.path().join("SKILL.md"))?;
    let name = store::parse_frontmatter(&text).name;
    let fallback = chosen
        .path
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| chosen.repo.split('/').next_back().unwrap());
    let slug = store::sanitize_slug(
        req.name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or(name.as_deref())
            .unwrap_or(fallback),
    )?;
    let dest = store.skill_dir(&slug)?;
    let _guard = db_lock(store)?;
    let exists = dest.try_exists()?;
    if exists && !req.overwrite {
        return Err(AppError::Conflict(format!("Skill déjà installé · {slug}")));
    }
    let backup = exists.then(backup_id);
    store::write_source_metadata(stage.path(), &chosen.url())?;
    save_tracking(
        stage.path(),
        &Tracking {
            digest: tree.digest(&chosen)?,
            revision: Some(tree.sha.clone()),
            source: chosen,
            automatic: false,
            backup: backup.clone(),
        },
    )?;
    if let Some(id) = backup {
        swap(store, stage.path(), &slug, &fingerprint(&dest)?.digest, &id)?;
    } else {
        fs::rename(stage.path(), &dest)?;
    }
    installer::build_result(store, &slug, exists)
}

#[tauri::command]
pub async fn github_skills(url: String) -> AppResult<Vec<Source>> {
    let src = Source::parse(&url)?;
    let tree = Snapshot::browse(&net::client()?, &src).await?;
    let choices = tree.choices(&src);
    if choices.is_empty() {
        return Err(AppError::not_found(
            "Aucun SKILL.md dans ce dossier GitHub.",
        ));
    }
    Ok(choices)
}

#[derive(Default)]
struct Snapshots(HashMap<(String, String), Result<Arc<Snapshot>, String>>);

impl Snapshots {
    async fn get(&mut self, client: &reqwest::Client, src: &Source) -> AppResult<Arc<Snapshot>> {
        let key = (src.repo.to_ascii_lowercase(), src.branch.clone());
        // Private trees are scoped to a directory. ':' cannot occur in a validated ref.
        let scoped = (key.0.clone(), format!("{}:{}", src.branch, src.path));
        if let Some(entry) = self.0.get(&key).or_else(|| self.0.get(&scoped)) {
            return entry.clone().map_err(AppError::internal);
        }
        let entry = Snapshot::fetch(client, src)
            .await
            .map(Arc::new)
            .map_err(|e| e.to_string());
        let target = if entry.as_ref().is_ok_and(|s| !s.private) {
            key
        } else {
            scoped
        };
        self.0.insert(target, entry.clone());
        entry.map_err(AppError::internal)
    }
}

pub async fn scan(
    store: &SkillStore,
    online: bool,
    automatic: bool,
) -> AppResult<Vec<SkillVersion>> {
    let mut versions = available(store)?;
    if !online {
        return Ok(versions);
    }
    let client = net::client()?;
    let mut fetched = Snapshots::default();
    for row in &mut versions {
        if row.state != "unchecked" {
            continue;
        }
        let result = async {
            let tree = fetched.get(&client, row.source.as_ref().unwrap()).await?;
            check(row, &tree)?;
            if automatic && row.state == "update" && row.automatic {
                apply(store, &client, &tree, row).await?;
                *row = inspect(store, &store.get_skill(&row.slug)?)?;
                row.latest = row.revision.clone();
                row.state = "updated".into();
            }
            Ok::<_, AppError>(())
        }
        .await;
        if let Err(e) = result {
            row.state = "error".into();
            row.message = Some(e.to_string())
        }
    }
    Ok(versions)
}

#[tauri::command]
pub async fn skill_versions(
    state: State<'_, AppState>,
    online: bool,
    automatic: bool,
) -> AppResult<Vec<SkillVersion>> {
    let allow_automatic = automatic && state.settings().check_skill_updates;
    scan(&state.store, online, allow_automatic).await
}

pub async fn link(
    store: &SkillStore,
    slug: &str,
    url: &str,
    digest: &str,
) -> AppResult<SkillVersion> {
    let mut source = Source::parse(url)?;
    let tree = Snapshot::fetch(&net::client()?, &source).await?;
    source = tree.canonical(tree.resolve(&source, Some(slug))?);
    let remote = tree.digest(&source)?;
    let _guard = db_lock(store)?;
    let dir = expect_same(store, slug, digest)?;
    let revision = (digest == remote).then(|| tree.sha.clone());
    let backup = read_tracking(&dir)?.and_then(|t| t.backup);
    save_tracking(
        &dir,
        &Tracking {
            source,
            revision,
            digest: digest.into(),
            automatic: false,
            backup,
        },
    )?;
    let mut row = inspect(store, &store.get_skill(slug)?)?;
    check(&mut row, &tree)?;
    Ok(row)
}

#[tauri::command]
pub async fn connect_source(
    state: State<'_, AppState>,
    slug: String,
    url: String,
    digest: String,
) -> AppResult<SkillVersion> {
    link(&state.store, &slug, &url, &digest).await
}

#[derive(Deserialize, Clone)]
pub struct UpdateRequest {
    slug: String,
    revision: String,
    digest: String,
    source: Source,
}

#[derive(Serialize, Clone)]
pub struct UpdateOutcome {
    slug: String,
    result: Result<SkillVersion, String>,
}

async fn update_one(
    store: &SkillStore,
    client: &reqwest::Client,
    snapshots: &mut Snapshots,
    request: &UpdateRequest,
) -> AppResult<SkillVersion> {
    let slug = &request.slug;
    let mut row = inspect(store, &store.get_skill(slug)?)?;
    if row.state != "unchecked"
        || row.digest != request.digest
        || row.source.as_ref() != Some(&request.source)
    {
        return Err(AppError::Conflict("La copie locale a changé.".into()));
    }
    let tree = snapshots.get(client, &request.source).await?;
    if tree.sha != request.revision {
        return Err(AppError::Conflict(
            "Une autre version est parue. Relancez la vérification.".into(),
        ));
    }
    check(&mut row, &tree)?;
    apply(store, client, &tree, &row).await?;
    let mut installed = inspect(store, &store.get_skill(slug)?)?;
    installed.latest = installed.revision.clone();
    installed.state = "updated".into();
    Ok(installed)
}

// A batch is an explicit list of reviewed revisions. Never expand it to a new scan.
// Keep one snapshot per repository/branch and independent transactions per skill.
async fn update_many(
    store: &SkillStore,
    requests: Vec<UpdateRequest>,
    mut snapshots: Snapshots,
    mut on_progress: impl FnMut(&UpdateOutcome),
) -> AppResult<Vec<UpdateOutcome>> {
    let mut seen = std::collections::HashSet::new();
    if requests.is_empty()
        || requests
            .iter()
            .any(|r| !seen.insert(r.slug.to_ascii_lowercase()))
    {
        return Err(AppError::invalid("Sélection vide ou en double."));
    }
    let client = net::client()?;
    let mut results = Vec::with_capacity(requests.len());
    for req in requests {
        let result = update_one(store, &client, &mut snapshots, &req)
            .await
            .map_err(|e| e.to_string());
        let outcome = UpdateOutcome {
            slug: req.slug,
            result,
        };
        on_progress(&outcome);
        results.push(outcome);
    }
    Ok(results)
}

#[tauri::command]
pub async fn update_skills(
    state: State<'_, AppState>,
    requests: Vec<UpdateRequest>,
    progress: tauri::ipc::Channel<String>,
) -> AppResult<Vec<UpdateOutcome>> {
    update_many(&state.store, requests, Snapshots::default(), |outcome| {
        let _ = progress.send(outcome.slug.clone());
    })
    .await
}

#[tauri::command]
pub fn set_skill_auto(
    state: State<'_, AppState>,
    slug: String,
    digest: String,
    enabled: bool,
) -> AppResult<()> {
    set_auto(&state.store, &slug, &digest, enabled)
}

fn set_auto(store: &SkillStore, slug: &str, digest: &str, enabled: bool) -> AppResult<()> {
    let _guard = db_lock(store)?;
    let dir = expect_same(store, slug, digest)?;
    let row = inspect(store, &store.get_skill(slug)?)?;
    if !enabled {
        if let Some(mut tracked) = read_tracking(&dir)? {
            tracked.automatic = false;
            save_tracking(&dir, &tracked)?;
        }
        return Ok(());
    }
    if row.revision.is_none()
        || row.state != "unchecked"
        || !matches!(row.kind.as_str(), "tracked" | "verified")
    {
        return Err(AppError::invalid(
            "Validez d’abord la version GitHub de ce skill.",
        ));
    }
    save_tracking(
        &dir,
        &Tracking {
            source: row.source.unwrap(),
            revision: row.revision,
            digest: row.digest,
            automatic: true,
            backup: row.backup,
        },
    )
}

#[tauri::command]
pub fn restore_skill(state: State<'_, AppState>, slug: String, digest: String) -> AppResult<()> {
    restore(&state.store, &slug, &digest)
}
fn restore(store: &SkillStore, slug: &str, digest: &str) -> AppResult<()> {
    let _guard = db_lock(store)?;
    let dir = expect_same(store, slug, digest)?;
    let tracked = read_tracking(&dir)?.ok_or_else(|| AppError::not_found("Suivi absent."))?;
    let id = tracked
        .backup
        .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit() || c == b'-'))
        .ok_or_else(|| AppError::not_found("Sauvegarde absente."))?;
    let root = store.root().parent().unwrap().join("backups");
    let old = root.join(slug).join(id);
    if root.is_symlink() || root.join(slug).is_symlink() || old.is_symlink() || !old.is_dir() {
        return Err(AppError::invalid("Sauvegarde invalide."));
    }
    let _ = fingerprint(&old)?;
    // Restoring is a deliberate opt-out from automatic updates.
    if let Some(mut previous) = read_tracking(&old)? {
        previous.automatic = false;
        save_tracking(&old, &previous)?;
    }
    swap(store, &old, slug, digest, &backup_id())?;
    Ok(())
}
