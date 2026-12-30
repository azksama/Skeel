//! Installation de Skills depuis un dossier local, une archive ZIP ou une URL GitHub.

use std::fs;
use std::io::{Cursor, Read, Seek};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::Client;
use url::Url;

use crate::models::{AppError, AppResult, InstallRequest, InstallResult};
use crate::store::{
    find_skill_markdown, is_metadata_file, parse_frontmatter, sanitize_slug, write_source_metadata,
    SkillStore,
};

const USER_AGENT: &str = concat!("Skeel/", env!("CARGO_PKG_VERSION"));
const MAX_MARKDOWN_BYTES: u64 = 5 * 1024 * 1024;
const MAX_DOWNLOAD_BYTES: u64 = 25 * 1024 * 1024;
const MAX_ZIP_FILES: usize = 500;
const MAX_ZIP_TOTAL_BYTES: u64 = 50 * 1024 * 1024;
const MAX_REDIRECTS: usize = 10;

// ---------------------------------------------------------------------------
// Temporary directories
// ---------------------------------------------------------------------------

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn staging_dir(store: &SkillStore) -> std::io::Result<tempfile::TempDir> {
    tempfile::Builder::new()
        .prefix(".skeel-tmp-")
        .tempdir_in(store.root())
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

pub async fn install_skill(store: &SkillStore, req: InstallRequest) -> AppResult<InstallResult> {
    install_with_access(store, req, true).await
}

pub(crate) async fn install_with_access(
    store: &SkillStore,
    req: InstallRequest,
    use_account: bool,
) -> AppResult<InstallResult> {
    let trimmed = req.source.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid("Source d'installation requise"));
    }

    let lower = trimmed.to_ascii_lowercase();
    let is_http = lower.starts_with("http://") || lower.starts_with("https://");
    if !is_http {
        if trimmed.contains("://") {
            return Err(AppError::invalid(
                "Schéma d'URL non pris en charge : seuls http et https sont acceptés",
            ));
        }
        let path = PathBuf::from(trimmed);
        return install_from_local_path_with_source(
            store,
            &path,
            req.name.as_deref(),
            req.overwrite,
            trimmed,
        );
    }

    if let Ok(source) = crate::github::Source::parse(trimmed) {
        return crate::github::install(store, source, &req, use_account).await;
    }
    let remote = parse_remote_source(trimmed)?;
    let plan = remote.fetch_plan();
    let client = http_client()?;
    let name_override = req.name.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let label = trimmed;

    match plan {
        FetchPlan::Markdown { url } => {
            let downloaded = fetch_url(&client, &url).await?;
            let text = decode_markdown(&downloaded.bytes)?;
            let (file_name, parent) = virtual_names_from_url(&downloaded.final_url);
            install_markdown_text(
                store,
                &text,
                &file_name,
                parent.as_deref(),
                name_override,
                req.overwrite,
                label,
            )
        }
        FetchPlan::Sniff { url } => {
            let downloaded = fetch_url(&client, &url).await?;
            if looks_like_zip(
                &downloaded.bytes,
                downloaded.content_type.as_deref(),
                &downloaded.final_url,
            ) {
                let stem =
                    url_stem(&downloaded.final_url).unwrap_or_else(|| "imported-skill".to_string());
                install_zip_reader(
                    store,
                    Cursor::new(downloaded.bytes),
                    None,
                    name_override,
                    req.overwrite,
                    label,
                    &stem,
                )
            } else {
                let text = decode_markdown(&downloaded.bytes)?;
                let (file_name, parent) = virtual_names_from_url(&downloaded.final_url);
                install_markdown_text(
                    store,
                    &text,
                    &file_name,
                    parent.as_deref(),
                    name_override,
                    req.overwrite,
                    label,
                )
            }
        }
        FetchPlan::Archive { urls, subpath } => {
            let fallback_stem = match &remote {
                RemoteSource::GitHubRepo { repo, .. } => repo.clone(),
                RemoteSource::GitHubTree { repo, subpath, .. } => subpath
                    .split(['/', '\\'])
                    .rfind(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| repo.clone()),
                _ => "imported-skill".to_string(),
            };

            let mut last_err: Option<AppError> = None;
            let mut archive: Option<Downloaded> = None;
            for candidate in &urls {
                match fetch_url(&client, candidate).await {
                    Ok(downloaded) => {
                        archive = Some(downloaded);
                        break;
                    }
                    Err(err) => last_err = Some(err),
                }
            }
            let Some(downloaded) = archive else {
                return Err(last_err.unwrap_or_else(|| AppError::not_found("Archive introuvable")));
            };
            install_zip_reader(
                store,
                Cursor::new(downloaded.bytes),
                subpath.as_deref(),
                name_override,
                req.overwrite,
                label,
                &fallback_stem,
            )
        }
    }
}

pub fn install_from_local_path(
    store: &SkillStore,
    path: &Path,
    name_override: Option<&str>,
    overwrite: bool,
) -> AppResult<InstallResult> {
    let label = path.to_string_lossy().into_owned();
    install_from_local_path_with_source(store, path, name_override, overwrite, &label)
}

pub fn install_from_local_path_with_source(
    store: &SkillStore,
    path: &Path,
    name_override: Option<&str>,
    overwrite: bool,
    source_label: &str,
) -> AppResult<InstallResult> {
    let meta = fs::metadata(path).map_err(|err| match err.kind() {
        std::io::ErrorKind::NotFound => {
            AppError::not_found(format!("Chemin introuvable : {}", path.display()))
        }
        _ => AppError::from(err),
    })?;
    let override_clean = name_override.map(str::trim).filter(|s| !s.is_empty());

    if meta.is_dir() {
        install_directory(store, path, override_clean, overwrite, source_label, None)
    } else if meta.is_file() {
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let lower = file_name.to_ascii_lowercase();
        if lower.ends_with(".zip") {
            let stem = url_stem(&file_name).unwrap_or_else(|| "imported-skill".to_string());
            let file = fs::File::open(path)?;
            install_zip_reader(
                store,
                std::io::BufReader::new(file),
                None,
                override_clean,
                overwrite,
                source_label,
                &stem,
            )
        } else if lower.ends_with(".md") {
            let bytes = read_limited(path, MAX_MARKDOWN_BYTES)?;
            let text = decode_markdown(&bytes)?;
            let parent = path
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned());
            install_markdown_text(
                store,
                &text,
                &file_name,
                parent.as_deref(),
                override_clean,
                overwrite,
                source_label,
            )
        } else {
            Err(AppError::invalid(format!(
                "Type de fichier non pris en charge : {file_name}"
            )))
        }
    } else {
        Err(AppError::invalid("Chemin non pris en charge"))
    }
}

// ---------------------------------------------------------------------------
// URL intelligence (pure helpers)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum RemoteSource {
    GitHubBlob {
        owner: String,
        repo: String,
        branch: String,
        path: String,
    },
    GitHubTree {
        owner: String,
        repo: String,
        branch: String,
        subpath: String,
    },
    GitHubRepo {
        owner: String,
        repo: String,
    },
    Direct {
        url: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FetchPlan {
    /// Download raw bytes, then decide between ZIP and Markdown.
    Sniff { url: String },
    /// Download as Markdown.
    Markdown { url: String },
    /// Download the first working archive URL, extract, optionally from a subpath.
    Archive {
        urls: Vec<String>,
        subpath: Option<String>,
    },
}

fn github_raw_url(owner: &str, repo: &str, branch: &str, path: &str) -> String {
    format!("https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{path}")
}

fn github_branch_archive_url(owner: &str, repo: &str, branch: &str) -> String {
    format!("https://github.com/{owner}/{repo}/archive/refs/heads/{branch}.zip")
}

fn parse_remote_source(raw: &str) -> AppResult<RemoteSource> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid("URL vide"));
    }
    let url =
        Url::parse(trimmed).map_err(|err| AppError::invalid(format!("URL invalide : {err}")))?;
    let scheme = url.scheme().to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(AppError::invalid(format!(
            "Schéma d'URL interdit : {scheme}"
        )));
    }

    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    if host == "github.com" || host == "www.github.com" {
        let parts: Vec<String> = url
            .path_segments()
            .map(|segments| {
                segments
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .collect()
            })
            .unwrap_or_default();
        if parts.len() < 2 {
            return Err(AppError::invalid("URL GitHub incomplète"));
        }
        let owner = parts[0].clone();
        let repo_raw = parts[1].as_str();
        let repo = repo_raw
            .strip_suffix(".git")
            .unwrap_or(repo_raw)
            .to_string();
        if owner.is_empty() || repo.is_empty() {
            return Err(AppError::invalid("URL GitHub incomplète"));
        }
        if parts.len() == 2 {
            return Ok(RemoteSource::GitHubRepo { owner, repo });
        }
        match parts[2].as_str() {
            "blob" if parts.len() >= 5 => {
                let branch = parts[3].clone();
                let path = parts[4..].join("/");
                if branch.is_empty() || path.is_empty() {
                    return Err(AppError::invalid("URL GitHub blob incomplète"));
                }
                Ok(RemoteSource::GitHubBlob {
                    owner,
                    repo,
                    branch,
                    path,
                })
            }
            "tree" if parts.len() >= 4 => {
                let branch = parts[3].clone();
                if branch.is_empty() {
                    return Err(AppError::invalid("URL GitHub tree incomplète"));
                }
                let subpath = if parts.len() > 4 {
                    parts[4..].join("/")
                } else {
                    String::new()
                };
                Ok(RemoteSource::GitHubTree {
                    owner,
                    repo,
                    branch,
                    subpath,
                })
            }
            _ => Err(AppError::invalid("URL GitHub non prise en charge")),
        }
    } else {
        Ok(RemoteSource::Direct {
            url: url.to_string(),
        })
    }
}

impl RemoteSource {
    fn fetch_plan(&self) -> FetchPlan {
        match self {
            RemoteSource::GitHubBlob {
                owner,
                repo,
                branch,
                path,
            } => {
                let raw = github_raw_url(owner, repo, branch, path);
                if path.to_ascii_lowercase().ends_with(".zip") {
                    FetchPlan::Sniff { url: raw }
                } else {
                    FetchPlan::Markdown { url: raw }
                }
            }
            RemoteSource::GitHubTree {
                owner,
                repo,
                branch,
                subpath,
            } => FetchPlan::Archive {
                urls: vec![github_branch_archive_url(owner, repo, branch)],
                subpath: if subpath.trim().is_empty() {
                    None
                } else {
                    Some(subpath.clone())
                },
            },
            RemoteSource::GitHubRepo { owner, repo } => FetchPlan::Archive {
                urls: vec![
                    format!("https://github.com/{owner}/{repo}/archive/refs/heads/main.zip"),
                    format!("https://github.com/{owner}/{repo}/archive/refs/heads/master.zip"),
                ],
                subpath: None,
            },
            RemoteSource::Direct { url } => FetchPlan::Sniff { url: url.clone() },
        }
    }
}

fn url_stem(name_or_url: &str) -> Option<String> {
    let raw = match Url::parse(name_or_url) {
        Ok(url) => url.path_segments()?.rfind(|s| !s.is_empty())?.to_string(),
        Err(_) => name_or_url.to_string(),
    };
    let last = raw.trim();
    if last.is_empty() {
        return None;
    }
    let lower = last.to_ascii_lowercase();
    let stem = if lower.ends_with(".zip") {
        &last[..last.len() - 4]
    } else if lower.ends_with(".md") {
        &last[..last.len() - 3]
    } else {
        last
    };
    let stem = stem.trim();
    if stem.is_empty() {
        None
    } else {
        Some(stem.to_string())
    }
}

fn virtual_names_from_url(final_url: &str) -> (String, Option<String>) {
    let segments: Vec<String> = Url::parse(final_url)
        .ok()
        .and_then(|url| {
            url.path_segments().map(|it| {
                it.filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .collect()
            })
        })
        .unwrap_or_default();
    let file_name = segments
        .last()
        .cloned()
        .unwrap_or_else(|| "skill.md".to_string());
    let parent = if segments.len() >= 2 {
        Some(segments[segments.len() - 2].clone())
    } else {
        None
    };
    (file_name, parent)
}

// ---------------------------------------------------------------------------
// HTTP download
// ---------------------------------------------------------------------------

struct Downloaded {
    bytes: Vec<u8>,
    content_type: Option<String>,
    final_url: String,
}

fn http_client() -> AppResult<Client> {
    Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(30))
        .connect_timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::limited(MAX_REDIRECTS))
        .build()
        .map_err(AppError::from)
}

async fn fetch_url(client: &Client, url: &str) -> AppResult<Downloaded> {
    let mut resp = client.get(url).send().await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(AppError::not_found(format!(
            "Téléchargement impossible ({status}) : {url}"
        )));
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.to_ascii_lowercase());
    if let Some(len) = resp.content_length() {
        if len > MAX_DOWNLOAD_BYTES {
            return Err(AppError::invalid(format!(
                "Téléchargement trop volumineux (max {MAX_DOWNLOAD_BYTES} octets)"
            )));
        }
    }
    let final_url = resp.url().to_string();
    let mut bytes: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        if bytes.len() as u64 + chunk.len() as u64 > MAX_DOWNLOAD_BYTES {
            return Err(AppError::invalid(format!(
                "Téléchargement trop volumineux (max {MAX_DOWNLOAD_BYTES} octets)"
            )));
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.is_empty() {
        return Err(AppError::invalid(format!("Réponse vide : {url}")));
    }
    Ok(Downloaded {
        bytes,
        content_type,
        final_url,
    })
}

fn looks_like_zip(bytes: &[u8], content_type: Option<&str>, url: &str) -> bool {
    let content_type = content_type.unwrap_or("").to_ascii_lowercase();
    let lower_url = url.to_ascii_lowercase();
    let path = lower_url.split(['?', '#']).next().unwrap_or("");
    let ext_zip = path.ends_with(".zip");
    let magic = bytes.starts_with(b"PK\x03\x04")
        || bytes.starts_with(b"PK\x05\x06")
        || bytes.starts_with(b"PK\x07\x08");
    if magic {
        return true;
    }
    if content_type.contains("application/zip")
        || content_type.contains("application/x-zip-compressed")
    {
        return true;
    }
    if ext_zip {
        return true;
    }
    content_type.contains("application/octet-stream") && magic
}

// ---------------------------------------------------------------------------
// Markdown installation
// ---------------------------------------------------------------------------

fn decode_markdown(bytes: &[u8]) -> AppResult<String> {
    if bytes.len() as u64 > MAX_MARKDOWN_BYTES {
        return Err(AppError::invalid(format!(
            "Markdown trop volumineux (max {MAX_MARKDOWN_BYTES} octets)"
        )));
    }
    let text = String::from_utf8(bytes.to_vec())
        .map_err(|_| AppError::invalid("Le markdown doit être encodé en UTF-8 valide"))?;
    if text.trim().is_empty() {
        return Err(AppError::invalid("Le markdown est vide"));
    }
    Ok(text)
}

fn read_limited(path: &Path, max: u64) -> AppResult<Vec<u8>> {
    let meta = fs::metadata(path)?;
    if meta.len() > max {
        return Err(AppError::invalid(format!(
            "Fichier trop volumineux (max {max} octets)"
        )));
    }
    let file = fs::File::open(path)?;
    let mut limited = file.take(max.saturating_add(1));
    let mut buf = Vec::new();
    limited.read_to_end(&mut buf)?;
    if buf.len() as u64 > max {
        return Err(AppError::invalid(format!(
            "Fichier trop volumineux (max {max} octets)"
        )));
    }
    Ok(buf)
}

fn markdown_stem(file_name: &str) -> Option<String> {
    let trimmed = file_name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let stem = if lower.ends_with(".md") {
        trimmed[..trimmed.len() - 3].trim()
    } else {
        trimmed
    };
    if stem.is_empty() {
        None
    } else {
        Some(stem.to_string())
    }
}

/// Returns `(raw_name, is_explicit_override)`.
fn derive_skill_name(
    name_override: Option<&str>,
    frontmatter_name: Option<&str>,
    file_name: &str,
    parent_dir_name: Option<&str>,
) -> (String, bool) {
    if let Some(override_name) = name_override.map(str::trim).filter(|s| !s.is_empty()) {
        return (override_name.to_string(), true);
    }
    if let Some(front) = frontmatter_name.map(str::trim).filter(|s| !s.is_empty()) {
        return (front.to_string(), false);
    }
    if !file_name.eq_ignore_ascii_case("SKILL.md") {
        if let Some(stem) = markdown_stem(file_name) {
            return (stem, false);
        }
    }
    if let Some(parent) = parent_dir_name.map(str::trim).filter(|s| !s.is_empty()) {
        return (parent.to_string(), false);
    }
    ("imported-skill".to_string(), false)
}

fn sanitize_or_fallback(raw: &str, strict: bool) -> AppResult<String> {
    match sanitize_slug(raw) {
        Ok(slug) => Ok(slug),
        Err(_) if strict => Err(AppError::invalid(format!("Nom de skill invalide : {raw}"))),
        Err(_) => sanitize_slug("imported-skill"),
    }
}

#[allow(clippy::too_many_arguments)]
fn install_markdown_text(
    store: &SkillStore,
    text: &str,
    file_name: &str,
    parent_dir_name: Option<&str>,
    name_override: Option<&str>,
    overwrite: bool,
    source_label: &str,
) -> AppResult<InstallResult> {
    let parsed = parse_frontmatter(text);
    let (raw_name, is_override) = derive_skill_name(
        name_override,
        parsed.name.as_deref(),
        file_name,
        parent_dir_name,
    );
    let slug = sanitize_or_fallback(&raw_name, is_override)?;

    let dest = store.skill_dir(&slug)?;
    let existed = ensure_installable(store, &slug, &dest, overwrite)?;

    let stage = staging_dir(store)?;
    fs::write(stage.path().join("SKILL.md"), text.as_bytes())?;
    write_source_metadata(stage.path(), source_label)?;
    replace_destination(stage.path(), &dest, existed)?;
    build_result(store, &slug, existed)
}

// ---------------------------------------------------------------------------
// Local directory installation
// ---------------------------------------------------------------------------

fn is_ignored_dir(name: &str) -> bool {
    matches!(name, ".git" | "node_modules" | "target" | "__MACOSX") || is_metadata_file(name)
}

// Browse only the explicitly selected folder. Never recurse into an individual
// skill's assets/references, a dependency tree or a Windows junction.
pub(crate) fn local_skill_folders(root: &Path) -> AppResult<Vec<PathBuf>> {
    if !root.is_dir() || find_skill_markdown(root).is_some() {
        return Ok(Vec::new());
    }
    let mut todo = vec![root.to_path_buf()];
    let mut found = Vec::new();
    let mut visited = 0;
    while let Some(dir) = todo.pop() {
        let meta = fs::symlink_metadata(&dir)?;
        if crate::harnesses::is_link(&meta) {
            continue;
        }
        if let Some(doc) = find_skill_markdown(&dir) {
            if !crate::harnesses::is_link(&fs::symlink_metadata(doc)?) {
                found.push(dir);
            }
            continue;
        }
        for item in fs::read_dir(dir)? {
            let item = item?;
            visited += 1;
            if visited > 100_000 {
                return Err(AppError::invalid(
                    "Dossier trop volumineux. Choisissez un sous-dossier.",
                ));
            }
            if item.file_type()?.is_dir() && !is_ignored_dir(&item.file_name().to_string_lossy()) {
                todo.push(item.path());
            }
        }
    }
    found.sort();
    Ok(found)
}

fn find_single_markdown_opt(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut found: Option<PathBuf> = None;
    for entry in entries.filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_metadata_file(&name) {
            continue;
        }
        if !name.to_ascii_lowercase().ends_with(".md") {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_file() || file_type.is_symlink() {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(entry.path());
    }
    found
}

fn install_directory(
    store: &SkillStore,
    source_dir: &Path,
    name_override: Option<&str>,
    overwrite: bool,
    source_label: &str,
    unnamed_fallback: Option<&str>,
) -> AppResult<InstallResult> {
    let skill_md = find_skill_markdown(source_dir);
    let single_md = if skill_md.is_none() {
        find_single_markdown_opt(source_dir)
    } else {
        None
    };
    let md_path = match skill_md.or(single_md) {
        Some(path) => path,
        None => {
            return Err(AppError::not_found(format!(
                "Aucun SKILL.md trouvé dans {}",
                source_dir.display()
            )))
        }
    };

    let bytes = read_limited(&md_path, MAX_MARKDOWN_BYTES)?;
    let text = decode_markdown(&bytes)?;
    let parsed = parse_frontmatter(&text);

    let dir_name = source_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    let parent_fallback = unnamed_fallback.or(dir_name.as_deref());
    let (raw_name, is_override) = derive_skill_name(
        name_override,
        parsed.name.as_deref(),
        "SKILL.md",
        parent_fallback,
    );
    let slug = sanitize_or_fallback(&raw_name, is_override)?;

    let dest = store.skill_dir(&slug)?;
    let existed = ensure_installable(store, &slug, &dest, overwrite)?;

    let md_name = md_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let normalize_skill_md = md_name != "SKILL.md";

    let stage = staging_dir(store)?;
    copy_skill_dir(source_dir, stage.path(), &md_path, normalize_skill_md)?;
    write_source_metadata(stage.path(), source_label)?;
    replace_destination(stage.path(), &dest, existed)?;
    build_result(store, &slug, existed)
}

fn copy_skill_dir(
    source_dir: &Path,
    staging_dir: &Path,
    markdown_src: &Path,
    normalize_skill_md: bool,
) -> AppResult<()> {
    let markdown_bytes = if normalize_skill_md {
        Some(fs::read(markdown_src)?)
    } else {
        None
    };
    copy_entries(
        source_dir,
        source_dir,
        staging_dir,
        markdown_src,
        markdown_bytes.is_some(),
    )?;
    if let Some(bytes) = markdown_bytes {
        fs::write(staging_dir.join("SKILL.md"), bytes)?;
    }
    Ok(())
}

fn copy_entries(
    root: &Path,
    current: &Path,
    staging_dir: &Path,
    skip_md: &Path,
    skip_markdown: bool,
) -> AppResult<()> {
    for entry in fs::read_dir(current)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if is_metadata_file(&name_str) {
            continue;
        }
        let file_type = entry.file_type()?;
        if file_type.is_symlink()
            || (file_type.is_dir() && crate::harnesses::is_link(&entry.metadata()?))
        {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            if is_ignored_dir(&name_str) {
                continue;
            }
            let rel = path.strip_prefix(root).unwrap_or(&path);
            fs::create_dir_all(staging_dir.join(rel))?;
            copy_entries(root, &path, staging_dir, skip_md, skip_markdown)?;
        } else if file_type.is_file() {
            if skip_markdown && path.as_path() == skip_md {
                continue;
            }
            let rel = path.strip_prefix(root).unwrap_or(&path);
            let target = staging_dir.join(rel);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Filesystem primitives (staging, atomic-ish replace, cross-drive move)
// ---------------------------------------------------------------------------

fn ensure_installable(
    store: &SkillStore,
    slug: &str,
    dest: &Path,
    overwrite: bool,
) -> AppResult<bool> {
    let has_skill = store.has_skill(slug);
    let exists = dest.exists();
    if (has_skill || exists) && !overwrite {
        return Err(AppError::Conflict(format!(
            "Le skill '{slug}' est déjà installé"
        )));
    }
    Ok(exists)
}

fn remove_path(path: &Path) -> AppResult<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err.into()),
    };
    if meta.is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}

fn copy_any(src: &Path, dest: &Path) -> AppResult<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    if meta.is_dir() {
        fs::create_dir_all(dest)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            if entry.file_type()?.is_symlink() {
                continue;
            }
            copy_any(&entry.path(), &dest.join(entry.file_name()))?;
        }
        Ok(())
    } else if meta.is_file() {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dest)?;
        Ok(())
    } else {
        Ok(())
    }
}

fn move_dir_or_file(src: &Path, dest: &Path) -> AppResult<()> {
    if dest.exists() {
        remove_path(dest)?;
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::rename(src, dest) {
        Ok(()) => Ok(()),
        Err(_) => {
            copy_any(src, dest)?;
            remove_path(src)
        }
    }
}

fn unique_sibling(target: &Path, tag: &str) -> PathBuf {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "skill".to_string());
    loop {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let candidate = parent.join(format!(
            ".skeel-{tag}-{name}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        if !candidate.exists() {
            return candidate;
        }
    }
}

fn replace_destination(staged: &Path, dest: &Path, existed: bool) -> AppResult<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if existed && dest.exists() {
        let backup = unique_sibling(dest, "backup");
        move_dir_or_file(dest, &backup)?;
        match move_dir_or_file(staged, dest) {
            Ok(()) => {
                let _ = remove_path(&backup);
                Ok(())
            }
            Err(err) => {
                let _ = move_dir_or_file(&backup, dest);
                Err(err)
            }
        }
    } else {
        // Staging is inside the store. A second installer may have won the race.
        // Never run the overwrite helper when the destination did not exist.
        if dest.try_exists()? {
            return Err(AppError::Conflict(
                "Un autre import vient de se terminer.".into(),
            ));
        }
        fs::rename(staged, dest)?;
        Ok(())
    }
}

pub(crate) fn build_result(
    store: &SkillStore,
    slug: &str,
    overwritten: bool,
) -> AppResult<InstallResult> {
    store.changed(slug);
    let meta = store.get_skill(slug)?;
    Ok(InstallResult {
        slug: meta.slug,
        name: meta.name,
        description: meta.description,
        files_count: meta.files.len(),
        path: meta.path,
        overwritten,
    })
}

// ---------------------------------------------------------------------------
// ZIP installation
// ---------------------------------------------------------------------------

enum ZipRoot {
    Directory(PathBuf),
    Markdown(PathBuf),
}

fn install_zip_reader<R: Read + Seek>(
    store: &SkillStore,
    reader: R,
    subpath: Option<&str>,
    name_override: Option<&str>,
    overwrite: bool,
    source_label: &str,
    fallback_stem: &str,
) -> AppResult<InstallResult> {
    let temp = staging_dir(store)?;
    extract_zip(reader, temp.path())?;
    let root = locate_zip_root(temp.path(), subpath)?;
    match root {
        ZipRoot::Directory(dir) => {
            let unnamed_fallback = if dir == temp.path() {
                Some(fallback_stem)
            } else {
                None
            };
            install_directory(
                store,
                &dir,
                name_override,
                overwrite,
                source_label,
                unnamed_fallback,
            )
        }
        ZipRoot::Markdown(file) => {
            let file_name = file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let parent = file
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned());
            let bytes = read_limited(&file, MAX_MARKDOWN_BYTES)?;
            let text = decode_markdown(&bytes)?;
            install_markdown_text(
                store,
                &text,
                &file_name,
                parent.as_deref(),
                name_override,
                overwrite,
                source_label,
            )
        }
    }
}

fn extract_zip<R: Read + Seek>(reader: R, dest_root: &Path) -> AppResult<()> {
    let mut archive = zip::ZipArchive::new(reader)?;
    let mut file_count: usize = 0;
    let mut declared_total: u64 = 0;
    let mut actual_total: u64 = 0;

    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let raw_name = entry.name().to_string();
        if raw_name.contains('\0') {
            return Err(AppError::Forbidden(
                "Nom de fichier invalide dans l'archive".to_string(),
            ));
        }
        let normalized_raw = raw_name.replace('\\', "/");
        if normalized_raw.starts_with('/') {
            return Err(AppError::Forbidden(format!(
                "Chemin absolu interdit dans l'archive : {raw_name}"
            )));
        }
        if normalized_raw.split('/').any(|comp| comp == "..") {
            return Err(AppError::Forbidden(format!(
                "Traversée de chemin interdite dans l'archive : {raw_name}"
            )));
        }
        if normalized_raw
            .split('/')
            .next()
            .map(|first| first.len() >= 2 && first.as_bytes()[1] == b':')
            .unwrap_or(false)
        {
            return Err(AppError::Forbidden(format!(
                "Chemin absolu interdit dans l'archive : {raw_name}"
            )));
        }

        let Some(rel) = entry.enclosed_name() else {
            return Err(AppError::Forbidden(format!(
                "Chemin invalide dans l'archive : {raw_name}"
            )));
        };
        if rel
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
        {
            return Err(AppError::Forbidden(format!(
                "Chemin invalide dans l'archive : {raw_name}"
            )));
        }

        let mode = entry.unix_mode().unwrap_or(0);
        if (mode & 0o170000) == 0o120000 {
            return Err(AppError::Forbidden(format!(
                "Lien symbolique interdit dans l'archive : {raw_name}"
            )));
        }

        let out_path = dest_root.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
            continue;
        }

        file_count += 1;
        if file_count > MAX_ZIP_FILES {
            return Err(AppError::invalid(format!(
                "Trop de fichiers dans l'archive (max {MAX_ZIP_FILES})"
            )));
        }
        declared_total = declared_total
            .checked_add(entry.size())
            .ok_or_else(|| AppError::invalid("Archive trop volumineuse"))?;
        if declared_total > MAX_ZIP_TOTAL_BYTES {
            return Err(AppError::invalid(format!(
                "Archive trop volumineuse (max {MAX_ZIP_TOTAL_BYTES} octets)"
            )));
        }

        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let cap = MAX_ZIP_TOTAL_BYTES.saturating_sub(actual_total);
        let mut limited = (&mut entry).take(cap.saturating_add(1));
        let mut data = Vec::new();
        limited.read_to_end(&mut data)?;
        if data.len() as u64 > cap {
            return Err(AppError::invalid(format!(
                "Archive trop volumineuse (max {MAX_ZIP_TOTAL_BYTES} octets)"
            )));
        }
        actual_total += data.len() as u64;
        fs::write(&out_path, &data)?;
    }
    Ok(())
}

fn dir_has_skill_md(dir: &Path) -> bool {
    find_skill_markdown(dir).is_some()
}

fn single_top_level_dir(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut only_dir: Option<PathBuf> = None;
    for entry in entries.filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "__MACOSX" || name == ".DS_Store" || is_metadata_file(&name) {
            continue;
        }
        let file_type = entry.file_type().ok()?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            if only_dir.is_some() {
                return None;
            }
            only_dir = Some(entry.path());
        } else {
            return None;
        }
    }
    only_dir
}

fn single_skill_subdir(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut found: Option<PathBuf> = None;
    for entry in entries.filter_map(|e| e.ok()) {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() || !file_type.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_ignored_dir(&name) {
            continue;
        }
        if dir_has_skill_md(&entry.path()) {
            if found.is_some() {
                return None;
            }
            found = Some(entry.path());
        }
    }
    found
}

fn find_skill_dirs_recursive(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        if dir_has_skill_md(dir) {
            out.push(dir.to_path_buf());
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.filter_map(|e| e.ok()) {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() || !file_type.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_ignored_dir(&name) {
                continue;
            }
            walk(&entry.path(), out);
        }
    }
    let mut out = Vec::new();
    walk(dir, &mut out);
    out
}

fn markdown_file_root(candidate: &Path) -> Option<ZipRoot> {
    if !candidate.is_file() {
        return None;
    }
    let name = candidate
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if is_metadata_file(&name) || !name.to_ascii_lowercase().ends_with(".md") {
        return None;
    }
    Some(ZipRoot::Markdown(candidate.to_path_buf()))
}

fn validate_subpath(raw: &str) -> AppResult<PathBuf> {
    let normalized = raw.replace('\\', "/");
    let mut out = PathBuf::new();
    for component in normalized.split('/') {
        if component.is_empty() || component == "." {
            continue;
        }
        if component == ".." || component.contains(':') || component.contains('\0') {
            return Err(AppError::Forbidden(format!(
                "Chemin interdit dans l'archive : {raw}"
            )));
        }
        out.push(component);
    }
    if out.as_os_str().is_empty() {
        return Err(AppError::invalid("Sous-chemin vide"));
    }
    Ok(out)
}

fn locate_zip_root(temp_root: &Path, subpath: Option<&str>) -> AppResult<ZipRoot> {
    let not_found = || AppError::not_found("SKILL.md introuvable dans l'archive");

    if let Some(sub) = subpath.map(str::trim).filter(|s| !s.is_empty()) {
        let rel = validate_subpath(sub)?;
        let base = single_top_level_dir(temp_root).unwrap_or_else(|| temp_root.to_path_buf());
        let candidate = base.join(&rel);
        if candidate.is_file() {
            return markdown_file_root(&candidate).ok_or_else(not_found);
        }
        if candidate.is_dir() {
            if dir_has_skill_md(&candidate) {
                return Ok(ZipRoot::Directory(candidate));
            }
            if let Some(md) = find_single_markdown_opt(&candidate) {
                return Ok(ZipRoot::Markdown(md));
            }
            if let Some(dir) = single_skill_subdir(&candidate) {
                return Ok(ZipRoot::Directory(dir));
            }
            let nested = find_skill_dirs_recursive(&candidate);
            if nested.len() == 1 {
                return Ok(ZipRoot::Directory(nested[0].clone()));
            }
        }
        return Err(not_found());
    }

    // 1. SKILL.md directly at the extraction root.
    if dir_has_skill_md(temp_root) {
        return Ok(ZipRoot::Directory(temp_root.to_path_buf()));
    }

    // 2. Single top-level directory (typical GitHub archive root).
    if let Some(top) = single_top_level_dir(temp_root) {
        if dir_has_skill_md(&top) {
            return Ok(ZipRoot::Directory(top));
        }
        if let Some(dir) = single_skill_subdir(&top) {
            return Ok(ZipRoot::Directory(dir));
        }
        if let Some(md) = find_single_markdown_opt(&top) {
            return Ok(ZipRoot::Markdown(md));
        }
        let nested = find_skill_dirs_recursive(&top);
        if nested.len() == 1 {
            return Ok(ZipRoot::Directory(nested[0].clone()));
        }
        if nested.len() > 1 {
            return Err(AppError::invalid(
                "Plusieurs skills trouvés dans l'archive ; précisez un sous-chemin",
            ));
        }
    }

    // 3. Single .md file at the extraction root.
    if let Some(md) = find_single_markdown_opt(temp_root) {
        return Ok(ZipRoot::Markdown(md));
    }

    // 4. Last resort: a single skill directory nested anywhere.
    let nested = find_skill_dirs_recursive(temp_root);
    if nested.len() == 1 {
        return Ok(ZipRoot::Directory(nested[0].clone()));
    }
    if nested.len() > 1 {
        return Err(AppError::invalid(
            "Plusieurs skills trouvés dans l'archive ; précisez un sous-chemin",
        ));
    }

    Err(not_found())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::METADATA_FILE;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn make_zip(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn install_markdown_file_frontmatter_override_conflict_and_overwrite() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();

        let src = tmp.path().join("source-skill.md");
        fs::write(
            &src,
            "---\nname: Front Skill\ndescription: Une description\ntags: [a, b]\n---\n# Front\n\nCorps.\n",
        )
        .unwrap();

        let first = install_from_local_path(&store, &src, None, false).unwrap();
        assert_eq!(first.slug, "front-skill");
        assert_eq!(first.name, "Front Skill");
        assert_eq!(first.description, "Une description");
        assert_eq!(first.files_count, 1);
        assert!(!first.overwritten);
        assert!(store.has_skill("front-skill"));
        let meta = store.get_skill("front-skill").unwrap();
        assert_eq!(meta.source.as_deref(), Some(src.to_string_lossy().as_ref()));
        assert_eq!(meta.files, vec!["SKILL.md"]);

        let conflict = install_from_local_path(&store, &src, None, false).unwrap_err();
        assert!(
            matches!(conflict, AppError::Conflict(_)),
            "got {conflict:?}"
        );

        let overwritten = install_from_local_path(&store, &src, None, true).unwrap();
        assert_eq!(overwritten.slug, "front-skill");
        assert!(overwritten.overwritten);
        assert_eq!(overwritten.files_count, 1);

        let renamed = install_from_local_path(&store, &src, Some("Custom Name!!"), false).unwrap();
        assert_eq!(renamed.slug, "custom-name");
        assert!(!renamed.overwritten);
        assert!(store.has_skill("custom-name"));
        // The frontmatter name still wins for the displayed name.
        assert_eq!(renamed.name, "Front Skill");

        let conflict_renamed =
            install_from_local_path(&store, &src, Some("Custom Name!!"), false).unwrap_err();
        assert!(matches!(conflict_renamed, AppError::Conflict(_)));
        let overwrite_renamed =
            install_from_local_path(&store, &src, Some("Custom Name!!"), true).unwrap();
        assert!(overwrite_renamed.overwritten);
    }

    #[test]
    fn install_markdown_file_naming_fallbacks_and_validation() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();

        // No frontmatter name, no heading: file stem is used.
        let plain = tmp.path().join("my-plain-skill.md");
        fs::write(&plain, "Just a body without heading.\n").unwrap();
        let res = install_from_local_path(&store, &plain, None, false).unwrap();
        assert_eq!(res.slug, "my-plain-skill");
        assert_eq!(res.name, "my-plain-skill");
        assert_eq!(res.description, "Just a body without heading.");

        // File literally named SKILL.md: parent directory name is used.
        let parent = tmp.path().join("parent-skill-dir");
        fs::create_dir_all(&parent).unwrap();
        let skill_md = parent.join("SKILL.md");
        fs::write(&skill_md, "Parent folder based skill.\n").unwrap();
        let res = install_from_local_path(&store, &skill_md, None, false).unwrap();
        assert_eq!(res.slug, "parent-skill-dir");
        assert!(!res.overwritten);

        // SKILL.md at the filesystem root has no parent name: generic fallback.
        // (Simulated through the low-level helper with no parent.)
        let res =
            install_markdown_text(&store, "Orphan body.\n", "SKILL.md", None, None, false, "x")
                .unwrap();
        assert_eq!(res.slug, "imported-skill");

        // Empty markdown is rejected.
        let empty = tmp.path().join("empty.md");
        fs::write(&empty, "   \n").unwrap();
        assert!(matches!(
            install_from_local_path(&store, &empty, None, false),
            Err(AppError::InvalidArgument(_))
        ));
        // Missing path is rejected.
        assert!(matches!(
            install_from_local_path(&store, &tmp.path().join("nope.md"), None, false),
            Err(AppError::NotFound(_))
        ));
        // Unsupported extension is rejected.
        let txt = tmp.path().join("notes.txt");
        fs::write(&txt, "hello").unwrap();
        assert!(matches!(
            install_from_local_path(&store, &txt, None, false),
            Err(AppError::InvalidArgument(_))
        ));
    }

    #[test]
    fn folder_selection_copies_nested_references_and_preserves_creators() {
        let stage = tempfile::tempdir().unwrap();
        let store = SkillStore::new(stage.path().join("store")).unwrap();
        let root = stage.path().join("bundle");
        for name in ["one", "nested/two", "node_modules/skip"] {
            let dir = root.join(name);
            fs::create_dir_all(dir.join("references/deep")).unwrap();
            fs::write(
                dir.join("SKILL.md"),
                "---\nmetadata:\n  author: 'Team A'\n---\n# Skill",
            )
            .unwrap();
            fs::write(dir.join("references/deep/SKILL.md"), "example").unwrap();
        }
        let folders = local_skill_folders(&root).unwrap();
        assert_eq!(folders, [root.join("nested/two"), root.join("one")]);
        for path in folders {
            let slug = path.file_name().unwrap().to_str().unwrap();
            install_from_local_path(&store, &path, Some(slug), false).unwrap();
            assert_eq!(
                store.get_skill(slug).unwrap().author.as_deref(),
                Some("Team A")
            );
            assert_eq!(
                fs::read_to_string(
                    store
                        .skill_dir(slug)
                        .unwrap()
                        .join("references/deep/SKILL.md")
                )
                .unwrap(),
                "example"
            );
        }
    }

    #[test]
    fn install_directory_with_assets_ignores_git() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();

        let src = tmp.path().join("My Skill Dir");
        fs::create_dir_all(src.join("references")).unwrap();
        fs::create_dir_all(src.join("scripts")).unwrap();
        fs::create_dir_all(src.join(".git")).unwrap();
        fs::create_dir_all(src.join("node_modules")).unwrap();
        fs::create_dir_all(src.join("target")).unwrap();
        fs::write(
            src.join("SKILL.md"),
            "---\nname: Dir Skill\ndescription: Skill from directory\n---\n# Dir Skill\n",
        )
        .unwrap();
        fs::write(src.join("references/guide.md"), "# Guide\n").unwrap();
        fs::write(src.join("scripts/run.js"), "console.log('hi');\n").unwrap();
        fs::write(src.join(".git/config"), "[core]\n").unwrap();
        fs::write(src.join("node_modules/pkg.js"), "module.exports = 1;\n").unwrap();
        fs::write(src.join("target/artifact.bin"), "bin").unwrap();
        fs::write(src.join(METADATA_FILE), "{\"source\":\"spoofed\"}").unwrap();
        fs::write(src.join(".skillmode-meta.json"), "{\"source\":\"legacy\"}").unwrap();

        let source_label = "https://github.com/owner/repo/tree/main/my-skill";
        let res =
            install_from_local_path_with_source(&store, &src, None, false, source_label).unwrap();
        assert_eq!(res.slug, "dir-skill");
        assert_eq!(res.name, "Dir Skill");
        assert_eq!(res.description, "Skill from directory");
        assert_eq!(res.files_count, 3);
        assert!(!res.overwritten);
        assert!(!store.root().join("dir-skill/.skillmode-meta.json").exists());

        let meta = store.get_skill("dir-skill").unwrap();
        assert_eq!(
            meta.files,
            vec!["SKILL.md", "references/guide.md", "scripts/run.js"]
        );
        assert_eq!(meta.scripts, vec!["scripts/run.js"]);
        assert_eq!(meta.source.as_deref(), Some(source_label));
        let dest = store.skill_dir("dir-skill").unwrap();
        assert!(!dest.join(".git").exists());
        assert!(!dest.join("node_modules").exists());
        assert!(!dest.join("target").exists());

        // Conflict then overwrite.
        assert!(matches!(
            install_from_local_path_with_source(&store, &src, None, false, source_label),
            Err(AppError::Conflict(_))
        ));
        let again =
            install_from_local_path_with_source(&store, &src, None, true, source_label).unwrap();
        assert!(again.overwritten);
        assert_eq!(again.files_count, 3);
    }

    #[test]
    fn install_directory_single_markdown_and_name_fallbacks() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();

        // Directory with a single non-SKILL markdown: copied as SKILL.md.
        let src = tmp.path().join("plain-dir");
        fs::create_dir_all(src.join("notes")).unwrap();
        fs::write(src.join("guide.md"), "# Plain Skill\n\nSome description.\n").unwrap();
        fs::write(src.join("notes/extra.txt"), "extra").unwrap();

        let res = install_from_local_path(&store, &src, None, false).unwrap();
        // Frontmatter fallback picks up the heading as name.
        assert_eq!(res.slug, "plain-skill");
        assert_eq!(res.name, "Plain Skill");
        let meta = store.get_skill("plain-skill").unwrap();
        assert_eq!(meta.files, vec!["SKILL.md", "notes/extra.txt"]);
        assert!(!store
            .skill_dir("plain-skill")
            .unwrap()
            .join("guide.md")
            .exists());

        // Directory without heading/frontmatter name: directory name is used.
        let unnamed = tmp.path().join("Folder Name Here");
        fs::create_dir_all(&unnamed).unwrap();
        fs::write(unnamed.join("SKILL.md"), "No heading here.\n").unwrap();
        let res = install_from_local_path(&store, &unnamed, None, false).unwrap();
        assert_eq!(res.slug, "folder-name-here");
        assert_eq!(res.name, "folder-name-here");

        // Explicit override wins for the slug.
        let res = install_from_local_path(&store, &unnamed, Some("Override Slug"), false).unwrap();
        assert_eq!(res.slug, "override-slug");
        // No frontmatter/heading name: store falls back to the slug.
        assert_eq!(res.name, "override-slug");

        // Directory without SKILL.md and with multiple markdown files: rejected.
        let bad = tmp.path().join("multi-md");
        fs::create_dir_all(&bad).unwrap();
        fs::write(bad.join("a.md"), "# A\n").unwrap();
        fs::write(bad.join("b.md"), "# B\n").unwrap();
        assert!(matches!(
            install_from_local_path(&store, &bad, None, false),
            Err(AppError::NotFound(_))
        ));
    }

    #[test]
    fn install_zip_with_skill_md_at_root() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();

        let zip_bytes = make_zip(&[
            (
                "SKILL.md",
                "---\nname: Zip Root Skill\ndescription: Root archive skill\n---\n# Root\n",
            ),
            ("scripts/run.js", "console.log('root');\n"),
        ]);
        let zip_path = tmp.path().join("root-archive.zip");
        fs::write(&zip_path, &zip_bytes).unwrap();

        let res = install_from_local_path(&store, &zip_path, None, false).unwrap();
        assert_eq!(res.slug, "zip-root-skill");
        assert_eq!(res.name, "Zip Root Skill");
        assert_eq!(res.description, "Root archive skill");
        assert_eq!(res.files_count, 2);
        assert!(!res.overwritten);
        let meta = store.get_skill("zip-root-skill").unwrap();
        assert_eq!(meta.files, vec!["SKILL.md", "scripts/run.js"]);
        assert_eq!(
            meta.source.as_deref(),
            Some(zip_path.to_string_lossy().as_ref())
        );

        // Reinstall with overwrite works.
        let again = install_from_local_path(&store, &zip_path, None, true).unwrap();
        assert!(again.overwritten);
        assert_eq!(again.files_count, 2);
    }

    #[test]
    fn install_zip_with_nested_skill_directory_and_subpath() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();

        // Auto-location: single skill subfolder under repo-main/.
        let auto_zip = make_zip(&[
            ("repo-main/README.md", "# Repo\n"),
            (
                "repo-main/my-skill/SKILL.md",
                "---\nname: Nested Skill\ndescription: Nested archive skill\n---\n# Nested\n",
            ),
            ("repo-main/my-skill/references/guide.md", "# Guide\n"),
        ]);
        let auto_zip_path = tmp.path().join("nested.zip");
        fs::write(&auto_zip_path, &auto_zip).unwrap();
        let res = install_from_local_path(&store, &auto_zip_path, None, false).unwrap();
        assert_eq!(res.slug, "nested-skill");
        assert_eq!(res.files_count, 2);
        let meta = store.get_skill("nested-skill").unwrap();
        assert_eq!(meta.files, vec!["SKILL.md", "references/guide.md"]);

        // Repository archive with several skills: auto-location is ambiguous,
        // an explicit GitHub-tree style subpath selects the right one.
        let zip_bytes = make_zip(&[
            ("repo-main/README.md", "# Repo\n"),
            (
                "repo-main/my-skill/SKILL.md",
                "---\nname: Nested Skill\ndescription: Nested archive skill\n---\n# Nested\n",
            ),
            ("repo-main/my-skill/references/guide.md", "# Guide\n"),
            (
                "repo-main/other-skill/SKILL.md",
                "---\nname: Other Skill\n---\n# Other\n",
            ),
        ]);
        let res = install_zip_reader(
            &store,
            Cursor::new(zip_bytes.clone()),
            Some("other-skill"),
            None,
            false,
            "https://github.com/owner/repo/tree/main/other-skill",
            "repo",
        )
        .unwrap();
        assert_eq!(res.slug, "other-skill");
        assert_eq!(res.name, "Other Skill");
        assert_eq!(res.files_count, 1);
        let meta = store.get_skill("other-skill").unwrap();
        assert_eq!(
            meta.source.as_deref(),
            Some("https://github.com/owner/repo/tree/main/other-skill")
        );

        // Subpath pointing directly at a markdown file.
        let res = install_zip_reader(
            &store,
            Cursor::new(zip_bytes),
            Some("my-skill/references/guide.md"),
            None,
            false,
            "https://github.com/owner/repo/tree/main/my-skill/references/guide.md",
            "repo",
        )
        .unwrap();
        assert_eq!(res.slug, "guide");
        // Unknown subpath is rejected.
        assert!(matches!(
            install_zip_reader(
                &store,
                Cursor::new(make_zip(&[("repo-main/README.md", "# R\n")])),
                Some("missing-dir"),
                None,
                false,
                "src",
                "repo",
            ),
            Err(AppError::NotFound(_))
        ));
    }

    #[test]
    fn install_zip_single_markdown_at_root() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();

        let zip_bytes = make_zip(&[("solo-skill.md", "Solo description only.\n")]);
        let res = install_zip_reader(
            &store,
            Cursor::new(zip_bytes),
            None,
            None,
            false,
            "src",
            "archive",
        )
        .unwrap();
        // No frontmatter or heading: the markdown file stem is used.
        assert_eq!(res.slug, "solo-skill");
        assert_eq!(res.name, "solo-skill");
        assert_eq!(res.description, "Solo description only.");
        assert_eq!(res.files_count, 1);
    }

    #[test]
    fn install_zip_rejects_zip_slip_and_malicious_paths() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();

        for evil_name in ["../evil.txt", "SKILL.md/../../evil.txt", "..\\evil.txt"] {
            let zip_bytes = make_zip(&[("SKILL.md", "# Safe\n"), (evil_name, "pwned")]);
            let zip_path = tmp.path().join("evil.zip");
            fs::write(&zip_path, &zip_bytes).unwrap();
            let err = install_from_local_path(&store, &zip_path, None, false).unwrap_err();
            assert!(
                matches!(err, AppError::Forbidden(_)),
                "expected Forbidden for {evil_name}, got {err:?}"
            );
            assert!(!store.has_skill("safe"));
            assert!(!tmp.path().join("evil.txt").exists());
        }

        // Absolute path inside archive is rejected too.
        let zip_bytes = make_zip(&[("/abs-evil.txt", "pwned")]);
        assert!(matches!(
            install_zip_reader(
                &store,
                Cursor::new(zip_bytes),
                None,
                None,
                false,
                "src",
                "evil"
            ),
            Err(AppError::Forbidden(_))
        ));

        // Too many files is rejected (> 500).
        let mut many: Vec<(String, String)> = Vec::new();
        many.push(("SKILL.md".to_string(), "# Many\n".to_string()));
        for i in 0..MAX_ZIP_FILES {
            many.push((format!("files/f{i}.txt"), "x".to_string()));
        }
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in &many {
            writer
                .start_file(name.as_str(), SimpleFileOptions::default())
                .unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        let big = writer.finish().unwrap().into_inner();
        assert!(matches!(
            install_zip_reader(&store, Cursor::new(big), None, None, false, "src", "many"),
            Err(AppError::InvalidArgument(_))
        ));
        assert!(!store.has_skill("many"));
    }

    #[test]
    fn github_url_classification_and_rewriting() {
        // Blob -> raw.githubusercontent.com markdown.
        let blob =
            parse_remote_source("https://github.com/owner/repo/blob/main/skills/foo/SKILL.md")
                .unwrap();
        assert_eq!(
            blob,
            RemoteSource::GitHubBlob {
                owner: "owner".into(),
                repo: "repo".into(),
                branch: "main".into(),
                path: "skills/foo/SKILL.md".into(),
            }
        );
        assert_eq!(
            blob.fetch_plan(),
            FetchPlan::Markdown {
                url: "https://raw.githubusercontent.com/owner/repo/main/skills/foo/SKILL.md".into(),
            }
        );

        // Blob pointing to a zip: rewritten raw URL, sniffed.
        let blob_zip =
            parse_remote_source("https://github.com/owner/repo/blob/main/dist/my-skill.zip")
                .unwrap();
        assert_eq!(
            blob_zip.fetch_plan(),
            FetchPlan::Sniff {
                url: "https://raw.githubusercontent.com/owner/repo/main/dist/my-skill.zip".into(),
            }
        );

        // Tree -> branch archive + subpath.
        let tree = parse_remote_source("https://github.com/owner/repo/tree/main/my-skill").unwrap();
        assert_eq!(
            tree,
            RemoteSource::GitHubTree {
                owner: "owner".into(),
                repo: "repo".into(),
                branch: "main".into(),
                subpath: "my-skill".into(),
            }
        );
        assert_eq!(
            tree.fetch_plan(),
            FetchPlan::Archive {
                urls: vec!["https://github.com/owner/repo/archive/refs/heads/main.zip".into()],
                subpath: Some("my-skill".into()),
            }
        );

        // Nested tree subpath.
        let tree_nested =
            parse_remote_source("https://github.com/owner/repo/tree/dev/skills/pdf-tools").unwrap();
        assert_eq!(
            tree_nested.fetch_plan(),
            FetchPlan::Archive {
                urls: vec!["https://github.com/owner/repo/archive/refs/heads/dev.zip".into()],
                subpath: Some("skills/pdf-tools".into()),
            }
        );

        // Repo root (with optional .git / trailing slash) -> main.zip then master.zip.
        for raw in [
            "https://github.com/owner/repo",
            "https://github.com/owner/repo/",
            "https://github.com/owner/repo.git",
            "https://www.github.com/owner/repo",
        ] {
            let repo = parse_remote_source(raw).unwrap();
            assert_eq!(
                repo,
                RemoteSource::GitHubRepo {
                    owner: "owner".into(),
                    repo: "repo".into(),
                },
                "for {raw}"
            );
            assert_eq!(
                repo.fetch_plan(),
                FetchPlan::Archive {
                    urls: vec![
                        "https://github.com/owner/repo/archive/refs/heads/main.zip".into(),
                        "https://github.com/owner/repo/archive/refs/heads/master.zip".into(),
                    ],
                    subpath: None,
                }
            );
        }

        // Raw markdown URL and direct zip URL are sniffed as-is.
        let raw_md =
            parse_remote_source("https://raw.githubusercontent.com/o/r/main/SKILL.md").unwrap();
        assert_eq!(
            raw_md,
            RemoteSource::Direct {
                url: "https://raw.githubusercontent.com/o/r/main/SKILL.md".into(),
            }
        );
        assert_eq!(
            raw_md.fetch_plan(),
            FetchPlan::Sniff {
                url: "https://raw.githubusercontent.com/o/r/main/SKILL.md".into(),
            }
        );

        let direct_zip = parse_remote_source("https://example.com/files/skill.zip").unwrap();
        assert_eq!(
            direct_zip.fetch_plan(),
            FetchPlan::Sniff {
                url: "https://example.com/files/skill.zip".into(),
            }
        );

        // Invalid schemes and unsupported GitHub routes.
        assert!(parse_remote_source("file:///etc/passwd").is_err());
        assert!(parse_remote_source("ftp://example.com/skill.md").is_err());
        assert!(parse_remote_source("").is_err());
        assert!(parse_remote_source("not a url").is_err());
        assert!(parse_remote_source("https://github.com/owner").is_err());
        assert!(parse_remote_source("https://github.com/owner/repo/issues/1").is_err());
        assert!(parse_remote_source("https://github.com/owner/repo/blob/main").is_err());
    }

    #[test]
    fn zip_sniffing_helper() {
        assert!(looks_like_zip(
            b"PK\x03\x04rest",
            None,
            "https://example.com/a"
        ));
        assert!(looks_like_zip(
            b"anything",
            Some("application/zip"),
            "https://example.com/a"
        ));
        assert!(looks_like_zip(
            b"not a zip",
            None,
            "https://example.com/a.zip?dl=1"
        ));
        assert!(looks_like_zip(
            b"PK\x03\x04rest",
            Some("application/octet-stream"),
            "https://example.com/a"
        ));
        assert!(!looks_like_zip(
            b"# Markdown",
            Some("text/markdown"),
            "https://example.com/SKILL.md"
        ));
        assert!(!looks_like_zip(
            b"plain bytes",
            Some("application/octet-stream"),
            "https://example.com/data.bin"
        ));
    }

    #[tokio::test]
    async fn install_skill_routes_local_path_and_rejects_bad_sources() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();

        // Empty source.
        let err = install_skill(
            &store,
            InstallRequest {
                source: "   ".into(),
                name: None,
                overwrite: false,
            },
        )
        .await
        .unwrap_err();
        assert!(matches!(err, AppError::InvalidArgument(_)));

        // Non-HTTP schemes are rejected before any network call.
        for source in ["file:///C:/Windows/win.ini", "ftp://example.com/skill.md"] {
            let err = install_skill(
                &store,
                InstallRequest {
                    source: source.into(),
                    name: None,
                    overwrite: false,
                },
            )
            .await
            .unwrap_err();
            assert!(
                matches!(err, AppError::InvalidArgument(_)),
                "expected InvalidArgument for {source}, got {err:?}"
            );
        }

        // Local path routing works without network.
        let src = tmp.path().join("routed.md");
        fs::write(
            &src,
            "---\nname: Routed Skill\ndescription: via install_skill\n---\nBody\n",
        )
        .unwrap();
        let res = install_skill(
            &store,
            InstallRequest {
                source: format!("  {}  ", src.display()),
                name: Some("Routed Override".into()),
                overwrite: false,
            },
        )
        .await
        .unwrap();
        assert_eq!(res.slug, "routed-override");
        assert_eq!(res.name, "Routed Skill");
        assert_eq!(res.description, "via install_skill");
        assert_eq!(res.files_count, 1);
        let meta = store.get_skill("routed-override").unwrap();
        assert_eq!(meta.source.as_deref(), Some(src.to_string_lossy().as_ref()));
    }
}
