//! Opt-in desktop service. Only known editor folders are eligible. An item must
//! have identical contents in two successive scans before it can be moved.
use super::*;
use crate::{
    commands::AppState,
    github::{db_lock, fingerprint},
};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Default)]
struct Watch {
    previous: HashMap<PathBuf, String>,
}

#[derive(Default, Clone, serde::Serialize, PartialEq, Eq, Debug)]
struct Summary {
    imported: usize,
    moved: usize,
    kept: usize,
}

fn enabled(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    let settings = state.settings();
    settings.onboarding_completed && settings.sync_harness_skills
}

pub(crate) fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut watch = Watch::default();
        let mut last_kept = 0;
        let mut delay = 3;
        loop {
            tokio::time::sleep(Duration::from_secs(delay)).await;
            if !enabled(&app) {
                delay = 5;
                watch.previous.clear();
                last_kept = 0;
                continue;
            }
            delay = 30;
            let handle = app.clone();
            let result = tauri::async_runtime::spawn_blocking(move || {
                let state = handle.state::<AppState>();
                let summary = watch.tick(&state.store, current_specs(&[]), || enabled(&handle));
                (watch, summary)
            })
            .await;
            match result {
                Ok((next, summary)) => {
                    watch = next;
                    if summary.moved > 0 || summary.imported > 0 || last_kept != summary.kept {
                        last_kept = summary.kept;
                        let _ = app.emit("skeel-sync", summary);
                    }
                }
                Err(_) => watch = Watch::default(),
            }
        }
    });
}

fn plain(path: &Path) -> bool {
    path.ancestors()
        .all(|p| fs::symlink_metadata(p).is_ok_and(|m| !is_link(&m)))
}

fn reject() -> AppError {
    AppError::Conflict("Source conservée dans l’éditeur.".into())
}

fn source_digest(path: &Path) -> AppResult<String> {
    if !plain(path)
        || path
            .file_stem()
            .is_none_or(|s| s.eq_ignore_ascii_case("skeel") || s.to_string_lossy().starts_with('.'))
    {
        return Err(reject());
    }
    // Never automatically move files the importer excludes, even on a digest match.
    for entry in walkdir::WalkDir::new(path).follow_links(false) {
        let entry = entry.map_err(|_| reject())?;
        let meta = fs::symlink_metadata(entry.path())?;
        let name = entry.file_name().to_str().ok_or_else(reject)?;
        if is_link(&meta)
            || !(meta.is_dir() || meta.is_file())
            || is_metadata_file(name)
            || matches!(
                name.to_ascii_lowercase().as_str(),
                ".git" | "node_modules" | "target" | "__macosx" | ".skeel-managed"
            )
        {
            return Err(reject());
        }
    }
    let file = if path.is_file() {
        path.to_owned()
    } else {
        path.join("SKILL.md")
    };
    if fs::metadata(&file)?.len() > 5 * 1024 * 1024 {
        return Err(reject());
    }
    let doc = fs::read_to_string(file)?;
    // A standalone Markdown file might be an editor's README, changelog or notes.
    if path.is_file() {
        let mut lines = doc.lines();
        if lines.next() != Some("---") {
            return Err(reject());
        }
        let mut named = false;
        let mut closed = false;
        for line in lines {
            if line.trim() == "---" {
                closed = true;
                break;
            }
            named |= line
                .strip_prefix("name:")
                .is_some_and(|s| !s.trim().is_empty());
        }
        if !named || !closed {
            return Err(reject());
        }
    }
    if doc.trim().is_empty() {
        return Err(reject());
    }
    Ok(fingerprint(path)?.digest)
}

fn archive(
    store: &SkillStore,
    path: &Path,
    installed: &Path,
    digest: &str,
    active: &impl Fn() -> bool,
) -> AppResult<()> {
    let base = store.root().parent().ok_or_else(reject)?;
    let backups = base.join("backups");
    let archive_root = backups.join("harnesses");
    if !plain(base)
        || [backups.as_path(), &archive_root]
            .iter()
            .any(|dir| fs::symlink_metadata(dir).is_ok_and(|m| is_link(&m)))
    {
        return Err(reject());
    }
    fs::create_dir_all(&archive_root)?;
    let tmp = tempfile::Builder::new()
        .prefix("sync-")
        .tempdir_in(archive_root)?;
    let dest = tmp.path().join("original");
    fs::create_dir(&dest)?;
    let target = dest.join(path.file_name().ok_or_else(reject)?);
    fs::write(tmp.path().join("source.json"), serde_json::to_vec(path)?)?;
    if !plain(installed)
        || fingerprint(installed)?.digest != digest
        || source_digest(path)? != digest
        || !active()
    {
        return Err(reject());
    }
    // Same-volume rename only. On failure (locked item, different drive), preserve the source.
    fs::rename(path, &target)?;
    let _saved = tmp.keep();
    // If a concurrent write landed in the short rename window, put the original back.
    if !source_digest(&target).is_ok_and(|hash| hash == digest)
        || !fingerprint(installed).is_ok_and(|fp| fp.digest == digest)
    {
        if !path.try_exists()? {
            fs::rename(&target, path)?;
        }
        return Err(reject());
    }
    Ok(())
}

impl Watch {
    fn tick(
        &mut self,
        store: &SkillStore,
        mut specs: Vec<HarnessSpec>,
        active: impl Fn() -> bool,
    ) -> Summary {
        let mut summary = Summary::default();
        let mut next = HashMap::new();
        // Keep custom/project paths out of the automatic action, even for nested skill folders.
        specs.retain(|spec| spec.id != "workspace-custom");
        for spec in &mut specs {
            spec.skills_dirs
                .retain(|p| p.is_absolute() && p.is_dir() && plain(p));
        }
        let root = canonicalize_lossy(store.root());
        for item in scan_specs(store, &specs)
            .into_iter()
            .flat_map(|h| h.discovered_skills)
        {
            if !active() {
                break;
            }
            let path = PathBuf::from(&item.source_path);
            let canonical = canonicalize_lossy(&path);
            if is_within(&canonical, &root)
                || is_within(&root, &canonical)
                || item.slug == "skeel"
                || item.copy_state.as_deref().is_some_and(|s| s != "identical")
            {
                summary.kept += 1;
                continue;
            }
            let Ok(digest) = source_digest(&path) else {
                summary.kept += 1;
                continue;
            };
            if self.previous.get(&path) != Some(&digest) {
                next.insert(path, digest);
                continue;
            }
            let result = (|| -> AppResult<()> {
                let _guard = db_lock(store)?;
                if !active() || source_digest(&path)? != digest {
                    return Err(reject());
                }
                let slug = item.stored_slug.as_deref().unwrap_or(&item.slug);
                let dest = store.skill_dir(slug)?;
                if !dest.try_exists()? {
                    installer::install_from_local_path_with_source(
                        store,
                        &canonical,
                        Some(slug),
                        false,
                        &canonical.to_string_lossy(),
                    )?;
                    summary.imported += 1;
                }
                if store.read_file(slug, None)?.content.trim().is_empty() {
                    return Err(reject());
                }
                archive(store, &path, &dest, &digest, &active)
            })();
            if result.is_ok() {
                summary.moved += 1;
            } else {
                summary.kept += 1;
                next.insert(path, digest);
            }
        }
        self.previous = next;
        summary
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn skill(parent: &Path, name: &str, text: &str) -> PathBuf {
        let path = parent.join(name);
        fs::create_dir_all(&path).unwrap();
        fs::write(
            path.join("SKILL.md"),
            format!("---\nname: {name}\n---\n{text}"),
        )
        .unwrap();
        path
    }

    #[test]
    fn moves_only_verified_stable_sources_and_keeps_recoverable_originals() {
        let d = plain_test_home();
        let home = d.path();
        let store = SkillStore::new(home.join(".skeel/skills")).unwrap();
        let editor = home.join(".codex/skills");
        let project = home.join("project");
        let new = skill(&editor, "new", "first");
        let duplicate = skill(&editor, "same", "same");
        skill(store.root(), "same", "same");
        let conflict = skill(&editor, "conflict", "source");
        skill(store.root(), "conflict", "edited");
        let custom = skill(&project, "custom", "personal");
        let guide = skill(&editor, "skeel", "keep");
        let ignored = skill(&editor, "withgit", "keep");
        fs::create_dir(ignored.join(".git")).unwrap();
        let notes = editor.join("notes.md");
        fs::write(&notes, "# Notes").unwrap();
        let single = editor.join("standalone.md");
        fs::write(&single, "---\nname: standalone\n---\nText").unwrap();

        let mut watch = Watch::default();
        let tick = |watch: &mut Watch| {
            watch.tick(
                &store,
                specs_for(home, None, None, &[project.to_string_lossy().into()]),
                || true,
            )
        };
        assert_eq!(tick(&mut watch).moved, 0);
        fs::write(new.join("reference.md"), "updated").unwrap();
        let second = tick(&mut watch);
        assert_eq!((second.imported, second.moved), (1, 2));
        assert!(new.exists() && !duplicate.exists() && !single.exists());
        let third = tick(&mut watch);
        assert_eq!((third.imported, third.moved), (1, 1));
        assert!(!new.exists());
        assert_eq!(
            fs::read_to_string(store.root().join("new/reference.md")).unwrap(),
            "updated"
        );
        for path in [custom, conflict, ignored, guide, notes] {
            assert!(path.exists());
        }
        assert_eq!(
            fs::read_dir(home.join(".skeel/backups/harnesses"))
                .unwrap()
                .count(),
            3
        );
        assert!(store
            .read_file("conflict", None)
            .unwrap()
            .content
            .ends_with("edited"));
        assert_eq!(tick(&mut watch).moved, 0);
    }

    #[cfg(unix)]
    #[test]
    fn linked_editor_roots_are_still_excluded() {
        let home = plain_test_home();
        let actual = home.path().join("editor");
        let source = skill(&actual, "a", "sample");
        let link = home.path().join("linked");
        std::os::unix::fs::symlink(&actual, &link).unwrap();
        assert!(source_digest(&source).is_ok());
        assert!(source_digest(&link.join("a")).is_err());
    }

    #[test]
    fn same_length_change_and_disabled_sync_cannot_remove_a_source() {
        let d = plain_test_home();
        let store = SkillStore::new(d.path().join(".skeel/skills")).unwrap();
        let source = skill(&d.path().join("test"), "a", "same");
        let dest = skill(store.root(), "a", "diff");
        let digest = source_digest(&source).unwrap();
        assert!(archive(&store, &source, &dest, &digest, &|| true).is_err());
        skill(store.root(), "a", "same");
        assert!(archive(&store, &source, &dest, &digest, &|| false).is_err());
        assert!(source.exists());
    }
}
