use super::*;
use remote::TreeEntry;
use source::git_blob;
use tempfile::tempdir;
const DOC: &str = "---\nname: example\n---\n# Example\n";

fn src() -> Source {
    Source::parse("https://github.com/acme/demo/tree/main/skills/example").unwrap()
}
fn setup() -> (tempfile::TempDir, SkillStore, PathBuf) {
    let dir = tempdir().unwrap();
    let store = SkillStore::new(dir.path().join("skills")).unwrap();
    let folder = store.skill_dir("example").unwrap();
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("SKILL.md"), DOC).unwrap();
    (dir, store, folder)
}
fn tree(doc: &str) -> Snapshot {
    Snapshot {
        canonical_repo: None,
        private: false,
        sha: "a".repeat(40),
        truncated: false,
        tree: vec![
            TreeEntry {
                path: "skills/example/SKILL.md".into(),
                size: doc.len() as u64,
                mode: "100644".into(),
                sha: git_blob(doc.as_bytes()),
            },
            TreeEntry {
                path: "skills/other/SKILL.md".into(),
                size: 32,
                mode: "100644".into(),
                sha: "b".repeat(40),
            },
        ],
    }
}
#[test]
fn github_links_and_strict_paths() {
    let s = Source::parse(
        "https://github.com/acme/demo/blob/main/skills/example/SKILL.md?plain=1#title",
    )
    .unwrap();
    assert_eq!(s, src());
    assert_eq!(Source::parse(&s.url()).unwrap(), s);
    assert_eq!(
        Source::parse("https://github.com/owner/repo.git")
            .unwrap()
            .repo,
        "owner/repo"
    );
    for url in [
        "file:///tmp/x",
        "http://github.com/a/b",
        "https://github.com.evil.example/a/b",
        "https://x@github.com/a/b",
        "https://github.com/a/b/settings",
        "https://github.com/a/b/tree/main/../bad",
        "https://github.com/a/b/tree/main/%2f",
        "https://github.com/a/b/tree/main/CON",
        "https://github.com/a/b/blob/main/README.md",
    ] {
        assert!(Source::parse(url).is_err(), "{url}")
    }
    let mut t = tree(DOC);
    let mut root = src();
    root.path.clear();
    assert_eq!(t.choices(&root).len(), 2);
    assert!(t.resolve(&root, None).is_err());
    assert_eq!(t.resolve(&root, Some("example")).unwrap(), src());
    t.tree[0].mode = "120000".into();
    assert!(t.files(&src()).is_err());
    t.tree[0].mode = "100644".into();
    t.tree[0].path = "skills/example/../bad".into();
    assert!(t.files(&src()).is_err());
}
#[test]
fn origin_from_git_and_lock_and_metadata() {
    let (dir, store, path) = setup();
    let repo = dir.path().join("work");
    let working = repo.join("skills/example");
    fs::create_dir_all(&working).unwrap();
    fs::create_dir_all(repo.join(".git")).unwrap();
    fs::write(
        repo.join(".git/config"),
        "[remote \"origin\"]\n url = git@github.com:acme/demo.git\n",
    )
    .unwrap();
    fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    store::write_source_metadata(&path, working.to_str().unwrap()).unwrap();
    let get = || available(&store).unwrap().remove(0);
    assert_eq!(get().source.unwrap(), src());
    fs::remove_file(repo.join(".git/config")).unwrap();
    fs::write(
        repo.join(".skill-lock.json"),
        r#"{"skills":{"example":{"source":"acme/demo","skillPath":"skills/example/SKILL.md"}}}"#,
    )
    .unwrap();
    assert_eq!(get().source.unwrap().path, "skills/example");
    fs::remove_file(repo.join(".skill-lock.json")).unwrap();
    fs::write(path.join("SKILL.md"),"---\nname: example\nmetadata:\n  repository: https://github.com/acme/demo/tree/main/skills/example\n---\n").unwrap();
    let hint = get();
    assert_eq!(hint.kind, "metadata");
    assert_eq!(hint.state, "candidate");
    assert_eq!(hint.source.unwrap(), src());
    assert!(set_auto(&store, "example", &hint.digest, true).is_err());
}

#[test]
fn updates_only_for_changed_content_and_protect_local_changes() {
    let (_d, store, path) = setup();
    let d = fingerprint(&path).unwrap().digest;
    save_tracking(
        &path,
        &Tracking {
            source: src(),
            revision: Some("b".repeat(40)),
            digest: d.clone(),
            automatic: false,
            backup: None,
        },
    )
    .unwrap();
    let mut row = available(&store).unwrap().remove(0);
    check(&mut row, &tree(DOC)).unwrap();
    assert_eq!(row.state, "current");
    check(&mut row, &tree("other")).unwrap();
    assert_eq!(row.state, "update");
    set_auto(&store, "example", &d, true).unwrap();
    assert!(available(&store).unwrap()[0].automatic);
    fs::write(path.join("ref.txt"), "custom").unwrap();
    let local = available(&store).unwrap().remove(0);
    assert_eq!(local.state, "modified");
    assert!(expect_same(&store, "example", &d).is_err());
    set_auto(&store, "example", &local.digest, false).unwrap();
    assert_eq!(available(&store).unwrap()[0].state, "modified");
    assert!(set_auto(&store, "example", &local.digest, true).is_err());
}
#[test]
fn transactional_replace_restore_and_failed_stage_recovery() {
    let (dir, store, path) = setup();
    let before = fingerprint(&path).unwrap().digest;
    assert!(swap(
        &store,
        &dir.path().join("absent"),
        "example",
        &before,
        &backup_id()
    )
    .is_err());
    assert_eq!(fs::read_to_string(path.join("SKILL.md")).unwrap(), DOC);
    let id = backup_id();
    let temp = tempdir().unwrap();
    fs::write(temp.path().join("SKILL.md"), "new version").unwrap();
    let next = fingerprint(temp.path()).unwrap().digest;
    save_tracking(
        temp.path(),
        &Tracking {
            source: src(),
            revision: Some("b".repeat(40)),
            digest: next.clone(),
            automatic: true,
            backup: Some(id.clone()),
        },
    )
    .unwrap();
    swap(&store, temp.path(), "example", &before, &id).unwrap();
    assert!(restore(&store, "example", &before).is_err());
    restore(&store, "example", &next).unwrap();
    assert_eq!(fingerprint(&path).unwrap().digest, before);
}

#[tokio::test]
async fn batch_uses_reviewed_sources_and_reports_each_failure_independently() {
    let (_dir, store, folder) = setup();
    let digest = fingerprint(&folder).unwrap().digest;
    let req = UpdateRequest {
        slug: "example".into(),
        source: src(),
        revision: "b".repeat(40),
        digest: digest.clone(),
    };
    save_tracking(
        &folder,
        &Tracking {
            source: src(),
            revision: Some("c".repeat(40)),
            digest,
            automatic: false,
            backup: None,
        },
    )
    .unwrap();
    let mut snapshots = Snapshots::default();
    snapshots.0.insert(
        ("acme/demo".into(), "main".into()),
        Ok(Arc::new(tree("different"))),
    );
    assert!(update_many(&store, vec![], Snapshots::default(), |_| {})
        .await
        .is_err());
    assert!(update_many(
        &store,
        vec![req.clone(), req.clone()],
        Snapshots::default(),
        |_| {}
    )
    .await
    .is_err());
    let mut changed = req.clone();
    changed.source.path = "skills/other".into();
    let result = update_many(&store, vec![changed], Snapshots::default(), |_| {})
        .await
        .unwrap();
    assert!(result[0]
        .result
        .as_ref()
        .unwrap_err()
        .contains("copie locale"));
    let missing = UpdateRequest {
        slug: "missing".into(),
        ..req.clone()
    };
    let mut progress = Vec::new();
    let results = update_many(&store, vec![missing, req], snapshots, |r| {
        progress.push(r.slug.clone())
    })
    .await
    .unwrap();
    assert_eq!(progress, ["missing", "example"]);
    assert!(results[0].result.is_err());
    assert!(results[1]
        .result
        .as_ref()
        .unwrap_err()
        .contains("Une autre version"));
    assert_eq!(fs::read_to_string(folder.join("SKILL.md")).unwrap(), DOC);
}

#[tokio::test]
#[ignore = "Downloads an older public skill into a temporary library and verifies opt-in update and restore"]
async fn live_update_and_restore() {
    let dir = tempdir().unwrap();
    let store = SkillStore::new(dir.path().join("skills")).unwrap();
    let client = net::client().unwrap();
    let src = Source::parse("https://github.com/android/skills/tree/HEAD/jetpack-compose/adaptive")
        .unwrap();
    let latest = Snapshot::fetch(&client, &src).await.unwrap();
    let current = latest.digest(&src).unwrap();
    let historical = include_str!("../../data/sources.tsv")
        .lines()
        .map(|r| r.split('\t').collect::<Vec<_>>())
        .find(|c| c[2] == src.repo && c[3] == src.path && c[1] != current)
        .expect("historical version");
    let old = Source {
        branch: historical[4].into(),
        ..src.clone()
    };
    let remote = Snapshot::fetch(&client, &old).await.unwrap();
    let target = store.skill_dir("adaptive").unwrap();
    fs::create_dir(&target).unwrap();
    remote.download(&client, &old, &target).await.unwrap();
    let original = fingerprint(&target).unwrap().digest;
    assert_eq!(original, historical[1]);
    let row = scan(&store, true, true).await.unwrap().pop().unwrap();
    assert_eq!(row.kind, "verified");
    assert_eq!(row.state, "update", "{:?}", row.message);
    assert!(!row.automatic);
    assert_eq!(original, fingerprint(&target).unwrap().digest);
    set_auto(&store, "adaptive", &original, true).unwrap();
    let row = scan(&store, true, true).await.unwrap().pop().unwrap();
    assert_eq!(row.state, "updated", "{:?}", row.message);
    assert_eq!(row.digest, current);
    assert!(row.backup.is_some());
    restore(&store, "adaptive", &row.digest).unwrap();
    let restored = inspect(&store, &store.get_skill("adaptive").unwrap()).unwrap();
    assert_eq!(restored.digest, original);
    assert!(!restored.automatic);
    println!(
        "adaptive: {} -> {} -> {} (automatic updates paused)",
        &old.branch[..8],
        &latest.sha[..8],
        &old.branch[..8]
    );
}

#[tokio::test]
#[ignore = "Read-only diagnostics on a supplied copy"]
async fn sample_library() {
    let store = SkillStore::new(PathBuf::from(std::env::var("SKEEL_SAMPLE").unwrap())).unwrap();
    let versions = scan(&store, true, false).await.unwrap();
    let mut counts = std::collections::BTreeMap::new();
    for row in &versions {
        *counts
            .entry(format!("{} / {}", row.kind, row.state))
            .or_insert(0) += 1;
    }
    let tagged = store
        .list_skills()
        .unwrap()
        .iter()
        .filter(|s| !s.inferred_tags.is_empty())
        .count();
    println!(
        "{} skills, {tagged} auto-tagged, {counts:?}",
        versions.len()
    );
    for r in versions.iter().filter(|v| v.state == "error").take(5) {
        println!("{:?} {:?}", r.source, r.message);
    }
}

#[tokio::test]
#[ignore = "Validates the public catalog with real GitHub snapshots"]
async fn live_catalog() {
    let client = net::client().unwrap();
    let mut snapshots = HashMap::new();
    let entries: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("../../../src/catalog.json")).unwrap();
    let mut seen = std::collections::HashSet::new();
    let mut count = 0;
    for entry in &entries {
        let src = Source {
            repo: entry["repo"].as_str().unwrap().to_string(),
            branch: "HEAD".into(),
            path: entry["path"].as_str().unwrap().into(),
        };
        let slug = entry["slug"].as_str().unwrap();
        assert!(seen.insert(slug));
        if !snapshots.contains_key(&src.repo) {
            snapshots.insert(
                src.repo.clone(),
                Snapshot::fetch(&client, &src).await.unwrap(),
            );
        }
        let tree = &snapshots[&src.repo];
        let files = tree.files(&src).unwrap();
        if std::env::var_os("SKEEL_FULL_CATALOG").is_some()
            || matches!(slug, "frontend-design" | "adaptive")
        {
            let stage = tempdir().unwrap();
            tree.download(&client, &src, stage.path())
                .await
                .unwrap_or_else(|e| panic!("{slug} {e}"));
            assert!(stage.path().join("SKILL.md").is_file());
            assert_eq!(
                tree.digest(&src).unwrap(),
                fingerprint(stage.path()).unwrap().digest
            );
            println!("{slug}: {} files", files.len());
            count += 1;
        }
    }
    println!(
        "{} skills in {} public repos · {count} full downloads checked",
        entries.len(),
        snapshots.len()
    );
}
