use super::source::{git_blob, ignored, manifest_digest, safe_part, sha};
use super::*;
use crate::net;
use reqwest::Client;
use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_BYTES: usize = 50 * 1024 * 1024;
#[derive(Deserialize, Debug)]
pub(super) struct TreeEntry {
    pub path: String,
    pub mode: String,
    pub sha: String,
    #[serde(default)]
    pub size: u64,
}
#[derive(Deserialize, Debug)]
pub(super) struct Snapshot {
    #[serde(skip)]
    pub canonical_repo: Option<String>,
    #[serde(skip)]
    pub private: bool,
    pub sha: String,
    pub truncated: bool,
    pub tree: Vec<TreeEntry>,
}

struct RecentTree {
    repo: String,
    branch: String,
    fetched: Instant,
    tree: Arc<Snapshot>,
}

static BROWSED: Mutex<Vec<RecentTree>> = Mutex::new(Vec::new());

impl Snapshot {
    /// Share a short-lived repository snapshot between the picker and its installs.
    /// Explicit update checks always fetch fresh data, even inside this window.
    pub async fn browse(client: &Client, source: &Source) -> AppResult<Arc<Self>> {
        source.validate()?;
        let key = source.repo.to_ascii_lowercase();
        {
            let mut list = BROWSED.lock().unwrap();
            list.retain(|entry| entry.fetched.elapsed() < Duration::from_secs(90));
            if let Some(entry) = list
                .iter()
                .find(|e| e.repo == key && e.branch == source.branch)
            {
                return Ok(Arc::clone(&entry.tree));
            }
        }
        let tree = Arc::new(Self::fetch(client, source).await?);
        if !tree.private && tree.tree.len() <= 5000 {
            let mut list = BROWSED.lock().unwrap();
            list.retain(|e| e.repo != key || e.branch != source.branch);
            if list.len() >= 8 {
                list.remove(0);
            }
            list.push(RecentTree {
                repo: key,
                branch: source.branch.clone(),
                fetched: Instant::now(),
                tree: Arc::clone(&tree),
            });
        }
        Ok(tree)
    }

    pub async fn fetch(client: &Client, source: &Source) -> AppResult<Self> {
        Self::fetch_with_access(client, source, true).await
    }

    pub(super) async fn fetch_with_access(
        client: &Client,
        source: &Source,
        use_account: bool,
    ) -> AppResult<Self> {
        source.validate()?;
        let mut private = false;
        let mut base = format!("https://api.github.com/repos/{}", source.repo);
        let mut canonical_repo = None;
        let auth = if use_account {
            account::authorization().await?
        } else {
            None
        };
        if auth.is_some() {
            #[derive(Deserialize)]
            struct Repository {
                private: bool,
                full_name: String,
            }
            let metadata = net::api_get(
                client,
                &base,
                512 * 1024,
                "application/vnd.github+json",
                auth.as_ref(),
            )
            .await?;
            let repository = serde_json::from_slice::<Repository>(&metadata)?;
            private = repository.private;
            if repository.full_name != source.repo {
                let canonical = Source {
                    repo: repository.full_name,
                    ..source.clone()
                };
                canonical.validate()?;
                base = format!("https://api.github.com/repos/{}", canonical.repo);
                canonical_repo = Some(canonical.repo);
            }
        }
        let rev = if sha(&source.branch) {
            source.branch.clone()
        } else {
            let raw = net::api_get(
                client,
                &format!("{base}/commits/{}", source.branch),
                256,
                "application/vnd.github.sha",
                auth.as_ref(),
            )
            .await?;
            String::from_utf8_lossy(&raw).trim().to_owned()
        };
        if !sha(&rev) {
            return Err(AppError::invalid("Révision GitHub invalide."));
        }
        // A skill folder can live in a repository too large to list recursively.
        // GitHub accepts <commit>:<directory> as a tree identifier.
        let scoped = private && !source.path.is_empty();
        let tree_id = if scoped {
            let spec = format!("{rev}:{}", source.path);
            percent_encoding::utf8_percent_encode(&spec, percent_encoding::NON_ALPHANUMERIC)
                .to_string()
        } else {
            rev.clone()
        };
        let data = net::api_get(
            client,
            &format!("{base}/git/trees/{tree_id}?recursive=1"),
            20 * 1024 * 1024,
            "application/vnd.github+json",
            auth.as_ref(),
        )
        .await?;
        let mut tree: Self = serde_json::from_slice(&data)?;
        if tree.truncated {
            return Err(AppError::invalid(
                "Arborescence GitHub incomplète. Aucun fichier installé.",
            ));
        }
        // A tree ID identifies content, not necessarily a commit that raw URLs can address.
        tree.private = private;
        if scoped {
            let prefix = source.prefix();
            for entry in &mut tree.tree {
                entry.path.insert_str(0, &prefix);
            }
        }
        tree.sha = rev;
        tree.canonical_repo = canonical_repo;
        Ok(tree)
    }
    pub fn canonical(&self, mut source: Source) -> Source {
        if let Some(repo) = &self.canonical_repo {
            source.repo.clone_from(repo);
        }
        source
    }
    pub fn choices(&self, src: &Source) -> Vec<Source> {
        let mut found = Vec::new();
        let prefix = src.prefix();
        for f in &self.tree {
            if !f.path.starts_with(&prefix) || !matches!(f.mode.as_str(), "100644" | "100755") {
                continue;
            }
            let (dir, name) = f.path.rsplit_once('/').unwrap_or(("", &f.path));
            if !name.eq_ignore_ascii_case("SKILL.md") {
                continue;
            }
            let choice = Source {
                path: dir.into(),
                ..src.clone()
            };
            if choice.validate().is_ok() {
                found.push(choice)
            }
        }
        found.sort_by_key(|s| (s.path != src.path, s.path.clone()));
        found.dedup();
        found
    }
    pub fn resolve(&self, src: &Source, slug: Option<&str>) -> AppResult<Source> {
        let choices = self.choices(src);
        if let Some(exact) = choices.iter().find(|c| c.path == src.path) {
            return Ok(exact.clone());
        }
        if let Some(want) = slug {
            let matching: Vec<_> = choices
                .iter()
                .filter(|s| {
                    s.path
                        .rsplit('/')
                        .next()
                        .is_some_and(|x| x.eq_ignore_ascii_case(want))
                })
                .collect();
            if matching.len() == 1 {
                return Ok(matching[0].clone());
            }
        }
        match choices.as_slice() {
            [one] => Ok(one.clone()),
            [] => Err(AppError::not_found(
                "SKILL.md absent de cette version du dépôt.",
            )),
            _ => Err(AppError::invalid(
                "Ce dépôt contient plusieurs skills. Choisissez le dossier du skill.",
            )),
        }
    }

    pub fn files(&self, src: &Source) -> AppResult<BTreeMap<String, &TreeEntry>> {
        src.validate()?;
        let prefix = src.prefix();
        let mut result = BTreeMap::new();
        let mut seen = std::collections::HashSet::new();
        let mut bytes = 0u64;
        for f in &self.tree {
            let Some(name) = f.path.strip_prefix(&prefix) else {
                continue;
            };
            if f.mode == "040000" || name.split('/').any(ignored) {
                continue;
            }
            if !matches!(f.mode.as_str(), "100644" | "100755")
                || !sha(&f.sha)
                || !name.split('/').all(safe_part)
                || !seen.insert(name.to_lowercase())
            {
                return Err(AppError::invalid(
                    "Chemin ambigu, fichier spécial ou lien dans ce skill.",
                ));
            }
            bytes = bytes.saturating_add(f.size);
            if bytes > MAX_BYTES as u64
                || result.len() >= 500
                || (name.eq_ignore_ascii_case("SKILL.md") && f.size > 5 * 1024 * 1024)
            {
                return Err(AppError::invalid(
                    "Limite de fichiers ou de taille dépassée pour ce skill.",
                ));
            }
            result.insert(
                if name.eq_ignore_ascii_case("SKILL.md") {
                    "SKILL.md".into()
                } else {
                    name.into()
                },
                f,
            );
        }
        if !result.contains_key("SKILL.md") {
            return Err(AppError::not_found(
                "Skill absent de cette version du dépôt.",
            ));
        }
        Ok(result)
    }
    pub fn digest(&self, src: &Source) -> AppResult<String> {
        let files = self.files(src)?;
        Ok(manifest_digest(
            files
                .iter()
                .map(|(name, entry)| (name.as_str(), entry.sha.as_str())),
        ))
    }
    pub async fn download(&self, client: &Client, src: &Source, dest: &Path) -> AppResult<()> {
        let mut files = self.files(src)?;
        let repo = self.canonical_repo.as_ref().unwrap_or(&src.repo);
        // Never send a private path or credential to a raw/CDN endpoint.
        let auth = if self.private {
            Some(account::authorization().await?.ok_or_else(|| {
                AppError::Forbidden("Connectez-vous avec GitHub CLI ou utilisez un jeton.".into())
            })?)
        } else {
            None
        };
        if !self.private && files.len() > 6 {
            let url = format!("https://codeload.github.com/{}/zip/{}", repo, self.sha);
            if let Ok(bytes) = net::get(client, &url, 25 * 1024 * 1024, "application/zip").await {
                let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
                let names: HashMap<_, _> = files
                    .iter()
                    .map(|(name, f)| (f.path.clone(), name.clone()))
                    .collect();
                for i in 0..archive.len() {
                    let mut z = archive.by_index(i)?;
                    let Some((_, path)) = z.name().split_once('/') else {
                        continue;
                    };
                    let Some(name) = names.get(path) else {
                        continue;
                    };
                    let Some(f) = files.remove(name) else {
                        continue;
                    };
                    if z.size() != f.size {
                        return Err(AppError::invalid("Taille de fichier inattendue."));
                    }
                    let mut data = Vec::new();
                    z.by_ref().take(f.size + 1).read_to_end(&mut data)?;
                    write_file(&dest.join(name), &data, f)?;
                }
            }
        }
        // Raw blobs also cover missing archive entries and oversized repositories.
        let mut pending = tokio::task::JoinSet::new();
        for (name, f) in files {
            let auth = auth.clone();
            let url = if self.private {
                format!("https://api.github.com/repos/{repo}/git/blobs/{}", f.sha)
            } else {
                let mut url = url::Url::parse("https://raw.githubusercontent.com").unwrap();
                url.path_segments_mut()
                    .unwrap()
                    .extend(repo.split('/'))
                    .push(&self.sha)
                    .extend(f.path.split('/'));
                url.to_string()
            };
            let path = dest.join(name);
            let f = TreeEntry {
                path: f.path.clone(),
                sha: f.sha.clone(),
                mode: f.mode.clone(),
                size: f.size,
            };
            let client = client.clone();
            pending.spawn(async move {
                let data = match auth {
                    Some(header) => {
                        net::read_bytes(
                            net::api_request(&url, "application/vnd.github.raw+json", header)
                                .await?,
                            f.size as usize,
                        )
                        .await?
                    }
                    None => net::get(&client, &url, f.size as usize, "*/*").await?,
                };
                write_file(&path, &data, &f)
            });
            if pending.len() >= 6 {
                pending
                    .join_next()
                    .await
                    .unwrap()
                    .map_err(|e| AppError::internal(e.to_string()))??;
            }
        }
        while let Some(r) = pending.join_next().await {
            r.map_err(|e| AppError::internal(e.to_string()))??;
        }
        let text = fs::read_to_string(dest.join("SKILL.md"))?;
        if text.trim().is_empty() {
            return Err(AppError::invalid("SKILL.md vide."));
        }
        if fingerprint(dest)?.digest != self.digest(src)? {
            return Err(AppError::invalid("Copie incomplète."));
        }
        Ok(())
    }
}
fn write_file(path: &Path, bytes: &[u8], entry: &TreeEntry) -> AppResult<()> {
    if entry.size != bytes.len() as u64 || entry.sha != git_blob(bytes) {
        return Err(AppError::invalid(format!(
            "Contenu GitHub non conforme · {}",
            entry.path
        )));
    }
    fs::create_dir_all(path.parent().unwrap())?;
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    #[cfg(unix)]
    if entry.mode == "100755" {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}
