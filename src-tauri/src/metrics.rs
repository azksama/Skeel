//! Estimations locales. Seuls les appels MCP alimentent l'activité persistante.

use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDate, Utc};
use tempfile::NamedTempFile;

use crate::models::{AppResult, OnboardingSavingsEstimate, TokenMetrics};
use crate::store::SkillStore;

pub const ESTIMATION_METHOD: &str = "local_chars_div_4";

pub fn estimate_tokens(text: &str) -> u64 {
    (text.chars().count() as u64).div_ceil(4)
}

pub fn compute_store_full_load_tokens(store: &SkillStore) -> u64 {
    store
        .index
        .stats(store)
        .map(|s| s.total)
        .unwrap_or_default()
}

fn savings(baseline: u64, consumed: u64) -> (u64, f64) {
    let saved = baseline.saturating_sub(consumed);
    let percent = if baseline == 0 {
        0.0
    } else {
        saved as f64 * 100.0 / baseline as f64
    };
    (saved, percent)
}

// Store only recognized public model IDs. A client-supplied label, prompt or
// provider credential must never reach the metrics file as a dynamic key.
fn model_id(raw: &str) -> Option<&'static str> {
    #[derive(serde::Deserialize)]
    struct Model {
        id: String,
    }
    static MODELS: std::sync::LazyLock<Vec<Model>> = std::sync::LazyLock::new(|| {
        serde_json::from_str(include_str!("../../src/api-pricing.json")).expect("model price table")
    });
    let lower = raw.trim().to_ascii_lowercase();
    let name = match lower.split_once('/') {
        Some(("openai" | "anthropic" | "google" | "models", id)) => id,
        Some(_) => return None,
        None => &lower,
    };
    MODELS.iter().find(|m| m.id == name).map(|m| m.id.as_str())
}

// Store local calendar dates and a bounded set of counters only. A tool name
// provided by an unknown client must never end up in the activity history.
fn record_day(
    metrics: &mut TokenMetrics,
    day: NaiveDate,
    tool: &str,
    consumed: u64,
    saved: u64,
    model: Option<&str>,
) {
    let name = match tool {
        "search" | "resolve" | "read" | "execute" | "install" | "uninstall" => tool,
        _ => "other",
    };
    let totals = metrics
        .daily
        .entry(day)
        .or_default()
        .entry(name.into())
        .or_default();
    totals.calls = totals.calls.saturating_add(1);
    totals.consumed_tokens = totals.consumed_tokens.saturating_add(consumed);
    totals.saved_tokens = totals.saved_tokens.saturating_add(saved);
    if let Some(id) = model.and_then(model_id) {
        for (counters, amount) in [
            (&mut totals.saved_by_model, saved),
            (&mut metrics.saved_by_model, saved),
            (&mut totals.consumed_by_model, consumed),
            (&mut metrics.consumed_by_model, consumed),
        ] {
            if amount > 0 {
                let count = counters.entry(id.into()).or_default();
                *count = count.saturating_add(amount);
            }
        }
    }
    metrics
        .daily
        .retain(|date, _| (0..90).contains(&(day - *date).num_days()));
}

#[derive(Default)]
pub(crate) enum CallContext {
    #[default]
    Independent,
    Search(HashSet<String>),
    Read(String),
    Followup(String),
    Retained,
    Failed,
}

// Session identifiers, query-to-slug associations and discovery IDs never
// leave RAM. A new metrics generation on reset invalidates all processes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Scope {
    pub session: String,
    pub project: Option<String>,
    pub discovery: Option<String>,
}

#[derive(Clone, Debug)]
struct RecentSearch {
    slugs: HashSet<String>,
    model: Option<&'static str>,
    day: NaiveDate,
    started: Instant,
    generation: String,
    remaining: u64,
    tool: &'static str,
}

impl RecentSearch {
    fn debit(&mut self, metrics: &mut TokenMetrics, consumed: u64) -> u64 {
        // A follow-up read spends part of the saving credited to search. Above
        // the size of the full library the sequence has zero net savings.
        let Some(search) = metrics
            .daily
            .get_mut(&self.day)
            .and_then(|d| d.get_mut(self.tool))
        else {
            return 0;
        };
        let debit = self.remaining.min(consumed).min(search.saved_tokens);
        self.remaining -= debit;
        search.saved_tokens -= debit;
        if let Some(model) = self.model {
            for map in [&mut search.saved_by_model, &mut metrics.saved_by_model] {
                if let Some(tokens) = map.get_mut(model) {
                    *tokens = tokens.saturating_sub(debit);
                    if *tokens == 0 {
                        map.remove(model);
                    }
                }
            }
        }
        debit
    }
}

#[derive(Debug)]
pub struct MetricsStore {
    path: PathBuf,
    pending: Mutex<HashMap<Scope, RecentSearch>>,
}

impl MetricsStore {
    pub fn for_store(store: &SkillStore) -> Self {
        let root = store.root();
        Self {
            path: root.parent().unwrap_or(root).join("metrics.json"),
            pending: Mutex::default(),
        }
    }

    fn read(&self) -> io::Result<TokenMetrics> {
        match fs::read(&self.path) {
            Ok(bytes) => {
                let mut metrics: TokenMetrics = serde_json::from_slice(&bytes).unwrap_or_default();
                if metrics.daily.is_empty() && metrics.total_calls > 0 {
                    metrics.legacy_saved_tokens = metrics
                        .baseline_tokens
                        .saturating_sub(metrics.consumed_tokens);
                }
                Ok(metrics)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(TokenMetrics::default()),
            Err(e) => Err(e),
        }
    }

    fn refresh(mut metrics: TokenMetrics, full_load: u64) -> TokenMetrics {
        metrics.store_full_load_tokens = full_load;
        metrics.estimation_method = ESTIMATION_METHOD.into();
        (metrics.saved_tokens, metrics.savings_percent) =
            savings(metrics.baseline_tokens, metrics.consumed_tokens);
        metrics
    }

    /// Home and the title bar only need the counters. Never reopen the whole library on a timer.
    pub fn summary(&self) -> TokenMetrics {
        let mut metrics = self.read().unwrap_or_default();
        metrics.daily.clear();
        let last_known = metrics.store_full_load_tokens;
        Self::refresh(metrics, last_known)
    }

    pub fn load(&self, store: &SkillStore) -> TokenMetrics {
        Self::refresh(
            self.read().unwrap_or_default(),
            compute_store_full_load_tokens(store),
        )
    }

    fn update(
        &self,
        full_load: u64,
        change: impl FnOnce(&mut TokenMetrics),
    ) -> AppResult<TokenMetrics> {
        // Verrou système commun à Stdio et HTTP. Le fichier reste en place, le
        // verrou est relâché à la fermeture du descripteur, même après un crash.
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.path.with_extension("lock"))?;
        lock.lock()?;
        let mut metrics = self.read()?;
        change(&mut metrics);
        let metrics = Self::refresh(metrics, full_load);

        // Même répertoire pour un remplacement atomique. Un lecteur peut
        // consulter l'ancienne version jusqu'à la fin de la transaction.
        let mut tmp = NamedTempFile::new_in(self.path.parent().unwrap_or(Path::new(".")))?;
        serde_json::to_writer_pretty(&mut tmp, &metrics)?;
        tmp.as_file().sync_all()?;
        tmp.persist(&self.path).map_err(|e| e.error)?;
        Ok(metrics)
    }

    #[cfg(test)]
    pub fn record_tool_call(
        &self,
        tool_name: &str,
        consumed_tokens: u64,
        full_load: u64,
        model: Option<&str>,
    ) -> AppResult<TokenMetrics> {
        self.record_response(
            tool_name,
            consumed_tokens,
            full_load,
            model,
            CallContext::Independent,
        )
    }

    #[cfg(test)]
    pub(crate) fn record_response(
        &self,
        tool_name: &str,
        consumed_tokens: u64,
        full_load: u64,
        model: Option<&str>,
        context: CallContext,
    ) -> AppResult<TokenMetrics> {
        self.record_scoped(
            tool_name,
            consumed_tokens,
            full_load,
            model,
            context,
            Scope::default(),
        )
    }

    pub(crate) fn record_scoped(
        &self,
        tool_name: &str,
        consumed_tokens: u64,
        full_load: u64,
        model: Option<&str>,
        context: CallContext,
        scope: Scope,
    ) -> AppResult<TokenMetrics> {
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        pending.retain(|_, s| s.started.elapsed() < Duration::from_secs(300));
        let mut next = pending.get(&scope).cloned();
        let result = self.update(full_load, |metrics| {
            let now = Utc::now();
            let day = now.with_timezone(&Local).date_naive();
            let updated = now.to_rfc3339();
            let model = model.and_then(model_id);
            let generation = metrics
                .generation
                .get_or_insert_with(|| updated.clone())
                .clone();
            let explicit = scope.discovery.is_some();
            next = next
                .take()
                .filter(|s| s.day == day && s.model == model && s.generation == generation);
            let start = |slugs: HashSet<String>, tool| RecentSearch {
                slugs,
                day,
                model,
                started: Instant::now(),
                generation: generation.clone(),
                tool,
                remaining: full_load.saturating_sub(consumed_tokens),
            };
            let standalone = full_load.max(consumed_tokens);
            let baseline_tokens = match context {
                CallContext::Search(slugs) => {
                    if let Some(s) = next.as_mut().filter(|_| explicit) {
                        s.slugs.extend(slugs);
                        consumed_tokens - s.debit(metrics, consumed_tokens)
                    } else {
                        next = Some(start(
                            slugs,
                            if tool_name == "resolve" {
                                "resolve"
                            } else {
                                "search"
                            },
                        ));
                        standalone
                    }
                }
                CallContext::Read(ref slug) | CallContext::Followup(ref slug) => {
                    let followup = matches!(context, CallContext::Followup(_));
                    if let Some(s) = next.as_mut().filter(|s| {
                        explicit
                            || (s.slugs.contains(slug)
                                && (matches!(s.tool, "search" | "resolve") || followup))
                    }) {
                        consumed_tokens - s.debit(metrics, consumed_tokens)
                    } else if followup && !explicit {
                        // References are not part of the full SKILL.md baseline.
                        consumed_tokens
                    } else {
                        next = Some(start(HashSet::from([slug.clone()]), "read"));
                        standalone
                    }
                }
                // Confirming a previously delivered file earns no new full load.
                CallContext::Retained => match next.as_mut().filter(|_| explicit) {
                    Some(s) => consumed_tokens - s.debit(metrics, consumed_tokens),
                    None => consumed_tokens,
                },
                CallContext::Independent if matches!(tool_name, "search" | "read" | "execute") => {
                    standalone
                }
                _ => consumed_tokens,
            };
            metrics.total_calls = metrics.total_calls.saturating_add(1);
            let counter = match tool_name {
                "search" => Some(&mut metrics.search_calls),
                "resolve" => Some(&mut metrics.resolve_calls),
                "read" => Some(&mut metrics.read_calls),
                "execute" => Some(&mut metrics.execute_calls),
                "install" => Some(&mut metrics.install_calls),
                "uninstall" => Some(&mut metrics.uninstall_calls),
                _ => None,
            };
            if let Some(count) = counter {
                *count = count.saturating_add(1);
            }
            metrics.consumed_tokens = metrics.consumed_tokens.saturating_add(consumed_tokens);
            metrics.baseline_tokens = metrics.baseline_tokens.saturating_add(baseline_tokens);
            record_day(
                metrics,
                day,
                tool_name,
                consumed_tokens,
                baseline_tokens.saturating_sub(consumed_tokens),
                model,
            );
            metrics.updated_at = Some(updated);
        })?;
        pending.remove(&scope);
        if let Some(current) = next {
            if pending.len() >= 256 {
                if let Some(old) = pending
                    .iter()
                    .min_by_key(|(_, s)| s.started)
                    .map(|(k, _)| k.clone())
                {
                    pending.remove(&old);
                }
            }
            pending.insert(scope, current);
        }
        Ok(result)
    }

    pub fn reset(&self, store: &SkillStore) -> AppResult<TokenMetrics> {
        self.update(compute_store_full_load_tokens(store), |metrics| {
            *metrics = TokenMetrics::default();
        })
    }
}

pub fn estimate_onboarding_savings(
    store: &SkillStore,
    slugs: Option<&[String]>,
) -> AppResult<OnboardingSavingsEstimate> {
    let selected: HashSet<_> = slugs.unwrap_or_default().iter().collect();
    let mut estimate = OnboardingSavingsEstimate {
        estimation_method: ESTIMATION_METHOD.into(),
        ..Default::default()
    };
    let mut example_tokens = 0;
    for skill in store.list_skills()? {
        let slug = skill.slug;
        if !selected.is_empty() && !selected.contains(&slug) {
            continue;
        }
        let tokens = skill.estimated_tokens;
        estimate.skills_count += 1;
        estimate.full_load_tokens = estimate.full_load_tokens.saturating_add(tokens);
        if estimate.example_slug.is_none() || tokens > example_tokens {
            example_tokens = tokens;
            estimate.example_slug = Some(slug);
        }
    }
    let Some(example) = &estimate.example_slug else {
        return Ok(estimate);
    };

    // Même format que la réponse texte MCP de search(""), limité à l'import.
    let mut index = store.search("", None, None)?;
    index.retain(|skill| selected.is_empty() || selected.contains(&skill.slug));
    estimate.example_name = index
        .iter()
        .find(|skill| &skill.slug == example)
        .map(|s| s.name.clone());
    let summary = crate::mcp::compact_index(&index)?;
    estimate.filtered_tokens = estimate_tokens(&summary).saturating_add(example_tokens);
    (estimate.saved_tokens, estimate.savings_percent) =
        savings(estimate.full_load_tokens, estimate.filtered_tokens);
    Ok(estimate)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use tempfile::{tempdir, TempDir};

    fn fixture() -> (TempDir, SkillStore, MetricsStore) {
        let tmp = tempdir().unwrap();
        let store = SkillStore::new(tmp.path().join("skills")).unwrap();
        let metrics = MetricsStore::for_store(&store);
        assert_eq!(metrics.path, tmp.path().join("metrics.json"));
        (tmp, store, metrics)
    }

    fn add(store: &SkillStore, slug: &str, md: &str) {
        let dir = store.skill_dir(slug).unwrap();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), md).unwrap();
    }

    #[test]
    fn estimate_counts_unicode_scalars_and_rounds_up_per_file() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("x"), 1);
        assert_eq!(estimate_tokens("é😊あç"), 1);
        assert_eq!(estimate_tokens("é😊あç\n"), 2);
        let (_tmp, store, metrics) = fixture();
        add(&store, "one", "é");
        add(&store, "two", "😀");
        fs::write(store.root().join("one/data.txt"), "z".repeat(4096)).unwrap();
        assert_eq!(compute_store_full_load_tokens(&store), 2);
        assert_eq!(metrics.load(&store).store_full_load_tokens, 2);
        assert!(!metrics.path.exists());
    }

    #[test]
    fn records_all_tools_across_instances_and_refreshes_the_live_library() {
        let (_tmp, store, metrics) = fixture();
        for name in ["search", "read", "execute", "install", "uninstall"] {
            MetricsStore::for_store(&store)
                .record_tool_call(name, 5, if name == "read" { 30 } else { 1 }, None)
                .unwrap();
        }
        let fresh = SkillStore::new(store.root().into()).unwrap();
        add(&fresh, "new", "abcde");
        let summary = metrics.summary();
        assert_eq!(summary.total_calls, 5);
        assert_eq!(summary.store_full_load_tokens, 1);
        assert_eq!(summary.saved_tokens, 25);
        let counters = metrics.load(&fresh);
        assert_eq!(counters.total_calls, 5);
        assert_eq!(counters.search_calls, 1);
        assert_eq!(counters.read_calls, 1);
        assert_eq!(counters.execute_calls, 1);
        assert_eq!(counters.install_calls, 1);
        assert_eq!(counters.uninstall_calls, 1);
        assert_eq!(counters.consumed_tokens, 25);
        assert_eq!(counters.baseline_tokens, 50);
        assert_eq!(counters.saved_tokens, 25);
        assert_eq!(counters.savings_percent, 50.0);
        assert_eq!(counters.store_full_load_tokens, 2);
        assert_eq!(counters.estimation_method, ESTIMATION_METHOD);
        assert!(chrono::DateTime::parse_from_rfc3339(&counters.updated_at.unwrap()).is_ok());
        let json: serde_json::Value =
            serde_json::from_slice(&fs::read(&metrics.path).unwrap()).unwrap();
        assert_eq!(json["totalCalls"], 5);
        assert_eq!(json["savedTokens"], 25);
        assert_eq!(json["estimationMethod"], ESTIMATION_METHOD);
        assert!(json.get("updatedAt").unwrap().is_string());
    }

    #[test]
    fn legacy_totals_are_preserved_without_inventing_daily_history() {
        let (_tmp, store, metrics) = fixture();
        let old = TokenMetrics {
            total_calls: 9,
            consumed_tokens: 40,
            baseline_tokens: 90,
            ..Default::default()
        };
        let json = serde_json::to_value(old).unwrap();
        assert!(json.get("daily").is_none());
        fs::write(&metrics.path, serde_json::to_vec(&json).unwrap()).unwrap();
        metrics.record_tool_call("read", 4, 20, None).unwrap();
        metrics.record_tool_call("install", 3, 500, None).unwrap();
        let current = metrics.load(&store);
        assert_eq!((current.total_calls, current.saved_tokens), (11, 66));
        assert_eq!(current.legacy_saved_tokens, 50);
        assert_eq!(current.daily.len(), 1);
        let counters = current.daily.values().next().unwrap();
        assert_eq!(
            (counters["read"].calls, counters["read"].saved_tokens),
            (1, 16)
        );
        assert_eq!(
            (
                counters["install"].consumed_tokens,
                counters["install"].saved_tokens
            ),
            (3, 0)
        );
        assert!(metrics.summary().daily.is_empty());
        assert!(metrics.reset(&store).unwrap().daily.is_empty());
    }

    #[test]
    fn savings_keep_recognized_models_separate_and_discard_unknown_ids() {
        let (_tmp, store, metrics) = fixture();
        for model in [
            "openai/gpt-6.3-astra",
            "GPT-6.3-Astra",
            "claude-sonnet-4-6",
            "private label",
        ] {
            metrics
                .record_tool_call("search", 5, 25, Some(model))
                .unwrap();
        }
        let m = metrics.load(&store);
        assert_eq!(m.saved_tokens, 80);
        assert_eq!(m.saved_by_model.len(), 2);
        assert_eq!(m.saved_by_model["gpt-6.3-astra"], 40);
        assert_eq!(m.saved_by_model["claude-sonnet-4-6"], 20);
        assert_eq!(metrics.summary().saved_by_model, m.saved_by_model);
        assert_eq!(
            m.daily.values().next().unwrap()["search"].saved_by_model,
            m.saved_by_model
        );
        assert!(!fs::read_to_string(&metrics.path)
            .unwrap()
            .contains("private label"));
        assert!(metrics.reset(&store).unwrap().saved_by_model.is_empty());
    }

    #[test]
    fn search_debit_matches_site_model_and_daily_totals() {
        let (_tmp, store, metrics) = fixture();
        let model = Some("gpt-6.3-astra");
        let context = CallContext::Search(HashSet::from(["frontend-design".into()]));
        metrics
            .record_response("search", 274, 50_106, model, context)
            .unwrap();
        metrics
            .record_response(
                "read",
                2341,
                50_106,
                model,
                CallContext::Read("frontend-design".into()),
            )
            .unwrap();
        let m = metrics.load(&store);
        assert_eq!(
            (m.consumed_tokens, m.baseline_tokens, m.saved_tokens),
            (2615, 50106, 47491)
        );
        let day = m.daily.values().next().unwrap();
        assert_eq!(day["search"].saved_tokens, 47491);
        assert_eq!(day["read"].saved_tokens, 0);
        assert_eq!(day["read"].consumed_tokens, 2341);
        assert_eq!(day["search"].saved_by_model, m.saved_by_model);
        assert_eq!(m.saved_by_model["gpt-6.3-astra"], 47491);
        assert_eq!(m.consumed_by_model["gpt-6.3-astra"], 2615);
        assert_eq!(day["search"].consumed_by_model["gpt-6.3-astra"], 274);
        assert_eq!(day["read"].consumed_by_model["gpt-6.3-astra"], 2341);
        assert_eq!(
            m.consumed_by_model["gpt-6.3-astra"] + m.saved_by_model["gpt-6.3-astra"],
            m.baseline_tokens
        );
        metrics
            .record_response(
                "read",
                2341,
                50_106,
                model,
                CallContext::Read("unrelated".into()),
            )
            .unwrap();
        assert_eq!(metrics.summary().saved_tokens, 47491 + 50106 - 2341);
    }

    #[test]
    fn history_uses_calendar_days_and_fixed_tool_labels() {
        let mut counters = TokenMetrics::default();
        let today = NaiveDate::from_ymd_opt(2028, 3, 1).unwrap();
        for n in (0..100).rev() {
            record_day(
                &mut counters,
                today - chrono::Days::new(n),
                "untrusted input",
                20,
                0,
                None,
            );
        }
        record_day(&mut counters, today, "search", 3, 10, None);
        record_day(&mut counters, today, "search", 1, 2, None);
        assert_eq!(counters.daily.len(), 90);
        assert_eq!(counters.daily[&today]["other"].calls, 1);
        assert_eq!(counters.daily[&today]["search"].saved_tokens, 12);
        assert!(!serde_json::to_string(&counters)
            .unwrap()
            .contains("untrusted input"));
    }

    #[test]
    fn corrupt_metrics_recover_and_reset_preserves_live_cost_only() {
        let (_tmp, store, metrics) = fixture();
        add(&store, "present", "abcdefghij");
        fs::write(&metrics.path, b"{").unwrap();
        assert_eq!(metrics.load(&store).total_calls, 0);
        let one = metrics.record_tool_call("read", 1, 10, None).unwrap();
        assert_eq!((one.total_calls, one.saved_tokens), (1, 9));
        let mut stale = one;
        stale.saved_tokens = 0;
        stale.savings_percent = 0.0;
        fs::write(&metrics.path, serde_json::to_vec(&stale).unwrap()).unwrap();
        assert_eq!(metrics.load(&store).savings_percent, 90.0);
        let reset = metrics.reset(&store).unwrap();
        let expected = TokenMetrics {
            estimation_method: ESTIMATION_METHOD.into(),
            store_full_load_tokens: 3,
            ..Default::default()
        };
        let expected = serde_json::to_value(expected).unwrap();
        assert_eq!(serde_json::to_value(reset).unwrap(), expected);
        let fresh = MetricsStore::for_store(&store).load(&store);
        assert_eq!(serde_json::to_value(fresh).unwrap(), expected);
    }

    #[test]
    fn concurrent_writers_do_not_drop_calls_or_expose_partial_json() {
        let (_tmp, store, metrics) = fixture();
        metrics.reset(&store).unwrap();
        thread::scope(|scope| {
            for _ in 0..6 {
                scope.spawn(|| {
                    for _ in 0..12 {
                        MetricsStore::for_store(&store)
                            .record_tool_call("search", 1, 3, None)
                            .unwrap();
                        let bytes = fs::read(&metrics.path).unwrap();
                        let sample: TokenMetrics = serde_json::from_slice(&bytes).unwrap();
                        assert_eq!(sample.total_calls, sample.search_calls);
                        assert_eq!(sample.saved_tokens, 2 * sample.total_calls);
                    }
                });
            }
        });
        let result = metrics.load(&store);
        assert_eq!(result.total_calls, 72);
        assert_eq!(result.consumed_tokens, 72);
        assert_eq!(result.baseline_tokens, 216);
        assert_eq!(
            result
                .daily
                .values()
                .map(|day| day["search"].calls)
                .sum::<u64>(),
            72
        );
    }

    #[test]
    fn onboarding_counts_only_distinct_installed_slugs_and_includes_search_text() {
        let (_tmp, store, metrics) = fixture();
        let first = format!(
            "---\nname: Première\ndescription: Alpha\n---\n{}",
            "a".repeat(3000)
        );
        let second = format!("# Deuxième\n{}", "b".repeat(1800));
        add(&store, "first", &first);
        add(&store, "second", &second);
        add(&store, "other", &"x".repeat(5000));
        let slugs = ["first", "second", "first", "missing"].map(String::from);
        let sample = estimate_onboarding_savings(&store, Some(&slugs)).unwrap();
        assert!(!metrics.path.exists());
        assert_eq!(sample.skills_count, 2);
        assert_eq!(sample.example_name.as_deref(), Some("Première"));
        assert_eq!(sample.example_slug.as_deref(), Some("first"));
        assert_eq!(sample.estimation_method, ESTIMATION_METHOD);
        let mut index = store.search("", None, None).unwrap();
        index.retain(|skill| skill.slug != "other");
        let search = estimate_tokens(&crate::mcp::compact_index(&index).unwrap());
        assert_eq!(
            sample.full_load_tokens,
            estimate_tokens(&first) + estimate_tokens(&second)
        );
        assert_eq!(sample.filtered_tokens, search + estimate_tokens(&first));
        assert_eq!(sample.saved_tokens, estimate_tokens(&second) - search);
        assert!(sample.savings_percent > 0.0 && sample.savings_percent < 100.0);
        metrics.record_tool_call("execute", 11, 12, None).unwrap();
        let before = fs::read(&metrics.path).unwrap();
        let all = estimate_onboarding_savings(&store, None).unwrap();
        assert_eq!(all.skills_count, 3);
        assert_eq!(all.full_load_tokens, compute_store_full_load_tokens(&store));
        let empty = estimate_onboarding_savings(&store, Some(&[])).unwrap();
        assert_eq!(
            serde_json::to_value(all).unwrap(),
            serde_json::to_value(empty).unwrap()
        );
        assert_eq!(fs::read(&metrics.path).unwrap(), before);
    }

    #[test]
    fn onboarding_does_not_invent_savings_for_empty_or_small_libraries() {
        let (_tmp, store, metrics) = fixture();
        let empty = estimate_onboarding_savings(&store, None).unwrap();
        assert_eq!(
            (
                empty.skills_count,
                empty.filtered_tokens,
                empty.saved_tokens
            ),
            (0, 0, 0)
        );
        assert!(empty.example_slug.is_none() && empty.example_name.is_none());
        add(&store, "one", "Hi");
        let one = estimate_onboarding_savings(&store, None).unwrap();
        assert!(one.filtered_tokens > one.full_load_tokens);
        assert_eq!(one.saved_tokens, 0);
        assert_eq!(one.savings_percent, 0.0);
        assert!(!metrics.path.exists());
    }
}
