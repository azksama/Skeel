//! Single or batched skill resolution, with a separate unmodified text block per file.
use super::{
    budgeted, compact_index, enabled, retention::Confirmation, tool_text_result, CallContext,
    McpServerState,
};
use crate::{
    discovery,
    models::{AppError, AppResult, SkillSearchResult},
    store::{parse_frontmatter, SkillStore},
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    query: Option<String>,
    queries: Option<Vec<String>>,
    budget: Option<u64>,
    auto: Option<bool>,
    #[serde(rename = "project")]
    _project: Option<String>,
}

pub(super) fn verified(
    store: &SkillStore,
    candidate: &SkillSearchResult,
    exact: bool,
) -> AppResult<String> {
    let slug = &candidate.slug;
    let doc = store.read_file(slug, None)?;
    let parsed = parse_frontmatter(&doc.content);
    let name = parsed
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(slug);
    if candidate.name != name
        || (!exact && candidate.description != parsed.description.unwrap_or_default().trim())
    {
        store.changed(slug);
        return Err(AppError::invalid(
            "Skill changed during discovery. Retry search.",
        ));
    }
    Ok(doc.content)
}

fn choices(hits: &[SkillSearchResult], budget: Option<u64>) -> AppResult<(Value, usize)> {
    if let Some(size) = budget {
        let (s, n) = budgeted(hits, size);
        if n < hits.len() {
            return Ok((
                json!({"choices":serde_json::from_str::<Value>(&s)?,"more":hits.len()-n}),
                n,
            ));
        }
        return Ok((serde_json::from_str(&s)?, n));
    }
    let mut list: Vec<Value> = serde_json::from_str(&compact_index(hits)?)?;
    // Only drop tags already present verbatim as whole words in the visible row.
    for row in &mut list {
        let text = format!(
            "{} {}",
            row["slug"].as_str().unwrap_or_default(),
            row["description"].as_str().unwrap_or_default()
        )
        .to_lowercase();
        if let Some(tags) = row.get_mut("tags").and_then(Value::as_array_mut) {
            tags.retain(|t| {
                !text
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|w| w == t.as_str().unwrap_or_default())
            });
            if tags.is_empty() {
                row.as_object_mut().unwrap().remove("tags");
            }
        }
    }
    Ok((Value::Array(list), hits.len()))
}

pub(super) fn resolve(
    state: &McpServerState,
    args: &Value,
    project: Option<&str>,
    cache: &mut Confirmation,
    context: &mut CallContext,
) -> AppResult<Value> {
    let input: Request = serde_json::from_value(args.clone()).map_err(|_| {
        AppError::invalid("Expected query or queries with optional project, auto and budget.")
    })?;
    let queries = match (input.query, input.queries) {
        (Some(query), None) => vec![query],
        (None, Some(queries)) => queries,
        _ => {
            return Err(AppError::invalid(
                "Provide exactly one of query or queries.",
            ))
        }
    };
    if !(1..=8).contains(&queries.len())
        || queries
            .iter()
            .any(|q| q.trim().is_empty() || q.chars().count() > 512)
        || input.budget == Some(0)
    {
        return Err(AppError::invalid(
            "Use 1–8 nonempty queries of up to 512 characters and a positive budget.",
        ));
    }
    let results = discovery::batch(&state.store, &queries, project)?;
    let auto = input.auto.unwrap_or_else(|| {
        enabled("SKEEL_AUTO_RESOLVE")
            || state.stdio
                && state
                    .bound_project
                    .as_deref()
                    .is_some_and(|p| discovery::auto_enabled(&state.store, p))
    });
    let direct = |r: &discovery::Matches| (r.exact && r.hits.len() == 1) || (auto && r.confident);
    let lists = results
        .iter()
        .filter(|r| !r.hits.is_empty() && !direct(r))
        .count();
    // Only the Stdio Codex adapter needs a qualified follow-up signature.
    // Keep the generic MCP shape, documents and budgeted lists unchanged.
    let suggest_read = lists > 0
        && input.budget.is_none()
        && state.stdio
        && state.codex_stdio.load(std::sync::atomic::Ordering::Relaxed);
    const SELECT: &str = "tools.mcp__skeel__read({skill})";
    let share = input.budget.map(|b| b / lists.max(1) as u64);
    let mut matches = Vec::new();
    let mut files = Vec::new();
    let mut parts = Vec::new();
    let mut slugs = HashSet::new();
    let mut delivered = HashMap::new();
    let mut bytes = 0;
    for result in results {
        if result.hits.is_empty() {
            matches.push(Value::Null);
        } else if direct(&result) {
            let hit = &result.hits[0];
            let slug = &hit.slug;
            if let Some(index) = delivered.get(slug) {
                let earlier: &Value = &matches[*index];
                matches.push(earlier.clone());
                continue;
            }
            let doc = verified(&state.store, hit, result.exact)?;
            delivered.insert(slug.clone(), matches.len());
            slugs.insert(slug.clone());
            if cache.record(&state.receipts, slug, &doc, true) {
                matches.push(json!({"retained":slug}));
                continue;
            }
            bytes += doc.len();
            if bytes > 4 * 1024 * 1024 {
                return Err(AppError::invalid(
                    "Batch exceeds 4 MiB. Request fewer files.",
                ));
            }
            matches.push(json!(slug));
            files.push(slug.clone());
            parts.push(json!({"type":"text","text":doc}));
        } else {
            let hits = &result.hits[..result.hits.len().min(5)];
            let (options, count) = choices(hits, share)?;
            matches.push(options);
            slugs.extend(hits.iter().take(count).map(|h| h.slug.clone()));
        }
    }
    if let Some(project) = project {
        for slug in &files {
            let _ = discovery::selected(&state.store, project, slug);
        }
    }
    *context = if matches.iter().all(|v| v.get("retained").is_some()) {
        CallContext::Retained
    } else {
        CallContext::Search(slugs)
    };
    if matches.len() == 1 {
        if parts.is_empty() {
            return Ok(if suggest_read {
                tool_text_result(
                    json!({"choices":matches[0],"select":SELECT}).to_string(),
                    false,
                )
            } else if matches[0].is_null() {
                tool_text_result("No match. Retry only with new details.", false)
            } else {
                tool_text_result(matches[0].to_string(), false)
            });
        }
    } else {
        let mut manifest = json!({"matches":matches,"files":files});
        if suggest_read {
            manifest["select"] = json!(SELECT);
        }
        if matches.iter().any(Value::is_null) {
            manifest["null"] = json!("No match. Retry only with new details.");
        }
        parts.insert(0, json!({"type":"text","text":manifest.to_string()}));
    }
    Ok(json!({"content":parts,"isError":false}))
}
