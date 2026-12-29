// Prevents an additional console window on Windows in release builds.
// Note: `--mcp-stdio` reads/writes the inherited stdin/stdout pipes. Those
// standard handles stay valid for a GUI-subsystem process when spawned by an
// MCP host over pipes, so the `windows` subsystem is kept in release mode.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use skeel_lib::mcp::{self, McpServerState};
use skeel_lib::models::AppResult;
use skeel_lib::store::SkillStore;
use std::process::ExitCode;

fn run_stdio() -> AppResult<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    let store = SkillStore::new(SkillStore::default_root()?)?;
    runtime.block_on(mcp::run_stdio_server(McpServerState::new(store)))
}

fn main() -> ExitCode {
    if std::env::args().any(|arg| arg == "--mcp-stdio" || arg == "mcp") {
        if let Err(error) = run_stdio() {
            eprintln!("Serveur MCP stdio : {error}");
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }

    let app = velopack::VelopackApp::build().set_auto_apply_on_startup(false);
    #[cfg(windows)]
    let app = app.on_before_uninstall_fast_callback(|_| skeel_lib::links::unregister_owned());
    let mut app = app;
    app.run();
    skeel_lib::run();
    ExitCode::SUCCESS
}
