//! Détection des harnesses IA (Claude Code, Cursor, Cline, Codex, Gemini, etc.)
//! et de leurs configurations MCP.

mod guide;
mod settings_json;
pub(crate) mod sync;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};
use settings_json::SettingsJson;

use crate::installer;
use crate::models::{
    AppError, AppResult, DiscoveredSkill, HarnessStatus, ImportItemOutcome, ImportItemStatus,
    ImportReport, ImportRequest, McpInstallResult, McpTransport,
};
use crate::store::{
    find_skill_markdown, is_metadata_file, parse_frontmatter, sanitize_slug, SkillStore,
};

const SERVER_NAME: &str = "skeel";
const LEGACY_SERVER_NAME: &str = "skillmode";

fn server_names(name: &str) -> impl Iterator<Item = &str> {
    std::iter::once(name).chain((name == SERVER_NAME).then_some(LEGACY_SERVER_NAME))
}

#[derive(Debug, Clone)]
pub struct McpEndpointConfig {
    pub server_name: String,
    pub stdio_command: String,
    pub stdio_args: Vec<String>,
    pub http_url: String,
}

#[derive(Debug, Clone)]
struct HarnessSpec {
    id: &'static str,
    name: &'static str,
    skills_dirs: Vec<PathBuf>,
    detect_paths: Vec<PathBuf>,
    mcp_config: Option<PathBuf>,
    format: &'static str,
}

impl HarnessSpec {
    fn client(
        id: &'static str,
        name: &'static str,
        format: &'static str,
        config: impl Into<Option<PathBuf>>,
    ) -> Self {
        let mcp_config = config.into();
        Self {
            id,
            name,
            format,
            detect_paths: mcp_config.iter().cloned().collect(),
            mcp_config,
            skills_dirs: Vec::new(),
        }
    }

    fn detect_dir(mut self, dir: impl Into<Option<PathBuf>>) -> Self {
        self.detect_paths.extend(dir.into());
        self
    }

    fn skills(mut self, dir: PathBuf) -> Self {
        self.skills_dirs.push(dir);
        self
    }
}

fn path_key(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    }
    #[cfg(not(windows))]
    path.to_path_buf()
}

fn dedup_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in paths {
        if seen.insert(path_key(&p)) {
            out.push(p);
        }
    }
    out
}

fn specs_for(
    home: &Path,
    cfg_dir: Option<&Path>,
    copilot_home: Option<&Path>,
    extra_dirs: &[String],
) -> Vec<HarnessSpec> {
    let t3 = home.join(".t3/userdata");
    let claude_desktop = cfg_dir.map(|dir| dir.join("Claude"));
    let mut specs = vec![
        HarnessSpec::client(
            "claude-code",
            "Claude Code",
            "json",
            home.join(".claude.json"),
        )
        .detect_dir(home.join(".claude"))
        .skills(home.join(".claude/skills")),
        HarnessSpec::client("t3-code", "T3 Code", "t3code", t3.join("settings.json"))
            .detect_dir(t3),
        HarnessSpec::client(
            "claude-desktop",
            "Claude Desktop",
            "json",
            claude_desktop
                .as_ref()
                .map(|dir| dir.join("claude_desktop_config.json")),
        )
        .detect_dir(claude_desktop),
    ];

    let gemini = home.join(".gemini");
    let first_ago = gemini.join("config/mcp_config.json");
    let alt_ago = gemini.join("antigravity/mcp_config.json");
    let ago_cfg = if alt_ago.exists() && !first_ago.exists() {
        alt_ago
    } else {
        first_ago
    };
    specs.push(
        HarnessSpec::client("antigravity", "Google Antigravity", "json", ago_cfg)
            .detect_dir(gemini.join("config"))
            .detect_dir(gemini.join("antigravity"))
            .skills(gemini.join("skills"))
            .skills(gemini.join("antigravity/skills"))
            .skills(gemini.join("config/skills")),
    );

    let home_oc = home.join(".config/opencode");
    let platform_oc = cfg_dir
        .map(|dir| dir.join("opencode"))
        .filter(|dir| *dir != home_oc);
    let oc_cfg = platform_oc
        .as_ref()
        .map(|dir| dir.join("opencode.json"))
        .filter(|file| file.is_file())
        .unwrap_or_else(|| home_oc.join("opencode.json"));
    let mut opencode = HarnessSpec::client("opencode", "OpenCode", "opencode", oc_cfg)
        .skills(home_oc.join("skills"))
        .detect_dir(home_oc);
    if let Some(dir) = platform_oc {
        opencode = opencode.skills(dir.join("skills")).detect_dir(dir);
    }
    specs.push(opencode);

    let code = cfg_dir.map(|dir| dir.join("Code/User"));
    specs.extend([
        HarnessSpec::client(
            "codex",
            "OpenAI Codex",
            "toml",
            home.join(".codex/config.toml"),
        )
        .detect_dir(home.join(".codex"))
        .skills(home.join(".codex/skills")),
        HarnessSpec::client("cursor", "Cursor", "json", home.join(".cursor/mcp.json"))
            .detect_dir(home.join(".cursor"))
            .skills(home.join(".cursor/skills")),
        HarnessSpec::client(
            "windsurf",
            "Windsurf",
            "windsurf",
            home.join(".codeium/windsurf/mcp_config.json"),
        )
        .detect_dir(home.join(".codeium/windsurf"))
        .skills(home.join(".codeium/windsurf/skills")),
        HarnessSpec::client(
            "vscode",
            "VS Code / Copilot",
            "vscode",
            code.as_ref().map(|dir| dir.join("mcp.json")),
        )
        .detect_dir(code.clone())
        .skills(home.join(".copilot/skills")),
    ]);

    #[cfg(windows)]
    let zed_dir = cfg_dir.map(|dir| dir.join("Zed"));
    #[cfg(not(windows))]
    let zed_dir = Some(home.join(".config/zed"));
    specs.push(
        HarnessSpec::client(
            "zed",
            "Zed",
            "zed",
            zed_dir.as_ref().map(|dir| dir.join("settings.json")),
        )
        .detect_dir(zed_dir),
    );

    let copilot = copilot_home
        .filter(|dir| !dir.as_os_str().is_empty())
        .map_or_else(|| home.join(".copilot"), Path::to_path_buf);
    specs.push(
        HarnessSpec::client(
            "gemini-cli",
            "Gemini CLI",
            "json",
            gemini.join("settings.json"),
        )
        .skills(gemini.join("skills")),
    );
    specs.push(
        HarnessSpec::client(
            "copilot-cli",
            "GitHub Copilot CLI",
            "json",
            copilot.join("mcp-config.json"),
        )
        .skills(copilot.join("skills"))
        .detect_dir(copilot),
    );

    for (id, name, skills, extension, filename) in [
        (
            "cline",
            "Cline (VS Code)",
            ".cline",
            "saoudrizwan.claude-dev",
            "cline_mcp_settings.json",
        ),
        (
            "roo-code",
            "Roo Code (VS Code)",
            ".roo",
            "rooveterinaryinc.roo-cline",
            "mcp_settings.json",
        ),
        (
            "kilo-code",
            "Kilo Code (VS Code)",
            ".kilocode",
            "kilocode.kilo-code",
            "mcp_settings.json",
        ),
    ] {
        let storage = code
            .as_ref()
            .map(|dir| dir.join("globalStorage").join(extension));
        let config = storage
            .as_ref()
            .map(|dir| dir.join("settings").join(filename));
        let base = home.join(skills);
        specs.push(
            HarnessSpec::client(id, name, "json", config)
                .detect_dir(storage)
                .skills(base.join("skills"))
                .detect_dir(base),
        );
    }

    let kiro = home.join(".kiro");
    specs.push(
        HarnessSpec::client("kiro", "Kiro", "json", kiro.join("settings/mcp.json"))
            .skills(kiro.join("skills"))
            .detect_dir(kiro),
    );

    let trae = home.join(".trae");
    let platform_trae = cfg_dir.map(|dir| dir.join("Trae"));
    let primary = trae.join("mcp.json");
    let config = platform_trae
        .as_ref()
        .map(|dir| dir.join("User/mcp.json"))
        .filter(|path| path.is_file() && !primary.exists())
        .unwrap_or(primary);
    specs.push(
        HarnessSpec::client("trae", "Trae", "json", config)
            .skills(trae.join("skills"))
            .detect_dir(trae)
            .detect_dir(platform_trae),
    );

    let amp = home.join(".config/amp");
    let continue_dir = home.join(".continue");
    let factory = home.join(".factory");
    let amazon = home.join(".aws/amazonq");
    specs.extend([
        HarnessSpec::client("amp", "Amp", "amp", amp.join("settings.json"))
            .skills(home.join(".config/agents/skills"))
            .detect_dir(amp),
        HarnessSpec::client(
            "continue",
            "Continue",
            "json",
            continue_dir.join("mcpServers/skeel.json"),
        )
        .detect_dir(continue_dir),
        HarnessSpec::client("factory", "Factory Droid", "json", factory.join("mcp.json"))
            .skills(factory.join("skills"))
            .detect_dir(factory),
        HarnessSpec::client("amazon-q", "Amazon Q CLI", "json", amazon.join("mcp.json"))
            .detect_dir(amazon),
    ]);

    specs.push(HarnessSpec {
        id: "agents-global",
        name: "Agents Standard (.agents/skills)",
        skills_dirs: vec![home.join(".agents/skills")],
        detect_paths: vec![],
        mcp_config: None,
        format: "none",
    });

    if !extra_dirs.is_empty() {
        let mut ws_skills = Vec::new();
        for raw in extra_dirs {
            let dir = PathBuf::from(raw);
            if !dir.is_dir() {
                continue;
            }
            for sub in [
                ".agents/skills",
                ".claude/skills",
                ".cursor/skills",
                ".opencode/skills",
                ".codex/skills",
                "skills",
            ] {
                let p = dir.join(sub);
                if p.is_dir() {
                    ws_skills.push(p);
                }
            }
            ws_skills.push(dir);
        }
        specs.push(HarnessSpec {
            id: "workspace-custom",
            name: "Dossiers projets",
            skills_dirs: dedup_paths(ws_skills),
            detect_paths: vec![],
            mcp_config: None,
            format: "none",
        });
    }

    specs
}

fn current_specs(extra_dirs: &[String]) -> Vec<HarnessSpec> {
    let cfg = dirs::config_dir();
    let copilot_home = std::env::var_os("COPILOT_HOME").map(PathBuf::from);
    match dirs::home_dir() {
        Some(home) => specs_for(&home, cfg.as_deref(), copilot_home.as_deref(), extra_dirs),
        None => Vec::new(),
    }
}

fn spec_detected(spec: &HarnessSpec) -> bool {
    // Un dossier partagé ne prouve pas que tous ses clients MCP sont installés.
    if spec.format == "none" {
        return spec.skills_dirs.iter().any(|p| p.is_dir());
    }
    spec.detect_paths.iter().any(|p| {
        if Some(p) == spec.mcp_config.as_ref() {
            p.is_file()
        } else {
            p.is_dir()
        }
    })
}

fn canonicalize_lossy(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn is_within(child: &Path, root: &Path) -> bool {
    child == root || child.starts_with(root)
}

#[derive(Default)]
struct Discovery {
    dirs: HashSet<PathBuf>,
    sources: HashSet<PathBuf>,
    originals: HashMap<PathBuf, String>,
    by_document: HashMap<String, Vec<String>>,
    digests: HashMap<String, String>,
}

fn discover_dir(
    dir: &Path,
    spec: &HarnessSpec,
    store: &SkillStore,
    root: &Path,
    out: &mut Vec<DiscoveredSkill>,
    seen: &mut Discovery,
) {
    let Ok(canonical_dir) = fs::canonicalize(dir) else {
        return;
    };
    if is_within(&canonical_dir, root) || !seen.dirs.insert(path_key(&canonical_dir)) {
        return;
    }
    let mut entries: Vec<PathBuf> = match fs::read_dir(dir) {
        Ok(rd) => rd.filter_map(|e| e.ok().map(|e| e.path())).collect(),
        Err(_) => return,
    };
    entries.sort();
    for path in entries {
        let canon_src = canonicalize_lossy(&path);
        if is_within(&canon_src, root) || guide::managed(&canon_src) {
            continue;
        }
        let is_dir = path.is_dir();
        let md = if is_dir {
            let candidate = path.join("SKILL.md");
            if candidate.is_file() {
                candidate
            } else {
                continue;
            }
        } else if path.is_file()
            && path
                .extension()
                .map(|e| e.to_string_lossy().eq_ignore_ascii_case("md"))
                .unwrap_or(false)
        {
            let fname = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if fname.eq_ignore_ascii_case("README.md") {
                continue;
            }
            path.clone()
        } else {
            continue;
        };

        if !seen.sources.insert(path_key(&canon_src)) {
            continue;
        }

        let content = fs::read_to_string(&md).unwrap_or_default();
        let fm = parse_frontmatter(&content);
        let fallback = if is_dir {
            path.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            path.file_stem()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        };
        let name = fm
            .name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| fallback.clone());
        let slug = sanitize_slug(&name)
            .or_else(|_| sanitize_slug(&fallback))
            .unwrap_or_else(|_| "skill".to_string());
        let doc = crate::github::source_hash(content.as_bytes());
        let original = seen.originals.get(&path_key(&canon_src)).cloned();
        let same_slug = store.has_skill(&slug);
        let matching = seen.by_document.get(&doc);
        let stored_slug = original
            .clone()
            .or_else(|| same_slug.then(|| slug.clone()))
            .or_else(|| matching.filter(|m| m.len() == 1).map(|m| m[0].clone()));
        let copy_state = stored_slug.as_ref().map(|stored| {
            {
                let dest = store.skill_dir(stored).unwrap();
                let identical = crate::github::fingerprint(&canon_src)
                    .ok()
                    .is_some_and(|fp| {
                        let digest = seen.digests.entry(stored.clone()).or_insert_with(|| {
                            crate::github::fingerprint(&dest)
                                .map(|d| d.digest)
                                .unwrap_or_default()
                        });
                        fp.digest == *digest
                    });
                if identical {
                    "identical"
                } else if original.is_some() || matching.is_some_and(|v| v.contains(stored)) {
                    "changed"
                } else {
                    "nameOnly"
                }
            }
            .to_string()
        });
        let already_in_store = same_slug || copy_state.as_deref() == Some("identical");

        out.push(DiscoveredSkill {
            name,
            slug,
            description: fm.description.unwrap_or_default(),
            // Garder le lien d'origine pour que l'import puisse en refuser la suppression.
            source_path: path.to_string_lossy().to_string(),
            harness_id: spec.id.to_string(),
            harness_name: spec.name.to_string(),
            is_directory: is_dir,
            already_in_store,
            copy_state,
            stored_slug,
        });
    }
}

fn discover_for_spec(
    spec: &HarnessSpec,
    store: &SkillStore,
    root: &Path,
    seen: &mut Discovery,
) -> Vec<DiscoveredSkill> {
    let mut out = Vec::new();
    for dir in &spec.skills_dirs {
        discover_dir(dir, spec, store, root, &mut out, seen);
    }
    out
}

// ---------------------------------------------------------------------------
// MCP configuration helpers
// ---------------------------------------------------------------------------

fn json_root_key(format: &str) -> &'static str {
    match format {
        "opencode" => "mcp",
        "vscode" => "servers",
        "zed" => "context_servers",
        "amp" => "amp.mcpServers",
        _ => "mcpServers",
    }
}

fn detect_transport(format: &str, entry: &Value) -> Option<McpTransport> {
    match format {
        "t3code" => match entry.get("transport")?.get("type")?.as_str()? {
            "stdio" => Some(McpTransport::Stdio),
            "http" => Some(McpTransport::Http),
            _ => None,
        },
        "opencode" => match entry.get("type").and_then(|t| t.as_str()) {
            Some("local") => Some(McpTransport::Stdio),
            Some("remote") => Some(McpTransport::Http),
            _ => None,
        },
        "windsurf" => {
            if entry.get("serverUrl").is_some() {
                Some(McpTransport::Http)
            } else if entry.get("command").is_some() {
                Some(McpTransport::Stdio)
            } else {
                None
            }
        }
        "vscode" => match entry.get("type").and_then(|t| t.as_str()) {
            Some("http") => Some(McpTransport::Http),
            Some("stdio") => Some(McpTransport::Stdio),
            _ => {
                if entry.get("url").is_some() {
                    Some(McpTransport::Http)
                } else if entry.get("command").is_some() {
                    Some(McpTransport::Stdio)
                } else {
                    None
                }
            }
        },
        _ => {
            if entry.get("url").is_some() || entry.get("httpUrl").is_some() {
                Some(McpTransport::Http)
            } else if entry.get("command").is_some() {
                Some(McpTransport::Stdio)
            } else {
                None
            }
        }
    }
}

// Continue charge tous les fichiers de ce dossier. Une entrée conservée
// dans l'ancien fichier lancerait un second serveur après la mise à niveau.
fn legacy_continue(spec: &HarnessSpec) -> Option<HarnessSpec> {
    if spec.id != "continue" {
        return None;
    }
    let path = spec.mcp_config.as_ref()?.with_file_name("skillmode.json");
    path.is_file()
        .then(|| HarnessSpec::client(spec.id, spec.name, spec.format, path))
}

fn inspect_mcp(spec: &HarnessSpec, server_name: &str) -> (bool, Option<McpTransport>) {
    let current = inspect_mcp_file(spec, server_name);
    if !current.0 && server_name == SERVER_NAME {
        if let Some(legacy) = legacy_continue(spec) {
            return inspect_mcp_file(&legacy, server_name);
        }
    }
    current
}

fn inspect_mcp_file(spec: &HarnessSpec, server_name: &str) -> (bool, Option<McpTransport>) {
    let Some(path) = spec.mcp_config.as_ref() else {
        return (false, None);
    };
    let Ok(content) = fs::read_to_string(path) else {
        return (false, None);
    };
    if content.trim().is_empty() {
        return (false, None);
    }
    if spec.format == "toml" {
        let Ok(doc) = content.parse::<toml_edit::DocumentMut>() else {
            return (false, None);
        };
        let Some(table) = doc
            .get("mcp_servers")
            .and_then(|i| i.as_table())
            .and_then(|t| server_names(server_name).find_map(|name| t.get(name)))
            .and_then(|i| i.as_table())
        else {
            return (false, None);
        };
        let transport = if table.get("url").is_some() {
            Some(McpTransport::Http)
        } else if table.get("command").is_some() {
            Some(McpTransport::Stdio)
        } else {
            None
        };
        return (true, transport);
    }
    let Ok(root) = SettingsJson::new(spec.format, &content).and_then(|settings| settings.parse())
    else {
        return (false, None);
    };
    server_names(server_name)
        .map(|name| inspect_mcp_config(spec.format, &root, name))
        .find(|(installed, _)| *installed)
        .unwrap_or((false, None))
}

fn inspect_mcp_config(
    format: &str,
    root: &Value,
    server_name: &str,
) -> (bool, Option<McpTransport>) {
    let Some(entry) = root
        .get(json_root_key(format))
        .and_then(|servers| servers.get(server_name))
    else {
        return (false, None);
    };
    let transport = detect_transport(format, entry);
    if format == "t3code"
        && (entry.get("enabled") == Some(&Value::Bool(false)) || transport.is_none())
    {
        return (false, None);
    }
    (true, transport)
}

fn write_atomic(
    path: &Path,
    content: &[u8],
    permissions: Option<&fs::Permissions>,
) -> AppResult<()> {
    let tmp = path.with_added_extension("skeel.tmp");
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // Ne jamais tronquer un fichier temporaire existant (autre écriture ou lien).
    let mut file = options.open(&tmp)?;
    let result = (|| -> AppResult<()> {
        file.write_all(content)?;
        file.flush()?;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions.clone())?;
        }
        file.sync_all()?;
        drop(file);
        // rename remplace aussi sous Windows. Si le fichier est verrouillé, conserver l'original.
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn write_config(path: &Path, rendered: &str) -> AppResult<Option<String>> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let (backup, permissions) = if path.try_exists()? {
        let backup = path.with_added_extension("skeel.bak");
        let permissions = fs::metadata(path)?.permissions();
        if permissions.readonly() {
            return Err(AppError::Forbidden(format!(
                "Configuration en lecture seule : {}",
                path.display()
            )));
        }
        write_atomic(&backup, &fs::read(path)?, Some(&permissions))?;
        (
            Some(backup.to_string_lossy().into_owned()),
            Some(permissions),
        )
    } else {
        (None, None)
    };
    write_atomic(path, rendered.as_bytes(), permissions.as_ref())?;
    Ok(backup)
}

fn mcp_entry_json(
    spec: &HarnessSpec,
    transport: &McpTransport,
    endpoint: &McpEndpointConfig,
) -> Value {
    // Plusieurs clients partagent la clé mcpServers mais pas les noms des transports.
    let variant = if spec.format == "json" {
        spec.id
    } else {
        spec.format
    };
    match (variant, transport) {
        ("t3code", McpTransport::Stdio) => json!({
            "enabled": true,
            "transport": {
                "type": "stdio",
                "command": endpoint.stdio_command,
                "args": endpoint.stdio_args,
                "env": [],
            }
        }),
        ("t3code", McpTransport::Http) => json!({
            "enabled": true,
            "transport": { "type": "http", "url": endpoint.http_url, "headers": [] }
        }),
        ("zed", McpTransport::Stdio) => json!({
            "source": "custom",
            "command": endpoint.stdio_command,
            "args": endpoint.stdio_args,
            "env": {},
        }),
        ("zed", McpTransport::Http) => json!({ "source": "custom", "url": endpoint.http_url }),
        ("opencode", McpTransport::Stdio) => {
            let mut cmd: Vec<Value> = vec![Value::String(endpoint.stdio_command.clone())];
            cmd.extend(endpoint.stdio_args.iter().cloned().map(Value::String));
            json!({ "type": "local", "command": cmd, "enabled": true })
        }
        ("opencode", McpTransport::Http) => {
            json!({ "type": "remote", "url": endpoint.http_url, "enabled": true })
        }
        ("windsurf", McpTransport::Http) => json!({ "serverUrl": endpoint.http_url }),
        ("vscode" | "factory", McpTransport::Stdio) => json!({
            "type": "stdio",
            "command": endpoint.stdio_command,
            "args": endpoint.stdio_args,
        }),
        ("vscode" | "claude-code" | "factory", McpTransport::Http) => {
            json!({ "type": "http", "url": endpoint.http_url })
        }
        ("copilot-cli", McpTransport::Stdio) => json!({
            "type": "local", "command": endpoint.stdio_command, "args": endpoint.stdio_args,
            "tools": ["*"],
        }),
        ("gemini-cli", McpTransport::Http) => json!({ "httpUrl": endpoint.http_url }),
        ("copilot-cli", McpTransport::Http) => {
            json!({ "type": "http", "url": endpoint.http_url, "tools": ["*"] })
        }
        ("cline", McpTransport::Http) => {
            json!({ "type": "streamableHttp", "url": endpoint.http_url })
        }
        ("roo-code" | "kilo-code" | "continue", McpTransport::Http) => {
            json!({ "type": "streamable-http", "url": endpoint.http_url })
        }
        (_, McpTransport::Stdio) => json!({
            "command": endpoint.stdio_command,
            "args": endpoint.stdio_args,
        }),
        (_, McpTransport::Http) => json!({ "url": endpoint.http_url }),
    }
}

fn install_json_mcp(
    spec: &HarnessSpec,
    path: &Path,
    transport: &McpTransport,
    endpoint: &McpEndpointConfig,
) -> AppResult<McpInstallResult> {
    let server = &endpoint.server_name;
    let content = if path.exists() {
        fs::read_to_string(path)?
    } else {
        String::new()
    };
    let settings = SettingsJson::new(spec.format, &content)?;
    let mut root = if content.trim().is_empty() {
        json!({})
    } else {
        settings.parse()?
    };
    let Some(obj) = root.as_object_mut() else {
        return Err(AppError::invalid(format!(
            "Le fichier de configuration {} n'est pas un objet JSON.",
            path.display()
        )));
    };
    let key = json_root_key(spec.format);
    let bucket = obj
        .entry(key.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(bucket_obj) = bucket.as_object_mut() else {
        return Err(AppError::invalid(format!(
            "La clé '{}' de {} n'est pas un objet JSON.",
            key,
            path.display()
        )));
    };
    bucket_obj.insert(server.clone(), mcp_entry_json(spec, transport, endpoint));

    let mut rendered = settings.render(spec.format, key, server, &root)?;
    // Deux modifications en mémoire pour conserver les commentaires JSONC,
    // une seule sauvegarde de la configuration originale sur disque.
    if server == SERVER_NAME
        && root[key]
            .as_object_mut()
            .and_then(|bucket| bucket.remove(LEGACY_SERVER_NAME))
            .is_some()
    {
        rendered = SettingsJson::new(spec.format, &rendered)?.render(
            spec.format,
            key,
            LEGACY_SERVER_NAME,
            &root,
        )?;
    }
    let backup_path = write_config(path, &rendered)?;

    Ok(McpInstallResult {
        harness_id: spec.id.to_string(),
        harness_name: spec.name.to_string(),
        config_path: path.to_string_lossy().to_string(),
        backup_path,
        installed: true,
        transport: transport.clone(),
        message: format!("Serveur MCP '{}' installé pour {}.", server, spec.name),
    })
}

fn install_toml_mcp(
    spec: &HarnessSpec,
    path: &Path,
    transport: &McpTransport,
    endpoint: &McpEndpointConfig,
) -> AppResult<McpInstallResult> {
    let server = &endpoint.server_name;
    let content = if path.exists() {
        fs::read_to_string(path)?
    } else {
        String::new()
    };
    let mut doc = if content.trim().is_empty() {
        toml_edit::DocumentMut::new()
    } else {
        content.parse::<toml_edit::DocumentMut>().map_err(|e| {
            AppError::invalid(format!("TOML invalide dans {} : {}", path.display(), e))
        })?
    };

    let mut table = toml_edit::Table::new();
    match transport {
        McpTransport::Stdio => {
            table["command"] = toml_edit::value(endpoint.stdio_command.clone());
            let mut arr = toml_edit::Array::new();
            for a in &endpoint.stdio_args {
                arr.push(a.clone());
            }
            table["args"] = toml_edit::value(arr);
        }
        McpTransport::Http => {
            table["url"] = toml_edit::value(endpoint.http_url.clone());
        }
    }

    if let Some(item) = doc.get_mut("mcp_servers") {
        let Some(tbl) = item.as_table_mut() else {
            return Err(AppError::invalid(format!(
                "La table 'mcp_servers' de {} n'est pas une table TOML.",
                path.display()
            )));
        };
        if server == SERVER_NAME {
            tbl.remove(LEGACY_SERVER_NAME);
        }
        tbl.insert(server, toml_edit::Item::Table(table));
    } else {
        let mut top = toml_edit::Table::new();
        top.insert(server, toml_edit::Item::Table(table));
        doc.insert("mcp_servers", toml_edit::Item::Table(top));
    }

    let backup_path = write_config(path, &doc.to_string())?;

    Ok(McpInstallResult {
        harness_id: spec.id.to_string(),
        harness_name: spec.name.to_string(),
        config_path: path.to_string_lossy().to_string(),
        backup_path,
        installed: true,
        transport: transport.clone(),
        message: format!("Serveur MCP '{}' installé pour {}.", server, spec.name),
    })
}

fn install_mcp_to_spec(
    spec: &HarnessSpec,
    transport: McpTransport,
    endpoint: &McpEndpointConfig,
) -> AppResult<McpInstallResult> {
    let Some(path) = spec.mcp_config.as_ref() else {
        return Err(AppError::invalid(format!(
            "{} ne possède pas de configuration MCP.",
            spec.name
        )));
    };
    let mut result = if spec.format == "toml" {
        install_toml_mcp(spec, path, &transport, endpoint)?
    } else {
        let result = install_json_mcp(spec, path, &transport, endpoint)?;
        if endpoint.server_name == SERVER_NAME {
            if let Some(legacy) = legacy_continue(spec) {
                uninstall_mcp_file(&legacy, SERVER_NAME)?;
            }
        }
        result
    };
    if endpoint.server_name == SERVER_NAME {
        if let Err(e) = guide::install(spec) {
            result.message.push_str(&format!(" Guide Skeel : {e}"));
        }
    }
    Ok(result)
}

pub fn install_guides() -> Vec<String> {
    current_specs(&[])
        .iter()
        .filter(|s| inspect_mcp(s, SERVER_NAME).0)
        .filter_map(|s| guide::install(s).err().map(|e| format!("{} · {e}", s.name)))
        .collect()
}

fn uninstall_mcp_from_spec(spec: &HarnessSpec, server_name: &str) -> AppResult<McpInstallResult> {
    let result = uninstall_mcp_file(spec, server_name)?;
    if server_name == SERVER_NAME {
        guide::drop_owner(spec)?;
        if let Some(legacy) = legacy_continue(spec) {
            let old = uninstall_mcp_file(&legacy, server_name)?;
            if result.backup_path.is_none() && old.backup_path.is_some() {
                return Ok(old);
            }
        }
    }
    Ok(result)
}

fn uninstall_mcp_file(spec: &HarnessSpec, server_name: &str) -> AppResult<McpInstallResult> {
    let Some(path) = spec.mcp_config.as_ref() else {
        return Err(AppError::invalid(format!(
            "{} ne possède pas de configuration MCP.",
            spec.name
        )));
    };
    let (installed, transport) = inspect_mcp_file(spec, server_name);
    let transport = transport.unwrap_or(McpTransport::Stdio);
    if !installed {
        return Ok(McpInstallResult {
            harness_id: spec.id.to_string(),
            harness_name: spec.name.to_string(),
            config_path: path.to_string_lossy().to_string(),
            backup_path: None,
            installed: false,
            transport,
            message: format!(
                "Serveur MCP '{}' non installé pour {}.",
                server_name, spec.name
            ),
        });
    }

    let content = fs::read_to_string(path)?;
    let rendered = if spec.format == "toml" {
        let mut doc = content.parse::<toml_edit::DocumentMut>().map_err(|e| {
            AppError::invalid(format!("TOML invalide dans {} : {}", path.display(), e))
        })?;
        if let Some(tbl) = doc.get_mut("mcp_servers").and_then(|i| i.as_table_mut()) {
            for name in server_names(server_name) {
                tbl.remove(name);
            }
        }
        doc.to_string()
    } else {
        let mut root = SettingsJson::new(spec.format, &content)?.parse()?;
        let key = json_root_key(spec.format);
        let mut rendered = content;
        for name in server_names(server_name) {
            if root[key]
                .as_object_mut()
                .and_then(|bucket| bucket.remove(name))
                .is_some()
            {
                rendered = SettingsJson::new(spec.format, &rendered)?.render(
                    spec.format,
                    key,
                    name,
                    &root,
                )?;
            }
        }
        rendered
    };
    let backup_path = write_config(path, &rendered)?;

    Ok(McpInstallResult {
        harness_id: spec.id.to_string(),
        harness_name: spec.name.to_string(),
        config_path: path.to_string_lossy().to_string(),
        backup_path,
        installed: false,
        transport,
        message: format!(
            "Serveur MCP '{}' désinstallé de {}.",
            server_name, spec.name
        ),
    })
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

pub fn scan_harnesses(store: &SkillStore, extra_dirs: &[String]) -> AppResult<Vec<HarnessStatus>> {
    Ok(scan_specs(store, &current_specs(extra_dirs)))
}

fn scan_specs(store: &SkillStore, specs: &[HarnessSpec]) -> Vec<HarnessStatus> {
    let root = canonicalize_lossy(store.root());
    let mut seen = Discovery::default();
    if let Ok(files) = store.skill_markdowns() {
        for (slug, file) in files {
            if let Some((source, _)) = file.parent().map(crate::store::read_source_metadata) {
                if let Some(path) = source.map(PathBuf::from).filter(|p| p.is_absolute()) {
                    seen.originals
                        .insert(path_key(&canonicalize_lossy(&path)), slug.clone());
                }
            }
            if let Ok(raw) = fs::read(file) {
                seen.by_document
                    .entry(crate::github::source_hash(&raw))
                    .or_default()
                    .push(slug);
            }
        }
    }
    // Attribuer une source partagée au premier client détecté qui la déclare.
    let mut clients: Vec<_> = specs.iter().map(|s| (s, spec_detected(s))).collect();
    clients.sort_by_key(|(_, detected)| !detected);
    let mut out = Vec::new();
    for (spec, detected) in clients {
        let discovered = discover_for_spec(spec, store, &root, &mut seen);
        let (mcp_installed, mcp_transport) = inspect_mcp(spec, SERVER_NAME);
        out.push(HarnessStatus {
            id: spec.id.to_string(),
            name: spec.name.to_string(),
            detected,
            skills_dirs: spec
                .skills_dirs
                .iter()
                .map(|d| d.to_string_lossy().to_string())
                .collect(),
            mcp_config_path: spec
                .mcp_config
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default(),
            mcp_config_format: spec.format.to_string(),
            mcp_installed,
            guide_status: guide::state(spec).into(),
            mcp_transport,
            discovered_skills: discovered,
        });
    }
    out
}

// macOS exposes temporary folders through /var -> /private/var. These tests
// need a real home directory with no symlink ancestors, just like /Users/... .
#[cfg(test)]
fn plain_test_home() -> tempfile::TempDir {
    let path = std::env::temp_dir();
    #[cfg(unix)]
    let path = path.canonicalize().unwrap();
    tempfile::tempdir_in(path).unwrap()
}

pub(crate) fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Les jonctions NTFS sont aussi des points de réanalyse.
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.is_dir() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    meta.is_symlink()
}

fn verify_imported_dir(source: &Path, installed: &Path, top_level: bool) -> AppResult<()> {
    let dest_meta = fs::symlink_metadata(installed)?;
    if !dest_meta.is_dir() || is_link(&dest_meta) {
        return Err(AppError::Forbidden(format!(
            "Destination invalide : {}",
            installed.display()
        )));
    }
    // L'installeur renomme le Markdown principal en SKILL.md, même s'il était seul et nommé autrement.
    let main_md = if top_level {
        find_skill_markdown(source)
    } else {
        None
    };
    let mut main_seen = false;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)?;
        if is_metadata_file(&name.to_string_lossy()) || is_link(&meta) {
            continue;
        }
        if meta.is_dir() {
            if !matches!(
                name.to_str(),
                Some(".git" | "node_modules" | "target" | "__MACOSX")
            ) {
                verify_imported_dir(&path, &installed.join(&name), false)?;
            }
        } else if meta.is_file() {
            let is_main = top_level
                && main_md.as_ref().map_or_else(
                    || {
                        path.extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
                    },
                    |md| md == &path,
                );
            let dest = if is_main {
                if main_seen {
                    return Err(AppError::invalid(
                        "Plusieurs fichiers Markdown principaux après l'import.",
                    ));
                }
                main_seen = true;
                installed.join("SKILL.md")
            } else {
                installed.join(&name)
            };
            let copied = fs::symlink_metadata(&dest).map_err(|err| {
                AppError::not_found(format!(
                    "Copie inaccessible pour {} ({err})",
                    path.display()
                ))
            })?;
            if !copied.is_file() || is_link(&copied) || copied.len() != meta.len() {
                return Err(AppError::invalid(format!(
                    "Copie non conforme : {}",
                    path.display()
                )));
            }
        }
    }
    if top_level && !main_seen {
        return Err(AppError::not_found("Le fichier Markdown source a disparu."));
    }
    Ok(())
}

fn delete_verified_source(path: &Path, original: &Path, installed: &Path) -> AppResult<bool> {
    let meta = fs::symlink_metadata(path)?;
    if is_link(&meta) {
        return Ok(false);
    }
    if meta.is_dir() {
        verify_imported_dir(path, installed, true)?;
    }
    // Recontrôler le chemin après la vérification et ne jamais supprimer la cible canonique.
    if is_link(&fs::symlink_metadata(path)?) {
        return Ok(false);
    }
    if fs::canonicalize(path)? != original {
        return Err(AppError::Forbidden(
            "La source a changé pendant l'import.".to_string(),
        ));
    }
    if meta.is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(true)
}

pub fn import_skills(store: &SkillStore, req: ImportRequest) -> AppResult<ImportReport> {
    let root = fs::canonicalize(store.root())?;
    let mut report = ImportReport::default();
    let mut requested = HashSet::new();
    let mut seen = HashSet::new();

    for raw in &req.skill_paths {
        if raw.trim().is_empty() {
            continue;
        }
        let path: PathBuf = Path::new(raw).components().collect();
        // Le premier import peut avoir déjà supprimé la source avant le second accès.
        if !requested.insert(path_key(&path)) {
            continue;
        }
        let source = fs::symlink_metadata(&path)
            .and_then(|meta| fs::canonicalize(&path).map(|canon| (is_link(&meta), canon)));
        let (source_is_link, canon) = match source {
            Ok(source) => source,
            Err(err) => {
                report.error_count += 1;
                report.items.push(ImportItemOutcome {
                    source_path: raw.clone(),
                    slug: None,
                    status: ImportItemStatus::Error,
                    deleted_source: false,
                    message: format!("Source inaccessible : {err}"),
                });
                continue;
            }
        };
        if !seen.insert(path_key(&canon)) {
            continue;
        }
        if guide::managed(&canon) || canon.is_file() && canon.parent().is_some_and(guide::managed) {
            report.skipped_count += 1;
            report.items.push(ImportItemOutcome {
                source_path: raw.clone(),
                slug: None,
                status: ImportItemStatus::Skipped,
                deleted_source: false,
                message: "Guide Skeel ignoré.".into(),
            });
            continue;
        }
        if is_within(&canon, &root) || is_within(&root, &canon) {
            report.error_count += 1;
            report.items.push(ImportItemOutcome {
                source_path: raw.clone(),
                slug: None,
                status: ImportItemStatus::Error,
                deleted_source: false,
                message: "Import refusé : le chemin source appartient au store Skeel.".to_string(),
            });
            continue;
        }

        let source_label = canon.to_string_lossy().to_string();
        match installer::install_from_local_path_with_source(
            store,
            &canon,
            None,
            req.overwrite,
            &source_label,
        ) {
            Err(AppError::Conflict(msg)) => {
                report.skipped_count += 1;
                report.items.push(ImportItemOutcome {
                    source_path: raw.clone(),
                    slug: None,
                    status: ImportItemStatus::Skipped,
                    deleted_source: false,
                    message: msg,
                });
            }
            Err(err) => {
                report.error_count += 1;
                report.items.push(ImportItemOutcome {
                    source_path: raw.clone(),
                    slug: None,
                    status: ImportItemStatus::Error,
                    deleted_source: false,
                    message: err.to_string(),
                });
            }
            Ok(res) => {
                let verified = store
                    .read_file(&res.slug, None)
                    .is_ok_and(|r| !r.content.trim().is_empty());
                if !verified {
                    report.error_count += 1;
                    report.items.push(ImportItemOutcome {
                        source_path: raw.clone(),
                        slug: Some(res.slug),
                        status: ImportItemStatus::Error,
                        deleted_source: false,
                        message: "Vérification de l'import échouée.".to_string(),
                    });
                    continue;
                }

                let mut deleted_source = false;
                if req.delete_sources && !source_is_link {
                    let installed = store.skill_dir(&res.slug)?;
                    match delete_verified_source(&path, &canon, &installed) {
                        Ok(deleted) => deleted_source = deleted,
                        Err(err) => {
                            report.error_count += 1;
                            report.items.push(ImportItemOutcome {
                                source_path: raw.clone(),
                                slug: Some(res.slug),
                                status: ImportItemStatus::Error,
                                deleted_source: false,
                                message: format!("Importé, mais source non supprimée : {err}"),
                            });
                            continue;
                        }
                    }
                }

                report.imported_count += 1;
                if deleted_source {
                    report.deleted_count += 1;
                }
                report.items.push(ImportItemOutcome {
                    source_path: raw.clone(),
                    slug: Some(res.slug),
                    status: ImportItemStatus::Imported,
                    deleted_source,
                    message: if req.delete_sources && !deleted_source {
                        "Importé, mais source non supprimée (lien symbolique)".to_string()
                    } else {
                        "Import réussi.".to_string()
                    },
                });
            }
        }
    }
    Ok(report)
}

pub fn install_mcp_to_harness(
    harness_id: &str,
    transport: McpTransport,
    endpoint: &McpEndpointConfig,
) -> AppResult<McpInstallResult> {
    let specs = current_specs(&[]);
    let spec = specs
        .iter()
        .find(|s| s.id == harness_id)
        .ok_or_else(|| AppError::not_found(format!("Harness inconnu : {}", harness_id)))?;
    install_mcp_to_spec(spec, transport, endpoint)
}

pub fn uninstall_mcp_from_harness(harness_id: &str) -> AppResult<McpInstallResult> {
    let specs = current_specs(&[]);
    let spec = specs
        .iter()
        .find(|s| s.id == harness_id)
        .ok_or_else(|| AppError::not_found(format!("Harness inconnu : {}", harness_id)))?;
    uninstall_mcp_from_spec(spec, SERVER_NAME)
}

pub fn install_mcp_to_all_detected(
    _store: &SkillStore,
    transport: McpTransport,
    endpoint: &McpEndpointConfig,
) -> AppResult<Vec<McpInstallResult>> {
    let specs = current_specs(&[]);
    let mut results = Vec::new();
    for spec in specs.iter().filter(|s| spec_detected(s)) {
        if spec.mcp_config.is_none() {
            continue;
        }
        match install_mcp_to_spec(spec, transport.clone(), endpoint) {
            Ok(res) => results.push(res),
            Err(err) => results.push(McpInstallResult {
                harness_id: spec.id.to_string(),
                harness_name: spec.name.to_string(),
                config_path: spec
                    .mcp_config
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default(),
                backup_path: None,
                installed: false,
                transport: transport.clone(),
                message: format!("Échec de l'installation : {}", err),
            }),
        }
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::METADATA_FILE;
    use tempfile::tempdir;

    fn make_store(home: &Path) -> SkillStore {
        let root = home.join("skeel-store");
        fs::create_dir_all(&root).unwrap();
        SkillStore::new(root).unwrap()
    }

    fn make_skill_dir(parent: &Path, dir_name: &str, name: &str) -> PathBuf {
        let dir = parent.join(dir_name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            format!(
                "---\nname: {}\ndescription: Skill {}\n---\n\n# {}\n",
                name, name, name
            ),
        )
        .unwrap();
        dir
    }

    #[test]
    fn compare_all_skill_files_and_preserve_sources() {
        let home = tempdir().unwrap();
        let store = make_store(home.path());
        let harness = home.path().join("editor");
        let identical = make_skill_dir(&harness, "same", "same");
        make_skill_dir(store.root(), "same", "same");
        let changed = make_skill_dir(&harness, "changed", "changed");
        make_skill_dir(store.root(), "changed", "changed");
        fs::write(changed.join("notes.txt"), "editor-only").unwrap();
        let name = make_skill_dir(&harness, "other", "other");
        make_skill_dir(store.root(), "other", "other");
        fs::write(
            name.join("SKILL.md"),
            "---\nname: other\n---\n# Different content",
        )
        .unwrap();
        let client = HarnessSpec::client("test", "Editor", "none", None).skills(harness);
        let rows = scan_specs(&store, &[client])
            .pop()
            .unwrap()
            .discovered_skills;
        for (path, expected) in [
            (&identical, "identical"),
            (&changed, "changed"),
            (&name, "nameOnly"),
        ] {
            let item = rows
                .iter()
                .find(|r| canonicalize_lossy(Path::new(&r.source_path)) == canonicalize_lossy(path))
                .unwrap();
            assert_eq!(item.copy_state.as_deref(), Some(expected));
            assert!(path.join("SKILL.md").is_file());
        }
    }

    fn endpoint() -> McpEndpointConfig {
        McpEndpointConfig {
            server_name: SERVER_NAME.to_string(),
            stdio_command: "C:/skeel/skeel.exe".to_string(),
            stdio_args: vec!["--mcp-stdio".to_string()],
            http_url: "http://127.0.0.1:4123/mcp".to_string(),
        }
    }

    fn spec<'a>(specs: &'a [HarnessSpec], id: &str) -> &'a HarnessSpec {
        specs.iter().find(|s| s.id == id).unwrap()
    }

    fn read_json(path: &Path) -> Value {
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn legacy_clients_upgrade_to_one_skeel_server_and_keep_neighbors() {
        let tmp = tempdir().unwrap();
        let specs = specs_for(tmp.path(), Some(&tmp.path().join("config")), None, &[]);
        let clients = specs
            .iter()
            .filter(|s| s.mcp_config.is_some())
            .collect::<Vec<_>>();
        assert_eq!(clients.len(), 21);
        for client in clients {
            let path = client.mcp_config.as_ref().unwrap();
            let mut old = endpoint();
            old.server_name = LEGACY_SERVER_NAME.into();
            let mut other = endpoint();
            other.server_name = "neighbor".into();
            install_mcp_to_spec(client, McpTransport::Http, &other).unwrap();
            install_mcp_to_spec(client, McpTransport::Stdio, &old).unwrap();
            assert_eq!(
                inspect_mcp(client, SERVER_NAME),
                (true, Some(McpTransport::Stdio))
            );
            let before = fs::read(path).unwrap();
            install_mcp_to_spec(client, McpTransport::Http, &endpoint()).unwrap();
            assert_eq!(
                fs::read(path.with_added_extension("skeel.bak")).unwrap(),
                before
            );
            assert_eq!(
                inspect_mcp(client, SERVER_NAME),
                (true, Some(McpTransport::Http))
            );
            assert!(!inspect_mcp(client, LEGACY_SERVER_NAME).0, "{}", client.id);
            install_mcp_to_spec(client, McpTransport::Stdio, &old).unwrap();
            uninstall_mcp_from_spec(client, SERVER_NAME).unwrap();
            assert!(!inspect_mcp(client, SERVER_NAME).0);
            assert!(!inspect_mcp(client, LEGACY_SERVER_NAME).0);
            assert!(inspect_mcp(client, "neighbor").0);
        }
    }

    #[test]
    fn continue_migrates_the_old_drop_in_without_removing_unrelated_entries() {
        let tmp = tempdir().unwrap();
        let specs = specs_for(tmp.path(), None, None, &[]);
        let client = spec(&specs, "continue");
        let old = tmp.path().join(".continue/mcpServers/skillmode.json");
        let original = r#"{"mcpServers":{"skillmode":{"command":"old"},"peer":{"url":"keep"}}}"#;
        write_fixture(&old, original);
        assert_eq!(
            inspect_mcp(client, SERVER_NAME),
            (true, Some(McpTransport::Stdio))
        );
        install_mcp_to_spec(client, McpTransport::Http, &endpoint()).unwrap();
        assert_eq!(
            read_json(&old),
            json!({"mcpServers":{"peer":{"url":"keep"}}})
        );
        assert_eq!(
            fs::read_to_string(old.with_added_extension("skeel.bak")).unwrap(),
            original
        );
        assert_eq!(
            inspect_mcp(client, SERVER_NAME),
            (true, Some(McpTransport::Http))
        );
        write_fixture(&old, original);
        uninstall_mcp_from_spec(client, SERVER_NAME).unwrap();
        assert!(!inspect_mcp(client, SERVER_NAME).0);
        assert_eq!(read_json(&old)["mcpServers"]["peer"]["url"], "keep");
    }

    fn write_fixture(path: &Path, contents: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    #[test]
    fn t3_code_round_trip_preserves_settings_servers_and_backups() {
        let tmp = tempdir().unwrap();
        let specs = specs_for(tmp.path(), None, None, &[]);
        let client = spec(&specs, "t3-code");
        let dir = tmp.path().join(".t3/userdata");
        let config = dir.join("settings.json");
        assert_eq!(client.mcp_config.as_ref(), Some(&config));
        assert!(!spec_detected(client));
        fs::create_dir_all(&dir).unwrap();
        assert!(spec_detected(client));
        let before = json!({
            "theme": "dark",
            "projects": [{"name": "Démo", "pinned": true}],
            "mcpServers": {"other": {"enabled": false, "transport": {"type": "http"}}}
        });
        fs::write(&config, before.to_string()).unwrap();
        let mut ep = endpoint();
        ep.stdio_command = tmp
            .path()
            .join("Program Files/Skeel.exe")
            .display()
            .to_string();
        ep.http_url = "http://127.0.0.1:4891/mcp".into();

        let installed = install_mcp_to_spec(client, McpTransport::Stdio, &ep).unwrap();
        let backup = config.with_added_extension("skeel.bak");
        assert_eq!(
            installed.backup_path.as_deref().map(Path::new),
            Some(backup.as_path())
        );
        assert_eq!(fs::read_to_string(&backup).unwrap(), before.to_string());
        let mut expected = before.clone();
        expected["mcpServers"][SERVER_NAME] = json!({
            "enabled": true,
            "transport": {"type": "stdio", "command": ep.stdio_command, "args": ["--mcp-stdio"], "env": []}
        });
        assert_eq!(read_json(&config), expected);
        assert_eq!(
            inspect_mcp(client, SERVER_NAME),
            (true, Some(McpTransport::Stdio))
        );

        install_mcp_to_spec(client, McpTransport::Http, &ep).unwrap();
        assert_eq!(read_json(&backup), expected);
        expected["mcpServers"][SERVER_NAME] = json!({
            "enabled": true,
            "transport": {"type": "http", "url": ep.http_url, "headers": []}
        });
        assert_eq!(read_json(&config), expected);
        assert_eq!(
            inspect_mcp(client, SERVER_NAME),
            (true, Some(McpTransport::Http))
        );
        uninstall_mcp_from_spec(client, SERVER_NAME).unwrap();
        assert_eq!(read_json(&backup), expected);
        assert_eq!(read_json(&config), before);
        assert_eq!(inspect_mcp(client, SERVER_NAME), (false, None));
    }

    #[test]
    fn t3_code_ignores_disabled_and_unrecognized_transports_and_rejects_bad_settings() {
        let tmp = tempdir().unwrap();
        let specs = specs_for(tmp.path(), None, None, &[]);
        let client = spec(&specs, "t3-code");
        let path = client.mcp_config.as_ref().unwrap();
        let mut settings = json!({"mcpServers":{"skeel":{"transport":{"type":"http"}}}});
        write_fixture(path, &settings.to_string());
        assert_eq!(
            inspect_mcp(client, SERVER_NAME),
            (true, Some(McpTransport::Http))
        );
        settings["mcpServers"][SERVER_NAME]["enabled"] = json!(false);
        write_fixture(path, &settings.to_string());
        assert_eq!(inspect_mcp(client, SERVER_NAME), (false, None));
        settings["mcpServers"][SERVER_NAME] = json!({"url": "ignored", "transport":{"type":"sse"}});
        write_fixture(path, &settings.to_string());
        assert_eq!(inspect_mcp(client, SERVER_NAME), (false, None));
        for invalid in [r#"{"mcpServers":[]}"#, "{"] {
            write_fixture(path, invalid);
            assert!(install_mcp_to_spec(client, McpTransport::Http, &endpoint()).is_err());
            assert_eq!(fs::read_to_string(path).unwrap(), invalid);
            assert!(!path.with_added_extension("skeel.bak").exists());
        }
    }

    #[test]
    fn t3_code_edits_only_the_target_entry_even_with_nested_settings() {
        let tmp = tempdir().unwrap();
        let specs = specs_for(tmp.path(), None, None, &[]);
        let client = spec(&specs, "t3-code");
        let path = client.mcp_config.as_ref().unwrap();
        let unrelated =
            r#""id": 123456789012345678901234, "layout" : [{ "mcpServers": "untouched" }]"#;
        let peer = r#""other" : { "url": "https://example.test/a,b" }"#;
        let entry = r#""skeel": {"transport":{"type":"stdio"}}"#;
        for servers in [
            format!("{peer}, {entry}"),
            format!("{entry}, {peer}"),
            format!("{peer},{entry},\"tail\":false"),
        ] {
            let before = format!("{{{unrelated}, \"mcpServers\": {{{servers}}}}}");
            write_fixture(path, &before);
            install_mcp_to_spec(client, McpTransport::Http, &endpoint()).unwrap();
            let changed = fs::read_to_string(path).unwrap();
            assert!(changed.contains(unrelated) && changed.contains(peer));
            assert_eq!(
                inspect_mcp(client, SERVER_NAME),
                (true, Some(McpTransport::Http))
            );
            uninstall_mcp_from_spec(client, SERVER_NAME).unwrap();
            let after = fs::read_to_string(path).unwrap();
            assert!(after.contains(unrelated) && after.contains(peer));
            assert!(read_json(path)["mcpServers"].get(SERVER_NAME).is_none());
        }
    }

    #[test]
    fn zed_preserves_jsonc_comments_trailing_commas_and_urls() {
        let tmp = tempdir().unwrap();
        let specs = specs_for(tmp.path(), Some(&tmp.path().join("platform")), None, &[]);
        let client = spec(&specs, "zed");
        let config = client.mcp_config.as_ref().unwrap();
        let header = "// Réglages Zed\r\n{\r\n  \"theme\": \"a\\\"//b/*c*/\",";
        let other = r#""other": {"url": "https://example.test/mcp",},"#;
        let before = format!("{header}\n  \"context_servers\": {{ /* garder */ {other} }},\n}}");
        write_fixture(config, &before);
        for transport in [McpTransport::Stdio, McpTransport::Http] {
            install_mcp_to_spec(client, transport.clone(), &endpoint()).unwrap();
            assert_eq!(inspect_mcp(client, SERVER_NAME), (true, Some(transport)));
        }
        uninstall_mcp_from_spec(client, SERVER_NAME).unwrap();
        let after = fs::read_to_string(config).unwrap();
        assert!(after.starts_with(header));
        assert!(after.contains("/* garder */") && after.contains(other));
        assert!(!after.contains(SERVER_NAME));
        write_fixture(
            config,
            r#"{"context_servers":{"skeel":{"url":"http://localhost"}, /* ok */ },}"#,
        );
        uninstall_mcp_from_spec(client, SERVER_NAME).unwrap();
        assert_eq!(
            fs::read_to_string(config).unwrap(),
            r#"{"context_servers":{ /* ok */ },}"#
        );
        for invalid in ["{/* not closed", "{,}", r#"{"bad": [ , ]}"#] {
            write_fixture(config, invalid);
            assert!(install_mcp_to_spec(client, McpTransport::Stdio, &endpoint()).is_err());
            assert_eq!(fs::read_to_string(config).unwrap(), invalid);
        }
    }

    #[test]
    fn zed_and_amp_use_their_own_keys_and_preserve_unrelated_servers() {
        let tmp = tempdir().unwrap();
        let cfg = tmp.path().join("platform");
        let specs = specs_for(tmp.path(), Some(&cfg), None, &[]);
        let zed = if cfg!(windows) {
            cfg.join("Zed")
        } else {
            tmp.path().join(".config/zed")
        };
        let ep = endpoint();
        for (id, dir, key) in [
            ("zed", zed, "context_servers"),
            ("amp", tmp.path().join(".config/amp"), "amp.mcpServers"),
        ] {
            let client = spec(&specs, id);
            let config = dir.join("settings.json");
            assert_eq!(client.mcp_config.as_ref(), Some(&config));
            assert!(!spec_detected(client));
            fs::create_dir_all(&dir).unwrap();
            assert!(spec_detected(client));
            let before = json!({"theme":"light", "mcpServers":{"other":{}}, (key):{"keep":{"command":"other"}}});
            fs::write(&config, before.to_string()).unwrap();
            let mut expected = before.clone();
            for transport in [McpTransport::Stdio, McpTransport::Http] {
                install_mcp_to_spec(client, transport.clone(), &ep).unwrap();
                let mut entry = match transport {
                    McpTransport::Stdio => json!({"command":ep.stdio_command,"args":ep.stdio_args}),
                    McpTransport::Http => json!({"url":ep.http_url}),
                };
                if id == "zed" {
                    entry["source"] = json!("custom");
                    if transport == McpTransport::Stdio {
                        entry["env"] = json!({});
                    }
                }
                expected[key][SERVER_NAME] = entry;
                assert_eq!(read_json(&config), expected);
                assert_eq!(inspect_mcp(client, SERVER_NAME), (true, Some(transport)));
            }
            uninstall_mcp_from_spec(client, SERVER_NAME).unwrap();
            assert_eq!(read_json(&config), before);
        }
    }

    #[test]
    fn vscode_extensions_have_separate_skills_and_mcp_settings() {
        let tmp = tempdir().unwrap();
        let home = tmp.path();
        let cfg = home.join("platform");
        let specs = specs_for(home, Some(&cfg), None, &[]);
        assert!(!specs.iter().any(|s| s.id == "cline-roo"));
        for (id, base, extension, filename) in [
            (
                "cline",
                ".cline",
                "saoudrizwan.claude-dev",
                "cline_mcp_settings.json",
            ),
            (
                "roo-code",
                ".roo",
                "rooveterinaryinc.roo-cline",
                "mcp_settings.json",
            ),
            (
                "kilo-code",
                ".kilocode",
                "kilocode.kilo-code",
                "mcp_settings.json",
            ),
        ] {
            let client = spec(&specs, id);
            let storage = cfg.join("Code/User/globalStorage").join(extension);
            let config = storage.join("settings").join(filename);
            assert_eq!(client.mcp_config.as_ref(), Some(&config));
            assert_eq!(client.skills_dirs, [home.join(base).join("skills")]);
            assert!(!spec_detected(client));
            fs::create_dir_all(&storage).unwrap();
            assert!(spec_detected(client));
            fs::remove_dir(&storage).unwrap();
            fs::create_dir(home.join(base)).unwrap();
            assert!(spec_detected(client));
            install_mcp_to_spec(client, McpTransport::Stdio, &endpoint()).unwrap();
            assert_eq!(
                read_json(&config)["mcpServers"][SERVER_NAME]["args"],
                json!(["--mcp-stdio"])
            );
            install_mcp_to_spec(client, McpTransport::Http, &endpoint()).unwrap();
            assert_eq!(
                read_json(&config)["mcpServers"][SERVER_NAME]["url"],
                endpoint().http_url
            );
            assert_eq!(
                inspect_mcp(client, SERVER_NAME),
                (true, Some(McpTransport::Http))
            );
            uninstall_mcp_from_spec(client, SERVER_NAME).unwrap();
            assert!(read_json(&config)["mcpServers"].get(SERVER_NAME).is_none());
        }
    }

    #[test]
    fn home_json_clients_register_both_transports_and_remove_only_skeel() {
        let tmp = tempdir().unwrap();
        let home = tmp.path();
        let specs = specs_for(home, Some(&home.join("platform")), None, &[]);
        assert_eq!(specs.iter().filter(|s| s.mcp_config.is_some()).count(), 21);
        for (id, config, skills) in [
            (
                "gemini-cli",
                ".gemini/settings.json",
                Some(".gemini/skills"),
            ),
            (
                "copilot-cli",
                ".copilot/mcp-config.json",
                Some(".copilot/skills"),
            ),
            ("kiro", ".kiro/settings/mcp.json", Some(".kiro/skills")),
            ("trae", ".trae/mcp.json", Some(".trae/skills")),
            ("factory", ".factory/mcp.json", Some(".factory/skills")),
            ("amazon-q", ".aws/amazonq/mcp.json", None),
        ] {
            let client = spec(&specs, id);
            let path = home.join(config);
            assert_eq!(client.mcp_config.as_ref(), Some(&path));
            assert_eq!(
                client.skills_dirs,
                skills.map(|s| home.join(s)).into_iter().collect::<Vec<_>>()
            );
            assert_eq!(client.format, "json");
            assert!(!spec_detected(client));
            let before = json!({"unrelated": 42, "mcpServers":{"other": {}}});
            write_fixture(&path, &before.to_string());
            assert!(spec_detected(client));
            install_mcp_to_spec(client, McpTransport::Stdio, &endpoint()).unwrap();
            assert_eq!(
                read_json(&path)["mcpServers"][SERVER_NAME]["command"],
                endpoint().stdio_command
            );
            assert_eq!(
                inspect_mcp(client, SERVER_NAME),
                (true, Some(McpTransport::Stdio))
            );
            install_mcp_to_spec(client, McpTransport::Http, &endpoint()).unwrap();
            let url_key = if id == "gemini-cli" { "httpUrl" } else { "url" };
            assert_eq!(
                read_json(&path)["mcpServers"][SERVER_NAME][url_key],
                endpoint().http_url
            );
            assert_eq!(
                inspect_mcp(client, SERVER_NAME),
                (true, Some(McpTransport::Http))
            );
            uninstall_mcp_from_spec(client, SERVER_NAME).unwrap();
            assert_eq!(read_json(&path), before);
        }
    }

    #[test]
    fn copilot_home_override_and_trae_platform_precedence() {
        let tmp = tempdir().unwrap();
        let home = tmp.path();
        let cfg = home.join("platform");
        let custom = home.join("custom Copilot");
        let platform_trae = cfg.join("Trae/User/mcp.json");
        let primary = home.join(".trae/mcp.json");
        write_fixture(&platform_trae, "{}");
        let specs = specs_for(home, Some(&cfg), Some(&custom), &[]);
        let copilot = spec(&specs, "copilot-cli");
        assert_eq!(copilot.skills_dirs, [custom.join("skills")]);
        assert_eq!(copilot.mcp_config, Some(custom.join("mcp-config.json")));
        fs::create_dir_all(home.join(".copilot")).unwrap();
        assert!(!spec_detected(copilot));
        fs::create_dir(&custom).unwrap();
        assert!(spec_detected(copilot));
        assert_eq!(spec(&specs, "trae").mcp_config, Some(platform_trae));
        write_fixture(&primary, "{}");
        let specs = specs_for(home, Some(&cfg), None, &[]);
        assert_eq!(spec(&specs, "trae").mcp_config, Some(primary));
    }

    #[test]
    fn continue_only_updates_its_drop_in_and_never_touches_yaml() {
        let tmp = tempdir().unwrap();
        let home = tmp.path();
        let specs = specs_for(home, None, None, &[]);
        let client = spec(&specs, "continue");
        assert!(client.skills_dirs.is_empty());
        let yaml = home.join(".continue/config.yaml");
        let drop_in = home.join(".continue/mcpServers/skeel.json");
        let original = "# keep\nname: Local\n";
        write_fixture(&yaml, original);
        assert!(spec_detected(client));
        install_mcp_to_spec(client, McpTransport::Stdio, &endpoint()).unwrap();
        let installed = read_json(&drop_in);
        assert_eq!(
            installed["mcpServers"][SERVER_NAME]["args"][0],
            "--mcp-stdio"
        );
        let removed = uninstall_mcp_from_spec(client, SERVER_NAME).unwrap();
        assert_eq!(
            read_json(Path::new(&removed.backup_path.unwrap())),
            installed
        );
        assert!(read_json(&drop_in)["mcpServers"].get(SERVER_NAME).is_none());
        let before = json!({"version":1,"mcpServers":{"keep":{"command":"other"}}});
        fs::write(&drop_in, before.to_string()).unwrap();
        install_mcp_to_spec(client, McpTransport::Http, &endpoint()).unwrap();
        assert_eq!(
            inspect_mcp(client, SERVER_NAME),
            (true, Some(McpTransport::Http))
        );
        uninstall_mcp_from_spec(client, SERVER_NAME).unwrap();
        assert_eq!(read_json(&drop_in), before);
        assert_eq!(fs::read_to_string(yaml).unwrap(), original);
    }

    #[test]
    fn shared_and_linked_skills_dirs_are_scanned_and_imported_once_even_with_deletion() {
        let tmp = tempdir().unwrap();
        let home = tmp.path();
        let store = make_store(home);
        let cfg = home.join("platform");
        let gemini = home.join(".gemini/skills");
        let copilot = home.join(".copilot/skills");
        make_skill_dir(&gemini, "alpha", "Alpha");
        make_skill_dir(&copilot, "beta", "Beta");
        let linked = home.join("shared");
        crate::store::tests::link_dir(&gemini, &linked);
        let specs = specs_for(home, Some(&cfg), None, &[linked.display().to_string()]);
        // Les dossiers de skills seuls ne justifient pas de créer une config chez l'autre client.
        assert!(!spec_detected(spec(&specs, "antigravity")));
        assert!(!spec_detected(spec(&specs, "gemini-cli")));
        assert!(!spec_detected(spec(&specs, "vscode")));
        write_fixture(&home.join(".gemini/settings.json"), "{}");
        let statuses = scan_specs(&store, &specs);
        let sources: Vec<_> = statuses.iter().flat_map(|s| &s.discovered_skills).collect();
        assert_eq!(sources.len(), 2);
        assert!(sources.iter().any(|s| s.harness_id == "gemini-cli"));
        assert!(sources.iter().any(|s| s.harness_id == "copilot-cli"));

        fs::create_dir_all(cfg.join("Code/User")).unwrap();
        fs::create_dir_all(home.join(".gemini/antigravity")).unwrap();
        let mut paths: Vec<_> = scan_specs(&store, &specs)
            .into_iter()
            .flat_map(|s| s.discovered_skills)
            .map(|s| s.source_path)
            .collect();
        assert_eq!(paths.len(), 2);
        paths.extend_from_within(..);
        let report = import_skills(
            &store,
            ImportRequest {
                skill_paths: paths,
                delete_sources: true,
                overwrite: false,
            },
        )
        .unwrap();
        assert_eq!((report.imported_count, report.deleted_count), (2, 2));
        assert_eq!((report.skipped_count, report.error_count), (0, 0));
        assert!(store.has_skill("alpha") && store.has_skill("beta"));
        assert!(linked.is_dir());
    }

    #[test]
    fn claude_code_requires_its_own_config_or_directory() {
        let home = tempdir().unwrap();
        let specs = specs_for(home.path(), None, None, &[]);
        let claude = spec(&specs, "claude-code");
        assert!(!spec_detected(claude));
        let config = home.path().join(".claude.json");
        fs::write(&config, "{}").unwrap();
        assert!(spec_detected(claude));
        fs::remove_file(config).unwrap();
        fs::create_dir(home.path().join(".claude")).unwrap();
        assert!(spec_detected(claude));
    }

    #[test]
    fn config_replacement_preserves_backup_and_never_truncates_an_existing_temp_file() {
        let tmp = tempdir().unwrap();
        let config = tmp.path().join("client.json");
        let staging = tmp.path().join("client.json.skeel.tmp");
        let backup = tmp.path().join("client.json.skeel.bak");
        assert!(write_config(&config, "original").unwrap().is_none());
        fs::write(&staging, "en cours").unwrap();
        assert!(write_config(&config, "nouveau").is_err());
        assert_eq!(fs::read_to_string(&config).unwrap(), "original");
        assert_eq!(fs::read_to_string(&staging).unwrap(), "en cours");
        fs::remove_file(&staging).unwrap();
        let saved = write_config(&config, "nouveau").unwrap().unwrap();
        assert_eq!(Path::new(&saved), backup);
        assert_eq!(fs::read_to_string(&backup).unwrap(), "original");
        assert_eq!(fs::read_to_string(&config).unwrap(), "nouveau");
        assert!(!staging.exists());
        assert!(!backup.with_added_extension("skeel.tmp").exists());
    }

    #[test]
    fn failed_replacement_keeps_the_existing_configuration() {
        let tmp = tempdir().unwrap();
        let config = tmp.path().join("config.toml");
        fs::write(&config, "original = true\n").unwrap();
        // Une sauvegarde impossible doit bloquer tout remplacement.
        let backup = config.with_added_extension("skeel.bak");
        fs::create_dir(&backup).unwrap();
        assert!(write_config(&config, "original = false\n").is_err());
        assert_eq!(fs::read_to_string(&config).unwrap(), "original = true\n");
        assert!(!backup.with_added_extension("skeel.tmp").exists());
    }

    #[cfg(windows)]
    #[test]
    fn locked_windows_config_keeps_both_original_and_backup_on_rename_error() {
        use std::os::windows::fs::OpenOptionsExt;
        let tmp = tempdir().unwrap();
        let config = tmp.path().join("config.toml");
        fs::write(&config, "original = true\n").unwrap();
        let _lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&config)
            .unwrap();
        assert!(write_config(&config, "original = false\n").is_err());
        assert_eq!(fs::read_to_string(&config).unwrap(), "original = true\n");
        assert_eq!(
            fs::read_to_string(config.with_added_extension("skeel.bak")).unwrap(),
            "original = true\n"
        );
        assert!(!config.with_added_extension("skeel.tmp").exists());
    }

    #[test]
    fn discovery_finds_dirs_and_markdown_only() {
        let tmp = tempdir().unwrap();
        let home = tmp.path();
        let skills = home.join(".claude/skills");
        make_skill_dir(&skills, "alpha", "Alpha");
        fs::write(
            skills.join("beta.md"),
            "---\nname: Beta\ndescription: B\n---\nbody",
        )
        .unwrap();
        fs::write(skills.join("README.md"), "readme").unwrap();
        let store = make_store(home);
        let specs = specs_for(home, None, None, &[]);
        let found = discover_for_spec(
            spec(&specs, "claude-code"),
            &store,
            &canonicalize_lossy(store.root()),
            &mut Discovery::default(),
        );
        assert_eq!(found.len(), 2);
        let alpha = found.iter().find(|s| s.name == "Alpha").unwrap();
        let beta = found.iter().find(|s| s.name == "Beta").unwrap();
        assert!(alpha.is_directory);
        assert!(!alpha.already_in_store);
        assert!(!beta.is_directory);
        assert!(!found.iter().any(|s| s.name.contains("README")));
    }

    #[test]
    fn importing_a_discovered_link_never_deletes_the_link_or_its_target() {
        let tmp = tempdir().unwrap();
        let store = make_store(tmp.path());
        let target = make_skill_dir(tmp.path(), "original", "Linked");
        let skills = tmp.path().join(".claude/skills");
        fs::create_dir_all(&skills).unwrap();
        let link = skills.join("linked");
        crate::store::tests::link_dir(&target, &link);
        let specs = specs_for(tmp.path(), None, None, &[]);
        let found = discover_for_spec(
            spec(&specs, "claude-code"),
            &store,
            &store.root().canonicalize().unwrap(),
            &mut Discovery::default(),
        );
        assert_eq!(found.len(), 1);
        assert_eq!(Path::new(&found[0].source_path), link);
        let report = import_skills(
            &store,
            ImportRequest {
                skill_paths: vec![found[0].source_path.clone()],
                delete_sources: true,
                overwrite: false,
            },
        )
        .unwrap();
        assert_eq!(report.imported_count, 1);
        assert_eq!(report.deleted_count, 0);
        assert!(!report.items[0].deleted_source);
        assert_eq!(
            report.items[0].message,
            "Importé, mais source non supprimée (lien symbolique)"
        );
        assert!(store.has_skill("linked"));
        assert!(link.join("SKILL.md").is_file());
        assert!(target.join("SKILL.md").is_file());
    }

    #[test]
    fn missing_or_truncated_nested_files_prevent_source_deletion() {
        let tmp = tempdir().unwrap();
        let src = make_skill_dir(tmp.path(), "source", "Sample");
        let dest = make_skill_dir(tmp.path(), "copy", "Sample");
        let original = src.canonicalize().unwrap();
        for dir in [&src, &dest] {
            fs::create_dir_all(dir.join("docs/nested")).unwrap();
        }
        let extra = "docs/nested/data.bin";
        fs::write(src.join(extra), [0, 1, 2, 255]).unwrap();
        assert!(delete_verified_source(&src, &original, &dest).is_err());
        fs::write(dest.join(extra), [0, 1]).unwrap();
        assert!(delete_verified_source(&src, &original, &dest).is_err());
        assert_eq!(fs::read(src.join(extra)).unwrap(), [0, 1, 2, 255]);
        fs::copy(src.join(extra), dest.join(extra)).unwrap();
        assert!(delete_verified_source(&src, &original, &dest).unwrap());
        assert!(!src.exists());
    }

    #[test]
    fn import_verifies_a_single_renamed_markdown_and_its_references() {
        let tmp = tempdir().unwrap();
        let store = make_store(tmp.path());
        let src = tmp.path().join("incoming");
        fs::create_dir_all(src.join("references")).unwrap();
        fs::write(src.join("guide.md"), "# My Guide\n").unwrap();
        fs::write(src.join("references/extra.md"), "extra").unwrap();
        let report = import_skills(
            &store,
            ImportRequest {
                skill_paths: vec![src.to_string_lossy().into_owned()],
                delete_sources: true,
                overwrite: false,
            },
        )
        .unwrap();
        assert_eq!(report.deleted_count, 1, "{report:?}");
        assert!(!src.exists());
        let slug = report.items[0].slug.as_deref().unwrap();
        assert_eq!(store.read_file(slug, None).unwrap().content, "# My Guide\n");
        assert_eq!(
            store
                .read_file(slug, Some("references/extra.md"))
                .unwrap()
                .content,
            "extra"
        );
    }

    #[test]
    fn import_deletes_source_only_after_verification() {
        let tmp = tempdir().unwrap();
        let store = make_store(tmp.path());
        let src = make_skill_dir(&tmp.path().join("incoming"), "gamma", "Gamma");
        fs::create_dir_all(src.join("scripts")).unwrap();
        fs::write(src.join("scripts/hello.js"), "1 + 1").unwrap();
        fs::create_dir_all(src.join(".git")).unwrap();
        fs::write(src.join(".git/config"), "ignored").unwrap();
        fs::write(src.join(METADATA_FILE), "ignored").unwrap();
        let report = import_skills(
            &store,
            ImportRequest {
                skill_paths: vec![src.to_string_lossy().to_string()],
                delete_sources: true,
                overwrite: false,
            },
        )
        .unwrap();
        assert_eq!(report.imported_count, 1);
        assert_eq!(report.deleted_count, 1);
        assert!(report.items[0].deleted_source);
        assert_eq!(report.items[0].status, ImportItemStatus::Imported);
        assert!(!src.exists());
        assert!(store.has_skill("gamma"));
        assert_eq!(
            store
                .read_file("gamma", Some("scripts/hello.js"))
                .unwrap()
                .content,
            "1 + 1"
        );
    }

    #[test]
    fn import_keeps_source_when_delete_sources_false() {
        let tmp = tempdir().unwrap();
        let store = make_store(tmp.path());
        let src = make_skill_dir(&tmp.path().join("incoming"), "delta", "Delta");
        let report = import_skills(
            &store,
            ImportRequest {
                skill_paths: vec![src.to_string_lossy().to_string()],
                delete_sources: false,
                overwrite: false,
            },
        )
        .unwrap();
        assert_eq!(report.imported_count, 1);
        assert_eq!(report.deleted_count, 0);
        assert!(!report.items[0].deleted_source);
        assert!(src.exists());
    }

    #[test]
    fn conflict_is_skipped_and_source_is_never_deleted() {
        let tmp = tempdir().unwrap();
        let store = make_store(tmp.path());
        let src = make_skill_dir(&tmp.path().join("incoming"), "epsilon", "Epsilon");
        let path = src.to_string_lossy().to_string();
        import_skills(
            &store,
            ImportRequest {
                skill_paths: vec![path.clone()],
                delete_sources: false,
                overwrite: false,
            },
        )
        .unwrap();
        let report = import_skills(
            &store,
            ImportRequest {
                skill_paths: vec![path],
                delete_sources: true,
                overwrite: false,
            },
        )
        .unwrap();
        assert_eq!(report.skipped_count, 1);
        assert_eq!(report.imported_count, 0);
        assert_eq!(report.deleted_count, 0);
        assert_eq!(report.items[0].status, ImportItemStatus::Skipped);
        assert!(!report.items[0].deleted_source);
        assert!(src.exists());
    }

    #[test]
    fn import_refuses_paths_inside_or_ancestor_of_store() {
        let tmp = tempdir().unwrap();
        let store = make_store(tmp.path());
        let inner = make_skill_dir(store.root(), "zeta", "Zeta");
        let report = import_skills(
            &store,
            ImportRequest {
                skill_paths: vec![
                    store.root().to_string_lossy().to_string(),
                    inner.to_string_lossy().to_string(),
                    tmp.path().to_string_lossy().to_string(),
                ],
                delete_sources: true,
                overwrite: true,
            },
        )
        .unwrap();
        assert_eq!(report.imported_count, 0);
        assert_eq!(report.error_count, 3);
        assert!(inner.exists());
    }

    #[test]
    fn json_mcp_install_inspect_uninstall_with_backup() {
        let tmp = tempdir().unwrap();
        let home = tmp.path();
        let cfg = home.join(".claude.json");
        fs::write(&cfg, "{\"theme\": \"dark\"}\n").unwrap();
        let specs = specs_for(home, None, None, &[]);
        let claude = spec(&specs, "claude-code");

        let res = install_mcp_to_spec(claude, McpTransport::Stdio, &endpoint()).unwrap();
        assert!(res.installed);
        let bak = res.backup_path.clone().unwrap();
        assert!(Path::new(&bak).exists());
        let json: Value = serde_json::from_str(&fs::read_to_string(&cfg).unwrap()).unwrap();
        assert_eq!(json["theme"], "dark");
        assert_eq!(json["mcpServers"]["skeel"]["command"], "C:/skeel/skeel.exe");
        assert_eq!(json["mcpServers"]["skeel"]["args"][0], "--mcp-stdio");
        let (installed, transport) = inspect_mcp(claude, SERVER_NAME);
        assert!(installed);
        assert_eq!(transport, Some(McpTransport::Stdio));

        let res = uninstall_mcp_from_spec(claude, SERVER_NAME).unwrap();
        assert!(!res.installed);
        assert!(res.backup_path.is_some());
        let json: Value = serde_json::from_str(&fs::read_to_string(&cfg).unwrap()).unwrap();
        assert_eq!(json["theme"], "dark");
        assert!(json["mcpServers"].get("skeel").is_none());
        assert!(!inspect_mcp(claude, SERVER_NAME).0);
    }

    #[test]
    fn opencode_mcp_install_and_uninstall() {
        let tmp = tempdir().unwrap();
        let home = tmp.path();
        let specs = specs_for(home, None, None, &[]);
        let oc = spec(&specs, "opencode");

        let res = install_mcp_to_spec(oc, McpTransport::Http, &endpoint()).unwrap();
        assert!(res.installed);
        let cfg = home.join(".config/opencode/opencode.json");
        let json: Value = serde_json::from_str(&fs::read_to_string(&cfg).unwrap()).unwrap();
        assert_eq!(json["mcp"]["skeel"]["type"], "remote");
        assert_eq!(json["mcp"]["skeel"]["url"], "http://127.0.0.1:4123/mcp");
        assert_eq!(json["mcp"]["skeel"]["enabled"], true);
        assert_eq!(
            inspect_mcp(oc, SERVER_NAME),
            (true, Some(McpTransport::Http))
        );

        let res = uninstall_mcp_from_spec(oc, SERVER_NAME).unwrap();
        assert!(!res.installed);
        let json: Value = serde_json::from_str(&fs::read_to_string(&cfg).unwrap()).unwrap();
        assert!(json["mcp"].get("skeel").is_none());
        assert!(!inspect_mcp(oc, SERVER_NAME).0);
    }

    #[test]
    fn vscode_mcp_install_and_uninstall() {
        let tmp = tempdir().unwrap();
        let home = tmp.path();
        let cfg_dir = home.join("AppData/Roaming");
        let specs = specs_for(home, Some(&cfg_dir), None, &[]);
        let vs = spec(&specs, "vscode");

        let res = install_mcp_to_spec(vs, McpTransport::Stdio, &endpoint()).unwrap();
        assert!(res.installed);
        let cfg = cfg_dir.join("Code/User/mcp.json");
        let json: Value = serde_json::from_str(&fs::read_to_string(&cfg).unwrap()).unwrap();
        assert_eq!(json["servers"]["skeel"]["type"], "stdio");
        assert_eq!(json["servers"]["skeel"]["command"], "C:/skeel/skeel.exe");
        assert_eq!(json["servers"]["skeel"]["args"][0], "--mcp-stdio");
        assert_eq!(
            inspect_mcp(vs, SERVER_NAME),
            (true, Some(McpTransport::Stdio))
        );

        uninstall_mcp_from_spec(vs, SERVER_NAME).unwrap();
        let json: Value = serde_json::from_str(&fs::read_to_string(&cfg).unwrap()).unwrap();
        assert!(json["servers"].get("skeel").is_none());
        assert!(!inspect_mcp(vs, SERVER_NAME).0);
    }

    #[test]
    fn codex_toml_install_preserves_comments_and_uninstalls() {
        let tmp = tempdir().unwrap();
        let home = tmp.path();
        let cfg = home.join(".codex/config.toml");
        fs::create_dir_all(cfg.parent().unwrap()).unwrap();
        fs::write(
            &cfg,
            "# user comment\ntheme = \"dark\"\n\n# keep me\nmodel = \"o3\"\n",
        )
        .unwrap();
        let specs = specs_for(home, None, None, &[]);
        let codex = spec(&specs, "codex");

        let res = install_mcp_to_spec(codex, McpTransport::Stdio, &endpoint()).unwrap();
        assert!(res.installed);
        assert!(res
            .backup_path
            .as_ref()
            .map(|b| Path::new(b).exists())
            .unwrap_or(false));
        let content = fs::read_to_string(&cfg).unwrap();
        assert!(content.contains("# user comment"));
        assert!(content.contains("# keep me"));
        assert!(content.contains("[mcp_servers.skeel]"));
        assert!(content.contains("command = \"C:/skeel/skeel.exe\""));
        assert!(content.contains("--mcp-stdio"));
        assert_eq!(
            inspect_mcp(codex, SERVER_NAME),
            (true, Some(McpTransport::Stdio))
        );

        let res = uninstall_mcp_from_spec(codex, SERVER_NAME).unwrap();
        assert!(!res.installed);
        let content = fs::read_to_string(&cfg).unwrap();
        assert!(content.contains("# user comment"));
        assert!(content.contains("# keep me"));
        assert!(!content.contains("[mcp_servers.skeel]"));
        assert!(!inspect_mcp(codex, SERVER_NAME).0);
    }
}
