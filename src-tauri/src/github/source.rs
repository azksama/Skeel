use super::*;
use percent_encoding::percent_decode_str;
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::collections::BTreeMap;
use std::sync::LazyLock;
use url::Url;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct Source {
    pub repo: String,
    pub branch: String,
    pub path: String,
}

fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !matches!(s, "." | "..")
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

pub(super) fn safe_part(s: &str) -> bool {
    let base = s
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !(s.is_empty()
        || s.ends_with(['.', ' '])
        || s.len() > 240
        || s.chars()
            .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
        || matches!(
            base.as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        ))
}
pub(super) fn ignored(part: &str) -> bool {
    matches!(
        part.to_ascii_lowercase().as_str(),
        ".git" | "node_modules" | "target" | "__macosx"
    ) || crate::store::is_metadata_file(part)
}
pub(super) fn sha(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|c| c.is_ascii_hexdigit())
}

impl Source {
    pub fn parse(raw: &str) -> AppResult<Self> {
        let invalid = || {
            AppError::invalid(
                "Utilisez l’URL HTTPS du dépôt GitHub, du dossier ou du fichier SKILL.md.",
            )
        };
        if raw.len() > 2048
            || raw.contains('\\')
            || raw
                .split('/')
                .any(|p| matches!(p, ".." | ".") || p.to_lowercase().contains("%2e"))
        {
            return Err(invalid());
        }
        let url = Url::parse(raw.trim()).map_err(|_| invalid())?;
        if url.scheme() != "https"
            || url.host_str() != Some("github.com")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
        {
            return Err(invalid());
        }
        let parts = url
            .path()
            .trim_matches('/')
            .split('/')
            .map(|s| {
                percent_decode_str(s)
                    .decode_utf8()
                    .map(|x| x.into_owned())
                    .map_err(|_| invalid())
            })
            .collect::<AppResult<Vec<_>>>()?;
        if parts.len() < 2 || !parts.iter().all(|s| safe_part(s)) {
            return Err(invalid());
        }
        let repo = format!("{}/{}", parts[0], parts[1].trim_end_matches(".git"));
        let (branch, mut path) = match parts.len() {
            2 => ("HEAD".to_owned(), String::new()),
            n if n >= 4 && matches!(parts[2].as_str(), "tree" | "blob") => {
                (parts[3].clone(), parts[4..].join("/"))
            }
            _ => return Err(invalid()),
        };
        if parts.get(2).is_some_and(|s| s == "blob") {
            if !path
                .rsplit('/')
                .next()
                .is_some_and(|p| p.eq_ignore_ascii_case("SKILL.md"))
            {
                return Err(invalid());
            }
            path = path
                .rsplit_once('/')
                .map(|p| p.0.to_owned())
                .unwrap_or_default();
        }
        let source = Self { repo, branch, path };
        source.validate()?;
        Ok(source)
    }
    pub fn validate(&self) -> AppResult<()> {
        if self.repo.split('/').count() != 2
            || !self.repo.split('/').all(valid_name)
            || !valid_name(&self.branch)
            || (!self.path.is_empty() && !self.path.split('/').all(|p| safe_part(p) && !ignored(p)))
        {
            return Err(AppError::invalid(
                "Dépôt, branche ou dossier GitHub invalide.",
            ));
        }
        Ok(())
    }
    pub fn url(&self) -> String {
        let mut u = Url::parse("https://github.com").unwrap();
        let mut parts = u.path_segments_mut().unwrap();
        parts.extend(self.repo.split('/'));
        if self.branch != "HEAD" || !self.path.is_empty() {
            parts.push("tree").push(&self.branch);
            if !self.path.is_empty() {
                parts.extend(self.path.split('/'));
            }
        }
        drop(parts);
        u.into()
    }
    pub fn prefix(&self) -> String {
        if self.path.is_empty() {
            String::new()
        } else {
            format!("{}/", self.path)
        }
    }
}

pub(crate) fn git_blob(bytes: &[u8]) -> String {
    let mut hasher = Sha1::new();
    hasher.update(format!("blob {}\0", bytes.len()));
    hasher.update(bytes);
    hex(&hasher.finalize())
}
pub(super) fn manifest_digest<'a>(entries: impl Iterator<Item = (&'a str, &'a str)>) -> String {
    let mut h = Sha256::new();
    for (name, oid) in entries {
        h.update(name);
        h.update([0]);
        h.update(oid);
        h.update(b"\n");
    }
    hex(&h.finalize())
}
pub(crate) fn hex(bytes: &[u8]) -> String {
    const CHARS: &[u8] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(CHARS[(byte >> 4) as usize] as char);
        out.push(CHARS[(byte & 15) as usize] as char);
    }
    out
}
#[derive(Debug)]
pub struct Fingerprint {
    pub digest: String,
    pub main: String,
}

pub fn fingerprint(dir: &Path) -> AppResult<Fingerprint> {
    if dir.is_symlink() {
        return Err(AppError::invalid("Dossier lié."));
    }
    let mut entries = BTreeMap::new();
    let mut total = 0;
    for item in walkdir::WalkDir::new(dir)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !ignored(&e.file_name().to_string_lossy()))
    {
        let e = item.map_err(|e| AppError::invalid(e.to_string()))?;
        if e.file_type().is_symlink() {
            return Err(AppError::invalid("Lien dans les fichiers du skill."));
        }
        if !e.file_type().is_file() {
            continue;
        }
        let name = if e.depth() == 0 {
            "SKILL.md".to_string()
        } else {
            e.path()
                .strip_prefix(dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        };
        let name = if name.eq_ignore_ascii_case("SKILL.md") {
            "SKILL.md".into()
        } else {
            name
        };
        total += fs::metadata(e.path())?.len();
        if total > 128 * 1024 * 1024 || entries.len() >= 5000 {
            return Err(AppError::invalid(
                "Skill trop volumineux pour la comparaison.",
            ));
        }
        let hash = git_blob(&fs::read(e.path())?);
        entries.insert(name, hash);
    }
    let main = entries
        .get("SKILL.md")
        .ok_or_else(|| AppError::not_found("SKILL.md"))?
        .clone();
    Ok(Fingerprint {
        digest: manifest_digest(entries.iter().map(|(k, v)| (k.as_str(), v.as_str()))),
        main,
    })
}

#[derive(Deserialize)]
struct CatalogEntry {
    slug: String,
    repo: String,
    path: String,
}
static CATALOG: LazyLock<Vec<CatalogEntry>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../src/catalog.json")).expect("catalog")
});
type IndexedVersion<'a> = (&'a str, &'a str, &'a str, &'a str);
static VERSIONS: LazyLock<HashMap<&str, Vec<IndexedVersion<'static>>>> = LazyLock::new(|| {
    let mut versions: HashMap<_, Vec<_>> = HashMap::new();
    for row in include_str!("../../data/sources.tsv").lines() {
        let mut cells = row.split('\t');
        let mut col = || cells.next().expect("source index");
        versions
            .entry(col())
            .or_default()
            .push((col(), col(), col(), col()));
    }
    versions
});

fn from_git(path: &Path) -> Option<Source> {
    // Read origin only. Never invoke git, load helpers, or propagate credentials.
    let folder = if path.is_file() { path.parent()? } else { path };
    for parent in folder.ancestors().take(10) {
        let git = parent.join(".git");
        if !git.is_dir() || git.is_symlink() {
            continue;
        }
        let text = fs::read_to_string(git.join("config")).ok()?;
        let mut origin = false;
        for l in text.lines().map(str::trim) {
            if l.starts_with('[') {
                origin = l == "[remote \"origin\"]";
                continue;
            }
            if !origin {
                continue;
            }
            let Some((key, value)) = l.split_once('=') else {
                continue;
            };
            if key.trim() != "url" {
                continue;
            }
            let value = value.trim().trim_matches('"').replacen(
                "git@github.com:",
                "https://github.com/",
                1,
            );
            let mut s = Source::parse(&value).ok()?;
            s.path = folder
                .strip_prefix(parent)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            if let Ok(head) = fs::read_to_string(git.join("HEAD")) {
                if let Some(b) = head
                    .trim()
                    .strip_prefix("ref: refs/heads/")
                    .filter(|b| valid_name(b))
                {
                    s.branch = b.into()
                }
            }
            return s.validate().ok().map(|_| s);
        }
    }
    None
}

fn from_lock(path: &Path, slug: &str) -> Option<Source> {
    for folder in path.ancestors().skip(1).take(5) {
        for name in [".skill-lock.json", "skills-lock.json"] {
            let file = folder.join(name);
            if !file.is_file()
                || file.is_symlink()
                || fs::metadata(&file).ok()?.len() > 4 * 1024 * 1024
            {
                continue;
            }
            let Ok(lock) = serde_json::from_slice::<serde_json::Value>(&fs::read(file).ok()?)
            else {
                continue;
            };
            let entry = &lock["skills"][slug];
            let Some(repo) = entry["source"].as_str() else {
                continue;
            };
            if entry["sourceType"].as_str().is_some_and(|t| t != "github") {
                continue;
            }
            let mut src = Source::parse(&format!("https://github.com/{repo}")).ok()?;
            if let Some(p) = entry["skillPath"].as_str() {
                src.path = p.trim_end_matches("SKILL.md").trim_matches('/').into();
            }
            return src.validate().ok().map(|_| src);
        }
    }
    None
}

fn declared(markdown: &str) -> Option<Source> {
    let mut lines = markdown.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    for l in lines.take(90).take_while(|l| l.trim() != "---") {
        let Some((k, v)) = l.trim().split_once(':') else {
            continue;
        };
        if matches!(
            k,
            "repository" | "repository_url" | "source" | "repo" | "github"
        ) {
            if let Ok(s) = Source::parse(v.trim().trim_matches(['\'', '"'])) {
                return Some(s);
            }
        }
    }
    None
}

pub(super) fn infer(
    skill: &SkillMeta,
    fp: &Fingerprint,
    doc: &str,
) -> Option<(Source, &'static str, Option<String>)> {
    let explicit = skill.source.as_deref().and_then(|s| Source::parse(s).ok());
    let by_blob = VERSIONS.get(fp.main.as_str());
    if let Some((_, repo, path, rev)) = by_blob.and_then(|rows| {
        let mut matches = rows.iter().filter(|r| {
            r.0 == fp.digest
                && explicit.as_ref().is_none_or(|s| {
                    s.repo.eq_ignore_ascii_case(r.1) && (s.path.is_empty() || s.path == r.2)
                })
        });
        let first = matches.next()?;
        // Never grant automatic update privileges when different repos carry the same files.
        matches.all(|m| m.1 == first.1).then_some(first)
    }) {
        return Some((
            Source {
                repo: repo.to_string(),
                path: path.to_string(),
                branch: explicit.map_or_else(|| "HEAD".into(), |s| s.branch),
            },
            "verified",
            Some(rev.to_string()),
        ));
    }
    if let Some(source) = explicit {
        return Some((source, "github", None));
    }
    if let Some(p) = skill
        .source
        .as_deref()
        .map(Path::new)
        .filter(|p| p.is_absolute())
    {
        if let Some(source) = from_git(p).or_else(|| from_lock(p, &skill.slug)) {
            return Some((source, "git", None));
        }
    }
    if let Some(source) = declared(doc) {
        return Some((source, "metadata", None));
    }
    if let Some((_, repo, path, _)) = by_blob.and_then(|rows| rows.first()) {
        return Some((
            Source {
                repo: repo.to_string(),
                branch: "HEAD".into(),
                path: path.to_string(),
            },
            "partial",
            None,
        ));
    }
    CATALOG.iter().find(|e| e.slug == skill.slug).map(|e| {
        (
            Source {
                repo: e.repo.clone(),
                path: e.path.clone(),
                branch: "HEAD".into(),
            },
            "catalog",
            None,
        )
    })
}
