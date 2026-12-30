//! Small, shared and reversible discovery hint. Never adopt a user's own directory.
use super::*;
const TEXT: &str = include_str!("../../data/guide.md");
const PREVIOUS: &str = "---\nname: skeel\ndescription: All skills are on Skeel MCP. Search before starting a task.\n---\nUse search(query), then read(skill) for relevant matches.\n";
const PREVIOUS_DIRECT: &str = "---\nname: skeel\ndescription: Find skills on Skeel MCP.\n---\nKnown slug? Use read. Otherwise search. An exact match gives the full skill. Do not read it twice.\n";
const PREVIOUS_BATCH: &str = "---\nname: skeel\ndescription: Find skills on Skeel MCP.\n---\nKnown slug? read(skill). Else search(query). Exact returns SKILL.md. Batch independent calls.\n";
fn previous(text: &str) -> bool {
    matches!(text, PREVIOUS | PREVIOUS_DIRECT | PREVIOUS_BATCH)
}
const DIR: &str = "skeel";
const MARKER: &str = ".skeel-managed";
const SIGN: &str = "Skeel guide v1\n";

fn location(spec: &HarnessSpec) -> Option<PathBuf> {
    // T3 delegates skill discovery to the agent provider.
    if spec.id == "t3-code" {
        return Some(
            spec.mcp_config
                .as_ref()?
                .ancestors()
                .nth(3)?
                .join(".agents/skills")
                .join(DIR),
        );
    }
    spec.skills_dirs.first().map(|dir| dir.join(DIR))
}

fn plain_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && !is_link(&m))
}
fn marker(dir: &Path) -> bool {
    let mark = dir.join(MARKER);
    dir.file_name().is_some_and(|s| s == DIR)
        && fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && !is_link(&m))
        && plain_file(&mark)
        && fs::read_to_string(mark).is_ok_and(|v| v == SIGN)
}
pub(super) fn managed(dir: &Path) -> bool {
    marker(dir)
        && plain_file(&dir.join("SKILL.md"))
        && fs::read_to_string(dir.join("SKILL.md")).is_ok_and(|v| {
            let text = v.replace("\r\n", "\n");
            text == TEXT.replace("\r\n", "\n") || previous(&text)
        })
}
fn owner(dir: &Path, spec: &HarnessSpec) -> PathBuf {
    dir.join(format!(".skeel-client-{}", spec.id))
}
fn owns(dir: &Path, spec: &HarnessSpec) -> bool {
    let file = owner(dir, spec);
    plain_file(&file) && fs::read_to_string(file).is_ok_and(|v| v == SIGN)
}
pub(super) fn state(spec: &HarnessSpec) -> &'static str {
    let Some(dir) = location(spec) else {
        return "mcp";
    };
    if managed(&dir) && owns(&dir, spec) {
        "installed"
    } else if dir.exists() && !managed(&dir) {
        "conflict"
    } else {
        "missing"
    }
}
fn create(path: &Path, text: &str) -> AppResult<()> {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    Ok(())
}
pub(super) fn install(spec: &HarnessSpec) -> AppResult<()> {
    let Some(dir) = location(spec) else {
        return Ok(());
    };
    let parent = dir.parent().unwrap();
    if parent
        .ancestors()
        .any(|d| fs::symlink_metadata(d).is_ok_and(|m| is_link(&m)))
    {
        return Err(AppError::Forbidden(
            "Dossier de skills lié, guide ignoré.".into(),
        ));
    }
    if !dir.try_exists()? {
        fs::create_dir_all(parent)?;
        let tmp = tempfile::Builder::new()
            .prefix(".skeel-guide-")
            .tempdir_in(parent)?;
        create(&tmp.path().join("SKILL.md"), TEXT)?;
        create(&tmp.path().join(MARKER), SIGN)?;
        create(&owner(tmp.path(), spec), SIGN)?;
        fs::rename(tmp.path(), &dir)?;
    } else {
        if !managed(&dir) {
            return Err(AppError::Conflict(
                "Guide personnel existant conservé.".into(),
            ));
        }
        let doc = dir.join("SKILL.md");
        let existing = fs::read_to_string(&doc)?.replace("\r\n", "\n");
        if previous(&existing) {
            let tmp = tempfile::NamedTempFile::new_in(&dir)?;
            fs::write(tmp.path(), TEXT)?;
            tmp.persist(&doc).map_err(|e| e.error)?;
        }
        if !owns(&dir, spec) {
            create(&owner(&dir, spec), SIGN)?;
        }
    }
    Ok(())
}
pub(super) fn drop_owner(spec: &HarnessSpec) -> AppResult<()> {
    let Some(dir) = location(spec) else {
        return Ok(());
    };
    if !managed(&dir)
        || !owns(&dir, spec)
        || dir
            .ancestors()
            .any(|d| fs::symlink_metadata(d).is_ok_and(|m| is_link(&m)))
    {
        return Ok(());
    }
    fs::remove_file(owner(&dir, spec))?;
    if fs::read_dir(&dir)?.any(|e| {
        e.is_ok_and(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with(".skeel-client-")
        })
    }) {
        return Ok(());
    }
    if managed(&dir) {
        fs::remove_file(dir.join("SKILL.md"))?;
        fs::remove_file(dir.join(MARKER))?;
        if fs::read_dir(&dir)?.next().is_none() {
            fs::remove_dir(dir)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_guide_not_imported_and_removed_only_after_last_owner() {
        let d = plain_test_home();
        let specs = specs_for(d.path(), Some(&d.path().join("config")), None, &[]);
        let a = specs.iter().find(|h| h.id == "vscode").unwrap();
        let b = specs.iter().find(|h| h.id == "copilot-cli").unwrap();
        install(a).unwrap();
        install(a).unwrap();
        install(b).unwrap();
        let dir = location(a).unwrap();
        assert_eq!(state(a), "installed");
        assert!(TEXT.len() < 160);
        let store = SkillStore::new(d.path().join("store")).unwrap();
        assert!(scan_specs(&store, &specs)
            .iter()
            .all(|h| h.discovered_skills.is_empty()));
        let report = import_skills(
            &store,
            ImportRequest {
                skill_paths: vec![dir.to_string_lossy().into()],
                delete_sources: true,
                overwrite: true,
            },
        )
        .unwrap();
        assert_eq!(report.imported_count, 0);
        assert!(managed(&dir));
        drop_owner(a).unwrap();
        assert!(managed(&dir));
        drop_owner(b).unwrap();
        assert!(!dir.exists());
    }
    #[test]
    fn known_previous_guide_remains_managed_and_upgrades_on_install() {
        let d = plain_test_home();
        let a = HarnessSpec::client("test", "test", "json", None).skills(d.path().to_owned());
        let dir = location(&a).unwrap();
        install(&a).unwrap();
        for version in [PREVIOUS, PREVIOUS_DIRECT, PREVIOUS_BATCH] {
            fs::write(dir.join("SKILL.md"), version.replace('\n', "\r\n")).unwrap();
            assert!(managed(&dir));
            install(&a).unwrap();
            assert_eq!(fs::read_to_string(dir.join("SKILL.md")).unwrap(), TEXT);
        }
        for hint in ["read({skill})", "resolve({queries})", "SKILL.md"] {
            assert!(TEXT.contains(hint));
        }
    }
    #[test]
    fn existing_or_edited_guide_is_preserved() {
        let d = plain_test_home();
        let a = HarnessSpec::client("test", "test", "json", None).skills(d.path().to_owned());
        let file = location(&a).unwrap().join("SKILL.md");
        install(&a).unwrap();
        fs::write(&file, "personal").unwrap();
        assert!(install(&a).is_err());
        drop_owner(&a).unwrap();
        assert_eq!(fs::read_to_string(file).unwrap(), "personal");
    }
}
