//! Opt-in GitHub authentication for read-only, public API calls.
//! The webview receives the login and quota only, never a stored credential.
#[cfg(windows)]
use super::vault;
use super::*;
use reqwest::header::{HeaderMap, HeaderValue};
use zeroize::Zeroizing;

#[cfg(not(windows))]
mod vault {
    use super::*;
    static SESSION: std::sync::Mutex<Option<Zeroizing<String>>> = std::sync::Mutex::new(None);
    pub(super) fn read(_: &Path) -> AppResult<Option<Zeroizing<String>>> {
        Ok(SESSION.lock().unwrap().clone())
    }
    pub(super) fn save(_: &Path, value: &str) -> AppResult<()> {
        *SESSION.lock().unwrap() = Some(Zeroizing::new(value.to_owned()));
        Ok(())
    }
    pub(super) fn clear(_: &Path) -> AppResult<()> {
        SESSION.lock().unwrap().take();
        Ok(())
    }
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    linked: bool,
    cli_available: bool,
    session_only: bool,
    login: Option<String>,
    remaining: Option<u64>,
    limit: Option<u64>,
    reset: Option<u64>,
    error: Option<String>,
}

fn base() -> Account {
    Account {
        cli_available: cli_path().is_some(),
        session_only: !cfg!(windows),
        ..Account::default()
    }
}

#[cfg(windows)]
fn windows_cli(get: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    // Look only under registered installation roots. Never execute a bare "gh",
    // a relative PATH entry, or a program from the current skill directory.
    const LOCATIONS: &[(&str, &str)] = &[
        ("ProgramW6432", r"GitHub CLI\gh.exe"),
        ("ProgramFiles", r"GitHub CLI\gh.exe"),
        ("ProgramFiles(x86)", r"GitHub CLI\gh.exe"),
        ("LOCALAPPDATA", r"GitHub CLI\gh.exe"),
        ("LOCALAPPDATA", r"Programs\GitHub CLI\gh.exe"),
        (
            "LOCALAPPDATA",
            r"Microsoft\WinGet\Packages\GitHub.cli_Microsoft.Winget.Source_8wekyb3d8bbwe\bin\gh.exe",
        ),
        ("LOCALAPPDATA", r"Microsoft\WinGet\Links\gh.exe"),
        (
            "ProgramFiles",
            r"WinGet\Packages\GitHub.cli_Microsoft.Winget.Source_8wekyb3d8bbwe\bin\gh.exe",
        ),
        ("ProgramFiles", r"WinGet\Links\gh.exe"),
        ("SCOOP", r"apps\gh\current\bin\gh.exe"),
        ("SCOOP_GLOBAL", r"apps\gh\current\bin\gh.exe"),
        ("USERPROFILE", r"scoop\apps\gh\current\bin\gh.exe"),
        ("ProgramData", r"scoop\apps\gh\current\bin\gh.exe"),
        ("USERPROFILE", r"scoop\shims\gh.exe"),
        ("ProgramData", r"scoop\shims\gh.exe"),
        ("SCOOP", r"shims\gh.exe"),
        ("SCOOP_GLOBAL", r"shims\gh.exe"),
        ("ChocolateyInstall", r"bin\gh.exe"),
        ("ProgramData", r"chocolatey\bin\gh.exe"),
    ];
    LOCATIONS
        .iter()
        .filter_map(|(root, path)| get(root).map(|p| p.join(path)))
        .find(|p| p.is_absolute() && p.is_file())
}

#[cfg(windows)]
fn cli_path() -> Option<PathBuf> {
    use windows_registry::{CURRENT_USER, LOCAL_MACHINE};
    windows_cli(|v| std::env::var_os(v).map(PathBuf::from)).or_else(|| {
        [LOCAL_MACHINE, CURRENT_USER]
            .into_iter()
            .find_map(|registry| {
                let key = registry
                    .open(r"Software\Microsoft\Windows\CurrentVersion\App Paths\gh.exe")
                    .ok()?;
                let path = PathBuf::from(key.get_string("").ok()?.trim_matches('"'));
                (path.is_absolute()
                    && path.file_name()?.eq_ignore_ascii_case("gh.exe")
                    && path.is_file())
                .then_some(path)
            })
    })
}
#[cfg(not(windows))]
fn cli_path() -> Option<PathBuf> {
    [
        "/usr/bin/gh",
        "/usr/local/bin/gh",
        "/opt/homebrew/bin/gh",
        "/opt/local/bin/gh",
    ]
    .into_iter()
    .map(PathBuf::from)
    .find(|p| p.is_file())
}

fn invalid() -> AppError {
    AppError::Forbidden("Connexion GitHub invalide ou expirée.".into())
}
fn cli_error() -> AppError {
    AppError::Forbidden("Connectez-vous avec GitHub CLI ou utilisez un jeton.".into())
}
fn cli() -> AppResult<tokio::process::Command> {
    let path = cli_path().ok_or_else(cli_error)?;
    let mut cmd = tokio::process::Command::new(path);
    for var in [
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "GH_ENTERPRISE_TOKEN",
        "GITHUB_ENTERPRISE_TOKEN",
        "GH_DEBUG",
        "GH_HOST",
    ] {
        cmd.env_remove(var);
    }
    cmd.env("GH_NO_UPDATE_NOTIFIER", "1");
    Ok(cmd)
}

async fn cli_token(login: Option<&str>) -> AppResult<Zeroizing<String>> {
    let mut cmd = cli()?;
    cmd.args(["auth", "token", "--hostname", "github.com"])
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    if let Some(user) = login {
        cmd.args(["--user", user]);
    }
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let output = tokio::time::timeout(std::time::Duration::from_secs(8), cmd.output())
        .await
        .map_err(|_| cli_error())?
        .map_err(|_| cli_error())?;
    let token = Zeroizing::new(output.stdout);
    if !output.status.success() {
        return Err(cli_error());
    }
    let text = std::str::from_utf8(&token).map_err(|_| cli_error())?.trim();
    if text.is_empty() {
        return Err(cli_error());
    }
    Ok(Zeroizing::new(text.to_owned()))
}

fn bearer(token: &str) -> AppResult<HeaderValue> {
    if token.is_empty()
        || token.len() > 512
        || !token
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(invalid());
    }
    let bytes = Zeroizing::new(format!("Bearer {token}"));
    let mut header = HeaderValue::from_str(&bytes).map_err(|_| invalid())?;
    header.set_sensitive(true);
    Ok(header)
}

async fn from_saved(saved: &str) -> AppResult<HeaderValue> {
    if let Some(login) = saved.strip_prefix("gh:") {
        bearer(&cli_token(Some(login)).await?)
    } else {
        bearer(saved)
    }
}

pub(crate) async fn authorization() -> AppResult<Option<HeaderValue>> {
    match vault::read(&SkillStore::default_base_dir()?)? {
        None => Ok(None),
        Some(value) => from_saved(&value).await.map(Some),
    }
}

fn quota(headers: &HeaderMap, name: &str) -> Option<u64> {
    headers.get(name)?.to_str().ok()?.parse().ok()
}

async fn verify(auth: HeaderValue) -> AppResult<Account> {
    #[derive(Deserialize)]
    struct User {
        login: String,
    }
    let res = net::api_request(
        "https://api.github.com/user",
        "application/vnd.github+json",
        auth,
    )
    .await?;
    let remaining = quota(res.headers(), "x-ratelimit-remaining");
    let limit = quota(res.headers(), "x-ratelimit-limit");
    let reset = quota(res.headers(), "x-ratelimit-reset");
    let raw = net::read_bytes(res, 256 * 1024).await?;
    let user: User = serde_json::from_slice(&raw).map_err(|_| invalid())?;
    if user.login.is_empty()
        || user.login.len() > 100
        || !user
            .login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err(invalid());
    }
    Ok(Account {
        linked: true,
        login: Some(user.login),
        remaining,
        limit,
        reset,
        ..base()
    })
}

#[tauri::command]
pub async fn github_account() -> AppResult<Account> {
    let Some(value) = vault::read(&SkillStore::default_base_dir()?)? else {
        return Ok(base());
    };
    let result = async { verify(from_saved(&value).await?).await }.await;
    // Keep disconnect available if offline, revoked or signed out in gh.
    Ok(result.unwrap_or_else(|e| Account {
        linked: true,
        error: Some(e.to_string()),
        ..base()
    }))
}

#[tauri::command]
pub async fn connect_github(token: Option<String>) -> AppResult<Account> {
    let personal = token.map(Zeroizing::new);
    let value = match &personal {
        Some(token) if token.trim().starts_with("github_pat_") => {
            Zeroizing::new(token.trim().to_owned())
        }
        Some(_) => return Err(invalid()),
        None => cli_token(None).await?,
    };
    let user = verify(bearer(&value)?).await?;
    let root = SkillStore::default_base_dir()?;
    if personal.is_some() {
        vault::save(&root, &value)?;
    } else {
        vault::save(
            &root,
            &format!("gh:{}", user.login.as_deref().ok_or_else(invalid)?),
        )?;
    }
    Ok(user)
}

#[tauri::command]
pub fn disconnect_github() -> AppResult<Account> {
    vault::clear(&SkillStore::default_base_dir()?)?;
    Ok(base())
}

#[tauri::command]
pub fn open_github_token_page() -> AppResult<()> {
    // GitHub defaults to public repository read access. Never request write scopes.
    let url = "https://github.com/settings/personal-access-tokens/new?name=Skeel&description=Skeel%20public%20skills";
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let url: Vec<u16> = url.encode_utf16().chain([0]).collect();
        // SAFETY: default Windows URL handler, fixed HTTPS address, no parameters.
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                std::ptr::null(),
                url.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if (result as isize) <= 32 {
            return Err(AppError::internal("Impossible d’ouvrir GitHub."));
        }
    }
    #[cfg(not(windows))]
    std::process::Command::new(if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    })
    .arg(url)
    .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    fn cli_discovery_recognizes_package_managers_without_path_search() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        fs::write(root.join("gh.exe"), b"").unwrap();
        assert_eq!(windows_cli(|_| Some(root.to_owned())), None);
        for (var, subpath) in [
            ("ProgramFiles", r"GitHub CLI\gh.exe"),
            ("LOCALAPPDATA", r"Programs\GitHub CLI\gh.exe"),
            ("USERPROFILE", r"scoop\apps\gh\current\bin\gh.exe"),
            ("SCOOP", r"shims\gh.exe"),
            ("ChocolateyInstall", r"bin\gh.exe"),
            (
                "LOCALAPPDATA",
                r"Microsoft\WinGet\Packages\GitHub.cli_Microsoft.Winget.Source_8wekyb3d8bbwe\bin\gh.exe",
            ),
            ("LOCALAPPDATA", r"Microsoft\WinGet\Links\gh.exe"),
        ] {
            let file = root.join(subpath);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, b"").unwrap();
            assert_eq!(
                windows_cli(|name| (name == var).then(|| root.to_owned())).as_ref(),
                Some(&file)
            );
            fs::remove_file(file).unwrap();
        }
    }

    #[test]
    fn token_validation_and_redaction() {
        for value in ["", "abc\r\nOther: abc", "abc def", &"a".repeat(513)] {
            assert!(bearer(value).is_err());
        }
        let value = bearer("github_pat_synthetic").unwrap();
        assert!(value.is_sensitive());
        assert!(!format!("{value:?}").contains("synthetic"));
        let mut h = HeaderMap::new();
        h.insert("x-ratelimit-remaining", "4856".parse().unwrap());
        assert_eq!(quota(&h, "x-ratelimit-remaining"), Some(4856));
        assert_eq!(quota(&h, "x-ratelimit-limit"), None);
    }
    #[tokio::test]
    #[ignore = "Explicitly verify an existing GitHub CLI session without saving it"]
    async fn live_cli_account() {
        let header = bearer(&cli_token(None).await.unwrap()).unwrap();
        let profile = verify(header.clone()).await.unwrap();
        assert!(profile.login.is_some());
        assert!(profile.limit.unwrap() > 60);
        let token = cli_token(profile.login.as_deref()).await.unwrap();
        assert!(header == bearer(&token).unwrap());
        println!("GitHub authenticated request limit: {:?}", profile.limit);
    }
}
