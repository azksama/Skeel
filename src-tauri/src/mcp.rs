//! Serveur MCP (HTTP via axum + transport stdio) exposant les outils Code Mode.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Map, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::installer;
use crate::metrics::{compute_store_full_load_tokens, estimate_tokens, CallContext, MetricsStore};
use crate::models::{AppError, AppResult, ExecuteRequest, InstallRequest};
use crate::sandbox;
use crate::store::SkillStore;

const SERVER_NAME: &str = "skeel";
const PROTOCOL_DEFAULT: &str = "2024-11-05";
const LOCAL_ORIGINS: &[&str] = &[
    "http://localhost",
    "https://localhost",
    "http://127.0.0.1",
    "https://127.0.0.1",
    "http://[::1]",
    "tauri://localhost",
    "http://tauri.localhost",
    "https://tauri.localhost",
];
const INSTRUCTIONS: &str =
    "Known slug: read directly. Otherwise search. An exact match returns SKILL.md, no second read. Batch with execute. Use install/uninstall only on request.";

#[derive(Debug, Clone)]
pub struct McpServerState {
    pub store: SkillStore,
    pub tool_calls_count: Arc<AtomicU64>,
    metrics: Arc<MetricsStore>,
}

impl McpServerState {
    pub fn new(store: SkillStore) -> Self {
        Self::with_counter(store, Arc::new(AtomicU64::new(0)))
    }

    pub fn with_counter(store: SkillStore, tool_calls_count: Arc<AtomicU64>) -> Self {
        Self {
            metrics: Arc::new(MetricsStore::for_store(&store)),
            store,
            tool_calls_count,
        }
    }

    pub fn tool_calls(&self) -> u64 {
        self.tool_calls_count.load(Ordering::Relaxed)
    }
}

fn rpc_result(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
}

fn rpc_error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into(),
        },
    })
}

fn initialize_result(params: &Value) -> Value {
    let requested = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or("");
    let protocol = match requested {
        "2025-03-26" | "2024-11-05" => requested,
        _ => PROTOCOL_DEFAULT,
    };
    json!({
        "protocolVersion": protocol,
        "capabilities": {
            "tools": { "listChanged": false },
        },
        "serverInfo": {
            "name": SERVER_NAME,
            "version": env!("CARGO_PKG_VERSION"),
        },
        "instructions": INSTRUCTIONS,
    })
}

fn tools_catalog() -> Vec<Value> {
    let text = json!({"type":"string"});
    let positive = json!({"type":"integer","minimum":1});
    vec![
        json!({"name":"search","description":"Unique exact slug or name returns SKILL.md. Otherwise top 5, blank lists all. Set limit for list only, detail for files.",
        "inputSchema":{"type":"object","properties":{
            "query":{"type":"string","default":""},"limit":positive,"tag":text,"detail":{"type":"boolean"}
        }}}),
        json!({"name":"read","description":"Read by slug, optional character offset and length. Missing slug suggests alternatives.",
            "inputSchema":{"type":"object","properties":{"skill":text,"path":{"type":"string","default":"SKILL.md"},
            "offset":{"type":"integer","minimum":0},"length":positive},"required":["skill"]}}),
        json!({"name":"execute","description":"JS, returns last expression. skills.list/search/read/listFiles/runScript; SKILL is the slug. Scripts run locally.",
            "inputSchema":{"type":"object","properties":{"code":text,"skill":text,"timeout_ms":positive,"timeoutMs":positive},"required":["code"]}}),
        json!({"name":"install","description":"Install from Markdown, ZIP, folder or URL.",
            "inputSchema":{"type":"object","properties":{"source":text,"name":text,"overwrite":{"type":"boolean","default":false}},"required":["source"]}}),
        json!({"name":"uninstall","description":"Delete a shared skill by slug.",
            "inputSchema":{"type":"object","properties":{"skill":text},"required":["skill"]}}),
    ]
}

fn tool_text_result(text: impl Into<String>, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": text.into() }],
        "isError": is_error,
    })
}

fn tool_json_result<T: serde::Serialize>(value: &T, is_error: bool) -> Value {
    match serde_json::to_string(value) {
        Ok(text) => tool_text_result(text, is_error),
        Err(err) => tool_text_result(format!("Serialization error: {err}"), true),
    }
}

fn required_string(args: &Value, key: &str) -> AppResult<String> {
    match args.get(key).and_then(Value::as_str).map(str::trim) {
        Some(value) if !value.is_empty() => Ok(value.to_string()),
        _ => Err(AppError::invalid(format!(
            "Missing required argument: {key}"
        ))),
    }
}

fn required_code(args: &Value, key: &str) -> AppResult<String> {
    match args.get(key).and_then(Value::as_str) {
        Some(value) if !value.trim().is_empty() => Ok(value.to_string()),
        _ => Err(AppError::invalid(format!(
            "Missing required argument: {key}"
        ))),
    }
}

fn optional_string(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn optional_u64(args: &Value, key: &str) -> Option<u64> {
    let value = args.get(key)?;
    if let Some(number) = value.as_u64() {
        Some(number)
    } else if let Some(number) = value.as_i64() {
        if number >= 0 {
            Some(number as u64)
        } else {
            None
        }
    } else if let Some(number) = value.as_f64() {
        if number.is_finite() && number >= 0.0 {
            Some(number as u64)
        } else {
            None
        }
    } else if let Some(text) = value.as_str() {
        text.trim().parse::<u64>().ok()
    } else {
        None
    }
}

pub(crate) fn compact_index(
    hits: &[crate::models::SkillSearchResult],
) -> serde_json::Result<String> {
    let rows = hits
        .iter()
        .map(|hit| {
            let mut row = json!({"slug":hit.slug});
            if !hit.description.is_empty() {
                let desc = hit
                    .description
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                let mut short = desc.chars().take(144).collect::<String>();
                if short.len() < desc.len() {
                    short.push('…');
                }
                row["description"] = short.into();
            } else if hit.name != hit.slug {
                row["name"] = json!(hit.name);
            }
            if !hit.tags.is_empty() {
                row["tags"] = json!(hit.tags);
            }
            row
        })
        .collect::<Vec<_>>();
    serde_json::to_string(&rows)
}

fn tool_search(state: &McpServerState, args: &Value, context: &mut CallContext) -> Value {
    let query = args.get("query").and_then(Value::as_str).unwrap_or("");
    let detail = args.get("detail").and_then(Value::as_bool).unwrap_or(false);
    let tag = optional_string(args, "tag");
    let limit = optional_u64(args, "limit").map(|v| v as usize);
    let resolve = !query.trim().is_empty() && !detail && tag.is_none() && limit.is_none();
    match state.store.search(query, limit, tag.as_deref()) {
        Ok(mut results) => {
            if resolve {
                // Check *every* matching slug and title before applying top-k. A
                // high score, a tag or even one partial hit never means identity.
                let key = query.trim().to_lowercase();
                let exact = |hit: &crate::models::SkillSearchResult| {
                    hit.slug == key || hit.name.trim().to_lowercase() == key
                };
                let mut matches = results.iter().filter(|hit| exact(hit));
                if let Some(hit) = matches.next() {
                    if matches.next().is_none() {
                        return match state.store.read_file(&hit.slug, None) {
                            Ok(doc) => {
                                *context =
                                    CallContext::Search([hit.slug.clone()].into_iter().collect());
                                tool_text_result(doc.content, false)
                            }
                            Err(err) => tool_text_result(err.to_string(), true),
                        };
                    }
                    // If several names clash, put actual choices before unrelated keyword hits.
                    results.retain(exact);
                }
                results.truncate(5);
            }
            *context = CallContext::Search(results.iter().map(|hit| hit.slug.clone()).collect());
            if detail {
                return tool_json_result(&results, false);
            }
            match compact_index(&results) {
                Ok(raw) => tool_text_result(raw, false),
                Err(err) => tool_text_result(err.to_string(), true),
            }
        }
        Err(err) => tool_text_result(err.to_string(), true),
    }
}

// Bounded spelling distance is only used for suggestions, never for resolution.
fn similar_label(query: &str, label: &str) -> usize {
    let n = query.chars().count();
    let m = label.chars().count();
    if !(3..=96).contains(&n) || m > 160 {
        return 0;
    }
    if query == label {
        return 100;
    }
    let parts: Vec<_> = query.split('-').filter(|s| s.len() >= 3).collect();
    let shared = parts
        .iter()
        .filter(|p| label.split('-').any(|w| w == **p))
        .count();
    let words = if parts.is_empty() {
        0
    } else {
        shared * 60 / parts.len()
    };
    let max_edits = match n {
        0..=6 => 1,
        7..=14 => 2,
        _ => 3,
    };
    if m.abs_diff(n) > max_edits {
        return words;
    }
    let mut distance: Vec<usize> = (0..=m).collect();
    for (i, a) in query.chars().enumerate() {
        let mut diagonal = distance[0];
        distance[0] = i + 1;
        for (j, b) in label.chars().enumerate() {
            let next = (diagonal + usize::from(a != b)).min(1 + distance[j].min(distance[j + 1]));
            diagonal = std::mem::replace(&mut distance[j + 1], next);
        }
    }
    if distance[m] <= max_edits {
        90 - distance[m]
    } else {
        words
    }
}

fn missing_skill(state: &McpServerState, skill: &str) -> Value {
    let normalize = |s: &str| s.trim().to_lowercase().replace([' ', '_'], "-");
    let key = normalize(skill);
    // Use the ordinary search index. Do not send a guessed file to the caller.
    let mut suggestions = Vec::new();
    if let Ok(index) = state.store.search("", None, None) {
        for hit in index {
            let mut score = similar_label(&key, &normalize(&hit.slug))
                .max(similar_label(&key, &normalize(&hit.name)));
            if hit.tags.iter().any(|tag| normalize(tag) == key) {
                score = score.max(30);
            }
            if score >= 30 {
                suggestions.push((std::cmp::Reverse(score), hit.slug));
            }
        }
        suggestions.sort();
    }
    let slugs: Vec<_> = suggestions
        .into_iter()
        .take(3)
        .map(|(_, slug)| slug)
        .collect();
    tool_json_result(
        &json!({"error":"Skill unavailable", "requested":skill, "suggestions":slugs}),
        true,
    )
}

fn tool_read(state: &McpServerState, args: &Value) -> Value {
    let result = (|| -> AppResult<Value> {
        let skill = required_string(args, "skill")?;
        let path = optional_string(args, "path");
        let read = match state.store.read_file(&skill, path.as_deref()) {
            Ok(doc) => doc,
            Err(AppError::SkillNotFound(_)) => return Ok(missing_skill(state, &skill)),
            Err(AppError::InvalidArgument(_))
                if skill.len() <= 96
                    && skill
                        .chars()
                        .all(|c| c.is_alphanumeric() || " _-".contains(c))
                    && state.store.skill_dir(&skill).is_err() =>
            {
                return Ok(missing_skill(state, &skill))
            }
            Err(e) => return Err(e),
        };
        let offset = optional_u64(args, "offset").unwrap_or(0) as usize;
        let length = optional_u64(args, "length").unwrap_or(u64::MAX) as usize;
        let text = if offset == 0 && length == usize::MAX {
            read.content
        } else {
            read.content.chars().skip(offset).take(length).collect()
        };
        Ok(tool_text_result(text, false))
    })();
    match result {
        Ok(value) => value,
        Err(err) => tool_text_result(err.to_string(), true),
    }
}

async fn tool_execute(state: &McpServerState, args: &Value) -> Value {
    let code = match required_code(args, "code") {
        Ok(code) => code,
        Err(err) => return tool_text_result(err.to_string(), true),
    };
    let skill = optional_string(args, "skill");
    let timeout_ms = optional_u64(args, "timeout_ms").or_else(|| optional_u64(args, "timeoutMs"));
    let req = ExecuteRequest {
        code,
        skill,
        timeout_ms,
    };
    let store = state.store.clone();
    match tokio::task::spawn_blocking(move || sandbox::execute_code(&store, req)).await {
        Ok(result) => tool_json_result(&result, !result.ok),
        Err(err) => tool_text_result(format!("Execution task failed: {err}"), true),
    }
}

fn build_install_request(args: &Value) -> AppResult<InstallRequest> {
    let source = required_string(args, "source")?;
    let name = optional_string(args, "name");
    let overwrite = args
        .get("overwrite")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(InstallRequest {
        source,
        name,
        overwrite,
    })
}

async fn tool_install(state: &McpServerState, args: &Value) -> Value {
    let req = match build_install_request(args) {
        Ok(req) => req,
        Err(err) => return tool_text_result(err.to_string(), true),
    };
    match installer::install_with_access(&state.store, req, false).await {
        Ok(result) => tool_json_result(&result, false),
        Err(err) => tool_text_result(err.to_string(), true),
    }
}

fn tool_uninstall(state: &McpServerState, args: &Value) -> Value {
    let result = (|| -> AppResult<Value> {
        let skill = required_string(args, "skill")?;
        let removed = state.store.uninstall(&skill)?;
        Ok(tool_json_result(&removed, false))
    })();
    match result {
        Ok(value) => value,
        Err(err) => tool_text_result(err.to_string(), true),
    }
}

async fn call_tool(state: &McpServerState, params: &Value) -> Result<Value, (i64, String)> {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let empty = Value::Object(Map::new());
    let args = match params.get("arguments") {
        Some(value) if value.is_object() => value,
        _ => &empty,
    };

    let mut context = CallContext::Independent;
    let response = match name {
        "search" => tool_search(state, args, &mut context),
        "read" => {
            if let Some(slug) = optional_string(args, "skill") {
                context = CallContext::Read(slug);
            }
            tool_read(state, args)
        }
        "execute" => tool_execute(state, args).await,
        "install" => tool_install(state, args).await,
        "uninstall" => tool_uninstall(state, args),
        other => return Err((-32602, format!("Unknown tool: {other}"))),
    };

    if response["isError"] == true {
        context = CallContext::Failed;
    }
    let metrics = state.metrics.clone();
    state.tool_calls_count.fetch_add(1, Ordering::Relaxed);
    // Compter le texte exact présenté au modèle, erreurs d'outil comprises.
    let consumed = estimate_tokens(response["content"][0]["text"].as_str().unwrap_or_default());
    // MCP does not require the caller to identify its model. Only use an
    // explicit per-request hint or a model configured for this server process.
    let model = ["skeel.azks.fr/model", "model", "modelId"]
        .into_iter()
        .find_map(|key| optional_string(&params["_meta"], key))
        .or_else(|| std::env::var("SKEEL_MODEL").ok());
    let store = state.store.clone();
    let name = name.to_owned();
    let recorded = tokio::task::spawn_blocking(move || {
        let full_load = compute_store_full_load_tokens(&store);
        metrics.record_response(&name, consumed, full_load, model.as_deref(), context)
    })
    .await;
    // Une erreur de comptage ne doit pas faire rejouer une installation réussie.
    match recorded {
        Ok(Ok(_)) => {}
        Ok(Err(err)) => eprintln!("Métriques MCP : {err}"),
        Err(err) => eprintln!("Tâche de comptage MCP : {err}"),
    }
    Ok(response)
}

/// Handles a single JSON-RPC 2.0 request object (returns `None` for notifications).
pub async fn handle_jsonrpc_message(state: &McpServerState, message: Value) -> Option<Value> {
    let Some(object) = message.as_object() else {
        return Some(rpc_error(Value::Null, -32600, "Invalid Request"));
    };

    let id = object.get("id").cloned()?;

    let Some(method) = object.get("method").and_then(Value::as_str) else {
        return Some(rpc_error(id, -32600, "Invalid Request: missing method"));
    };

    if method == "notifications/initialized" || method.starts_with("notifications/") {
        return None;
    }

    let params = object.get("params").cloned().unwrap_or(Value::Null);
    let outcome = match method {
        "initialize" => Ok(initialize_result(&params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools_catalog() })),
        "tools/call" => call_tool(state, &params).await,
        other => Err((-32601, format!("Method not found: {other}"))),
    };

    Some(match outcome {
        Ok(result) => rpc_result(id, result),
        Err((code, message)) => rpc_error(id, code, message),
    })
}

async fn handle_jsonrpc_payload(state: &McpServerState, payload: Value) -> Option<Value> {
    match payload {
        Value::Array(items) => {
            if items.is_empty() {
                return Some(rpc_error(
                    Value::Null,
                    -32600,
                    "Invalid Request: empty batch",
                ));
            }
            let mut responses = Vec::new();
            for item in items {
                if let Some(response) = handle_jsonrpc_message(state, item).await {
                    responses.push(response);
                }
            }
            if responses.is_empty() {
                None
            } else {
                Some(Value::Array(responses))
            }
        }
        other => handle_jsonrpc_message(state, other).await,
    }
}

/// Runs the newline-delimited JSON-RPC 2.0 MCP server over stdin/stdout (exits cleanly on EOF).
pub async fn run_stdio_server(state: McpServerState) -> AppResult<()> {
    let mut reader = BufReader::new(tokio::io::stdin());
    let mut stdout = tokio::io::stdout();
    let mut line = String::new();

    loop {
        line.clear();
        let bytes_read = reader.read_line(&mut line).await?;
        if bytes_read == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let response = match serde_json::from_str::<Value>(trimmed) {
            Ok(value) => handle_jsonrpc_payload(&state, value).await,
            Err(err) => Some(rpc_error(
                Value::Null,
                -32700,
                format!("Parse error: {err}"),
            )),
        };

        if let Some(response) = response {
            let serialized = serde_json::to_string(&response)?;
            stdout.write_all(serialized.as_bytes()).await?;
            stdout.write_all(b"\n").await?;
            stdout.flush().await?;
        }
    }

    Ok(())
}

async fn http_health(State(state): State<McpServerState>) -> Json<Value> {
    let skills_count = state
        .store
        .skill_markdowns()
        .map(|skills| skills.len())
        .unwrap_or(0);
    Json(json!({
        "ok": true,
        "server": SERVER_NAME,
        "version": env!("CARGO_PKG_VERSION"),
        "skillsCount": skills_count,
        "toolCallsCount": state.tool_calls().max(MetricsStore::for_store(&state.store).load(&state.store).total_calls),
    }))
}

fn local_origin(origin: &HeaderValue) -> bool {
    let Ok(value) = origin.to_str() else {
        return false;
    };
    LOCAL_ORIGINS.iter().any(|&base| {
        let Some(suffix) = value.strip_prefix(base) else {
            return false;
        };
        suffix.is_empty()
            || suffix.strip_prefix(':').is_some_and(|port| {
                port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok()
            })
    })
}

async fn check_origin(request: Request, next: Next) -> Response {
    // CORS seul n'empêche pas l'exécution d'une requête simple. Vérifier avant le dispatch.
    let mut origins = request.headers().get_all(header::ORIGIN).iter();
    if let Some(origin) = origins.next() {
        if !local_origin(origin) || origins.next().is_some() {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({ "error": "Forbidden origin" })),
            )
                .into_response();
        }
    }
    next.run(request).await
}

async fn http_mcp_post(State(state): State<McpServerState>, body: Bytes) -> Response {
    let payload: Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(err) => {
            return Json(rpc_error(
                Value::Null,
                -32700,
                format!("Parse error: {err}"),
            ))
            .into_response();
        }
    };

    match handle_jsonrpc_payload(&state, payload).await {
        None => StatusCode::ACCEPTED.into_response(),
        Some(response) => Json(response).into_response(),
    }
}

/// Without SSE, Axum's POST-only route answers GET /mcp with 405 and Allow: POST.
pub fn build_http_router(state: McpServerState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origin, _| local_origin(origin)))
        .allow_methods([Method::GET, Method::POST])
        .allow_headers([header::CONTENT_TYPE, header::ACCEPT]);
    Router::new()
        .route("/health", get(http_health))
        .route("/mcp", post(http_mcp_post))
        .layer(cors)
        .layer(middleware::from_fn(check_origin))
        .with_state(state)
}

/// Binds `127.0.0.1:<port>` and serves the HTTP MCP server until `shutdown` fires.
pub async fn run_http_server(
    state: McpServerState,
    port: u16,
    shutdown: tokio::sync::oneshot::Receiver<()>,
) -> AppResult<()> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    run_http_server_with_listener(state, listener, shutdown).await
}

pub async fn run_http_server_with_listener(
    state: McpServerState,
    listener: tokio::net::TcpListener,
    shutdown: tokio::sync::oneshot::Receiver<()>,
) -> AppResult<()> {
    let router = build_http_router(state);

    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            let _ = shutdown.await;
        })
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn make_state() -> (tempfile::TempDir, McpServerState) {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();
        (tmp, McpServerState::new(store))
    }

    fn request(id: u64, method: &str, params: Value) -> Value {
        json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        })
    }

    async fn tool_call(state: &McpServerState, id: u64, name: &str, arguments: Value) -> Value {
        let response = handle_jsonrpc_message(
            state,
            request(
                id,
                "tools/call",
                json!({ "name": name, "arguments": arguments }),
            ),
        )
        .await
        .expect("tools/call must produce a response");
        assert!(
            response.get("error").is_none(),
            "unexpected JSON-RPC error: {response}"
        );
        response["result"].clone()
    }

    fn parse_tool_json(result: &Value) -> Value {
        serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    #[tokio::test]
    async fn compact_search_retains_full_detail_and_read_pages_unicode() {
        let (_tmp, state) = make_state();
        let description = "café 編輯器 🔎 ".repeat(24);
        for n in 0..7 {
            let dir = state.store.skill_dir(&format!("alpha-{n}")).unwrap();
            std::fs::create_dir(&dir).unwrap();
            std::fs::write(
                dir.join("SKILL.md"),
                format!("---\nname: alpha-{n}\ndescription: {description}\n---\nHello"),
            )
            .unwrap();
            std::fs::write(dir.join("note.txt"), "aé日🔎xyz").unwrap();
        }
        let compact =
            parse_tool_json(&tool_call(&state, 1, "search", json!({"query":"alpha"})).await);
        assert_eq!(compact.as_array().unwrap().len(), 5);
        assert!(compact[0].get("files").is_none());
        assert!(compact[0]["description"].as_str().unwrap().chars().count() <= 145);
        let full = parse_tool_json(
            &tool_call(&state, 2, "search", json!({"query":"alpha","detail":true})).await,
        );
        assert_eq!(full.as_array().unwrap().len(), 7);
        assert!(full[0]["files"].is_array());
        assert_eq!(full[0]["description"], description.trim());
        let index = parse_tool_json(&tool_call(&state, 3, "search", json!({"query":""})).await);
        assert_eq!(index.as_array().unwrap().len(), 7);
        let read = tool_call(
            &state,
            4,
            "read",
            json!({"skill":"alpha-0","path":"note.txt","offset":1,"length":3}),
        )
        .await;
        assert_eq!(read["content"][0]["text"], "é日🔎");
    }

    #[tokio::test]
    async fn exact_search_requires_one_identity_before_truncation_and_preserves_filters() {
        let (_tmp, state) = make_state();
        let add = |slug: &str, name: &str| {
            let dir = state.store.skill_dir(slug).unwrap();
            std::fs::create_dir_all(&dir).unwrap();
            let text = format!("---\nname: {name}\n---\n# Internal instruction {slug}");
            std::fs::write(dir.join("SKILL.md"), &text).unwrap();
            text
        };
        let expected = add("design-kit", "Design Toolkit");
        add("design-kit-web", "Web Components");
        for query in ["design-kit", " DESIGN-KIT ", "Design Toolkit"] {
            let doc = tool_call(&state, 1, "search", json!({"query":query})).await;
            assert_eq!(doc["content"][0]["text"], expected);
        }
        for args in [
            json!({"query":"design-kit","limit":1}),
            json!({"query":"design-kit","detail":true}),
            json!({"query":"design-kit","tag":"none"}),
            json!({"query":"components"}),
            json!({"query":"design"}),
        ] {
            let hits = parse_tool_json(&tool_call(&state, 2, "search", args).await);
            assert!(hits.is_array());
        }
        for i in 0..7 {
            add(&format!("other-{i}"), "Design Toolkit");
        }
        add("duplicate", "design-kit");
        for (q, n) in [("design-kit", 2), ("Design Toolkit", 5)] {
            let hits = parse_tool_json(&tool_call(&state, 3, "search", json!({"query":q})).await);
            assert_eq!(hits.as_array().unwrap().len(), n);
            assert!(!hits.to_string().contains("Internal instruction"));
        }
        let doc = tool_call(&state, 4, "read", json!({"skill":"design-kit"})).await;
        assert_eq!(doc["content"][0]["text"], expected);
    }

    #[tokio::test]
    async fn missing_slug_suggests_only_and_missing_reference_never_substitutes() {
        let (_tmp, state) = make_state();
        for slug in [
            "pdf-export",
            "pdf-import",
            "pdf-tools",
            "pdf-pages",
            "kotlin",
        ] {
            let dir = state.store.skill_dir(slug).unwrap();
            std::fs::create_dir(&dir).unwrap();
            std::fs::write(
                dir.join("SKILL.md"),
                "---\nname: Sample\n---\n# Private instructions",
            )
            .unwrap();
        }
        for (name, first) in [("pdf-exprot", "pdf-export"), ("PDF Import", "pdf-import")] {
            let reply = tool_call(&state, 1, "read", json!({"skill":name})).await;
            assert_eq!(reply["isError"], true);
            let info = parse_tool_json(&reply);
            assert_eq!(info["requested"], name);
            assert_eq!(info["suggestions"][0], first);
            assert!(info["suggestions"].as_array().unwrap().len() <= 3);
            assert!(!info.to_string().contains("Private instructions"));
        }
        let empty = tool_call(&state, 2, "read", json!({"skill":"unrelated"})).await;
        assert_eq!(parse_tool_json(&empty)["suggestions"], json!([]));
        for args in [
            json!({"skill":"pdf-export","path":"references/absent.md"}),
            json!({"skill":"../pdf-export"}),
        ] {
            let error = tool_call(&state, 3, "read", args).await;
            assert_eq!(error["isError"], true);
            assert!(!error.to_string().contains("suggestions"));
        }
        assert_eq!(state.metrics.load(&state.store).saved_tokens, 0);
    }

    #[tokio::test]
    async fn search_and_multiple_reads_share_one_full_load() {
        let (_tmp, state) = make_state();
        for slug in ["first", "second"] {
            let path = state.store.skill_dir(slug).unwrap();
            std::fs::create_dir(&path).unwrap();
            std::fs::write(path.join("SKILL.md"), "x".repeat(4000)).unwrap();
        }
        let metrics = MetricsStore::for_store(&state.store);
        let search = tool_call(&state, 1, "search", json!({})).await;
        let lookup = estimate_tokens(search["content"][0]["text"].as_str().unwrap());
        assert!(lookup < 1000);
        let _ = tool_call(&state, 2, "read", json!({"skill":"first","length":400})).await;
        let _ = tool_call(&state, 3, "read", json!({"skill":"first","offset":400})).await;
        let m = metrics.load(&state.store);
        assert_eq!(m.total_calls, 3);
        assert_eq!(m.baseline_tokens, 2000);
        assert_eq!(m.consumed_tokens, lookup + 1000);
        assert_eq!(m.saved_tokens, 1000 - lookup);
        let _ = tool_call(&state, 4, "read", json!({"skill":"second"})).await;
        let m = metrics.load(&state.store);
        assert_eq!(m.saved_tokens, 0);
        assert_eq!(m.baseline_tokens, m.consumed_tokens);
        let _ = tool_call(&state, 5, "search", json!({})).await;
        metrics.reset(&state.store).unwrap();
        let _ = tool_call(&state, 6, "read", json!({"skill":"first"})).await;
        assert_eq!(metrics.load(&state.store).saved_tokens, 1000);
    }

    #[tokio::test]
    async fn metrics_floor_large_outputs_and_never_credit_install_or_uninstall() {
        let (tmp, state) = make_state();
        let other = state.store.skill_dir("other").unwrap();
        std::fs::create_dir(&other).unwrap();
        std::fs::write(other.join("SKILL.md"), "x".repeat(4000)).unwrap();
        std::fs::write(other.join("long.txt"), "é".repeat(4800)).unwrap();
        let md = tmp.path().join("demo.md");
        std::fs::write(&md, "# Demo").unwrap();
        let metrics = MetricsStore::for_store(&state.store);
        let mut consumed = 0;
        for (tool, args) in [
            ("install", json!({"source":md, "name":"demo"})),
            ("uninstall", json!({"skill":"demo"})),
            ("read", json!({"skill":"other","path":"long.txt"})),
            (
                "execute",
                json!({"code":"console.log('test'); 'x'.repeat(5000)"}),
            ),
        ] {
            let response = tool_call(&state, 1, tool, args).await;
            assert_eq!(response["isError"], false, "{response}");
            consumed += estimate_tokens(response["content"][0]["text"].as_str().unwrap());
            let m = metrics.load(&state.store);
            assert_eq!(m.consumed_tokens, consumed);
            assert_eq!(m.baseline_tokens, consumed);
            assert_eq!(m.saved_tokens, 0);
        }
        let response = tool_call(&state, 2, "search", json!({"query":"absent"})).await;
        assert_eq!(response["content"][0]["text"], "[]");
        let m = metrics.load(&state.store);
        assert_eq!(m.saved_tokens, 999);
        assert_eq!(m.consumed_tokens, consumed + 1);
    }

    #[tokio::test]
    async fn initialize_handshake_and_notifications() {
        let (_tmp, state) = make_state();

        let response = handle_jsonrpc_message(
            &state,
            request(
                1,
                "initialize",
                json!({
                    "protocolVersion": "2025-03-26",
                    "capabilities": {},
                    "clientInfo": { "name": "test-client", "version": "1.0.0" }
                }),
            ),
        )
        .await
        .expect("initialize response");
        assert_eq!(response["jsonrpc"], "2.0");
        assert_eq!(response["id"], 1);
        assert_eq!(response["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(
            response["result"]["capabilities"]["tools"]["listChanged"],
            false
        );
        assert_eq!(response["result"]["serverInfo"]["name"], "skeel");
        assert_eq!(
            response["result"]["serverInfo"]["version"],
            env!("CARGO_PKG_VERSION")
        );
        let instructions = response["result"]["instructions"].as_str().unwrap();
        assert!(instructions.contains("search"));
        assert!(instructions.contains("read"));
        assert!(instructions.contains("execute"));
        assert!(instructions.contains("install"));
        assert!(instructions.contains("uninstall"));

        let response = handle_jsonrpc_message(
            &state,
            request(2, "initialize", json!({ "protocolVersion": "2024-11-05" })),
        )
        .await
        .unwrap();
        assert_eq!(response["result"]["protocolVersion"], "2024-11-05");

        let response = handle_jsonrpc_message(
            &state,
            request(3, "initialize", json!({ "protocolVersion": "1999-01-01" })),
        )
        .await
        .unwrap();
        assert_eq!(response["result"]["protocolVersion"], "2024-11-05");

        let response = handle_jsonrpc_message(&state, request(4, "initialize", json!({})))
            .await
            .unwrap();
        assert_eq!(response["result"]["protocolVersion"], "2024-11-05");

        let notification = json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized",
        });
        assert!(handle_jsonrpc_message(&state, notification).await.is_none());

        let no_id = json!({
            "jsonrpc": "2.0",
            "method": "tools/list",
        });
        assert!(handle_jsonrpc_message(&state, no_id).await.is_none());

        let ping = handle_jsonrpc_message(&state, request(5, "ping", json!({})))
            .await
            .unwrap();
        assert_eq!(ping["result"], json!({}));
        assert_eq!(state.tool_calls(), 0);
    }

    #[tokio::test]
    async fn tools_list_returns_exact_five_tools() {
        let (_tmp, state) = make_state();

        let response = handle_jsonrpc_message(&state, request(1, "tools/list", json!({})))
            .await
            .unwrap();
        let tools = response["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 5);
        let names: Vec<&str> = tools
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            vec!["search", "read", "execute", "install", "uninstall"]
        );

        for tool in tools {
            assert!(!tool["description"].as_str().unwrap().is_empty());
            assert_eq!(tool["inputSchema"]["type"], "object");
            assert!(tool["inputSchema"]["properties"].is_object());
        }

        let find = |name: &str| tools.iter().find(|tool| tool["name"] == name).unwrap();

        let search_props = &find("search")["inputSchema"]["properties"];
        assert_eq!(search_props["query"]["type"], "string");
        assert_eq!(search_props["query"]["default"], "");
        assert_eq!(search_props["limit"]["type"], "integer");
        assert_eq!(search_props["tag"]["type"], "string");
        assert!(find("search")["inputSchema"].get("required").is_none());

        let read_schema = &find("read")["inputSchema"];
        assert_eq!(read_schema["required"], json!(["skill"]));
        assert_eq!(read_schema["properties"]["skill"]["type"], "string");
        assert_eq!(read_schema["properties"]["path"]["type"], "string");
        assert_eq!(read_schema["properties"]["path"]["default"], "SKILL.md");

        let execute_schema = &find("execute")["inputSchema"];
        assert_eq!(execute_schema["required"], json!(["code"]));
        assert_eq!(execute_schema["properties"]["code"]["type"], "string");
        assert_eq!(execute_schema["properties"]["skill"]["type"], "string");
        assert_eq!(
            execute_schema["properties"]["timeout_ms"]["type"],
            "integer"
        );
        assert_eq!(execute_schema["properties"]["timeoutMs"]["type"], "integer");

        let install_schema = &find("install")["inputSchema"];
        assert_eq!(install_schema["required"], json!(["source"]));
        assert_eq!(install_schema["properties"]["source"]["type"], "string");
        assert_eq!(install_schema["properties"]["name"]["type"], "string");
        assert_eq!(install_schema["properties"]["overwrite"]["type"], "boolean");
        assert_eq!(install_schema["properties"]["overwrite"]["default"], false);

        let uninstall_schema = &find("uninstall")["inputSchema"];
        assert_eq!(uninstall_schema["required"], json!(["skill"]));
        assert_eq!(uninstall_schema["properties"]["skill"]["type"], "string");

        assert_eq!(state.tool_calls(), 0);
    }

    #[tokio::test]
    async fn end_to_end_tool_lifecycle() {
        let (_tmp, state) = make_state();
        let src_dir = tempdir().unwrap();
        let markdown = "---\nname: Demo Greeter\ndescription: Greets people warmly\ntags: [demo, greeting]\n---\n# Demo Greeter\n\nUse this skill to greet people.\n";
        let skill_md = src_dir.path().join("greeter.md");
        std::fs::write(&skill_md, markdown).unwrap();

        let installed = tool_call(
            &state,
            1,
            "install",
            json!({ "source": skill_md.to_string_lossy() }),
        )
        .await;
        assert_eq!(installed["isError"], false, "install failed: {installed}");
        let installed_json = parse_tool_json(&installed);
        assert_eq!(installed_json["slug"], "demo-greeter");
        assert_eq!(installed_json["name"], "Demo Greeter");
        assert_eq!(installed_json["description"], "Greets people warmly");
        assert!(state.store.has_skill("demo-greeter"));

        let found = tool_call(
            &state,
            2,
            "search",
            json!({ "query": "greet", "tag": "demo", "limit": 10 }),
        )
        .await;
        assert_eq!(found["isError"], false);
        let results = parse_tool_json(&found);
        let results = results.as_array().unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0]["slug"], "demo-greeter");

        let read = tool_call(&state, 3, "read", json!({ "skill": "demo-greeter" })).await;
        assert_eq!(read["isError"], false);
        assert_eq!(read["content"][0]["type"], "text");
        assert_eq!(read["content"][0]["text"], markdown);

        let code = r##"
            const md = skills.read("demo-greeter");
            const found = skills.search("greet", 5);
            ({
                mentions: md.indexOf("# Demo Greeter") >= 0,
                foundSlug: found.length > 0 ? found[0].slug : null,
                scoped: SKILL
            })
        "##;
        let executed = tool_call(
            &state,
            4,
            "execute",
            json!({ "code": code, "skill": "demo-greeter" }),
        )
        .await;
        assert_eq!(executed["isError"], false, "execute failed: {executed}");
        let executed_json = parse_tool_json(&executed);
        assert_eq!(executed_json["ok"], true);
        assert_eq!(executed_json["result"]["mentions"], true);
        assert_eq!(executed_json["result"]["foundSlug"], "demo-greeter");
        assert_eq!(executed_json["result"]["scoped"], "demo-greeter");
        assert!(executed_json["durationMs"].is_number());
        assert!(executed_json["logs"].is_array());

        let removed = tool_call(&state, 5, "uninstall", json!({ "skill": "demo-greeter" })).await;
        assert_eq!(removed["isError"], false);
        let removed_json = parse_tool_json(&removed);
        assert_eq!(removed_json["slug"], "demo-greeter");
        assert_eq!(removed_json["removed"], true);
        assert!(!state.store.has_skill("demo-greeter"));
        assert!(state.store.list_skills().unwrap().is_empty());

        assert_eq!(state.tool_calls(), 5);
        assert_eq!(state.tool_calls_count.load(Ordering::Relaxed), 5);

        let cost =
            |response: &Value| estimate_tokens(response["content"][0]["text"].as_str().unwrap());
        let consumed = [&installed, &found, &read, &executed, &removed]
            .into_iter()
            .map(cost)
            .sum::<u64>();
        let baseline = cost(&installed)
            + cost(&removed)
            + (cost(&found) + cost(&read)).max(estimate_tokens(markdown))
            + cost(&executed).max(estimate_tokens(markdown));
        let metrics = MetricsStore::for_store(&state.store).load(&state.store);
        assert_eq!(
            (
                metrics.total_calls,
                metrics.search_calls,
                metrics.read_calls
            ),
            (5, 1, 1)
        );
        assert_eq!(
            (
                metrics.execute_calls,
                metrics.install_calls,
                metrics.uninstall_calls
            ),
            (1, 1, 1)
        );
        assert_eq!(metrics.consumed_tokens, consumed);
        assert_eq!(metrics.baseline_tokens, baseline);
        assert_eq!(metrics.store_full_load_tokens, 0);
    }

    #[tokio::test]
    async fn unknown_method_and_unknown_tool_errors() {
        let (_tmp, state) = make_state();

        let response = handle_jsonrpc_message(&state, request(7, "does/not/exist", json!({})))
            .await
            .unwrap();
        assert_eq!(response["jsonrpc"], "2.0");
        assert_eq!(response["id"], 7);
        assert_eq!(response["error"]["code"], -32601);
        assert!(response["error"]["message"]
            .as_str()
            .unwrap()
            .contains("does/not/exist"));
        assert!(response.get("result").is_none());

        let response = handle_jsonrpc_message(
            &state,
            request(8, "tools/call", json!({ "name": "nope", "arguments": {} })),
        )
        .await
        .unwrap();
        assert_eq!(response["id"], 8);
        assert_eq!(response["error"]["code"], -32602);
        assert!(response["error"]["message"]
            .as_str()
            .unwrap()
            .contains("nope"));
        assert!(response.get("result").is_none());
    }

    #[tokio::test]
    async fn domain_errors_return_tool_error_results() {
        let (_tmp, state) = make_state();

        let missing = tool_call(&state, 1, "read", json!({ "skill": "ghost" })).await;
        assert_eq!(missing["isError"], true);
        let message = missing["content"][0]["text"].as_str().unwrap();
        assert!(!message.is_empty());
        assert!(message.contains("ghost"));

        let missing = tool_call(&state, 2, "uninstall", json!({ "skill": "ghost" })).await;
        assert_eq!(missing["isError"], true);

        let src_dir = tempdir().unwrap();
        let md = src_dir.path().join("evil.md");
        std::fs::write(&md, "---\nname: Evil Skill\ndescription: x\n---\n# Evil\n").unwrap();
        let installed = tool_call(
            &state,
            3,
            "install",
            json!({ "source": md.to_string_lossy() }),
        )
        .await;
        assert_eq!(installed["isError"], false);

        let traversal = tool_call(
            &state,
            4,
            "read",
            json!({ "skill": "evil-skill", "path": "../secret.txt" }),
        )
        .await;
        assert_eq!(traversal["isError"], true);
        let message = traversal["content"][0]["text"].as_str().unwrap();
        assert!(!message.is_empty());

        let not_found = tool_call(
            &state,
            5,
            "read",
            json!({ "skill": "evil-skill", "path": "missing.md" }),
        )
        .await;
        assert_eq!(not_found["isError"], true);

        let missing_arg = tool_call(&state, 6, "uninstall", json!({})).await;
        assert_eq!(missing_arg["isError"], true);
        assert!(missing_arg["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("skill"));

        let missing_code = tool_call(&state, 7, "execute", json!({})).await;
        assert_eq!(missing_code["isError"], true);

        let failed_exec = tool_call(
            &state,
            8,
            "execute",
            json!({ "code": "throw new Error('boom')" }),
        )
        .await;
        assert_eq!(failed_exec["isError"], true);
        let failed_json = parse_tool_json(&failed_exec);
        assert_eq!(failed_json["ok"], false);
        assert!(failed_json["error"].is_string());

        assert_eq!(state.tool_calls(), 8);
        assert_eq!(
            MetricsStore::for_store(&state.store)
                .load(&state.store)
                .total_calls,
            8
        );
    }

    #[tokio::test]
    async fn install_conflict_and_overwrite() {
        let (_tmp, state) = make_state();
        let src_dir = tempdir().unwrap();
        let md = src_dir.path().join("tool.md");
        std::fs::write(
            &md,
            "---\nname: Tool One\ndescription: first\n---\n# Tool One\n",
        )
        .unwrap();

        let first = tool_call(
            &state,
            1,
            "install",
            json!({ "source": md.to_string_lossy() }),
        )
        .await;
        assert_eq!(first["isError"], false);
        assert_eq!(parse_tool_json(&first)["slug"], "tool-one");

        let conflict = tool_call(
            &state,
            2,
            "install",
            json!({ "source": md.to_string_lossy() }),
        )
        .await;
        assert_eq!(conflict["isError"], true);
        assert!(!conflict["content"][0]["text"].as_str().unwrap().is_empty());

        let overwritten = tool_call(
            &state,
            3,
            "install",
            json!({
                "source": md.to_string_lossy(),
                "name": "Tool One",
                "overwrite": true
            }),
        )
        .await;
        assert_eq!(
            overwritten["isError"], false,
            "overwrite failed: {overwritten}"
        );
        let overwritten_json = parse_tool_json(&overwritten);
        assert_eq!(overwritten_json["slug"], "tool-one");
        assert_eq!(overwritten_json["overwritten"], true);
        assert_eq!(state.store.list_skills().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn batch_requests_return_only_non_notification_responses() {
        let (_tmp, state) = make_state();

        let batch = json!([
            { "jsonrpc": "2.0", "id": 1, "method": "ping" },
            { "jsonrpc": "2.0", "method": "notifications/initialized" },
            { "jsonrpc": "2.0", "id": 2, "method": "tools/list" },
            { "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 1 } }
        ]);
        let response = handle_jsonrpc_payload(&state, batch).await.unwrap();
        let responses = response.as_array().unwrap();
        assert_eq!(responses.len(), 2);
        assert_eq!(responses[0]["id"], 1);
        assert_eq!(responses[0]["result"], json!({}));
        assert_eq!(responses[1]["id"], 2);
        assert_eq!(responses[1]["result"]["tools"].as_array().unwrap().len(), 5);

        let notifications = json!([
            { "jsonrpc": "2.0", "method": "notifications/initialized" }
        ]);
        assert!(handle_jsonrpc_payload(&state, notifications)
            .await
            .is_none());

        let empty = handle_jsonrpc_payload(&state, json!([])).await.unwrap();
        assert_eq!(empty["error"]["code"], -32600);
        assert_eq!(empty["id"], Value::Null);

        let invalid = handle_jsonrpc_payload(&state, json!("not-an-object"))
            .await
            .unwrap();
        assert_eq!(invalid["error"]["code"], -32600);
        assert_eq!(invalid["id"], Value::Null);
    }

    #[tokio::test]
    async fn read_explicit_path_and_execute_timeout_variants() {
        let (_tmp, state) = make_state();
        let src_dir = tempdir().unwrap();
        let skill_dir = src_dir.path().join("my-skill");
        std::fs::create_dir_all(skill_dir.join("docs")).unwrap();
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: My Skill\ndescription: docs demo\n---\n# My Skill\n",
        )
        .unwrap();
        std::fs::write(skill_dir.join("docs/guide.md"), "Guide body\n").unwrap();

        let installed = tool_call(
            &state,
            1,
            "install",
            json!({ "source": skill_dir.to_string_lossy() }),
        )
        .await;
        assert_eq!(installed["isError"], false, "install failed: {installed}");
        assert_eq!(parse_tool_json(&installed)["filesCount"], 2);

        let read = tool_call(
            &state,
            2,
            "read",
            json!({ "skill": "my-skill", "path": "docs/guide.md" }),
        )
        .await;
        assert_eq!(read["isError"], false);
        assert_eq!(read["content"][0]["text"], "Guide body\n");

        let read_default = tool_call(&state, 3, "read", json!({ "skill": "my-skill" })).await;
        assert_eq!(read_default["isError"], false);
        assert!(read_default["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("# My Skill"));

        let exec = tool_call(
            &state,
            4,
            "execute",
            json!({ "code": "1 + 1", "timeout_ms": 2000 }),
        )
        .await;
        assert_eq!(exec["isError"], false);
        assert_eq!(parse_tool_json(&exec)["result"], 2);

        let exec = tool_call(
            &state,
            5,
            "execute",
            json!({ "code": "2 + 3", "timeoutMs": 2000 }),
        )
        .await;
        assert_eq!(exec["isError"], false);
        assert_eq!(parse_tool_json(&exec)["result"], 5);

        let exec = tool_call(
            &state,
            6,
            "execute",
            json!({ "code": "while (true) {}", "timeout_ms": 100 }),
        )
        .await;
        assert_eq!(exec["isError"], true);
        assert_eq!(parse_tool_json(&exec)["ok"], false);

        assert_eq!(state.tool_calls(), 6);
    }

    #[tokio::test]
    async fn state_counter_initial_and_with_counter() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();
        let counter = Arc::new(AtomicU64::new(41));
        let state = McpServerState::with_counter(store.clone(), counter.clone());
        assert_eq!(state.tool_calls(), 41);

        let result = tool_call(&state, 1, "search", json!({})).await;
        assert_eq!(result["isError"], false);
        assert_eq!(result["content"][0]["text"], "[]");
        assert_eq!(state.tool_calls(), 42);
        assert_eq!(counter.load(Ordering::Relaxed), 42);

        let fresh = McpServerState::new(store);
        assert_eq!(fresh.tool_calls(), 0);
    }

    #[test]
    fn origin_requires_an_exact_local_origin_and_optional_numeric_port() {
        for &origin in LOCAL_ORIGINS {
            assert!(local_origin(&HeaderValue::from_str(origin).unwrap()));
            let with_port = format!("{origin}:1420");
            assert!(local_origin(&HeaderValue::from_str(&with_port).unwrap()));
        }
        for origin in [
            "null",
            "",
            "http://localhost.example",
            "http://localhost:80@evil.example",
            "http://127.0.0.1/",
            "http://[::1]:65536",
            "tauri://localhost:",
            "https://tauri.localhost:+42",
            "file://localhost",
        ] {
            assert!(
                !local_origin(&HeaderValue::from_str(origin).unwrap()),
                "{origin}"
            );
        }
    }

    #[tokio::test]
    async fn http_server_checks_origins_before_handling_requests() {
        let (_tmp, state) = make_state();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(run_http_server_with_listener(state.clone(), listener, rx));
        let client = reqwest::Client::new();
        let url = format!("{base}/mcp");
        let call = request(1, "tools/call", json!({ "name": "search" }));
        for denied in [
            client.post(&url).json(&call),
            client.get(format!("{base}/health")),
            client.request(Method::OPTIONS, &url),
            client
                .post(&url)
                .header(header::ORIGIN, "http://localhost")
                .json(&call),
        ] {
            let response = denied
                .header(header::ORIGIN, "https://evil.example")
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
            assert!(!response
                .headers()
                .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN));
            assert_eq!(
                response.json::<Value>().await.unwrap(),
                json!({"error": "Forbidden origin"})
            );
        }
        assert_eq!(state.tool_calls(), 0);

        let origin = "http://localhost:1420";
        let response = client
            .post(&url)
            .header(header::ORIGIN, origin)
            .json(&call)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
            origin
        );
        let response = client.post(&url).json(&call).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(state.tool_calls(), 2);
        tx.send(()).unwrap();
        server.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn http_server_health_and_mcp() {
        let (_tmp, state) = make_state();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(run_http_server_with_listener(state, listener, shutdown_rx));

        let base = format!("http://{addr}");
        let client = reqwest::Client::new();

        let response = client.get(format!("{base}/health")).send().await.unwrap();
        assert_eq!(response.status(), 200);
        let health: Value = response.json().await.unwrap();
        assert_eq!(health["ok"], true);
        assert_eq!(health["server"], "skeel");
        assert_eq!(health["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(health["skillsCount"], 0);
        assert_eq!(health["toolCallsCount"], 0);

        let response = client.get(format!("{base}/mcp")).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(response.headers()[header::ALLOW], "POST");

        let response = client
            .post(format!("{base}/mcp"))
            .json(&request(1, "tools/list", json!({})))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let listed: Value = response.json().await.unwrap();
        assert_eq!(listed["result"]["tools"].as_array().unwrap().len(), 5);

        let response = client
            .post(format!("{base}/mcp"))
            .json(&json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized"
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 202);
        assert!(response.text().await.unwrap().is_empty());

        let response = client
            .post(format!("{base}/mcp"))
            .json(&request(
                2,
                "tools/call",
                json!({ "name": "search", "arguments": { "query": "" } }),
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let called: Value = response.json().await.unwrap();
        assert_eq!(called["result"]["isError"], false);
        assert_eq!(parse_tool_json(&called["result"]), json!([]));

        let response = client
            .post(format!("{base}/mcp"))
            .json(&json!([
                request(3, "ping", json!({})),
                { "jsonrpc": "2.0", "method": "notifications/initialized" }
            ]))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let batched: Value = response.json().await.unwrap();
        let responses = batched.as_array().unwrap();
        assert_eq!(responses.len(), 1);
        assert_eq!(responses[0]["id"], 3);
        assert_eq!(responses[0]["result"], json!({}));

        let response = client
            .post(format!("{base}/mcp"))
            .header("content-type", "application/json")
            .body("{ not valid json")
            .send()
            .await
            .unwrap();
        let parse_error: Value = response.json().await.unwrap();
        assert_eq!(parse_error["error"]["code"], -32700);
        assert_eq!(parse_error["id"], Value::Null);

        let health: Value = client
            .get(format!("{base}/health"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(health["toolCallsCount"], 1);

        shutdown_tx.send(()).unwrap();
        let joined = server.await.unwrap();
        assert!(joined.is_ok(), "server error: {:?}", joined.err());
    }

    #[tokio::test]
    async fn run_http_server_serves_and_shuts_down() {
        let (_tmp, state) = make_state();

        let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);

        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let handle = tokio::spawn(run_http_server(state, port, shutdown_rx));

        let client = reqwest::Client::new();
        let url = format!("http://127.0.0.1:{port}/health");
        let mut ready = false;
        for _ in 0..100 {
            if let Ok(response) = client.get(&url).send().await {
                if response.status() == 200 {
                    ready = true;
                    break;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(ready, "HTTP server did not become ready on port {port}");

        let mcp_response = client
            .post(format!("http://127.0.0.1:{port}/mcp"))
            .json(&request(1, "ping", json!({})))
            .send()
            .await
            .unwrap();
        assert_eq!(mcp_response.status(), 200);
        let pong: Value = mcp_response.json().await.unwrap();
        assert_eq!(pong["result"], json!({}));

        shutdown_tx.send(()).unwrap();
        let joined = tokio::time::timeout(std::time::Duration::from_secs(5), handle)
            .await
            .expect("server shutdown timed out")
            .expect("server task panicked");
        assert!(joined.is_ok(), "server error: {:?}", joined.err());
    }
}
