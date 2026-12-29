use super::*;
use std::collections::BTreeMap;
use windows_registry::{Key, CLASSES_ROOT, CURRENT_USER, LOCAL_MACHINE};

const PATHS: &[(&str, &str)] = &[
    ("Helium", r"imput\Helium\Application\chrome.exe"),
    ("Helium", r"Helium\Application\helium.exe"),
    ("Helium", r"Helium\Application\chrome.exe"),
    ("Google Chrome", r"Google\Chrome\Application\chrome.exe"),
    ("Chrome Beta", r"Google\Chrome Beta\Application\chrome.exe"),
    ("Chrome Canary", r"Google\Chrome SxS\Application\chrome.exe"),
    ("Chrome Dev", r"Google\Chrome Dev\Application\chrome.exe"),
    ("Chromium", r"Chromium\Application\chrome.exe"),
    ("Microsoft Edge", r"Microsoft\Edge\Application\msedge.exe"),
    ("Edge Beta", r"Microsoft\Edge Beta\Application\msedge.exe"),
    ("Edge Dev", r"Microsoft\Edge Dev\Application\msedge.exe"),
    ("Edge Canary", r"Microsoft\Edge SxS\Application\msedge.exe"),
    (
        "Brave",
        r"BraveSoftware\Brave-Browser\Application\brave.exe",
    ),
    (
        "Brave Beta",
        r"BraveSoftware\Brave-Browser-Beta\Application\brave.exe",
    ),
    (
        "Brave Nightly",
        r"BraveSoftware\Brave-Browser-Nightly\Application\brave.exe",
    ),
    ("Vivaldi", r"Vivaldi\Application\vivaldi.exe"),
    ("Opera", r"Opera\opera.exe"),
    ("Opera GX", r"Opera GX\opera.exe"),
    (
        "Yandex Browser",
        r"Yandex\YandexBrowser\Application\browser.exe",
    ),
    ("Thorium", r"Thorium\Application\thorium.exe"),
    ("Firefox", r"Mozilla Firefox\firefox.exe"),
    (
        "Firefox Developer Edition",
        r"Firefox Developer Edition\firefox.exe",
    ),
    ("Firefox Nightly", r"Firefox Nightly\firefox.exe"),
    ("Zen Browser", r"Zen Browser\zen.exe"),
    ("Zen Twilight", r"Zen Browser Twilight\zen.exe"),
    ("LibreWolf", r"LibreWolf\librewolf.exe"),
    ("Waterfox", r"Waterfox\waterfox.exe"),
    ("Floorp", r"Floorp\floorp.exe"),
    ("Mullvad Browser", r"Mullvad Browser\Browser\firefox.exe"),
];

fn program(raw: &str) -> Option<PathBuf> {
    let raw = raw.trim();
    let exe = if let Some(q) = raw.strip_prefix('"') {
        q.split_once('"')?.0
    } else {
        &raw[..raw.to_ascii_lowercase().find(".exe")? + 4]
    };
    let path = PathBuf::from(exe);
    // Reject relative paths, shell commands, network shares and non-executables.
    if !path.is_absolute()
        || exe.starts_with(['\\', '/'])
        || !exe.to_ascii_lowercase().ends_with(".exe")
    {
        return None;
    }
    Some(path)
}

fn engine(dir: &Path) -> Option<Engine> {
    if dir.join("xul.dll").is_file() && dir.join("omni.ja").is_file() {
        return Some(Engine::Firefox);
    }
    let chromium = |dir: &Path| {
        [
            "chrome.dll",
            "msedge.dll",
            "chrome_elf.dll",
            "opera_browser.dll",
        ]
        .iter()
        .any(|f| dir.join(f).is_file())
            || dir.join("resources.pak").is_file() && dir.join("icudtl.dat").is_file()
    };
    if chromium(dir)
        || fs::read_dir(dir).ok()?.flatten().any(|entry| {
            let version = entry.file_name();
            let name = version.to_string_lossy();
            name.starts_with(|c: char| c.is_ascii_digit())
                && name.contains('.')
                && entry.file_type().is_ok_and(|t| t.is_dir())
                && chromium(&entry.path())
        })
    {
        return Some(Engine::Chromium);
    }
    None
}

#[derive(Default)]
struct Candidates(BTreeMap<String, Browser>);

impl Candidates {
    fn add(&mut self, exe: PathBuf, title: &str) {
        if !exe.is_absolute() || !exe.is_file() {
            return;
        }
        let Ok(resolved) = exe.canonicalize() else {
            return;
        };
        let Some(local) = resolved.to_str().and_then(|s| s.strip_prefix(r"\\?\")) else {
            return;
        };
        if local.as_bytes().get(1) != Some(&b':') {
            return;
        }
        let exe = PathBuf::from(local);
        let key = local.to_lowercase();
        if self.0.contains_key(&key) {
            return;
        }
        let Some(family) = exe.parent().and_then(engine) else {
            return;
        };
        let name = PATHS
            .iter()
            .find(|(_, suffix)| key.ends_with(&format!("\\{}", suffix.to_lowercase())))
            .map(|(name, _)| *name)
            .or_else(|| {
                (!title.trim().is_empty()
                    && !title.starts_with('@')
                    && title.len() <= 80
                    && !title.chars().any(char::is_control))
                .then_some(title)
            })
            .or_else(|| exe.file_stem().and_then(|n| n.to_str()))
            .unwrap_or("Browser")
            .to_owned();
        self.0.insert(key, browser(name, exe, family));
    }

    fn add_command(&mut self, key: &Key, title: &str) {
        if let Ok(cmd) = key
            .open(r"shell\open\command")
            .and_then(|k| k.get_string(""))
        {
            if let Some(exe) = program(&cmd) {
                self.add(exe, title);
            }
        }
    }

    fn registered(&mut self, root: &Key, prefix: &str) {
        if let Ok(clients) = root.open(format!(r"{prefix}\Clients\StartMenuInternet")) {
            for id in clients.keys().into_iter().flatten() {
                if let Ok(key) = clients.open(&id) {
                    self.add_command(&key, &key.get_string("").unwrap_or(id));
                }
            }
        }
        // Also pick up forks with an HTTP(S) association but no StartMenuInternet entry.
        if let Ok(apps) = root.open(format!(r"{prefix}\RegisteredApplications")) {
            for (name, _) in apps.values().into_iter().flatten() {
                let Ok(path) = apps.get_string(&name) else {
                    continue;
                };
                let Ok(assoc) = root.open(format!(r"{path}\URLAssociations")) else {
                    continue;
                };
                if let Ok(id) = assoc
                    .get_string("https")
                    .or_else(|_| assoc.get_string("http"))
                {
                    if !id.contains('\\') {
                        if let Ok(key) = CLASSES_ROOT.open(id) {
                            self.add_command(&key, &name);
                        }
                    }
                }
            }
        }
        if let Ok(apps) = root.open(format!(
            r"{prefix}\Microsoft\Windows\CurrentVersion\App Paths"
        )) {
            for id in apps.keys().into_iter().flatten() {
                if !PATHS.iter().any(|(_, p)| {
                    p.rsplit('\\')
                        .next()
                        .is_some_and(|s| s.eq_ignore_ascii_case(&id))
                }) {
                    continue;
                }
                if let Ok(raw) = apps.open(&id).and_then(|k| k.get_string("")) {
                    if let Some(exe) = program(&raw) {
                        self.add(exe, "");
                    }
                }
            }
        }
    }
}

pub(super) fn discover() -> Vec<Browser> {
    let mut list = Candidates::default();
    for root in [CURRENT_USER, LOCAL_MACHINE] {
        for prefix in [r"Software", r"Software\WOW6432Node"] {
            list.registered(root, prefix);
        }
    }
    for root in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
    {
        for (name, suffix) in PATHS {
            list.add(root.join(suffix), name);
            list.add(root.join("Programs").join(suffix), name);
        }
    }
    list.0.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detect_forks_by_installation_not_filename() {
        let tmp = tempfile::tempdir().unwrap();
        let mut list = Candidates::default();
        for (suffix, marker, title) in [
            (
                r"imput\Helium\Application\chrome.exe",
                r"133.0.1\chrome.dll",
                "Google Chrome",
            ),
            (r"Zen Browser\zen.exe", "xul.dll", "Firefox"),
            (r"Custom Browser\custom.exe", "chrome.dll", "New fork"),
            (r"No browser\chrome.exe", "other.dll", "Not a browser"),
        ] {
            let exe = tmp.path().join(suffix);
            let dir = exe.parent().unwrap();
            fs::create_dir_all(dir.join(marker).parent().unwrap()).unwrap();
            fs::write(&exe, []).unwrap();
            fs::write(dir.join(marker), []).unwrap();
            fs::write(dir.join("omni.ja"), []).unwrap();
            let cmd = format!("\"{}\" --ignored \"%1\"", exe.display());
            list.add(program(&cmd).unwrap(), title);
            list.add(exe, title);
        }
        let all: Vec<_> = list.0.into_values().map(|b| (b.name, b.engine)).collect();
        assert_eq!(all.len(), 3);
        assert!(all.contains(&("Helium".to_owned(), Engine::Chromium)));
        assert!(all.contains(&("Zen Browser".to_owned(), Engine::Firefox)));
        assert!(all.contains(&("New fork".to_owned(), Engine::Chromium)));
        for cmd in [
            "cmd.exe /c xyz",
            r"\\host\browser.exe",
            "javascript:alert(1)",
            r"C:\a.bat",
        ] {
            assert!(program(cmd).is_none());
        }
    }
}
