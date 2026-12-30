//! Commandes Tauri exposées au frontend (`#[tauri::command]`).

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock, RwLockReadGuard};

use tauri::{AppHandle, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use tokio::sync::oneshot;

use crate::harnesses::{self, McpEndpointConfig};
use crate::mcp::{self, McpServerState};
use crate::metrics::{self, MetricsStore};
use crate::models::{
    AppError, AppResult, AppSettings, ExecuteRequest, ExecuteResult, HarnessStatus, ImportReport,
    ImportRequest, InstallRequest, InstallResult, McpInstallResult, McpTransport,
    OnboardingSavingsEstimate, ServerStatus, SkillMeta, SkillReadResult, SkillSearchResult,
    TokenMetrics, UninstallResult,
};
use crate::store::SkillStore;
use crate::{installer, sandbox};

pub struct AppState {
    pub store: SkillStore,
    pub settings: RwLock<AppSettings>,
    pub tool_calls_count: Arc<AtomicU64>,
    pub server_running: Arc<AtomicBool>,
    http_read_only: Arc<AtomicBool>,
    http_shutdown: Mutex<Option<(u16, oneshot::Sender<()>)>>,
    http_generation: Arc<Mutex<u64>>,
}

impl AppState {
    pub fn new() -> AppResult<Self> {
        let store = SkillStore::new(SkillStore::default_root()?)?;
        Ok(Self::with_store(store, SkillStore::load_settings()))
    }

    fn with_store(store: SkillStore, settings: AppSettings) -> Self {
        Self {
            store,
            http_read_only: Arc::new(AtomicBool::new(settings.http_read_only)),
            settings: RwLock::new(settings),
            tool_calls_count: Arc::new(AtomicU64::new(0)),
            server_running: Arc::new(AtomicBool::new(false)),
            http_shutdown: Mutex::new(None),
            http_generation: Arc::new(Mutex::new(0)),
        }
    }

    pub(crate) fn settings(&self) -> RwLockReadGuard<'_, AppSettings> {
        self.settings.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn endpoint_config(&self) -> McpEndpointConfig {
        Self::endpoint_for_port(self.settings().port)
    }

    fn stdio_command() -> String {
        #[cfg(target_os = "linux")]
        if let Ok(path) = std::env::var("APPIMAGE") {
            if !path.trim().is_empty() {
                return path;
            }
        }
        std::env::current_exe()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "skeel".into())
    }

    fn endpoint_for_port(port: u16) -> McpEndpointConfig {
        McpEndpointConfig {
            server_name: "skeel".into(),
            stdio_command: Self::stdio_command(),
            stdio_args: vec!["--mcp-stdio".into()],
            http_url: format!("http://127.0.0.1:{port}/mcp"),
        }
    }

    pub fn start_http_server(&self, port: u16) {
        // Au démarrage, garder l'interface disponible pour choisir un autre port.
        if let Err(error) = self.try_start_http_server(port, || Ok(())) {
            eprintln!("Serveur MCP HTTP sur le port {port} : {error}");
        }
    }

    fn try_start_http_server(
        &self,
        port: u16,
        persist: impl FnOnce() -> AppResult<()>,
    ) -> AppResult<()> {
        let mut shutdown = self
            .http_shutdown
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if shutdown
            .as_ref()
            .is_some_and(|(active_port, tx)| *active_port == port && !tx.is_closed())
        {
            return persist();
        }

        let socket = std::net::TcpListener::bind(("127.0.0.1", port)).map_err(|err| {
            if err.kind() == std::io::ErrorKind::AddrInUse {
                AppError::Conflict(format!("Le port {port} est déjà utilisé."))
            } else {
                err.into()
            }
        })?;
        socket.set_nonblocking(true)?;
        let listener = {
            // Le setup et les commandes synchrones ne sont pas forcément dans un contexte Tokio.
            let runtime = tauri::async_runtime::handle();
            let _guard = runtime.inner().enter();
            tokio::net::TcpListener::from_std(socket)?
        };
        // Si l'écriture échoue, le nouveau socket est libéré et l'ancien serveur reste actif.
        persist()?;
        let (tx, rx) = oneshot::channel();
        if let Some((_, previous)) = shutdown.replace((port, tx)) {
            let _ = previous.send(());
        }

        let generation = Arc::clone(&self.http_generation);
        let running = Arc::clone(&self.server_running);
        let current = {
            let mut active = generation.lock().unwrap_or_else(PoisonError::into_inner);
            *active += 1;
            running.store(true, Ordering::Relaxed);
            *active
        };
        let server =
            McpServerState::with_counter(self.store.clone(), Arc::clone(&self.tool_calls_count))
                .with_http_policy(self.http_read_only.clone());
        tauri::async_runtime::spawn(async move {
            let result = mcp::run_http_server_with_listener(server, listener, rx).await;
            // Un ancien serveur peut finir son arrêt après le changement de port.
            let active = generation.lock().unwrap_or_else(PoisonError::into_inner);
            if *active == current {
                running.store(false, Ordering::Relaxed);
            }
            if let Err(error) = result {
                eprintln!("Serveur MCP HTTP sur le port {port} : {error}");
            }
        });
        Ok(())
    }

    pub fn stop_http_server(&self) {
        let mut shutdown = self
            .http_shutdown
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((_, tx)) = shutdown.take() {
            let _ = tx.send(());
        }
        self.server_running.store(false, Ordering::Relaxed);
    }
}

#[tauri::command]
pub async fn get_server_status(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ServerStatus> {
    let store = state.store.clone();
    let skills_count = tokio::task::spawn_blocking(move || store.index.stats(&store))
        .await
        .map_err(|e| AppError::internal(e.to_string()))??
        .count;
    let port = state.settings().port;
    let endpoint = AppState::endpoint_for_port(port);
    Ok(ServerStatus {
        running: state.server_running.load(Ordering::Relaxed),
        port,
        http_url: endpoint.http_url,
        stdio_command: endpoint.stdio_command,
        stdio_args: endpoint.stdio_args,
        store_path: state.store.root().to_string_lossy().into_owned(),
        skills_count,
        tool_calls_count: state
            .tool_calls_count
            .load(Ordering::Relaxed)
            .max(MetricsStore::for_store(&state.store).summary().total_calls),
        autostart_enabled: app.autolaunch().is_enabled().unwrap_or(false),
        platform: std::env::consts::OS.to_string(),
    })
}

#[tauri::command]
pub async fn get_token_metrics(
    state: State<'_, AppState>,
    summary_only: Option<bool>,
) -> AppResult<TokenMetrics> {
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || {
        let metrics = MetricsStore::for_store(&store);
        if summary_only.unwrap_or(false) {
            metrics.summary()
        } else {
            metrics.load(&store)
        }
    })
    .await
    .map_err(|error| AppError::internal(error.to_string()))
}

#[tauri::command]
pub fn reset_token_metrics(state: State<'_, AppState>) -> AppResult<TokenMetrics> {
    let metrics = MetricsStore::for_store(&state.store).reset(&state.store)?;
    state.tool_calls_count.store(0, Ordering::Relaxed);
    Ok(metrics)
}

#[tauri::command]
pub fn estimate_onboarding_savings(
    state: State<'_, AppState>,
    slugs: Option<Vec<String>>,
) -> AppResult<OnboardingSavingsEstimate> {
    metrics::estimate_onboarding_savings(&state.store, slugs.as_deref())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppResult<AppSettings> {
    Ok(state.settings().clone())
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> AppResult<AppSettings> {
    if settings.port < 1024 {
        return Err(AppError::invalid(
            "Le port doit être compris entre 1024 et 65535.",
        ));
    }
    if settings
        .projects
        .keys()
        .any(|id| id.trim().is_empty() || id.len() > 128 || id.trim() != id)
    {
        return Err(AppError::invalid("Identifiant de projet invalide"));
    }
    let mut current = state
        .settings
        .write()
        .unwrap_or_else(PoisonError::into_inner);
    let forget = current
        .projects
        .iter()
        .filter(|(id, prefs)| {
            prefs.history && !settings.projects.get(*id).is_some_and(|p| p.history)
        })
        .map(|(id, _)| id.clone())
        .collect::<Vec<_>>();
    state.try_start_http_server(settings.port, || {
        SkillStore::save_settings(&settings)?;
        state
            .http_read_only
            .store(settings.http_read_only, Ordering::Release);
        Ok(())
    })?;
    let update_tray = current.language != settings.language;
    *current = settings.clone();
    drop(current);
    for id in forget {
        crate::discovery::forget(&state.store, &id)?;
    }
    if update_tray {
        if let Some(tray) = app.try_state::<crate::TrayItems>() {
            tray.set_language(&settings.language);
        }
    }
    Ok(settings)
}

#[tauri::command]
pub async fn list_skills(state: State<'_, AppState>) -> AppResult<Vec<SkillMeta>> {
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || store.list_skills())
        .await
        .map_err(|error| AppError::internal(error.to_string()))?
}

#[tauri::command]
pub async fn search_skills(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
    tag: Option<String>,
) -> AppResult<Vec<SkillSearchResult>> {
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || store.search(&query, limit, tag.as_deref()))
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
}

#[tauri::command]
pub async fn resolve_skills(
    state: State<'_, AppState>,
    queries: Vec<String>,
    auto: bool,
    project: Option<String>,
) -> AppResult<Vec<String>> {
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || mcp::preview_resolution(store, queries, auto, project))
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
}

#[tauri::command]
pub fn read_skill_file(
    state: State<'_, AppState>,
    skill: String,
    path: Option<String>,
) -> AppResult<SkillReadResult> {
    state.store.read_file(&skill, path.as_deref())
}

#[tauri::command]
pub async fn local_skill_folders(source: std::path::PathBuf) -> AppResult<Vec<std::path::PathBuf>> {
    tauri::async_runtime::spawn_blocking(move || installer::local_skill_folders(&source))
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
}

#[tauri::command]
pub async fn install_skill(
    state: State<'_, AppState>,
    request: InstallRequest,
) -> AppResult<InstallResult> {
    installer::install_skill(&state.store, request).await
}

#[tauri::command]
pub fn uninstall_skill(state: State<'_, AppState>, skill: String) -> AppResult<UninstallResult> {
    state.store.uninstall(&skill)
}

#[tauri::command]
pub async fn execute_code(
    state: State<'_, AppState>,
    request: ExecuteRequest,
) -> AppResult<ExecuteResult> {
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || sandbox::execute_code(&store, request))
        .await
        .map_err(|error| AppError::internal(error.to_string()))
}

#[tauri::command]
pub async fn scan_harnesses(
    state: State<'_, AppState>,
    extra_dirs: Option<Vec<String>>,
) -> AppResult<Vec<HarnessStatus>> {
    let mut dirs = state.settings().custom_scan_dirs.clone();
    dirs.extend(extra_dirs.unwrap_or_default());
    let mut seen = HashSet::new();
    dirs.retain(|dir| seen.insert(dir.clone()));
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || harnesses::scan_harnesses(&store, &dirs))
        .await
        .map_err(|error| AppError::internal(error.to_string()))?
}

#[tauri::command]
pub fn import_skills(
    state: State<'_, AppState>,
    request: ImportRequest,
) -> AppResult<ImportReport> {
    harnesses::import_skills(&state.store, request)
}

#[tauri::command]
pub fn install_mcp(
    state: State<'_, AppState>,
    harness_id: String,
    transport: McpTransport,
) -> AppResult<McpInstallResult> {
    harnesses::install_mcp_to_harness(&harness_id, transport, &state.endpoint_config())
}

#[tauri::command]
pub fn install_guides() -> Vec<String> {
    harnesses::install_guides()
}

#[tauri::command]
pub fn uninstall_mcp(harness_id: String) -> AppResult<McpInstallResult> {
    harnesses::uninstall_mcp_from_harness(&harness_id)
}

#[tauri::command]
pub fn install_mcp_all(
    state: State<'_, AppState>,
    transport: McpTransport,
) -> AppResult<Vec<McpInstallResult>> {
    harnesses::install_mcp_to_all_detected(&state.store, transport, &state.endpoint_config())
}

#[tauri::command]
pub fn get_autostart_enabled(app: AppHandle) -> AppResult<bool> {
    app.autolaunch()
        .is_enabled()
        .map_err(|error| AppError::internal(error.to_string()))
}

#[tauri::command]
pub fn set_autostart_enabled(app: AppHandle, enabled: bool) -> AppResult<bool> {
    let autostart = app.autolaunch();
    if enabled {
        autostart.enable()
    } else {
        autostart.disable()
    }
    .map_err(|error| AppError::internal(error.to_string()))?;
    get_autostart_enabled(app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::time::Duration;

    #[tokio::test]
    async fn port_switch_requires_both_a_listener_and_saved_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();
        let state = AppState::with_store(store, AppSettings::default());
        let occupied = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let next_port = occupied.local_addr().unwrap().port();
        state.start_http_server(next_port);
        assert!(!state.server_running.load(Ordering::Relaxed));

        let port = TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        state.try_start_http_server(port, || Ok(())).unwrap();
        let client = reqwest::Client::builder()
            .no_proxy()
            .pool_max_idle_per_host(0)
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap();
        let health = |port| client.get(format!("http://127.0.0.1:{port}/health")).send();
        assert_eq!(health(port).await.unwrap().status(), 200);
        state.try_start_http_server(port, || Ok(())).unwrap();

        let result = state.try_start_http_server(next_port, || panic!("port indisponible"));
        assert!(result.is_err());
        assert!(state.server_running.load(Ordering::Relaxed));
        assert_eq!(health(port).await.unwrap().status(), 200);

        drop(occupied);
        let result = state.try_start_http_server(next_port, || Err(AppError::internal("écriture")));
        assert!(result.is_err());
        assert_eq!(health(port).await.unwrap().status(), 200);
        state.try_start_http_server(next_port, || Ok(())).unwrap();
        assert_eq!(health(next_port).await.unwrap().status(), 200);
        assert!(state.server_running.load(Ordering::Relaxed));
        state.stop_http_server();
        assert!(!state.server_running.load(Ordering::Relaxed));
    }
}
