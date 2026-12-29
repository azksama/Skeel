//! The browser may propose a GitHub URL. It never has access to the MCP endpoints.
use crate::{
    github::Source,
    models::{AppError, AppResult},
};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_deep_link::DeepLinkExt;
use url::Url;

#[derive(Default)]
pub struct Incoming(Mutex<Vec<String>>);

fn parse(args: &[String]) -> Option<String> {
    let [_, raw] = args else { return None };
    // ShellExecute normalizes an empty path to "/" for Chromium protocol links.
    // Check the raw route before URL parsing so dot segments cannot be normalized away.
    if raw.len() > 4096
        || !matches!(
            raw.split_once('?')?.0,
            "skeel://install" | "skeel://install/"
        )
        || raw.chars().any(char::is_control)
    {
        return None;
    }
    let u = Url::parse(raw).ok()?;
    if u.host_str() != Some("install") || u.fragment().is_some() || u.query_pairs().count() != 1 {
        return None;
    }
    let (key, value) = u.query_pairs().next()?;
    if key != "url" || value.chars().any(char::is_control) {
        return None;
    }
    let (base, fragment) = value
        .split_once('#')
        .map_or((value.as_ref(), None), |(s, f)| (s, Some(f)));
    if base.contains('?') {
        return None;
    }
    let mut canonical = Source::parse(base).ok()?.url();
    // A skills.sh slug is a hint for the picker, never a path or a command.
    if let Some(fragment) = fragment {
        let hint = fragment.strip_prefix("skeel-skill=")?;
        if hint.len() > 128
            || !hint.bytes().any(|b| b.is_ascii_alphanumeric())
            || !hint
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return None;
        }
        canonical.push_str("#skeel-skill=");
        canonical.push_str(hint);
    }
    Some(canonical)
}
pub(crate) fn receive(app: &AppHandle, args: &[String]) {
    if let Some(url) = parse(args) {
        let Some(queue) = app.try_state::<Incoming>() else {
            return;
        };
        let mut pending = queue.0.lock().unwrap();
        if pending.len() < 12 && !pending.contains(&url) {
            pending.push(url)
        }
        drop(pending);
        let _ = app.emit("skeel-incoming", ());
    }
}
#[tauri::command]
pub fn take_install_links(queue: State<'_, Incoming>) -> Vec<String> {
    std::mem::take(&mut *queue.0.lock().unwrap())
}

#[tauri::command]
pub fn browser_link_status(app: AppHandle) -> bool {
    #[cfg(target_os = "macos")]
    {
        // Launch Services reads CFBundleURLTypes from the installed .app bundle.
        let _ = app;
        std::env::current_exe().is_ok_and(|exe| {
            exe.ancestors().any(|dir| {
                dir.extension().is_some_and(|ext| ext == "app")
                    && dir.join("Contents/Info.plist").is_file()
            })
        })
    }
    #[cfg(not(target_os = "macos"))]
    app.deep_link().is_registered("skeel").unwrap_or(false)
}

#[tauri::command]
pub fn register_browser_link(app: AppHandle) -> AppResult<()> {
    if browser_link_status(app.clone()) {
        return Ok(());
    }
    #[cfg(windows)]
    {
        if windows_registry::CLASSES_ROOT.open("skeel").is_ok() {
            return Err(AppError::Conflict(
                "Le protocole skeel est déjà associé à une autre application.".into(),
            ));
        }
    }
    app.deep_link()
        .register("skeel")
        .map_err(|e| AppError::internal(e.to_string()))
}
pub(crate) fn setup(app: &AppHandle) {
    #[cfg(windows)]
    {
        // Development builds and test profiles must not change the default handler.
        if !cfg!(debug_assertions)
            && std::env::var_os("SKEEL_HOME").is_none()
            && std::env::var_os("SKILLMODE_HOME").is_none()
            && velopack::locator::auto_locate_app_manifest(
                velopack::locator::LocationContext::FromCurrentExe,
            )
            .is_ok_and(|l| l.get_manifest_id() == "Skeel" && !l.get_is_portable())
        {
            if let Err(e) = register_browser_link(app.clone()) {
                eprintln!("{e}")
            }
        }
    }
    receive(app, &std::env::args().collect::<Vec<_>>());
}

#[cfg(windows)]
pub fn unregister_owned() {
    use windows_registry::CURRENT_USER;
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let path = r"Software\Classes\skeel";
    let Ok(command) = CURRENT_USER
        .open(format!(r"{path}\shell\open\command"))
        .and_then(|k| k.get_string(""))
    else {
        return;
    };
    let owned = format!(
        "\"{}\" \"%1\"",
        exe.to_string_lossy().trim_start_matches(r"\\?\")
    );
    if command.eq_ignore_ascii_case(&owned)
        && CURRENT_USER
            .open(path)
            .and_then(|k| k.get_string(""))
            .is_ok_and(|label| label == "URL:com.skeel.app protocol")
    {
        let _ = CURRENT_USER.remove_tree(path);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_shell_links_reach_the_same_preview_as_raw_links() {
        let encoded = "https%3A%2F%2Fgithub.com%2Fvercel-labs%2Fskills%23skeel-skill%3Dfind-skills";
        for route in ["install", "install/"] {
            let args = ["app".into(), format!("skeel://{route}?url={encoded}")];
            assert_eq!(
                parse(&args).as_deref(),
                Some("https://github.com/vercel-labs/skills#skeel-skill=find-skills")
            );
        }
        for route in [
            "install//",
            "install/.",
            "install/x/..",
            "install/path",
            "user@install",
            "install:43",
        ] {
            assert!(parse(&["app".into(), format!("skeel://{route}?url={encoded}")]).is_none());
        }
    }
    #[test]
    fn only_unambiguous_github_install_intents() {
        let parse_link = |s: &str| parse(&["app".into(), format!("skeel://install?url={s}")]);
        assert_eq!(
            parse_link("https%3A%2F%2Fgithub.com%2Fdemo%2Fskills").unwrap(),
            "https://github.com/demo/skills"
        );
        assert_eq!(
            parse_link("https://github.com/demo/skills%23skeel-skill%3Ddemo-kit").unwrap(),
            "https://github.com/demo/skills#skeel-skill=demo-kit"
        );
        assert!(parse_link("https://github.com/demo/skills%23skeel-skill%3D..%2Fetc").is_none());
        for s in [
            "https://example.com/owner/repo",
            "file:///tmp/skill",
            "https://github.com/owner/repo&overwrite=true",
            "https://github.com/owner/repo#frag",
            "https://github.com/owner/repo%23other",
            "https://github.com/owner/repo%3Foverwrite%3Dtrue",
            "http://127.0.0.1:4123/mcp",
        ] {
            assert!(parse_link(s).is_none());
        }
        assert!(parse(&[
            "app".into(),
            "skeel://install?url=https://github.com/a/b".into(),
            "--hidden".into()
        ])
        .is_none());
    }
}
