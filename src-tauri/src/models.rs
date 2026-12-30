use serde::{Deserialize, Serialize, Serializer};

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum McpTransport {
    Stdio,
    Http,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillMeta {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub tags: Vec<String>,
    #[serde(default)]
    pub inferred_tags: Vec<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub estimated_tokens: u64,
    pub path: String,
    pub files: Vec<String>,
    pub scripts: Vec<String>,
    pub source: Option<String>,
    pub installed_at: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSearchResult {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub tags: Vec<String>,
    pub score: f64,
    pub snippet: String,
    pub files: Vec<String>,
    pub scripts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillReadResult {
    pub skill: String,
    pub path: String,
    pub content: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub estimated_tokens: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallRequest {
    pub source: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub files_count: usize,
    pub path: String,
    pub overwritten: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallResult {
    pub slug: String,
    pub removed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteRequest {
    pub code: String,
    #[serde(default)]
    pub skill: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteResult {
    pub ok: bool,
    pub result: serde_json::Value,
    pub logs: Vec<String>,
    pub duration_ms: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredSkill {
    pub name: String,
    pub slug: String,
    pub description: String,
    pub source_path: String,
    pub harness_id: String,
    pub harness_name: String,
    pub is_directory: bool,
    pub already_in_store: bool,
    pub copy_state: Option<String>,
    pub stored_slug: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessStatus {
    pub id: String,
    pub name: String,
    pub detected: bool,
    pub skills_dirs: Vec<String>,
    pub mcp_config_path: String,
    pub mcp_config_format: String,
    pub mcp_installed: bool,
    pub guide_status: String,
    pub mcp_transport: Option<McpTransport>,
    pub discovered_skills: Vec<DiscoveredSkill>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRequest {
    pub skill_paths: Vec<String>,
    #[serde(default)]
    pub delete_sources: bool,
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ImportItemStatus {
    Imported,
    Skipped,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportItemOutcome {
    pub source_path: String,
    pub slug: Option<String>,
    pub status: ImportItemStatus,
    pub deleted_source: bool,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub imported_count: usize,
    pub deleted_count: usize,
    pub skipped_count: usize,
    pub error_count: usize,
    pub items: Vec<ImportItemOutcome>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpInstallResult {
    pub harness_id: String,
    pub harness_name: String,
    pub config_path: String,
    pub backup_path: Option<String>,
    pub installed: bool,
    pub transport: McpTransport,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    pub running: bool,
    pub port: u16,
    pub http_url: String,
    pub stdio_command: String,
    pub stdio_args: Vec<String>,
    pub store_path: String,
    pub skills_count: usize,
    pub tool_calls_count: u64,
    pub autostart_enabled: bool,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillCollection {
    pub name: String,
    pub slugs: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscoveryProfile {
    pub technologies: Vec<String>,
    pub categories: Vec<String>,
    pub collections: Vec<String>,
    pub preferred: std::collections::BTreeSet<String>,
    pub history: bool,
    #[serde(rename = "codexGuide")]
    pub codex_guide: bool,
    #[serde(rename = "autoResolve")]
    pub auto_resolve: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default)]
    pub projects: std::collections::BTreeMap<String, DiscoveryProfile>,
    #[serde(default)]
    pub collections: Vec<SkillCollection>,
    pub port: u16,
    pub preferred_transport: McpTransport,
    #[serde(default)]
    pub http_read_only: bool,
    pub custom_scan_dirs: Vec<String>,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default)]
    pub delete_sources_on_import: bool,
    #[serde(default)]
    pub sync_harness_skills: bool,
    #[serde(default)]
    pub update_channel: crate::updater::Channel,
    #[serde(default = "enabled")]
    pub check_app_updates: bool,
    #[serde(default = "enabled")]
    pub check_skill_updates: bool,
    #[serde(default)]
    pub api_price_model: Option<String>,
    #[serde(default)]
    pub api_input_price: Option<f64>,
}

fn enabled() -> bool {
    true
}
fn default_language() -> String {
    "fr".into()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            projects: Default::default(),
            collections: Vec::new(),
            port: 4123,
            preferred_transport: McpTransport::Stdio,
            http_read_only: false,
            custom_scan_dirs: Vec::new(),
            language: default_language(),
            onboarding_completed: false,
            delete_sources_on_import: false,
            sync_harness_skills: false,
            update_channel: Default::default(),
            check_app_updates: true,
            check_skill_updates: true,
            api_price_model: None,
            api_input_price: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolTotals {
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub saved_by_model: std::collections::BTreeMap<String, u64>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub consumed_by_model: std::collections::BTreeMap<String, u64>,
    pub calls: u64,
    pub consumed_tokens: u64,
    pub saved_tokens: u64,
}

pub type DayTotals = std::collections::BTreeMap<String, ToolTotals>;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenMetrics {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation: Option<String>,
    #[serde(default)]
    pub legacy_saved_tokens: u64,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub saved_by_model: std::collections::BTreeMap<String, u64>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub consumed_by_model: std::collections::BTreeMap<String, u64>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub daily: std::collections::BTreeMap<chrono::NaiveDate, DayTotals>,
    pub total_calls: u64,
    pub search_calls: u64,
    #[serde(default)]
    pub resolve_calls: u64,
    pub read_calls: u64,
    pub execute_calls: u64,
    pub install_calls: u64,
    pub uninstall_calls: u64,
    pub consumed_tokens: u64,
    pub baseline_tokens: u64,
    pub saved_tokens: u64,
    pub savings_percent: f64,
    pub store_full_load_tokens: u64,
    pub estimation_method: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingSavingsEstimate {
    pub skills_count: usize,
    pub full_load_tokens: u64,
    pub filtered_tokens: u64,
    pub saved_tokens: u64,
    pub savings_percent: f64,
    pub example_slug: Option<String>,
    pub example_name: Option<String>,
    pub estimation_method: String,
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Index local : {0}")]
    Index(#[from] rusqlite::Error),
    #[error("Erreur d'entrée/sortie : {0}")]
    Io(#[from] std::io::Error),
    #[error("Erreur JSON : {0}")]
    Json(#[from] serde_json::Error),
    #[error("Erreur HTTP : {0}")]
    Http(#[from] reqwest::Error),
    #[error("Erreur d'archive : {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("Argument invalide : {0}")]
    InvalidArgument(String),
    #[error("Skill introuvable : {0}")]
    SkillNotFound(String),
    #[error("Ressource introuvable : {0}")]
    NotFound(String),
    #[error("Opération non autorisée : {0}")]
    Forbidden(String),
    #[error("Conflit : {0}")]
    Conflict(String),
    #[error("Délai dépassé : {0}")]
    Timeout(String),
    #[error("Erreur d'exécution : {0}")]
    Execution(String),
    #[error("Erreur interne : {0}")]
    Internal(String),
}

impl AppError {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::InvalidArgument(message.into())
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::Internal(message.into())
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound(message.into())
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Index(_) => "index_error",
            Self::Io(_) => "io_error",
            Self::Json(_) => "json_error",
            Self::Http(_) => "http_error",
            Self::Zip(_) => "zip_error",
            Self::InvalidArgument(_) => "invalid_argument",
            Self::SkillNotFound(_) => "skill_not_found",
            Self::NotFound(_) => "not_found",
            Self::Forbidden(_) => "forbidden",
            Self::Conflict(_) => "conflict",
            Self::Timeout(_) => "timeout",
            Self::Execution(_) => "execution_error",
            Self::Internal(_) => "internal_error",
        }
    }
}

impl From<String> for AppError {
    fn from(value: String) -> Self {
        Self::Internal(value)
    }
}

impl From<&str> for AppError {
    fn from(value: &str) -> Self {
        Self::Internal(value.to_owned())
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}
