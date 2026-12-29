pub mod commands;
pub mod harnesses;
pub mod installer;
pub mod mcp;
pub mod metrics;
pub mod models;
pub mod sandbox;
pub mod store;

use commands::AppState;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};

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
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .manage(app_state)
        .setup(|app| {
            let state = app.state::<AppState>();
            let port = state.settings().port;
            state.start_http_server(port);

            let open = MenuItem::with_id(app, "open", "Ouvrir Skeel", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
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
            commands::get_server_status,
            commands::get_token_metrics,
            commands::reset_token_metrics,
            commands::estimate_onboarding_savings,
            commands::get_settings,
            commands::save_settings,
            commands::list_skills,
            commands::search_skills,
            commands::read_skill_file,
            commands::install_skill,
            commands::uninstall_skill,
            commands::execute_code,
            commands::scan_harnesses,
            commands::import_skills,
            commands::install_mcp,
            commands::uninstall_mcp,
            commands::install_mcp_all,
            commands::get_autostart_enabled,
            commands::set_autostart_enabled,
        ])
        .run(context)
        .expect("Erreur lors de l'exécution de Skeel");
}
