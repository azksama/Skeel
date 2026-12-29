//! Exécution JavaScript sandboxée via Boa Engine et pont vers les Skills (Code Mode).

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use boa_engine::object::{JsObject, ObjectInitializer};
use boa_engine::property::{Attribute, PropertyKey};
use boa_engine::{
    Context, JsError, JsNativeError, JsResult, JsString, JsValue, NativeFunction, Source,
};

use crate::models::{AppError, ExecuteRequest, ExecuteResult};
use crate::store::SkillStore;

pub const DEFAULT_TIMEOUT_MS: u64 = 5_000;
pub const MAX_TIMEOUT_MS: u64 = 30_000;
pub const MAX_LOOP_ITERATIONS: u64 = 200_000;
pub const MAX_RECURSION_DEPTH: usize = 256;

const MIN_TIMEOUT_MS: u64 = 100;
const MAX_LOG_LINES: usize = 500;
const MAX_LOG_BYTES: usize = 256 * 1024;
const MAX_JSON_DEPTH: usize = 64;
const MAX_JSON_ITEMS: usize = 10_000;
const MAX_SCRIPT_ARGS: usize = 1_000;
const MAX_SCRIPT_OUTPUT_BYTES: usize = 512 * 1024;

fn effective_timeout_ms(requested: Option<u64>) -> u64 {
    requested
        .unwrap_or(DEFAULT_TIMEOUT_MS)
        .clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS)
}

/// Exécute du code JavaScript dans un bac à sable Boa (100 % Rust) avec les
/// bindings Code Mode `skills` et `console`.
pub fn execute_code(store: &SkillStore, req: ExecuteRequest) -> ExecuteResult {
    let started = Instant::now();

    if req.code.trim().is_empty() {
        return ExecuteResult {
            ok: false,
            result: serde_json::Value::Null,
            logs: Vec::new(),
            duration_ms: elapsed_ms(started),
            error: Some("Code vide".to_string()),
        };
    }

    let timeout_ms = effective_timeout_ms(req.timeout_ms);
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);

    let logs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let (tx, rx) = mpsc::channel::<SandboxOutcome>();

    let store_for_thread = store.clone();
    let logs_for_thread = Arc::clone(&logs);
    let code = req.code;
    let skill = req.skill;

    let spawn_result = thread::Builder::new()
        .name("skeel-sandbox".to_string())
        .spawn(move || {
            let outcome = run_sandbox(store_for_thread, code, skill, logs_for_thread, deadline);
            let _ = tx.send(outcome);
        });

    if let Err(err) = spawn_result {
        return ExecuteResult {
            ok: false,
            result: serde_json::Value::Null,
            logs: snapshot_logs(&logs),
            duration_ms: elapsed_ms(started),
            error: Some(format!("Impossible de démarrer le sandbox : {err}")),
        };
    }

    let outcome = match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
        Ok(outcome) => outcome,
        Err(RecvTimeoutError::Timeout) => {
            return ExecuteResult {
                ok: false,
                result: serde_json::Value::Null,
                logs: snapshot_logs(&logs),
                duration_ms: elapsed_ms(started),
                error: Some(format!("Délai d'exécution dépassé ({timeout_ms} ms)")),
            };
        }
        Err(RecvTimeoutError::Disconnected) => {
            return ExecuteResult {
                ok: false,
                result: serde_json::Value::Null,
                logs: snapshot_logs(&logs),
                duration_ms: elapsed_ms(started),
                error: Some("Erreur interne du sandbox (exécution interrompue)".to_string()),
            };
        }
    };

    let logs = snapshot_logs(&logs);
    match outcome {
        SandboxOutcome::Ok(value) => ExecuteResult {
            ok: true,
            result: value,
            logs,
            duration_ms: elapsed_ms(started),
            error: None,
        },
        SandboxOutcome::Err(message) => ExecuteResult {
            ok: false,
            result: serde_json::Value::Null,
            logs,
            duration_ms: elapsed_ms(started),
            error: Some(message),
        },
    }
}

enum SandboxOutcome {
    Ok(serde_json::Value),
    Err(String),
}

fn elapsed_ms(started: Instant) -> u64 {
    started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
}

fn snapshot_logs(logs: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    match logs.lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    }
}

fn run_sandbox(
    store: SkillStore,
    code: String,
    skill: Option<String>,
    logs: Arc<Mutex<Vec<String>>>,
    deadline: Instant,
) -> SandboxOutcome {
    let mut ctx = Context::default();
    ctx.runtime_limits_mut()
        .set_loop_iteration_limit(MAX_LOOP_ITERATIONS);
    ctx.runtime_limits_mut()
        .set_recursion_limit(MAX_RECURSION_DEPTH);

    if let Err(err) = install_bindings(&mut ctx, &store, logs, deadline, skill.as_deref()) {
        return SandboxOutcome::Err(format!("Initialisation du sandbox échouée : {err}"));
    }

    match ctx.eval(Source::from_bytes(code.as_bytes())) {
        Ok(value) => {
            let mut stack = Vec::new();
            let json = js_value_to_json_inner(&value, &mut ctx, 0, &mut stack);
            SandboxOutcome::Ok(json)
        }
        Err(err) => SandboxOutcome::Err(format_js_error(&err)),
    }
}

fn format_js_error(error: &JsError) -> String {
    error.to_string()
}

fn install_bindings(
    ctx: &mut Context,
    store: &SkillStore,
    logs: Arc<Mutex<Vec<String>>>,
    deadline: Instant,
    skill: Option<&str>,
) -> JsResult<()> {
    let console_object = {
        let mut builder = ObjectInitializer::new(ctx);
        builder.function(console_method(Arc::clone(&logs)), JsString::from("log"), 0);
        builder.function(console_method(Arc::clone(&logs)), JsString::from("info"), 0);
        builder.function(console_method(Arc::clone(&logs)), JsString::from("warn"), 0);
        builder.function(
            console_method(Arc::clone(&logs)),
            JsString::from("error"),
            0,
        );
        builder.build()
    };
    ctx.register_global_property(JsString::from("console"), console_object, Attribute::all())?;

    let skill_value = match skill {
        Some(name) => JsValue::from(JsString::from(name)),
        None => JsValue::Null,
    };
    ctx.register_global_property(JsString::from("SKILL"), skill_value, Attribute::all())?;

    let skills_object = {
        let mut builder = ObjectInitializer::new(ctx);
        builder.function(skills_list_method(store.clone()), JsString::from("list"), 0);
        builder.function(
            skills_search_method(store.clone()),
            JsString::from("search"),
            3,
        );
        builder.function(skills_read_method(store.clone()), JsString::from("read"), 2);
        builder.function(
            skills_list_files_method(store.clone()),
            JsString::from("listFiles"),
            1,
        );
        builder.function(
            skills_run_script_method(store.clone(), deadline),
            JsString::from("runScript"),
            3,
        );
        builder.build()
    };
    ctx.register_global_property(JsString::from("skills"), skills_object, Attribute::all())?;

    Ok(())
}

// Les closures natives ci-dessous capturent uniquement des valeurs Rust simples
// (`SkillStore`, `Arc<Mutex<Vec<String>>>`, `Instant`). Elles ne contiennent aucune
// valeur gérée par le GC de Boa (`boa_gc::Gc` / `JsValue` / `JsObject`), donc aucun
// handle JS n'a besoin d'être tracé par le ramasse-miettes : `from_closure` est sûr.

fn console_method(logs: Arc<Mutex<Vec<String>>>) -> NativeFunction {
    // SAFETY: la closure ne capture que `Arc<Mutex<Vec<String>>>` (aucun handle GC Boa).
    unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| {
            let mut parts = Vec::with_capacity(args.len());
            for value in args {
                parts.push(format_console_arg(value, ctx));
            }
            append_log(&logs, parts.join(" "));
            Ok(JsValue::Undefined)
        })
    }
}

fn append_log(logs: &Arc<Mutex<Vec<String>>>, line: String) {
    let mut guard = match logs.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if guard.len() >= MAX_LOG_LINES {
        return;
    }
    let used: usize = guard.iter().map(|entry| entry.len() + 1).sum();
    if used >= MAX_LOG_BYTES {
        return;
    }
    let remaining = MAX_LOG_BYTES - used;
    let line = if line.len() > remaining {
        let mut truncated: String = line.chars().take(remaining).collect();
        truncated.push_str("...");
        truncated
    } else {
        line
    };
    guard.push(line);
}

fn format_console_arg(value: &JsValue, ctx: &mut Context) -> String {
    match value {
        JsValue::String(text) => text.to_std_string_escaped(),
        JsValue::Null => "null".to_string(),
        JsValue::Undefined => "undefined".to_string(),
        JsValue::Object(_) => {
            if value.is_callable() {
                value
                    .to_string(ctx)
                    .map(|text| text.to_std_string_escaped())
                    .unwrap_or_else(|_| "[Function]".to_string())
            } else {
                let json = js_value_to_json_inner(value, ctx, 0, &mut Vec::new());
                serde_json::to_string(&json).unwrap_or_else(|_| value.display().to_string())
            }
        }
        _ => value.display().to_string(),
    }
}

fn skills_list_method(store: SkillStore) -> NativeFunction {
    // SAFETY: la closure ne capture que `SkillStore` (chemins Rust, aucun handle GC Boa).
    unsafe {
        NativeFunction::from_closure(move |_this, _args, ctx| {
            let skills = store.list_skills().map_err(js_error_from_app)?;
            let slugs: Vec<String> = skills.into_iter().map(|skill| skill.slug).collect();
            let json =
                serde_json::to_value(&slugs).map_err(|err| js_internal_error(err.to_string()))?;
            JsValue::from_json(&json, ctx)
        })
    }
}

fn skills_search_method(store: SkillStore) -> NativeFunction {
    // SAFETY: la closure ne capture que `SkillStore` (chemins Rust, aucun handle GC Boa).
    unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| {
            let query = optional_string_arg(args, 0, ctx)?.unwrap_or_default();
            let limit = optional_limit_arg(args, 1, ctx);
            let tag = optional_string_arg(args, 2, ctx)?;

            let results = store
                .search(&query, limit, tag.as_deref())
                .map_err(js_error_from_app)?;
            let json =
                serde_json::to_value(&results).map_err(|err| js_internal_error(err.to_string()))?;
            JsValue::from_json(&json, ctx)
        })
    }
}

fn skills_read_method(store: SkillStore) -> NativeFunction {
    // SAFETY: la closure ne capture que `SkillStore` (chemins Rust, aucun handle GC Boa).
    unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| {
            let skill = required_string_arg(args, 0, "skill", ctx)?;
            let path = optional_string_arg(args, 1, ctx)?;
            let result = store
                .read_file(&skill, path.as_deref())
                .map_err(js_error_from_app)?;
            Ok(JsValue::from(JsString::from(result.content)))
        })
    }
}

fn skills_list_files_method(store: SkillStore) -> NativeFunction {
    // SAFETY: la closure ne capture que `SkillStore` (chemins Rust, aucun handle GC Boa).
    unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| {
            let skill = required_string_arg(args, 0, "skill", ctx)?;
            let files = store.list_files(&skill).map_err(js_error_from_app)?;
            let json =
                serde_json::to_value(&files).map_err(|err| js_internal_error(err.to_string()))?;
            JsValue::from_json(&json, ctx)
        })
    }
}

fn skills_run_script_method(store: SkillStore, deadline: Instant) -> NativeFunction {
    // SAFETY: la closure ne capture que `SkillStore` et `Instant` (aucun handle GC Boa).
    unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| {
            let skill = required_string_arg(args, 0, "skill", ctx)?;
            let script_path = required_string_arg(args, 1, "scriptPath", ctx)?;
            let script_args = collect_script_args(args.get(2), ctx);

            let resolved = store
                .resolve_script_path(&skill, &script_path)
                .map_err(js_error_from_app)?;
            let spec = script_command_spec(&resolved)?;
            let cwd = store.skill_dir(&skill).ok();

            let outcome = if Instant::now() >= deadline {
                ScriptOutcome {
                    ok: false,
                    exit_code: None,
                    stdout: String::new(),
                    stderr: "Délai d'exécution du script dépassé".to_string(),
                }
            } else {
                execute_process(
                    &spec.programs,
                    &spec.base_args,
                    &script_args,
                    cwd.as_deref(),
                    deadline,
                )
            };

            Ok(script_outcome_to_js(outcome, ctx))
        })
    }
}

fn js_internal_error(message: impl Into<String>) -> JsError {
    JsError::from_native(JsNativeError::error().with_message(message.into()))
}

fn js_error_from_app(error: AppError) -> JsError {
    js_internal_error(error.to_string())
}

fn invalid_argument_error(name: &str) -> JsError {
    JsError::from_native(JsNativeError::typ().with_message(format!("Argument « {name} » requis")))
}

fn required_string_arg(
    args: &[JsValue],
    index: usize,
    name: &str,
    ctx: &mut Context,
) -> JsResult<String> {
    match args.get(index) {
        Some(value) if !value.is_null_or_undefined() => {
            let text = value
                .to_string(ctx)
                .map_err(|_| invalid_argument_error(name))?;
            Ok(text.to_std_string_escaped())
        }
        _ => Err(invalid_argument_error(name)),
    }
}

fn optional_string_arg(
    args: &[JsValue],
    index: usize,
    ctx: &mut Context,
) -> JsResult<Option<String>> {
    let Some(value) = args.get(index) else {
        return Ok(None);
    };
    if value.is_null_or_undefined() {
        return Ok(None);
    }
    let text = value
        .to_string(ctx)
        .map_err(|_| invalid_argument_error("texte"))?
        .to_std_string_escaped();
    if text.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(text))
    }
}

fn optional_limit_arg(args: &[JsValue], index: usize, ctx: &mut Context) -> Option<usize> {
    let value = args.get(index)?;
    if value.is_null_or_undefined() {
        return None;
    }
    let number = value.to_number(ctx).ok()?;
    if number.is_finite() && number > 0.0 {
        Some((number as usize).min(500))
    } else {
        None
    }
}

fn collect_script_args(value: Option<&JsValue>, ctx: &mut Context) -> Vec<String> {
    let Some(value) = value else {
        return Vec::new();
    };
    if value.is_null_or_undefined() {
        return Vec::new();
    }
    let Some(object) = value.as_object() else {
        return vec![value_to_arg_string(value)];
    };
    if !object.is_array() {
        return vec![value_to_arg_string(value)];
    }
    let length = object
        .get(JsString::from("length"), ctx)
        .ok()
        .and_then(|len| len.as_number())
        .unwrap_or(0.0);
    let length = if length.is_finite() && length > 0.0 {
        (length as usize).min(MAX_SCRIPT_ARGS)
    } else {
        0
    };
    let mut out = Vec::with_capacity(length);
    for index in 0..length {
        let item = match object.get(index as u32, ctx) {
            Ok(item) => item,
            Err(_) => continue,
        };
        out.push(value_to_arg_string(&item));
    }
    out
}

fn value_to_arg_string(value: &JsValue) -> String {
    match value {
        JsValue::String(text) => text.to_std_string_escaped(),
        JsValue::Null => "null".to_string(),
        JsValue::Undefined => "undefined".to_string(),
        _ => value.display().to_string(),
    }
}

struct CommandSpec {
    programs: Vec<String>,
    base_args: Vec<String>,
}

struct ScriptOutcome {
    ok: bool,
    exit_code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn script_command_spec(path: &Path) -> JsResult<CommandSpec> {
    let script = display_process_path(path);
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .unwrap_or_default();

    match extension.as_str() {
        "py" => Ok(CommandSpec {
            programs: vec!["python".to_string(), "python3".to_string()],
            base_args: vec![script],
        }),
        "js" | "mjs" | "cjs" => Ok(CommandSpec {
            programs: vec!["node".to_string()],
            base_args: vec![script],
        }),
        "ps1" => Ok(CommandSpec {
            programs: vec!["powershell".to_string()],
            base_args: vec![
                "-NoProfile".to_string(),
                "-ExecutionPolicy".to_string(),
                "Bypass".to_string(),
                "-File".to_string(),
                script,
            ],
        }),
        "sh" => Ok(CommandSpec {
            programs: vec!["sh".to_string()],
            base_args: vec![script],
        }),
        "exe" | "bat" | "cmd" | "com" => Ok(CommandSpec {
            programs: vec![script],
            base_args: Vec::new(),
        }),
        _ => {
            if is_executable_file(path) {
                Ok(CommandSpec {
                    programs: vec![script],
                    base_args: Vec::new(),
                })
            } else {
                let label = if extension.is_empty() {
                    "sans extension".to_string()
                } else {
                    format!(".{extension}")
                };
                Err(JsError::from_native(JsNativeError::typ().with_message(
                    format!("Type de script non supporté : {label}"),
                )))
            }
        }
    }
}

fn is_executable_file(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        return std::fs::metadata(path)
            .map(|meta| meta.is_file() && (meta.permissions().mode() & 0o111) != 0)
            .unwrap_or(false);
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

fn display_process_path(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    #[cfg(windows)]
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        if let Some(unc) = rest.strip_prefix(r"UNC\") {
            return format!(r"\\{unc}");
        }
        if rest.as_bytes().get(1) == Some(&b':') {
            return rest.to_string();
        }
    }
    text
}

fn execute_process(
    programs: &[String],
    base_args: &[String],
    script_args: &[String],
    cwd: Option<&Path>,
    deadline: Instant,
) -> ScriptOutcome {
    let mut child = None;
    let mut last_error: Option<std::io::Error> = None;

    for program in programs {
        let mut command = Command::new(program);
        command
            .args(base_args)
            .args(script_args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = cwd {
            command.current_dir(dir);
        }
        match command.spawn() {
            Ok(spawned) => {
                child = Some(spawned);
                break;
            }
            Err(err) => {
                let not_found = err.kind() == std::io::ErrorKind::NotFound;
                last_error = Some(err);
                if !not_found {
                    break;
                }
            }
        }
    }

    let Some(mut child) = child else {
        let detail = last_error
            .map(|err| err.to_string())
            .unwrap_or_else(|| "commande introuvable".to_string());
        return ScriptOutcome {
            ok: false,
            exit_code: None,
            stdout: String::new(),
            stderr: format!("Impossible de lancer le script : {detail}"),
        };
    };

    let stdout_handle = child
        .stdout
        .take()
        .map(|stream| read_limited(stream, MAX_SCRIPT_OUTPUT_BYTES));
    let stderr_handle = child
        .stderr
        .take()
        .map(|stream| read_limited(stream, MAX_SCRIPT_OUTPUT_BYTES));

    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(5));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };

    let stdout_bytes = stdout_handle
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();
    let stderr_bytes = stderr_handle
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();
    let stdout = String::from_utf8_lossy(&stdout_bytes).into_owned();
    let mut stderr = String::from_utf8_lossy(&stderr_bytes).into_owned();

    if timed_out {
        if !stderr.is_empty() {
            stderr.push('\n');
        }
        stderr.push_str("Délai d'exécution du script dépassé");
        return ScriptOutcome {
            ok: false,
            exit_code: None,
            stdout,
            stderr,
        };
    }

    match status {
        Some(status) => ScriptOutcome {
            ok: status.success(),
            exit_code: status.code(),
            stdout,
            stderr,
        },
        None => ScriptOutcome {
            ok: false,
            exit_code: None,
            stdout,
            stderr,
        },
    }
}

fn read_limited<R: Read + Send + 'static>(
    mut reader: R,
    limit: usize,
) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut out = Vec::new();
        let mut buffer = [0u8; 8192];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    if out.len() < limit {
                        let remaining = limit - out.len();
                        let take = read.min(remaining);
                        out.extend_from_slice(&buffer[..take]);
                    }
                }
                Err(ref err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        out
    })
}

fn script_outcome_to_js(outcome: ScriptOutcome, ctx: &mut Context) -> JsValue {
    let exit_code = match outcome.exit_code {
        Some(code) => JsValue::from(code),
        None => JsValue::Null,
    };
    let object = ObjectInitializer::new(ctx)
        .property(
            JsString::from("ok"),
            JsValue::from(outcome.ok),
            Attribute::all(),
        )
        .property(JsString::from("exitCode"), exit_code, Attribute::all())
        .property(
            JsString::from("stdout"),
            JsValue::from(JsString::from(outcome.stdout)),
            Attribute::all(),
        )
        .property(
            JsString::from("stderr"),
            JsValue::from(JsString::from(outcome.stderr)),
            Attribute::all(),
        )
        .build();
    object.into()
}

fn js_value_to_json_inner(
    value: &JsValue,
    ctx: &mut Context,
    depth: usize,
    stack: &mut Vec<JsObject>,
) -> serde_json::Value {
    use serde_json::Value as Json;

    match value {
        JsValue::Undefined | JsValue::Null => Json::Null,
        JsValue::Boolean(flag) => Json::Bool(*flag),
        JsValue::Integer(number) => Json::from(*number),
        JsValue::Rational(number) => serde_json::Number::from_f64(*number)
            .map(Json::Number)
            .unwrap_or(Json::Null),
        JsValue::String(text) => Json::String(text.to_std_string_escaped()),
        JsValue::BigInt(_) | JsValue::Symbol(_) => Json::String(value.display().to_string()),
        JsValue::Object(object) => {
            if value.is_callable() {
                let rendered = value
                    .to_string(ctx)
                    .map(|text| text.to_std_string_escaped())
                    .unwrap_or_else(|_| "[Function]".to_string());
                return Json::String(rendered);
            }
            if depth >= MAX_JSON_DEPTH {
                return Json::String("[MaxDepth]".to_string());
            }
            if stack.iter().any(|seen| seen == object) {
                return Json::String("[Circular]".to_string());
            }
            stack.push(object.clone());
            let converted = if object.is_array() {
                let length = object
                    .get(JsString::from("length"), ctx)
                    .ok()
                    .and_then(|len| len.as_number())
                    .unwrap_or(0.0);
                let length = if length.is_finite() && length > 0.0 {
                    (length as usize).min(MAX_JSON_ITEMS)
                } else {
                    0
                };
                let mut items = Vec::with_capacity(length);
                for index in 0..length {
                    let item = object.get(index as u32, ctx).unwrap_or(JsValue::Undefined);
                    if item.is_undefined() || item.is_callable() || item.is_symbol() {
                        items.push(Json::Null);
                    } else {
                        items.push(js_value_to_json_inner(&item, ctx, depth + 1, stack));
                    }
                }
                Json::Array(items)
            } else {
                let mut map = serde_json::Map::new();
                if let Ok(keys) = object.own_property_keys(ctx) {
                    for key in keys.iter().take(MAX_JSON_ITEMS) {
                        if matches!(key, PropertyKey::Symbol(_)) {
                            continue;
                        }
                        let Ok(prop) = object.get(key.clone(), ctx) else {
                            continue;
                        };
                        if prop.is_undefined() || prop.is_callable() || prop.is_symbol() {
                            continue;
                        }
                        map.insert(
                            key.to_string(),
                            js_value_to_json_inner(&prop, ctx, depth + 1, stack),
                        );
                    }
                }
                Json::Object(map)
            };
            stack.pop();
            converted
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::process::Command;
    use tempfile::tempdir;

    fn write_skill(root: &Path, slug: &str, markdown: &str, extra: &[(&str, &str)]) {
        let dir = root.join(slug);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("SKILL.md"), markdown).unwrap();
        for (relative, content) in extra {
            let path = dir.join(relative);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(path, content).unwrap();
        }
    }

    fn make_store() -> (tempfile::TempDir, SkillStore) {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();
        (tmp, store)
    }

    fn request(code: &str, skill: Option<&str>) -> ExecuteRequest {
        ExecuteRequest {
            code: code.to_string(),
            skill: skill.map(str::to_string),
            timeout_ms: Some(2_000),
        }
    }

    #[test]
    fn empty_code_is_rejected() {
        let (_tmp, store) = make_store();
        let result = execute_code(&store, request("   \n\t ", None));
        assert!(!result.ok);
        assert_eq!(result.error.as_deref(), Some("Code vide"));
        assert!(result.result.is_null());
        assert!(result.logs.is_empty());
    }

    #[test]
    fn evaluates_javascript_logs_and_returns_json() {
        let (_tmp, store) = make_store();
        let result = execute_code(
            &store,
            request(
                r#"
                console.log("hello", 42);
                console.info({ kind: "info" });
                console.warn("careful");
                console.error("bad");
                ({
                    answer: 6 * 7,
                    tags: ["alpha", "beta"],
                    nested: { ok: true },
                    skillIsNull: SKILL === null
                })
                "#,
                None,
            ),
        );

        assert!(result.ok, "erreur inattendue : {:?}", result.error);
        assert_eq!(result.result["answer"], json!(42));
        assert_eq!(result.result["tags"][1], json!("beta"));
        assert_eq!(result.result["nested"]["ok"], json!(true));
        assert_eq!(result.result["skillIsNull"], json!(true));
        assert!(result.logs.iter().any(|line| line == "hello 42"));
        assert!(result.logs.iter().any(|line| line == r#"{"kind":"info"}"#));
        assert!(result.logs.iter().any(|line| line == "careful"));
        assert!(result.logs.iter().any(|line| line == "bad"));
    }

    #[test]
    fn skills_api_composes_search_list_files_and_read() {
        let (_tmp, store) = make_store();
        let root = store.root().to_path_buf();
        write_skill(
            &root,
            "alpha",
            "---\nname: Alpha Skill\ndescription: Extract text from pdf documents\ntags: [pdf, documents]\n---\n# Alpha\n\nAlpha body.\n",
            &[
                ("docs/guide.md", "Guide content\n"),
                ("scripts/tool.js", "console.log('tool');\n"),
            ],
        );
        write_skill(
            &root,
            "beta",
            "---\nname: Beta Math\ndescription: Calculator math helper\ntags: [math]\n---\n# Beta\n",
            &[],
        );

        let result = execute_code(
            &store,
            request(
                r#"
                const found = skills.search("pdf", 5);
                const all = skills.list();
                const files = skills.listFiles("alpha");
                const guide = skills.read("alpha", "docs/guide.md");
                const main = skills.read("alpha");
                ({
                    first: found.length > 0 ? found[0].slug : null,
                    scoreIsNumber: found.length > 0 && typeof found[0].score === "number",
                    tags: found.length > 0 ? found[0].tags : [],
                    all,
                    hasGuideFile: files.indexOf("docs/guide.md") >= 0,
                    hasToolScript: files.indexOf("scripts/tool.js") >= 0,
                    guide,
                    mainMentionsAlpha: main.indexOf("Alpha") >= 0,
                    scopedSkill: SKILL
                })
                "#,
                Some("alpha"),
            ),
        );

        assert!(result.ok, "erreur inattendue : {:?}", result.error);
        assert_eq!(result.result["first"], json!("alpha"));
        assert_eq!(result.result["scoreIsNumber"], json!(true));
        assert_eq!(result.result["tags"], json!(["pdf", "documents"]));
        assert_eq!(result.result["all"], json!(["alpha", "beta"]));
        assert_eq!(result.result["hasGuideFile"], json!(true));
        assert_eq!(result.result["hasToolScript"], json!(true));
        assert_eq!(result.result["guide"], json!("Guide content\n"));
        assert_eq!(result.result["mainMentionsAlpha"], json!(true));
        assert_eq!(result.result["scopedSkill"], json!("alpha"));

        let tagged = execute_code(
            &store,
            request(r#"skills.search("", 10, "math").map(r => r.slug)"#, None),
        );
        assert!(tagged.ok, "erreur inattendue : {:?}", tagged.error);
        assert_eq!(tagged.result, json!(["beta"]));
    }

    #[test]
    fn read_rejects_path_traversal() {
        let (_tmp, store) = make_store();
        let root = store.root().to_path_buf();
        write_skill(&root, "alpha", "# Alpha\n", &[]);
        std::fs::write(root.join("secret.txt"), "top secret").unwrap();

        let uncaught = execute_code(
            &store,
            request(r#"skills.read("alpha", "../secret.txt")"#, None),
        );
        assert!(!uncaught.ok);
        assert!(uncaught.result.is_null());
        let error = uncaught.error.unwrap_or_default();
        assert!(
            error.contains("Traversée") || error.contains("interdite"),
            "erreur inattendue : {error}"
        );

        let caught = execute_code(
            &store,
            request(
                r#"
                let message = "";
                try {
                    skills.read("alpha", "../secret.txt");
                } catch (err) {
                    message = String(err);
                }
                message
                "#,
                None,
            ),
        );
        assert!(caught.ok, "erreur inattendue : {:?}", caught.error);
        let message = caught.result.as_str().unwrap_or_default();
        assert!(
            message.contains("Traversée") || message.contains("interdite"),
            "message inattendu : {message}"
        );
        assert!(!message.contains("top secret"));
    }

    #[test]
    fn infinite_loop_is_stopped_by_runtime_limits() {
        let (_tmp, store) = make_store();
        let result = execute_code(
            &store,
            ExecuteRequest {
                code: "while (true) {}".to_string(),
                skill: None,
                timeout_ms: Some(10_000),
            },
        );
        assert!(!result.ok);
        let error = result.error.unwrap_or_default().to_lowercase();
        assert!(
            error.contains("limit") || error.contains("iteration"),
            "erreur inattendue : {error}"
        );
    }

    #[test]
    fn syntax_and_runtime_errors_are_structured() {
        let (_tmp, store) = make_store();

        let syntax = execute_code(&store, request("let broken = ;", None));
        assert!(!syntax.ok);
        assert!(syntax.result.is_null());
        let error = syntax.error.unwrap_or_default().to_lowercase();
        assert!(error.contains("syntax"), "erreur inattendue : {error}");

        let runtime = execute_code(&store, request("throw new Error('boom')", None));
        assert!(!runtime.ok);
        assert!(runtime.result.is_null());
        assert!(runtime.error.unwrap_or_default().contains("boom"));

        let reference = execute_code(&store, request("missingFunction()", None));
        assert!(!reference.ok);
        assert!(reference.error.is_some());
    }

    #[test]
    fn undefined_and_non_json_values_are_converted_safely() {
        let (_tmp, store) = make_store();

        let undefined = execute_code(&store, request("undefined", None));
        assert!(undefined.ok, "erreur inattendue : {:?}", undefined.error);
        assert!(undefined.result.is_null());

        let object = execute_code(
            &store,
            request("({ a: 1, b: undefined, c: null, d: [1, undefined] })", None),
        );
        assert!(object.ok, "erreur inattendue : {:?}", object.error);
        assert_eq!(object.result["a"], json!(1));
        assert!(object.result.get("b").is_none());
        assert!(object.result["c"].is_null());
        assert_eq!(object.result["d"], json!([1, null]));

        let function = execute_code(
            &store,
            request("(function add(a, b) { return a + b; })", None),
        );
        assert!(function.ok, "erreur inattendue : {:?}", function.error);
        assert!(function.result.is_string());
        assert!(function.result.as_str().unwrap_or_default().contains("add"));

        let cyclic = execute_code(
            &store,
            request(
                "const node = { name: 'loop' }; node.self = node; node",
                None,
            ),
        );
        assert!(cyclic.ok, "erreur inattendue : {:?}", cyclic.error);
        assert_eq!(cyclic.result["name"], json!("loop"));
        assert!(cyclic.result["self"].is_string());
    }

    #[test]
    fn timeout_is_clamped_to_minimum() {
        // Tester le délai réellement transmis à Boa sans supposer qu'un
        // nouveau thread sera planifié en moins de 100 ms sur une machine chargée.
        assert_eq!(effective_timeout_ms(Some(0)), 100);
        assert_eq!(effective_timeout_ms(Some(99)), 100);
        assert_eq!(effective_timeout_ms(Some(101)), 101);
        assert_eq!(effective_timeout_ms(None), 5_000);
        assert_eq!(effective_timeout_ms(Some(u64::MAX)), 30_000);
    }

    #[test]
    fn run_script_rejects_path_escape() {
        let (_tmp, store) = make_store();
        let root = store.root().to_path_buf();
        write_skill(
            &root,
            "runner",
            "# Runner\n",
            &[
                ("scripts/hello.js", "console.log('hello');\n"),
                ("outside.sh", "echo no\n"),
            ],
        );

        let result = execute_code(
            &store,
            request(
                r#"
                const rejections = [];
                for (const candidate of [
                    "../SKILL.md",
                    "../outside.sh",
                    "scripts/../outside.sh",
                    "/etc/passwd"
                ]) {
                    try {
                        skills.runScript("runner", candidate, []);
                        rejections.push(false);
                    } catch (err) {
                        rejections.push(true);
                    }
                }
                rejections
                "#,
                Some("runner"),
            ),
        );

        assert!(result.ok, "erreur inattendue : {:?}", result.error);
        assert_eq!(result.result, json!([true, true, true, true]));
    }

    #[test]
    fn run_script_executes_js_when_node_is_available() {
        let node_ok = Command::new("node")
            .arg("--version")
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false);
        if !node_ok {
            eprintln!("node absent : test runScript ignoré");
            return;
        }

        let (_tmp, store) = make_store();
        let root = store.root().to_path_buf();
        write_skill(
            &root,
            "runner",
            "# Runner\n",
            &[(
                "scripts/hello.js",
                "console.log('hello-from-node ' + process.argv.slice(2).join(','));\n",
            )],
        );

        let result = execute_code(
            &store,
            request(
                r#"skills.runScript("runner", "hello.js", ["world", "42"])"#,
                Some("runner"),
            ),
        );

        assert!(result.ok, "erreur inattendue : {:?}", result.error);
        assert_eq!(result.result["ok"], json!(true));
        assert_eq!(result.result["exitCode"], json!(0));
        assert!(result.result["stdout"]
            .as_str()
            .unwrap_or_default()
            .contains("hello-from-node world,42"));
    }
}
