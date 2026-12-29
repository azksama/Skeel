//! Gestion du store local des Skills (lecture, recherche, suppression).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::models::{
    AppError, AppResult, AppSettings, SkillMeta, SkillReadResult, SkillSearchResult,
    UninstallResult,
};

pub const METADATA_FILE: &str = ".skeel-meta.json";
const LEGACY_METADATA_FILE: &str = ".skillmode-meta.json";

pub(crate) fn is_metadata_file(name: &str) -> bool {
    name.eq_ignore_ascii_case(METADATA_FILE) || name.eq_ignore_ascii_case(LEGACY_METADATA_FILE)
}

const MAX_SLUG_LEN: usize = 80;
const MAX_READ_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, Default)]
pub struct ParsedFrontmatter {
    pub author: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceMetadata {
    #[serde(default)]
    source: String,
    #[serde(default, alias = "installed_at")]
    installed_at: String,
}

pub fn sanitize_slug(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return Err(AppError::invalid("Slug invalide"));
    }

    let mut out = String::new();
    let mut last_dash = false;

    for ch in trimmed.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_lowercase() || lower.is_ascii_digit() || lower == '_' || lower == '-' {
            out.push(lower);
            last_dash = lower == '-';
        } else if !out.is_empty() && !last_dash {
            out.push('-');
            last_dash = true;
        }
    }

    let slug = out.trim_matches(|c| c == '-' || c == '_').to_string();

    if slug.is_empty() || slug == "." || slug == ".." {
        return Err(AppError::invalid("Slug invalide"));
    }
    if slug.len() > MAX_SLUG_LEN {
        return Err(AppError::invalid(format!(
            "Slug trop long (max {MAX_SLUG_LEN} caractères)"
        )));
    }

    Ok(slug)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chomp {
    Strip,
    Clip,
    Keep,
}

#[derive(Debug, Clone, Copy)]
struct BlockScalar {
    folded: bool,
    chomp: Chomp,
}

fn block_scalar_indicator(value: &str) -> Option<BlockScalar> {
    let v = value.trim();
    let first = v.chars().next()?;
    if first != '>' && first != '|' {
        return None;
    }
    if !v[1..]
        .chars()
        .all(|c| c == '+' || c == '-' || c.is_ascii_digit() || c.is_whitespace())
    {
        return None;
    }
    let folded = first == '>';
    let chomp = if v.contains('-') {
        Chomp::Strip
    } else if v.contains('+') {
        Chomp::Keep
    } else {
        Chomp::Clip
    };
    Some(BlockScalar { folded, chomp })
}

fn leading_ws(line: &str) -> usize {
    line.chars().take_while(|c| *c == ' ' || *c == '\t').count()
}

fn collect_block_scalar(lines: &[&str], start: usize) -> (Vec<String>, usize) {
    let mut raw: Vec<&str> = Vec::new();
    let mut i = start;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() || line.starts_with(' ') || line.starts_with('\t') {
            raw.push(line);
            i += 1;
            continue;
        }
        break;
    }

    let base_indent = raw
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| leading_ws(l))
        .min()
        .unwrap_or(0);

    let processed: Vec<String> = raw
        .iter()
        .map(|l| {
            if l.trim().is_empty() {
                String::new()
            } else {
                l.chars()
                    .skip(base_indent)
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            }
        })
        .collect();

    (processed, i)
}

fn fold_lines(lines: &[String]) -> String {
    let mut out = String::new();
    let mut pending_blank = 0usize;
    let mut started = false;

    for line in lines {
        if line.is_empty() {
            if started {
                pending_blank += 1;
            } else {
                out.push('\n');
            }
            continue;
        }
        if started {
            if pending_blank == 0 {
                out.push(' ');
            } else {
                for _ in 0..pending_blank {
                    out.push('\n');
                }
            }
        }
        out.push_str(line);
        pending_blank = 0;
        started = true;
    }

    out
}

fn render_block_scalar(lines: &[String], scalar: BlockScalar) -> String {
    let mut end = lines.len();
    if scalar.chomp != Chomp::Keep {
        while end > 0 && lines[end - 1].is_empty() {
            end -= 1;
        }
    }
    let slice = &lines[..end];
    let mut content = if scalar.folded {
        fold_lines(slice)
    } else {
        slice.join("\n")
    };

    match scalar.chomp {
        Chomp::Strip => {
            while content.ends_with('\n') {
                content.pop();
            }
        }
        Chomp::Clip | Chomp::Keep => content.push('\n'),
    }

    content
}

fn unquote_scalar(value: &str) -> String {
    let v = value.trim();
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        let inner = &v[1..v.len() - 1];
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(c);
            }
        }
        return out.trim().to_string();
    }
    if v.len() >= 2 && v.starts_with('\'') && v.ends_with('\'') {
        let inner = &v[1..v.len() - 1];
        return inner.replace("''", "'").trim().to_string();
    }
    v.trim().to_string()
}

fn parse_inline_list(value: &str) -> Vec<String> {
    let v = value.trim();
    let inner = v.strip_prefix('[').unwrap_or(v);
    let inner = inner.strip_suffix(']').unwrap_or(inner);
    inner
        .split(',')
        .map(unquote_scalar)
        .filter(|s| !s.is_empty())
        .collect()
}

fn collect_list_items(lines: &[&str], start: usize) -> (Vec<String>, usize) {
    let mut items = Vec::new();
    let mut i = start;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed.is_empty() {
            let mut j = i + 1;
            while j < lines.len() && lines[j].trim().is_empty() {
                j += 1;
            }
            if j < lines.len() {
                let next = lines[j].trim_start();
                if next.starts_with("- ") || next.starts_with("-\t") || next == "-" {
                    i = j;
                    continue;
                }
            }
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("- ") {
            let item = unquote_scalar(rest);
            if !item.is_empty() {
                items.push(item);
            }
            i += 1;
        } else if trimmed == "-" {
            i += 1;
        } else {
            break;
        }
    }

    (items, i)
}

fn dedupe_tags(tags: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for tag in tags {
        let t = tag.trim().to_string();
        if t.is_empty() {
            continue;
        }
        if seen.insert(t.to_lowercase()) {
            out.push(t);
        }
    }
    out
}

fn set_scalar(out: &mut ParsedFrontmatter, key: &str, value: String) {
    let value = value.trim().to_string();
    match key {
        "name" => out.name = Some(value),
        "description" => out.description = Some(value),
        _ => {}
    }
}

fn author_label(input: &str) -> Option<String> {
    let name = unquote_scalar(input.trim());
    (!name.is_empty()
        && name.len() <= 120
        && !name.starts_with(['[', '{', '|', '>', '#'])
        && !name.chars().any(char::is_control))
    .then_some(name)
}

fn parse_yaml_fields(lines: &[&str]) -> ParsedFrontmatter {
    let mut out = ParsedFrontmatter::default();
    let mut i = 0;

    while i < lines.len() {
        let raw_line = lines[i];
        if raw_line.trim().is_empty() || raw_line.starts_with(' ') || raw_line.starts_with('\t') {
            i += 1;
            continue;
        }

        let line = raw_line.trim_end();
        let Some(colon_idx) = line.find(':') else {
            i += 1;
            continue;
        };

        let key = line[..colon_idx].trim().to_ascii_lowercase();
        let value = line[colon_idx + 1..].trim().to_string();
        i += 1;

        match key.as_str() {
            "author" | "creator" => {
                if let Some(author) = author_label(&value) {
                    out.author = Some(author);
                }
            }
            "metadata" if value.is_empty() => {
                for line in lines[i..]
                    .iter()
                    .take_while(|line| line.starts_with([' ', '\t']) || line.trim().is_empty())
                {
                    if let Some((key, value)) = line.trim().split_once(':') {
                        if key.eq_ignore_ascii_case("author") && out.author.is_none() {
                            out.author = author_label(value);
                        }
                    }
                }
            }
            "name" | "description" => {
                if let Some(indicator) = block_scalar_indicator(&value) {
                    let (block, next_i) = collect_block_scalar(lines, i);
                    i = next_i;
                    let text = render_block_scalar(&block, indicator);
                    set_scalar(&mut out, &key, text);
                } else {
                    // Many SKILL.md files wrap a plain YAML description onto indented
                    // lines without a block indicator. Keep the whole summary for search
                    // and classification, stopping at the next top-level field.
                    let mut scalar = value;
                    while let Some(next) = lines.get(i) {
                        if !next.starts_with([' ', '\t']) || next.trim().is_empty() {
                            break;
                        }
                        if !next.trim_start().starts_with('#') {
                            if !scalar.is_empty() {
                                scalar.push(' ');
                            }
                            scalar.push_str(next.trim());
                        }
                        i += 1;
                    }
                    set_scalar(&mut out, &key, unquote_scalar(&scalar));
                }
            }
            "tags" => {
                if value.is_empty() {
                    let (items, next_i) = collect_list_items(lines, i);
                    i = next_i;
                    out.tags = items;
                } else if value.starts_with('[') {
                    out.tags = parse_inline_list(&value);
                } else {
                    let item = unquote_scalar(&value);
                    out.tags = if item.is_empty() {
                        Vec::new()
                    } else {
                        vec![item]
                    };
                }
            }
            _ => {
                if value.is_empty() || block_scalar_indicator(&value).is_some() {
                    while i < lines.len()
                        && (lines[i].trim().is_empty()
                            || lines[i].starts_with(' ')
                            || lines[i].starts_with('\t'))
                    {
                        i += 1;
                    }
                }
            }
        }
    }

    out.tags = dedupe_tags(out.tags);
    out
}

fn extract_heading(body: &str) -> Option<String> {
    for line in body.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix('#') {
            let rest = rest.trim_start_matches('#');
            if rest.is_empty() {
                continue;
            }
            if rest.starts_with(' ') || rest.starts_with('\t') {
                let heading = rest.trim();
                if !heading.is_empty() {
                    return Some(heading.to_string());
                }
            }
        }
    }
    None
}

fn extract_first_paragraph(body: &str) -> Option<String> {
    for line in body.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if t.starts_with("```") {
            break;
        }
        let truncated: String = t.chars().take(240).collect();
        return Some(truncated.trim_end().to_string());
    }
    None
}

fn apply_fallbacks(parsed: &mut ParsedFrontmatter) {
    let needs_name = parsed
        .name
        .as_deref()
        .map(|s| s.trim().is_empty())
        .unwrap_or(true);
    let needs_desc = parsed
        .description
        .as_deref()
        .map(|s| s.trim().is_empty())
        .unwrap_or(true);

    if needs_name {
        if let Some(heading) = extract_heading(&parsed.body) {
            parsed.name = Some(heading);
        }
    }
    if needs_desc {
        if let Some(paragraph) = extract_first_paragraph(&parsed.body) {
            parsed.description = Some(paragraph);
        }
    }
}

pub fn parse_frontmatter(markdown: &str) -> ParsedFrontmatter {
    let normalized = markdown.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();

    let opens_frontmatter = lines.first().map(|l| l.trim() == "---").unwrap_or(false);
    if opens_frontmatter {
        if let Some(end_idx) = (1..lines.len()).find(|&i| lines[i].trim() == "---") {
            let fm_lines = &lines[1..end_idx];
            let body = lines[end_idx + 1..].join("\n");
            let mut parsed = parse_yaml_fields(fm_lines);
            parsed.body = body;
            apply_fallbacks(&mut parsed);
            return parsed;
        }
    }

    let mut parsed = ParsedFrontmatter {
        author: None,
        name: None,
        description: None,
        tags: Vec::new(),
        body: normalized,
    };
    apply_fallbacks(&mut parsed);
    parsed
}

pub fn write_source_metadata(skill_dir: &Path, source: &str) -> AppResult<()> {
    std::fs::create_dir_all(skill_dir)?;
    let meta = SourceMetadata {
        source: source.to_string(),
        installed_at: chrono::Utc::now().to_rfc3339(),
    };
    let json = serde_json::to_string_pretty(&meta)?;
    std::fs::write(skill_dir.join(METADATA_FILE), json)?;
    Ok(())
}

pub fn read_source_metadata(skill_dir: &Path) -> (Option<String>, Option<String>) {
    let meta = [METADATA_FILE, LEGACY_METADATA_FILE]
        .into_iter()
        .find_map(|name| {
            let path = skill_dir.join(name);
            if path.is_symlink() {
                return None;
            }
            serde_json::from_slice::<SourceMetadata>(&std::fs::read(path).ok()?).ok()
        });
    let Some(meta) = meta else {
        return (None, None);
    };
    let source = if meta.source.trim().is_empty() {
        None
    } else {
        Some(meta.source)
    };
    let installed_at = if meta.installed_at.trim().is_empty() {
        None
    } else {
        Some(meta.installed_at)
    };
    (source, installed_at)
}

pub fn find_skill_markdown(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut fallback: Option<PathBuf> = None;
    let mut exact: Option<PathBuf> = None;
    for entry in entries.filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.eq_ignore_ascii_case("skill.md") {
            continue;
        }
        let path = entry.path();
        if !entry.file_type().is_ok_and(|ty| ty.is_file()) {
            continue;
        }
        if name == "SKILL.md" {
            exact = Some(path);
            break;
        }
        if fallback.is_none() || name == "skill.md" {
            fallback = Some(path);
        }
    }
    exact.or(fallback)
}

fn directory_mtime(dir: &Path) -> String {
    std::fs::metadata(dir)
        .and_then(|m| m.modified())
        .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339())
        .unwrap_or_default()
}

fn normalize_relative(input: &str) -> AppResult<Vec<String>> {
    if input.contains('\0') {
        return Err(AppError::invalid("Chemin invalide"));
    }
    let normalized = input.replace('\\', "/");
    if normalized.starts_with('/') {
        return Err(AppError::Forbidden("Chemin absolu interdit".to_string()));
    }
    let bytes = normalized.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        return Err(AppError::Forbidden("Chemin absolu interdit".to_string()));
    }

    let mut parts = Vec::new();
    for comp in normalized.split('/') {
        if comp.is_empty() || comp == "." {
            continue;
        }
        if comp == ".." {
            return Err(AppError::Forbidden(
                "Traversée de chemin interdite".to_string(),
            ));
        }
        parts.push(comp.to_string());
    }
    if parts.is_empty() {
        return Err(AppError::invalid("Chemin vide"));
    }
    Ok(parts)
}

fn collapse_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push_str("...");
        out
    }
}

fn make_snippet(body: &str, terms: &[String], fallback: &str) -> String {
    let cleaned = collapse_whitespace(body);
    let lower = cleaned.to_lowercase();
    let total_chars = cleaned.chars().count();

    for term in terms {
        if let Some(byte_idx) = lower.find(term.as_str()) {
            let before = lower[..byte_idx].chars().count();
            let term_len = term.chars().count();
            let start_char = before.saturating_sub(80);
            let end_char = (before + term_len + 160).min(total_chars);
            let piece: String = cleaned
                .chars()
                .skip(start_char)
                .take(end_char - start_char)
                .collect();
            let mut out = String::new();
            if start_char > 0 {
                out.push_str("...");
            }
            out.push_str(piece.trim());
            if end_char < total_chars {
                out.push_str("...");
            }
            if !out.is_empty() {
                return out;
            }
        }
    }

    truncate_chars(&collapse_whitespace(fallback), 240)
}

#[derive(Debug, Clone)]
pub struct SkillStore {
    root: PathBuf,
}

impl SkillStore {
    pub fn default_base_dir() -> AppResult<PathBuf> {
        let configured = ["SKEEL_HOME", "SKILLMODE_HOME"]
            .into_iter()
            .filter_map(std::env::var_os)
            .find(|value| !value.to_string_lossy().trim().is_empty());
        let dir = match configured {
            Some(value) => PathBuf::from(value),
            None => dirs::home_dir()
                .ok_or_else(|| AppError::internal("Dossier personnel introuvable"))?
                .join(".skeel"),
        };
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    pub fn default_root() -> AppResult<PathBuf> {
        let root = Self::default_base_dir()?.join("skills");
        std::fs::create_dir_all(&root)?;
        Ok(root)
    }

    pub fn new(root: PathBuf) -> AppResult<Self> {
        std::fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn settings_path() -> AppResult<PathBuf> {
        Ok(Self::default_base_dir()?.join("settings.json"))
    }

    pub fn load_settings() -> AppSettings {
        Self::settings_path()
            .ok()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(settings: &AppSettings) -> AppResult<()> {
        let path = Self::settings_path()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(settings)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    pub fn skill_dir(&self, slug: &str) -> AppResult<PathBuf> {
        if slug.is_empty()
            || slug == "."
            || slug == ".."
            || slug.contains('/')
            || slug.contains('\\')
            || slug.contains('\0')
            || slug.contains("..")
        {
            return Err(AppError::invalid(format!("Slug invalide : {slug}")));
        }
        let sanitized = sanitize_slug(slug)?;
        if sanitized != slug {
            return Err(AppError::invalid(format!("Slug invalide : {slug}")));
        }
        Ok(self.root.join(slug))
    }

    fn canonical_skill_dir(&self, slug: &str) -> AppResult<PathBuf> {
        let dir = self.skill_dir(slug)?;
        if !dir.is_dir() {
            return Err(AppError::SkillNotFound(slug.to_string()));
        }
        let root = self.root.canonicalize()?;
        let dir = dir.canonicalize()?;
        if dir == root || !dir.starts_with(&root) {
            return Err(AppError::Forbidden("Chemin hors du store".to_string()));
        }
        Ok(dir)
    }

    pub fn has_skill(&self, slug: &str) -> bool {
        self.canonical_skill_dir(slug)
            .is_ok_and(|dir| find_skill_markdown(&dir).is_some())
    }

    // Les métriques n'ont besoin ni des scripts, ni des références, ni de leurs tailles.
    pub(crate) fn skill_markdowns(&self) -> AppResult<Vec<(String, PathBuf)>> {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(&self.root)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let slug = entry.file_name().to_string_lossy().into_owned();
            if let Ok(dir) = self.canonical_skill_dir(&slug) {
                if let Some(markdown) = find_skill_markdown(&dir) {
                    files.push((slug, markdown));
                }
            }
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(files)
    }

    pub fn list_skills(&self) -> AppResult<Vec<SkillMeta>> {
        self.skill_markdowns()?
            .into_iter()
            .map(|(slug, _)| self.get_skill(&slug))
            .collect()
    }

    pub fn get_skill(&self, slug: &str) -> AppResult<SkillMeta> {
        let dir = self.canonical_skill_dir(slug)?;
        let markdown_path =
            find_skill_markdown(&dir).ok_or_else(|| AppError::SkillNotFound(slug.to_string()))?;
        let raw = std::fs::read(&markdown_path)?;
        let text = String::from_utf8_lossy(&raw);
        let parsed = parse_frontmatter(text.as_ref());
        let inferred_tags = crate::tagger::classify(slug, &parsed, &raw);

        let name = parsed
            .name
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| slug.to_string());
        let description = parsed
            .description
            .map(|d| d.trim().to_string())
            .unwrap_or_default();
        let mut tags = parsed.tags;
        tags.extend(inferred_tags.iter().cloned());

        let files = Self::files_in_dir(&dir);
        let scripts = files
            .iter()
            .filter(|f| f.starts_with("scripts/"))
            .cloned()
            .collect();
        let size_bytes = files
            .iter()
            .map(|f| std::fs::metadata(dir.join(f)).map(|m| m.len()).unwrap_or(0))
            .sum();

        let (source, installed_at) = read_source_metadata(&dir);
        let installed_at = installed_at.unwrap_or_else(|| directory_mtime(&dir));

        Ok(SkillMeta {
            slug: slug.to_string(),
            name,
            description,
            tags,
            inferred_tags,
            author: parsed.author,
            estimated_tokens: crate::metrics::estimate_tokens(&text),
            path: self.root.join(slug).to_string_lossy().into_owned(),
            files,
            scripts,
            source,
            installed_at,
            size_bytes,
        })
    }

    pub fn list_files(&self, skill: &str) -> AppResult<Vec<String>> {
        Ok(Self::files_in_dir(&self.canonical_skill_dir(skill)?))
    }

    fn files_in_dir(dir: &Path) -> Vec<String> {
        let mut files = Vec::new();
        for entry in walkdir::WalkDir::new(dir)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file()
                || is_metadata_file(&entry.file_name().to_string_lossy())
            {
                continue;
            }
            let path = entry.path();
            let Ok(rel) = path.strip_prefix(dir) else {
                continue;
            };
            let rel_str = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            files.push(rel_str);
        }
        files.sort();
        files
    }

    pub fn search(
        &self,
        query: &str,
        limit: Option<usize>,
        tag: Option<&str>,
    ) -> AppResult<Vec<SkillSearchResult>> {
        let skills = self.list_skills()?;
        let tag_filter = tag
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty());
        let skills: Vec<SkillMeta> = skills
            .into_iter()
            .filter(|s| match &tag_filter {
                Some(tf) => s.tags.iter().any(|t| t.trim().to_lowercase() == *tf),
                None => true,
            })
            .collect();

        let trimmed = query.trim();
        if trimmed.is_empty() {
            let mut results: Vec<SkillSearchResult> = skills
                .into_iter()
                .map(|s| {
                    let snippet = truncate_chars(&collapse_whitespace(&s.description), 240);
                    SkillSearchResult {
                        slug: s.slug,
                        name: s.name,
                        description: s.description,
                        tags: s.tags,
                        score: 1.0,
                        snippet,
                        files: s.files,
                        scripts: s.scripts,
                    }
                })
                .collect();
            results.sort_by(|a, b| {
                a.name
                    .to_lowercase()
                    .cmp(&b.name.to_lowercase())
                    .then_with(|| a.slug.cmp(&b.slug))
            });
            if let Some(limit) = limit {
                results.truncate(limit);
            }
            return Ok(results);
        }

        let mut terms: Vec<String> = Vec::new();
        for raw in trimmed.split_whitespace() {
            let term = raw.to_lowercase();
            if !term.is_empty() && !terms.contains(&term) {
                terms.push(term);
            }
        }
        let query_lower = trimmed.to_lowercase();
        let mut results = Vec::new();

        for s in skills {
            let dir = self.skill_dir(&s.slug)?;
            let body = match find_skill_markdown(&dir) {
                Some(path) => std::fs::read(&path)
                    .map(|bytes| {
                        let text = String::from_utf8_lossy(&bytes).into_owned();
                        parse_frontmatter(&text).body
                    })
                    .unwrap_or_default(),
                None => String::new(),
            };

            let slug_l = s.slug.to_lowercase();
            let name_l = s.name.to_lowercase();
            let desc_l = s.description.to_lowercase();
            let body_l = body.to_lowercase();
            let tags_l: Vec<String> = s.tags.iter().map(|t| t.to_lowercase()).collect();
            let files_l: Vec<String> = s
                .files
                .iter()
                .chain(s.scripts.iter())
                .map(|f| f.to_lowercase())
                .collect();

            let mut score = 0.0_f64;
            for term in &terms {
                let mut term_score = 0.0_f64;
                if slug_l.contains(term.as_str()) {
                    term_score += 6.0;
                }
                if name_l.contains(term.as_str()) {
                    term_score += 5.0;
                }
                if tags_l.iter().any(|t| t.contains(term.as_str())) {
                    term_score += 4.0;
                }
                if desc_l.contains(term.as_str()) {
                    term_score += 2.0;
                }
                if files_l.iter().any(|f| f.contains(term.as_str())) {
                    term_score += 1.5;
                }
                if !body_l.is_empty() {
                    let occurrences = body_l.matches(term.as_str()).count().min(3);
                    term_score += occurrences as f64 * 0.75;
                }
                score += term_score;
            }
            if slug_l == query_lower || name_l == query_lower {
                score += 8.0;
            }
            if score <= 0.0 {
                continue;
            }

            let snippet = make_snippet(&body, &terms, &s.description);
            results.push(SkillSearchResult {
                slug: s.slug,
                name: s.name,
                description: s.description,
                tags: s.tags,
                score,
                snippet,
                files: s.files,
                scripts: s.scripts,
            });
        }

        results.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.slug.cmp(&b.slug))
        });
        if let Some(limit) = limit {
            results.truncate(limit);
        }
        Ok(results)
    }

    pub fn read_file(
        &self,
        skill: &str,
        relative_path: Option<&str>,
    ) -> AppResult<SkillReadResult> {
        let dir = self.canonical_skill_dir(skill)?;

        let default_name = find_skill_markdown(&dir)
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "SKILL.md".to_string());
        let requested = match relative_path {
            Some(p) if !p.trim().is_empty() => p.trim().to_string(),
            _ => default_name,
        };

        let parts = normalize_relative(&requested)?;
        let rel_display = parts.join("/");

        let mut candidate = dir.clone();
        for part in &parts {
            candidate.push(part);
        }
        if !candidate.exists() {
            return Err(AppError::not_found(format!(
                "Fichier introuvable : {rel_display}"
            )));
        }

        let canon_target = std::fs::canonicalize(&candidate)?;
        if !canon_target.starts_with(&dir) {
            return Err(AppError::Forbidden(
                "Chemin hors du dossier du skill".to_string(),
            ));
        }
        if !canon_target.is_file() {
            return Err(AppError::not_found(format!(
                "Fichier introuvable : {rel_display}"
            )));
        }

        let meta = std::fs::metadata(&canon_target)?;
        if meta.len() > MAX_READ_BYTES {
            return Err(AppError::invalid(format!(
                "Fichier trop volumineux (max {MAX_READ_BYTES} octets)"
            )));
        }

        let bytes = std::fs::read(&canon_target)?;
        let size_bytes = bytes.len() as u64;
        let content = match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
        };

        Ok(SkillReadResult {
            skill: skill.to_string(),
            path: rel_display,
            estimated_tokens: crate::metrics::estimate_tokens(&content),
            content,
            size_bytes,
        })
    }

    pub fn resolve_script_path(&self, skill: &str, script_path: &str) -> AppResult<PathBuf> {
        let dir = self.canonical_skill_dir(skill)?;

        let trimmed = script_path.trim();
        if trimmed.is_empty() {
            return Err(AppError::invalid("Chemin de script requis"));
        }

        let mut inner = normalize_relative(trimmed)?;
        if inner.first().map(|s| s == "scripts").unwrap_or(false) {
            inner.remove(0);
        }
        if inner.is_empty() {
            return Err(AppError::invalid("Chemin de script requis"));
        }

        let scripts_dir = dir.join("scripts");
        if !scripts_dir.is_dir() {
            return Err(AppError::not_found(format!(
                "Dossier scripts introuvable pour {skill}"
            )));
        }
        let canon_scripts = std::fs::canonicalize(&scripts_dir)?;
        if canon_scripts == dir || !canon_scripts.starts_with(&dir) {
            return Err(AppError::Forbidden(
                "Dossier scripts hors du skill".to_string(),
            ));
        }

        let mut candidate = canon_scripts.clone();
        for part in &inner {
            candidate.push(part);
        }
        if !candidate.exists() {
            return Err(AppError::not_found(format!(
                "Script introuvable : {}",
                inner.join("/")
            )));
        }
        let canon_candidate = std::fs::canonicalize(&candidate)?;
        if !canon_candidate.starts_with(&canon_scripts) {
            return Err(AppError::Forbidden(
                "Script hors du dossier scripts".to_string(),
            ));
        }
        if !canon_candidate.is_file() {
            return Err(AppError::not_found(format!(
                "Script introuvable : {}",
                inner.join("/")
            )));
        }
        Ok(canon_candidate)
    }

    pub fn uninstall(&self, skill: &str) -> AppResult<UninstallResult> {
        let slug = sanitize_slug(skill)?;
        if slug != skill {
            return Err(AppError::invalid(format!("Slug invalide : {skill}")));
        }
        let dir = self.skill_dir(skill)?;
        if !dir.exists() {
            return Err(AppError::SkillNotFound(skill.to_string()));
        }

        let link_meta = std::fs::symlink_metadata(&dir)?;
        if link_meta.file_type().is_symlink() {
            return Err(AppError::Forbidden(
                "Suppression d'un lien symbolique interdite".to_string(),
            ));
        }
        let canon_root = std::fs::canonicalize(&self.root)?;
        let canon_dir = std::fs::canonicalize(&dir)?;
        if canon_dir == canon_root || !canon_dir.starts_with(&canon_root) {
            return Err(AppError::Forbidden("Chemin hors du store".to_string()));
        }

        if link_meta.is_dir() {
            std::fs::remove_dir_all(&dir)?;
        } else {
            std::fs::remove_file(&dir)?;
        }
        Ok(UninstallResult {
            slug,
            removed: true,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn old_settings_keep_their_values_and_preserve_sources_by_default() {
        let old = r#"{"port":4567,"preferredTransport":"http","customScanDirs":["project"]}"#;
        let mut settings: AppSettings = serde_json::from_str(old).unwrap();
        assert_eq!(settings.port, 4567);
        assert_eq!(
            settings.preferred_transport,
            crate::models::McpTransport::Http
        );
        assert_eq!(settings.custom_scan_dirs, ["project"]);
        assert_eq!(settings.language, "fr");
        assert!(!settings.onboarding_completed);
        assert!(!settings.delete_sources_on_import);
        settings.language = "en".into();
        settings.onboarding_completed = true;
        let json = serde_json::to_value(settings).unwrap();
        assert_eq!(json["language"], "en");
        assert_eq!(json["onboardingCompleted"], true);
        assert_eq!(json["deleteSourcesOnImport"], false);
    }

    #[test]
    fn reads_legacy_source_but_prefers_skeel_and_hides_both_files() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();
        let dir = store.skill_dir("legacy").unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("SKILL.md"), "# Legacy").unwrap();
        std::fs::write(
            dir.join(".skillmode-meta.json"),
            r#"{"source":"old","installed_at":"today"}"#,
        )
        .unwrap();
        assert_eq!(
            read_source_metadata(&dir),
            (Some("old".into()), Some("today".into()))
        );
        write_source_metadata(&dir, "new").unwrap();
        assert_eq!(
            store.get_skill("legacy").unwrap().source.as_deref(),
            Some("new")
        );
        assert_eq!(store.list_files("legacy").unwrap(), ["SKILL.md"]);
        assert!(dir.join(".skeel-meta.json").is_file());
    }

    pub(crate) fn link_dir(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        if let Err(err) = std::os::windows::fs::symlink_dir(target, link) {
            // Une jonction NTFS permet le même test sans le privilège de création de symlinks.
            assert_eq!(err.raw_os_error(), Some(1314), "{err}");
            let result = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command",
                    "New-Item -ItemType Junction -Path $env:LINK_PATH -Target $env:LINK_TARGET -ErrorAction Stop"])
                .env("LINK_PATH", link)
                .env("LINK_TARGET", target)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
        }
    }

    fn write_skill(root: &Path, slug: &str, markdown: &str, extra: &[(&str, &str)]) -> PathBuf {
        let dir = root.join(slug);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("SKILL.md"), markdown).unwrap();
        for (rel, content) in extra {
            let p = dir.join(rel);
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(&p, content).unwrap();
        }
        dir
    }

    #[test]
    fn wrapped_descriptions_include_continuations_but_not_sibling_fields() {
        let doc = parse_frontmatter("---\nname: adaptive\ndescription: Support small and large\n  Android screens and\n  foldable devices.\nlicense: MIT\nmetadata:\n  owner: team\ntags: [manual]\n---\n# Body");
        assert_eq!(
            doc.description.as_deref(),
            Some("Support small and large Android screens and foldable devices.")
        );
        assert_eq!(doc.tags, ["manual"]);
        assert!(crate::tagger::classify("adaptive", &doc, b"wrapped").contains(&"android".into()));
    }

    #[test]
    fn frontmatter_folded_multiline_tags_and_quotes() {
        let md = "---\r\nname: \"My Cool Skill\"\r\ndescription: >-\r\n  First line\r\n  second line.\r\ntags: [alpha, \"beta gamma\", 'delta']\r\n---\r\n# Heading\r\nBody text here.\r\n";
        let parsed = parse_frontmatter(md);
        assert_eq!(parsed.name.as_deref(), Some("My Cool Skill"));
        assert_eq!(
            parsed.description.as_deref(),
            Some("First line second line.")
        );
        assert_eq!(parsed.tags, vec!["alpha", "beta gamma", "delta"]);
        assert!(parsed.body.contains("# Heading"));
        assert!(!parsed.body.contains("name:"));
    }

    #[test]
    fn frontmatter_literal_block_and_multiline_tags() {
        let md = "---\nname: 'Literal Skill'\ndescription: |-\n  Ligne un\n  Ligne deux\ntags:\n  - rust\n  - tauri\n  - rust\n---\nContenu\n";
        let parsed = parse_frontmatter(md);
        assert_eq!(parsed.name.as_deref(), Some("Literal Skill"));
        assert_eq!(parsed.description.as_deref(), Some("Ligne un\nLigne deux"));
        assert_eq!(parsed.tags, vec!["rust", "tauri"]);
        assert_eq!(parsed.body, "Contenu\n");
    }

    #[test]
    fn frontmatter_folded_paragraphs_and_clip() {
        let md = "---\nname: Parag\ndescription: >\n  Para one\n  continues.\n\n  Para two.\n---\nBody\n";
        let parsed = parse_frontmatter(md);
        assert_eq!(parsed.name.as_deref(), Some("Parag"));
        assert_eq!(
            parsed.description.as_deref(),
            Some("Para one continues.\nPara two.")
        );
    }

    #[test]
    fn frontmatter_fallback_when_missing() {
        let md = "# My Skill\n\nThis is the first paragraph of the body.\nSecond line.\n";
        let parsed = parse_frontmatter(md);
        assert_eq!(parsed.name.as_deref(), Some("My Skill"));
        assert_eq!(
            parsed.description.as_deref(),
            Some("This is the first paragraph of the body.")
        );
        assert!(parsed.tags.is_empty());
        assert_eq!(parsed.body, md);

        let long = "x".repeat(400);
        let md2 = format!("# T\n\n{long}\n");
        let parsed2 = parse_frontmatter(&md2);
        assert_eq!(parsed2.name.as_deref(), Some("T"));
        assert_eq!(parsed2.description.unwrap().chars().count(), 240);
    }

    #[test]
    fn slug_sanitization() {
        assert_eq!(sanitize_slug("My Cool Skill!!").unwrap(), "my-cool-skill");
        assert_eq!(
            sanitize_slug("  --Hello__World--  ").unwrap(),
            "hello__world"
        );
        assert_eq!(sanitize_slug("a/b\\c").unwrap(), "a-b-c");
        assert_eq!(sanitize_slug("UPPER_case-1").unwrap(), "upper_case-1");
        assert!(sanitize_slug("").is_err());
        assert!(sanitize_slug("   ").is_err());
        assert!(sanitize_slug(".").is_err());
        assert!(sanitize_slug("..").is_err());
        assert!(sanitize_slug("!!!").is_err());
        assert!(sanitize_slug(&"a".repeat(81)).is_err());
        assert_eq!(sanitize_slug(&"a".repeat(80)).unwrap().len(), 80);
    }

    #[test]
    fn source_metadata_roundtrip() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path().join("skill-a");
        let (src, at) = read_source_metadata(&dir);
        assert!(src.is_none() && at.is_none());

        write_source_metadata(&dir, "https://example.com/skill").unwrap();
        let (src, at) = read_source_metadata(&dir);
        assert_eq!(src.as_deref(), Some("https://example.com/skill"));
        let at = at.unwrap();
        assert!(chrono::DateTime::parse_from_rfc3339(&at).is_ok());

        let raw = std::fs::read_to_string(dir.join(METADATA_FILE)).unwrap();
        let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(json["source"], "https://example.com/skill");
        assert!(json["installedAt"].is_string());
    }

    #[test]
    fn find_skill_markdown_prefers_uppercase_and_falls_back() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path().join("s");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(find_skill_markdown(&dir).is_none());

        std::fs::write(dir.join("skill.md"), "lower").unwrap();
        let found = find_skill_markdown(&dir).unwrap();
        assert_eq!(found.file_name().unwrap(), "skill.md");

        std::fs::remove_file(dir.join("skill.md")).unwrap();
        std::fs::write(dir.join("SKILL.md"), "upper").unwrap();
        let found = find_skill_markdown(&dir).unwrap();
        assert_eq!(found.file_name().unwrap(), "SKILL.md");
    }

    #[test]
    fn store_lists_and_gets_skills() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();
        let root = store.root().to_path_buf();

        write_skill(
            &root,
            "beta",
            "---\nname: Beta Skill\ndescription: Deuxieme\ntags: [b]\n---\n# Beta\n",
            &[("scripts/run.py", "print('b')"), ("docs/readme.md", "doc")],
        );
        write_skill(
            &root,
            "alpha",
            "# Alpha Skill\n\nPremiere description.\n",
            &[("notes.txt", "hello")],
        );
        write_source_metadata(&root.join("beta"), "local:beta").unwrap();

        let skills = store.list_skills().unwrap();
        assert_eq!(
            skills.iter().map(|s| s.slug.as_str()).collect::<Vec<_>>(),
            vec!["alpha", "beta"]
        );

        let beta = skills.iter().find(|s| s.slug == "beta").unwrap();
        assert_eq!(beta.name, "Beta Skill");
        assert_eq!(beta.description, "Deuxieme");
        assert_eq!(beta.tags, vec!["b"]);
        assert_eq!(
            beta.files,
            vec!["SKILL.md", "docs/readme.md", "scripts/run.py"]
        );
        assert_eq!(beta.scripts, vec!["scripts/run.py"]);
        assert_eq!(beta.source.as_deref(), Some("local:beta"));
        assert!(!beta.installed_at.is_empty());
        assert!(!beta.files.iter().any(|f| f == METADATA_FILE));

        let expected_size = std::fs::metadata(root.join("beta/SKILL.md")).unwrap().len()
            + std::fs::metadata(root.join("beta/docs/readme.md"))
                .unwrap()
                .len()
            + std::fs::metadata(root.join("beta/scripts/run.py"))
                .unwrap()
                .len();
        assert_eq!(beta.size_bytes, expected_size);

        assert!(store.has_skill("alpha"));
        assert!(!store.has_skill("gamma"));
        assert!(!store.has_skill("../alpha"));

        let alpha = store.get_skill("alpha").unwrap();
        assert_eq!(alpha.name, "Alpha Skill");
        assert_eq!(alpha.description, "Premiere description.");
        assert!(alpha.source.is_none());
        assert_eq!(
            store.list_files("alpha").unwrap(),
            vec!["SKILL.md", "notes.txt"]
        );
        assert!(store.get_skill("gamma").is_err());
        assert!(store.skill_dir("../alpha").is_err());
        assert!(store.skill_dir("Alpha").is_err());
        assert!(store.skill_dir("alpha").is_ok());
    }

    #[test]
    fn search_ranking_empty_query_and_tag_filter() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();
        let root = store.root().to_path_buf();

        write_skill(
            &root,
            "pdf-tools",
            "---\nname: PDF Tools\ndescription: Extract text from pdf documents\ntags: [documents, pdf]\n---\n# PDF Tools\nWork with pdf files.\n",
            &[],
        );
        write_skill(
            &root,
            "notes",
            "---\nname: Notes\ndescription: Prise de notes\ntags: [writing]\n---\n# Notes\nYou can mention pdf here in the body only.\n",
            &[],
        );
        write_skill(
            &root,
            "calculator",
            "---\nname: Calculator\ndescription: Math helper\ntags: [math]\n---\n# Calculator\nNumbers.\n",
            &[],
        );

        let results = store.search("pdf", None, None).unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].slug, "pdf-tools");
        assert_eq!(results[1].slug, "notes");
        assert!(results[0].score > results[1].score);
        assert!(!results[0].snippet.is_empty());
        assert!(results[0].snippet.to_lowercase().contains("pdf"));

        let all = store.search("   ", None, None).unwrap();
        assert_eq!(all.len(), 3);
        assert!(all.iter().all(|r| r.score == 1.0));
        assert_eq!(
            all.iter().map(|r| r.slug.as_str()).collect::<Vec<_>>(),
            vec!["calculator", "notes", "pdf-tools"]
        );

        let tagged = store.search("", None, Some("DOCUMENTS")).unwrap();
        assert_eq!(tagged.len(), 1);
        assert_eq!(tagged[0].slug, "pdf-tools");

        let limited = store.search("", Some(2), None).unwrap();
        assert_eq!(limited.len(), 2);
        assert_eq!(store.search("pdf", Some(1), None).unwrap().len(), 1);
        assert!(store.search("zzzz-nothing", None, None).unwrap().is_empty());
    }

    #[test]
    fn token_weight_counts_the_main_document_and_references_separately() {
        let temp = tempfile::tempdir().unwrap();
        let store = SkillStore::new(temp.path().join("skills")).unwrap();
        let dir = store.skill_dir("alpha").unwrap();
        std::fs::create_dir_all(dir.join("references")).unwrap();
        std::fs::write(dir.join("SKILL.md"), "é界🦀ab").unwrap();
        std::fs::write(dir.join("references/notes.md"), "a".repeat(401)).unwrap();
        assert_eq!(store.list_skills().unwrap()[0].estimated_tokens, 2);
        assert_eq!(store.read_file("alpha", None).unwrap().estimated_tokens, 2);
        assert_eq!(
            store
                .read_file("alpha", Some("references/notes.md"))
                .unwrap()
                .estimated_tokens,
            101
        );
    }

    #[test]
    fn read_file_default_nested_and_guards() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();
        let root = store.root().to_path_buf();
        write_skill(
            &root,
            "demo",
            "# Demo\n\nHello\n",
            &[
                ("scripts/run.py", "print('ok')\n"),
                ("docs/guide.md", "# Guide\n"),
            ],
        );
        std::fs::write(root.join("secret.txt"), "top secret").unwrap();

        let default = store.read_file("demo", None).unwrap();
        assert_eq!(default.skill, "demo");
        assert_eq!(default.path, "SKILL.md");
        assert!(default.content.contains("# Demo"));
        assert_eq!(default.size_bytes, "# Demo\n\nHello\n".len() as u64);

        let nested = store.read_file("demo", Some("scripts/run.py")).unwrap();
        assert_eq!(nested.path, "scripts/run.py");
        assert_eq!(nested.content, "print('ok')\n");

        for bad in [
            "../secret.txt",
            "..\\secret.txt",
            "scripts/../../secret.txt",
            "/etc/passwd",
            "C:\\Windows\\win.ini",
            "SKILL.md\0.txt",
        ] {
            assert!(
                store.read_file("demo", Some(bad)).is_err(),
                "expected rejection for {bad}"
            );
        }
        assert!(store.read_file("demo", Some("missing.md")).is_err());
        assert!(store.read_file("nope", None).is_err());
    }

    #[test]
    fn skill_and_scripts_directories_cannot_redirect_reads_outside_the_store() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();
        let outside = write_skill(tmp.path(), "outside", "# Other", &[("scripts/run.js", "1")]);
        link_dir(&outside, &store.root().join("linked"));
        let local = write_skill(store.root(), "local", "# Local", &[]);
        link_dir(&outside.join("scripts"), &local.join("scripts"));

        assert_eq!(store.list_files("local").unwrap(), ["SKILL.md"]);
        assert!(matches!(
            store.read_file("linked", None),
            Err(AppError::Forbidden(_))
        ));
        assert!(matches!(
            store.list_files("linked"),
            Err(AppError::Forbidden(_))
        ));
        assert!(matches!(
            store.read_file("local", Some("scripts/run.js")),
            Err(AppError::Forbidden(_))
        ));
        for slug in ["linked", "local"] {
            assert!(matches!(
                store.resolve_script_path(slug, "run.js"),
                Err(AppError::Forbidden(_))
            ));
        }
    }

    #[test]
    fn resolve_script_path_confines_to_scripts_dir() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();
        let root = store.root().to_path_buf();
        write_skill(
            &root,
            "runner",
            "# Runner\n",
            &[
                ("scripts/run.py", "print('ok')\n"),
                ("scripts/sub/tool.sh", "echo hi\n"),
                ("outside.sh", "echo no\n"),
            ],
        );

        let a = store.resolve_script_path("runner", "run.py").unwrap();
        let b = store
            .resolve_script_path("runner", "scripts/run.py")
            .unwrap();
        assert_eq!(a, b);
        assert!(a.ends_with("run.py"));
        let canon_scripts = std::fs::canonicalize(root.join("runner").join("scripts")).unwrap();
        assert!(a.starts_with(&canon_scripts));
        let nested = store
            .resolve_script_path("runner", "scripts/sub/tool.sh")
            .unwrap();
        assert!(nested.ends_with("tool.sh"));

        for bad in [
            "../outside.sh",
            "scripts/../outside.sh",
            "sub/../../outside.sh",
            "/etc/passwd",
            "",
            "scripts",
            "..",
        ] {
            assert!(
                store.resolve_script_path("runner", bad).is_err(),
                "expected rejection for {bad}"
            );
        }
        assert!(store.resolve_script_path("runner", "missing.py").is_err());
        assert!(store
            .resolve_script_path("runner", "scripts/missing.py")
            .is_err());
        assert!(store.resolve_script_path("nope", "run.py").is_err());
    }

    #[test]
    fn uninstall_removes_only_target_skill() {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();
        let root = store.root().to_path_buf();
        write_skill(&root, "keep", "# Keep\n", &[]);
        write_skill(&root, "remove-me", "# Remove\n", &[("scripts/a.py", "1")]);

        let res = store.uninstall("remove-me").unwrap();
        assert_eq!(res.slug, "remove-me");
        assert!(res.removed);
        assert!(!root.join("remove-me").exists());
        assert!(root.join("keep").exists());
        assert!(store.has_skill("keep"));
        assert!(!store.has_skill("remove-me"));
        assert!(matches!(
            store.uninstall("remove-me"),
            Err(AppError::SkillNotFound(_))
        ));
        assert!(store.uninstall("../keep").is_err());
        assert!(store.uninstall("Keep").is_err());
        assert!(root.join("keep").exists());
    }
}
