//! Browser discovery reads only application registrations and installation files.
//! No profile, browsing history, extension setting or browser policy is modified.
use crate::{
    github::hex,
    models::{AppError, AppResult},
    store::SkillStore,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[cfg(windows)]
mod windows;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Chromium,
    Firefox,
}

#[derive(Serialize)]
pub struct Browser {
    id: String,
    name: String,
    engine: Engine,
    page: &'static str,
    executable: PathBuf,
}

fn browser(name: String, path: PathBuf, engine: Engine) -> Browser {
    let path_key = path.to_string_lossy().to_lowercase();
    let page = match engine {
        Engine::Firefox => "about:debugging#/runtime/this-firefox",
        Engine::Chromium => match path
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "msedge" | "microsoft edge" => "edge://extensions/",
            "brave" | "brave browser" => "brave://extensions/",
            "opera" | "launcher" if name.to_lowercase().contains("opera") => "opera://extensions/",
            "vivaldi" => "vivaldi://extensions/",
            _ => "chrome://extensions/",
        },
    };
    Browser {
        id: hex(&Sha256::digest(path_key)),
        name,
        engine,
        page,
        executable: path,
    }
}

#[cfg(target_os = "macos")]
fn mac_browsers() -> Vec<Browser> {
    let mut list = Vec::new();
    let roots = std::iter::once(PathBuf::from("/Applications"))
        .chain(dirs::home_dir().map(|home| home.join("Applications")));
    for root in roots {
        for (name, bin, engine) in [
            ("Google Chrome", "Google Chrome", Engine::Chromium),
            (
                "Google Chrome Canary",
                "Google Chrome Canary",
                Engine::Chromium,
            ),
            ("Chromium", "Chromium", Engine::Chromium),
            ("Brave Browser", "Brave Browser", Engine::Chromium),
            ("Microsoft Edge", "Microsoft Edge", Engine::Chromium),
            ("Vivaldi", "Vivaldi", Engine::Chromium),
            ("Arc", "Arc", Engine::Chromium),
            ("Opera", "Opera", Engine::Chromium),
            ("Helium", "Helium", Engine::Chromium),
            ("Firefox", "firefox", Engine::Firefox),
            ("Firefox Developer Edition", "firefox", Engine::Firefox),
            ("Zen", "zen", Engine::Firefox),
            ("LibreWolf", "librewolf", Engine::Firefox),
            ("Waterfox", "waterfox", Engine::Firefox),
            ("Floorp", "floorp", Engine::Firefox),
        ] {
            let path = root.join(format!("{name}.app/Contents/MacOS/{bin}"));
            if path.is_file() {
                list.push(browser(name.to_owned(), path, engine));
            }
        }
    }
    list
}

fn discover() -> Vec<Browser> {
    #[cfg(windows)]
    let mut list = windows::discover();
    #[cfg(target_os = "macos")]
    let mut list = mac_browsers();
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut list: Vec<Browser> = [
        ("Google Chrome", "google-chrome", Engine::Chromium),
        ("Chromium", "chromium", Engine::Chromium),
        ("Brave Browser", "brave-browser", Engine::Chromium),
        ("Helium", "helium", Engine::Chromium),
        ("Firefox", "firefox", Engine::Firefox),
        ("Zen", "zen", Engine::Firefox),
        ("LibreWolf", "librewolf", Engine::Firefox),
    ]
    .into_iter()
    .filter_map(|(name, cmd, engine)| {
        let file = PathBuf::from("/usr/bin").join(cmd);
        file.is_file()
            .then(|| browser(name.to_owned(), file, engine))
    })
    .collect();
    list.sort_by_key(|b| b.name.to_lowercase());
    list
}

#[tauri::command]
pub async fn detect_browsers() -> AppResult<Vec<Browser>> {
    tauri::async_runtime::spawn_blocking(discover)
        .await
        .map_err(|e| AppError::internal(e.to_string()))
}

#[tauri::command]
pub async fn open_extension_page(id: String) -> AppResult<()> {
    // The frontend supplies neither an executable nor arguments.
    let target = detect_browsers()
        .await?
        .into_iter()
        .find(|b| b.id == id)
        .ok_or_else(|| AppError::not_found("Navigateur introuvable."))?;
    let mut cmd = tokio::process::Command::new(target.executable);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    cmd.arg(target.page).spawn()?;
    Ok(())
}

const FILES: [(&str, &[u8]); 4] = [
    ("content.js", include_bytes!("../../extension/content.js")),
    ("button.css", include_bytes!("../../extension/button.css")),
    ("icon-32.png", include_bytes!("../../extension/icon-32.png")),
    (
        "icon-128.png",
        include_bytes!("../../extension/icon-128.png"),
    ),
];

fn prepare(root: &Path, engine: Engine) -> AppResult<PathBuf> {
    let mut manifest: serde_json::Value =
        serde_json::from_str(include_str!("../../extension/manifest.json"))?;
    let name = match engine {
        Engine::Chromium => "chromium",
        Engine::Firefox => {
            manifest["browser_specific_settings"] =
                serde_json::from_str(include_str!("../../extension/firefox.json"))?;
            "firefox"
        }
    };
    let data = serde_json::to_vec_pretty(&manifest)?;
    let files = || {
        FILES
            .into_iter()
            .chain([("manifest.json", data.as_slice())])
    };
    // Stable across Velopack installs. Never overwrite a changed or user-owned directory.
    let mut hash = Sha256::new();
    for (name, bytes) in files() {
        hash.update(name);
        hash.update(Sha256::digest(bytes));
    }
    let dir = root.join("browser-extensions");
    let dest = dir.join(format!("{name}-{}", &hex(&hash.finalize())[..16]));
    let unsafe_dir =
        || AppError::Conflict("Dossier d’extension modifié. Vérifiez son contenu.".into());
    if dir.is_symlink() || dest.is_symlink() {
        return Err(unsafe_dir());
    }
    fs::create_dir_all(&dir)?;
    if !dest.try_exists()? {
        let stage = tempfile::Builder::new()
            .prefix(".extension-")
            .tempdir_in(&dir)?;
        for (name, bytes) in files() {
            fs::write(stage.path().join(name), bytes)?;
        }
        fs::rename(stage.path(), &dest)?;
    } else {
        for (name, bytes) in files() {
            let path = dest.join(name);
            let meta = fs::symlink_metadata(&path)?;
            if !meta.is_file() || meta.len() != bytes.len() as u64 || fs::read(&path)? != bytes {
                return Err(unsafe_dir());
            }
        }
    }
    Ok(if engine == Engine::Firefox {
        dest.join("manifest.json")
    } else {
        dest
    })
}

#[tauri::command]
pub fn prepare_extension(engine: Engine) -> AppResult<PathBuf> {
    prepare(&SkillStore::default_base_dir()?, engine)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_packages_are_complete_and_do_not_overwrite_changes() {
        let t = tempfile::tempdir().unwrap();
        let chromium = prepare(t.path(), Engine::Chromium).unwrap();
        let firefox = prepare(t.path(), Engine::Firefox).unwrap();
        assert_eq!(chromium, prepare(t.path(), Engine::Chromium).unwrap());
        for path in [chromium.join("manifest.json"), firefox.clone()] {
            let m: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert_eq!(m["browser_specific_settings"].is_object(), path == firefox);
            assert!(m["content_scripts"][0]["matches"]
                .as_array()
                .unwrap()
                .iter()
                .any(|url| url == "https://www.skills.sh/*"));
            assert_eq!(
                m["version"],
                env!("CARGO_PKG_VERSION").split('-').next().unwrap()
            );
            assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 5);
        }
        fs::write(&firefox, "user edits").unwrap();
        assert!(prepare(t.path(), Engine::Firefox).is_err());
        assert_eq!(fs::read_to_string(firefox).unwrap(), "user edits");
    }

    #[test]
    #[ignore = "Read-only inventory of locally installed browsers"]
    fn installed_browsers() {
        for b in discover() {
            println!("{} {:?} {}", b.name, b.engine, b.page);
        }
    }
}
