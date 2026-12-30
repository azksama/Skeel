mod browsers;
pub mod commands;
mod discovery;
pub use discovery::prompt::run_codex_hint;
pub mod github;
pub mod harnesses;
mod index;
pub mod installer;
pub mod links;
pub mod mcp;
pub mod metrics;
pub mod models;
mod net;
pub mod sandbox;
pub mod store;
mod tagger;
pub mod updater;

use commands::AppState;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};

struct TrayItems {
    open: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

impl TrayItems {
    fn labels(language: &str) -> (&'static str, &'static str) {
        match language {
            "fr" => ("Ouvrir Skeel", "Quitter"),
            "de" => ("Skeel öffnen", "Beenden"),
            "zh-Hans" => ("打开 Skeel", "退出"),
            "zh-Hant" => ("開啟 Skeel", "結束"),
            "ja" => ("Skeel を開く", "終了"),
            "ko" => ("Skeel 열기", "종료"),
            _ => ("Open Skeel", "Quit"),
        }
    }

    fn set_language(&self, language: &str) {
        let (open, quit) = Self::labels(language);
        let _ = self.open.set_text(open);
        let _ = self.quit.set_text(quit);
    }
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn run() {
    let app_state = AppState::new().expect("Impossible d'initialiser Skeel");
    let mut context = tauri::generate_context!();
    #[cfg(windows)]
    if let Some(main) = context
        .config_mut()
        .app
        .windows
        .iter_mut()
        .find(|w| w.label == "main")
    {
        main.decorations = false;
    }
    // Masquer la fenêtre dès sa création évite un flash à l'ouverture de session.
    if std::env::args().any(|arg| arg == "--hidden") {
        if let Some(main) = context
            .config_mut()
            .app
            .windows
            .iter_mut()
            .find(|w| w.label == "main")
        {
            main.visible = false;
        }
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            links::receive(app, &args);
            if !args.iter().any(|a| a == "--hidden") {
                show_main_window(app);
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .manage(links::Incoming::default())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .manage(app_state)
        .manage(updater::Updater::default())
        .setup(|app| {
            links::setup(app.handle());
            harnesses::sync::start(app.handle().clone());
            let state = app.state::<AppState>();
            let port = state.settings().port;
            state.start_http_server(port);

            let (open_label, quit_label) = TrayItems::labels(&state.settings().language);
            let open = MenuItem::with_id(app, "open", open_label, true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            app.manage(TrayItems { open, quit });
            let tray = TrayIconBuilder::new()
                .icon(tauri::image::Image::from_bytes(include_bytes!(
                    "../icons/tray-icon.png"
                ))?)
                .tooltip("Skeel")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => show_main_window(app),
                    "quit" => {
                        app.state::<AppState>().stop_http_server();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });
            tray.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            browsers::detect_browsers,
            browsers::prepare_extension,
            browsers::open_extension_page,
            links::take_install_links,
            links::browser_link_status,
            links::register_browser_link,
            updater::check_app_update,
            updater::accept_app_update,
            github::account::github_account,
            github::account::connect_github,
            github::account::disconnect_github,
            github::account::open_github_token_page,
            github::skill_versions,
            github::github_skills,
            github::connect_source,
            github::set_skill_auto,
            github::update_skills,
            github::restore_skill,
            commands::get_server_status,
            commands::get_token_metrics,
            commands::reset_token_metrics,
            commands::estimate_onboarding_savings,
            commands::get_settings,
            commands::save_settings,
            commands::list_skills,
            commands::search_skills,
            commands::resolve_skills,
            commands::read_skill_file,
            commands::local_skill_folders,
            commands::install_skill,
            commands::uninstall_skill,
            commands::execute_code,
            commands::scan_harnesses,
            commands::import_skills,
            commands::install_mcp,
            commands::install_guides,
            commands::uninstall_mcp,
            commands::install_mcp_all,
            commands::get_autostart_enabled,
            commands::set_autostart_enabled,
        ])
        .build(context)
        .expect("Erreur lors de l'exécution de Skeel")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            match _event {
                tauri::RunEvent::Opened { urls } => {
                    for url in urls {
                        links::receive(_app, &["skeel".into(), url.into()]);
                    }
                    show_main_window(_app);
                }
                tauri::RunEvent::Reopen { .. } => show_main_window(_app),
                _ => {}
            }
        });
}
