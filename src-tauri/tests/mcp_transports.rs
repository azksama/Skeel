//! Vérifie le contrat entre le vrai exécutable Stdio et le serveur HTTP intégré.

use std::{path::Path, process::Stdio, time::Duration};

use serde_json::{json, Value};
use skeel_lib::mcp::{run_http_server_with_listener, McpServerState};
use skeel_lib::metrics::MetricsStore;
use skeel_lib::store::SkillStore;
use tempfile::tempdir;
use tokio::{io::AsyncWriteExt, process::Command, sync::oneshot, time::timeout};

fn skeel(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_skeel"));
    command
        .current_dir(home)
        .env("SKEEL_HOME", home)
        .env("SKILLMODE_HOME", home.join("unused"))
        .env_remove("VELOPACK_DEBUG")
        .kill_on_drop(true);
    for var in [
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "HOME",
        "TEMP",
        "TMP",
    ] {
        command.env(var, home);
    }
    command
}

async fn stdio(mut command: Command, request: &Value) {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin
        .write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    drop(stdin);
    let output = timeout(Duration::from_secs(10), child.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(reply["result"]["content"][0]["text"], "[]");
}

#[tokio::test]
async fn stdio_alias_and_http_share_counters_and_respect_home_precedence() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let store = SkillStore::new(home.join("skills")).unwrap();
    let example = store.skill_dir("alpha").unwrap();
    std::fs::create_dir(&example).unwrap();
    std::fs::write(example.join("SKILL.md"), "x".repeat(400)).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (shutdown, rx) = oneshot::channel();
    let server = tokio::spawn(run_http_server_with_listener(
        McpServerState::new(store.clone()),
        listener,
        rx,
    ));
    let request = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "search", "arguments": {"query": "absent"}}
    });

    let mut primary = skeel(home);
    primary.args(["--veloapp-install", "0.1.0", "--mcp-stdio"]);
    let mut alias = skeel(home);
    alias
        .arg("mcp")
        .env_remove("SKEEL_HOME")
        .env("SKILLMODE_HOME", home);
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let http = client.post(format!("{base}/mcp")).json(&request).send();
    let ((), (), reply) = tokio::join!(stdio(primary, &request), stdio(alias, &request), http);
    assert_eq!(
        reply.unwrap().json::<Value>().await.unwrap()["result"]["content"][0]["text"],
        "[]"
    );
    assert!(!home.join("unused").exists());
    let metrics = MetricsStore::for_store(&store).load(&store);
    assert_eq!((metrics.total_calls, metrics.search_calls), (3, 3));
    assert_eq!(
        (
            metrics.consumed_tokens,
            metrics.baseline_tokens,
            metrics.saved_tokens
        ),
        (3, 300, 297)
    );
    let health: Value = client
        .get(format!("{base}/health"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["server"], "skeel");
    assert_eq!(health["toolCallsCount"], 3);
    shutdown.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[cfg(windows)]
#[tokio::test]
async fn velopack_hooks_exit_before_initializing_tauri_or_the_store() {
    let dir = tempdir().unwrap();
    for hook in ["install", "updated", "obsolete", "uninstall"] {
        let mut command = skeel(dir.path());
        command.arg(format!("--veloapp-{hook}")).arg("0.1.0");
        let output = timeout(Duration::from_secs(10), command.output())
            .await
            .unwrap()
            .unwrap();
        assert!(output.status.success());
        assert!(output.stdout.is_empty());
    }
    assert!(!dir.path().join("skills").exists());
    assert!(!dir.path().join("metrics.json").exists());
}
