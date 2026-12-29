//! Estimations locales. Seuls les appels MCP alimentent l'activité persistante.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use chrono::Utc;
use tempfile::NamedTempFile;

use crate::models::{AppResult, OnboardingSavingsEstimate, TokenMetrics};
use crate::store::SkillStore;

pub const ESTIMATION_METHOD: &str = "local_chars_div_4";

pub fn estimate_tokens(text: &str) -> u64 {
    (text.chars().count() as u64).div_ceil(4)
}

fn markdown_tokens(path: &Path) -> io::Result<u64> {
    Ok(estimate_tokens(&String::from_utf8_lossy(&fs::read(path)?)))
}

pub fn compute_store_full_load_tokens(store: &SkillStore) -> u64 {
    store
        .skill_markdowns()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(_, path)| markdown_tokens(&path).ok())
        .fold(0, u64::saturating_add)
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

pub struct MetricsStore {
    path: PathBuf,
}

impl MetricsStore {
    pub fn for_store(store: &SkillStore) -> Self {
        let root = store.root();
        Self {
            path: root.parent().unwrap_or(root).join("metrics.json"),
        }
    }

    fn read(&self) -> io::Result<TokenMetrics> {
        match fs::read(&self.path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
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
        let metrics = self.read().unwrap_or_default();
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

    pub fn record_tool_call(
        &self,
        tool_name: &str,
        consumed_tokens: u64,
        full_load: u64,
    ) -> AppResult<TokenMetrics> {
        let baseline_tokens = match tool_name {
            "search" | "read" | "execute" => full_load,
            _ => consumed_tokens,
        };
        self.update(full_load, |metrics| {
            metrics.total_calls = metrics.total_calls.saturating_add(1);
            let counter = match tool_name {
                "search" => Some(&mut metrics.search_calls),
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
            metrics.baseline_tokens = metrics
                .baseline_tokens
                .saturating_add(baseline_tokens.max(consumed_tokens));
            metrics.updated_at = Some(Utc::now().to_rfc3339());
        })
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
    for (slug, path) in store.skill_markdowns()? {
        if !selected.is_empty() && !selected.contains(&slug) {
            continue;
        }
        let tokens = markdown_tokens(&path)?;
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
                .record_tool_call(name, 5, if name == "read" { 30 } else { 1 })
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
    fn corrupt_metrics_recover_and_reset_preserves_live_cost_only() {
        let (_tmp, store, metrics) = fixture();
        add(&store, "present", "abcdefghij");
        fs::write(&metrics.path, b"{").unwrap();
        assert_eq!(metrics.load(&store).total_calls, 0);
        let one = metrics.record_tool_call("read", 1, 10).unwrap();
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
                            .record_tool_call("search", 1, 3)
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
        metrics.record_tool_call("execute", 11, 12).unwrap();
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
