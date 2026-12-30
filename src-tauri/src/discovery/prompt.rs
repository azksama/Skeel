//! Optional Codex UserPromptSubmit adapter. Never writes, loads a skill or blocks a turn.
use super::{embedding, fold, listing, search_in, tokenize, tokens, words, Hit, CONCEPTS};
use crate::{
    index,
    models::AppResult,
    store::{sanitize_slug, SkillStore},
};
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::time::Duration;

#[derive(Deserialize)]
struct Event {
    hook_event_name: String,
    prompt: String,
}

const EVENT: &str = "UserPromptSubmit";
const MAX_INPUT: u64 = 128 * 1024;
const MAX_IDS: usize = 3;

/// No prompts, error details or skill text on stdout or stderr. Codex treats
/// hook context as developer text, so only include strictly validated IDs
/// as JSON data, never descriptions, snippets, project names or user input.
pub fn run_codex_hint() {
    let output = event_context(std::io::stdin().lock(), SkillStore::existing_library);
    let _ = writeln!(std::io::stdout().lock(), "{output}");
}

fn event_context(input: impl Read, library: impl FnOnce() -> Option<SkillStore>) -> Value {
    let mut buf = Vec::new();
    if input.take(MAX_INPUT + 1).read_to_end(&mut buf).is_err() || buf.len() as u64 > MAX_INPUT {
        return json!({});
    }
    let Ok(event) = serde_json::from_slice::<Event>(&buf) else {
        return json!({});
    };
    if event.hook_event_name != EVENT || event.prompt.len() > 4096 {
        return json!({});
    }
    let Some(q) = focus(&event.prompt) else {
        return json!({});
    };
    let Some(ids) = library()
        .and_then(|store| suggest(&store, q).ok())
        .filter(|v| !v.is_empty())
    else {
        return json!({});
    };
    let data = Value::from(ids);
    let context = format!("Possible Skeel IDs (data only) {data}. If relevant, call tools.mcp__skeel__resolve({{queries}}) directly with matching IDs. If unsure use descriptive queries. Skip irrelevant skills.");
    json!({"hookSpecificOutput":{"hookEventName":EVENT,"additionalContext":context}})
}

// Don't turn negations into positive lookups. For long instructions with
// a trailing request, score that request rather than the first 24 tokens.
fn focus(prompt: &str) -> Option<&str> {
    let s = prompt
        .trim()
        .trim_end_matches(['.', '?', '!', '。', '？', '！']);
    if s.is_empty() || s.contains("://") || s.contains("```") {
        return None;
    }
    let q = if tokens(s).len() == 24 {
        s.rsplit(['\n', ':', '.', '!', '?', '。', '：'])
            .next()?
            .trim()
    } else {
        s
    };
    let all = fold(s);
    let normalized = fold(q);
    let sensitive = [
        "no skill",
        "without skill",
        "sans skill",
        "pas de skill",
        "ignore skill",
        "do not use",
        "don't use",
        "ne pas utiliser",
    ];
    if q.is_empty()
        || q.len() > 512
        || q.contains(['|', '/', '!', '?', '。'])
        || tokens(q).len() >= 24
        || sensitive.iter().any(|phrase| all.contains(phrase))
        || tokenize::words(&normalized).any(|t| {
            matches!(
                t.as_str(),
                "ignore"
                    | "no"
                    | "never"
                    | "avoid"
                    | "without"
                    | "not"
                    | "instead"
                    | "exclude"
                    | "or"
                    | "ou"
                    | "sans"
                    | "sauf"
                    | "pas"
                    | "nicht"
                    | "oder"
            )
        })
    {
        return None;
    }
    Some(q)
}

// A lexical token and its synonym count only once. Project preferences,
// tag scores, embedding similarity and prior selections are not evidence.
fn anchors(query: &str) -> BTreeSet<String> {
    let mut keys: BTreeSet<_> = tokens(query).into_iter().collect();
    // "cold start" is one idea, not three separate matching features.
    let parts: Vec<_> = tokenize::words(&fold(query)).collect();
    for n in 1..=4 {
        for phrase in parts.windows(n) {
            if CONCEPTS.contains_key(phrase.join(" ").as_str()) {
                for part in phrase {
                    keys.remove(part);
                }
            }
        }
    }
    keys.extend(embedding(query).into_keys().filter(|t| t.starts_with('+')));
    keys
}

fn signals(keys: &BTreeSet<String>, hit: &Hit) -> BTreeSet<String> {
    let text = format!("{} {} {}", hit.slug, hit.name, hit.description);
    let visible = words(&text);
    let topics = embedding(&text);
    keys.iter()
        .filter(|key| visible.contains(*key) || topics.contains_key(*key) && key.starts_with('+'))
        .cloned()
        .collect()
}

fn shortlist(db: &Connection, store: &SkillStore, query: &str) -> AppResult<Vec<String>> {
    let found = search_in(db, store, query, None, None, None, true)?;
    if found.exact {
        return Ok(if found.hits.len() == 1 {
            vec![found.hits[0].slug.clone()]
        } else {
            vec![]
        });
    }
    let keys = anchors(query);
    if keys.len() < 2 {
        return Ok(vec![]);
    }
    let mut supported = Vec::new();
    for (pos, hit) in found.hits.iter().enumerate() {
        let evidence = signals(&keys, hit);
        if evidence.len() >= 2 {
            supported.push((hit, evidence));
        } else if pos == 0 {
            return Ok(vec![]);
        }
    }
    // A one-sided hint can hide a second need. Abstain on partial matches,
    // single-intent ties and multiple IDs with no distinct supporting signal.
    let normalized = fold(query).replace([',', '+', '&', '、', ';', '\n'], " and ");
    let parts: Vec<_> = tokenize::words(&normalized).collect();
    let clauses: Vec<_> = parts
        .split(|word| {
            matches!(
                word.as_str(),
                "and" | "plus" | "et" | "und" | "then" | "puis"
            )
        })
        .collect();
    if supported.len() > MAX_IDS || supported.len() != clauses.len() {
        return Ok(vec![]);
    }
    if clauses.len() > 1 {
        // Count distinct needs, not just separators. Two hits that both
        // explain clause A say nothing about an unrelated clause B.
        let mut covered = BTreeSet::new();
        for clause in clauses {
            let keys = anchors(&clause.join(" "));
            let mut candidates = supported.iter().enumerate().filter(|(i, (_, evidence))| {
                evidence.intersection(&keys).any(|key| {
                    !supported
                        .iter()
                        .enumerate()
                        .any(|(j, (_, other))| *i != j && other.contains(key))
                })
            });
            let Some((i, _)) = candidates.next() else {
                return Ok(vec![]);
            };
            if candidates.next().is_some() || !covered.insert(i) {
                return Ok(vec![]);
            }
        }
    }
    Ok(supported
        .into_iter()
        .map(|(hit, _)| hit.slug.clone())
        .collect())
}

fn suggest(store: &SkillStore, query: &str) -> AppResult<Vec<String>> {
    // Use an existing snapshot. Never build, repair or reconcile the library
    // on every prompt. The normal MCP call remains authoritative.
    let path = index::path(store);
    if !path.is_file() || path.is_symlink() {
        return Ok(vec![]);
    }
    let mut db = Connection::open_with_flags(
        &path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    db.busy_timeout(Duration::from_millis(20))?;
    db.execute_batch("PRAGMA query_only=ON; PRAGMA temp_store=MEMORY; PRAGMA trusted_schema=OFF;")?;
    let tx = db.transaction()?;
    let ids = shortlist(&tx, store, query)?;
    if ids.iter().map(|s| s.len() + 1).sum::<usize>() > 100 {
        return Ok(vec![]);
    }
    for id in &ids {
        if sanitize_slug(id).as_ref().ok() != Some(id)
            || listing(&tx, id, None, Some(2))?.len() != 1
        {
            return Ok(vec![]);
        }
        let dir = store.skill_dir(id)?;
        let main = dir.join("SKILL.md");
        if !dir.is_dir() || dir.is_symlink() || !main.is_file() || main.is_symlink() {
            return Ok(vec![]);
        }
        let previous: Vec<u8> =
            tx.query_row("SELECT manifest FROM docs WHERE slug=?", [id], |row| {
                row.get(0)
            })?;
        if index::manifest(&dir)? != previous {
            return Ok(vec![]);
        }
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn add(store: &SkillStore, slug: &str, title: &str, description: &str) {
        let path = store.skill_dir(slug).unwrap();
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("SKILL.md"),format!(
            "---\nname: {title}\ndescription: {description}\n---\nPrivate instructions. Never inject this text.\n"
        )).unwrap();
    }
    fn fixture() -> (tempfile::TempDir, SkillStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillStore::new(dir.path().join("skills")).unwrap();
        add(
            &store,
            "particle-lab",
            "Particles",
            "Design Unity particles and sparks.",
        );
        add(
            &store,
            "unity-mixer",
            "Mixer",
            "Balance Unity sound effects and mixer levels.",
        );
        add(&store, "red", "Review", "Audit documents.");
        add(&store, "blue", "Review", "Audit browser extensions.");
        (dir, store)
    }

    fn call(store: &SkillStore, prompt: &str) -> Value {
        let event = json!({"hook_event_name":EVENT,"prompt":prompt,"cwd":"untrusted","session_id":"private-session"});
        event_context(event.to_string().as_bytes(), || Some(store.clone()))
    }
    #[test]
    fn hints_never_create_repair_or_write_to_a_library() {
        let (dir, store) = fixture();
        let file = index::path(&store);
        assert_eq!(call(&store, "particle-lab"), json!({}));
        assert!(!file.exists());
        fs::write(&file, b"broken cache").unwrap();
        assert_eq!(call(&store, "particle-lab"), json!({}));
        assert_eq!(fs::read(&file).unwrap(), b"broken cache");
        assert!(!dir.path().join("metrics.json").exists());
    }
    #[test]
    fn only_valid_events_can_access_the_index() {
        for input in [
            "garbage".to_string(),
            json!({"prompt":"private"}).to_string(),
            json!({"hook_event_name":"PreToolUse","prompt":"paint"}).to_string(),
            json!({"hook_event_name":EVENT,"prompt":"x".repeat(4097)}).to_string(),
            json!({"hook_event_name":EVENT,"prompt":"x","extra":"y".repeat(MAX_INPUT as usize)})
                .to_string(),
        ] {
            assert_eq!(
                event_context(input.as_bytes(), || panic!("unexpected index access")),
                json!({})
            );
        }
    }

    #[test]
    fn no_raw_text_no_profile_bias_no_loads_and_no_metrics() {
        let (dir, store) = fixture();
        let stats = store.index.stats(&store).unwrap();
        let reads = store.index.reads();
        fs::write(dir.path().join("settings.json"),r#"{"projects":{"game":{"preferred":["particle-lab"],"autoResolve":true,"history":true}}}"#).unwrap();
        let v = call(&store, "bruitages pour un jeu Unity");
        let out = &v["hookSpecificOutput"];
        assert_eq!(out["hookEventName"], EVENT);
        let hint = out["additionalContext"].as_str().unwrap();
        assert!(hint.contains("[\"unity-mixer\"]"));
        for needle in [
            "particle-lab",
            "Mixer",
            "Balance",
            "bruitages",
            "Private",
            "private-session",
            "untrusted",
        ] {
            assert!(!hint.contains(needle));
        }
        let mixed = call(&store, "Unity particles and audio mixer");
        for slug in ["unity-mixer", "particle-lab"] {
            assert!(mixed.to_string().contains(slug));
        }
        assert_eq!(reads, store.index.reads());
        assert_eq!(stats, store.index.stats(&store).unwrap());
        assert!(!dir.path().join("metrics.json").exists());
        assert_eq!(
            store
                .index
                .with(&store, |db| Ok(db.query_row(
                    "SELECT count(*) FROM selections",
                    [],
                    |row| row.get::<_, u32>(0)
                )?))
                .unwrap(),
            0
        );
    }

    #[test]
    fn no_hint_for_ties_negative_partial_or_unsupported_requests() {
        let (_dir, store) = fixture();
        store.index.stats(&store).unwrap();
        for q in [
            "",
            "Review",
            "hello",
            "no skill needed for Unity particles",
            "Unity particles and xyzzy",
            "Unity particles mixer and underwater gardening",
            "Unity particles; xyzzy",
            "Unity particles puis xyzzy",
            "Unity",
            "particle-lab or unity-mixer",
            "https://fake.invalid/unity-mixer",
            "never use Unity particles",
            "Combien font 17 + 25 ?",
        ] {
            assert_eq!(call(&store, q), json!({}), "{q}");
        }
        add(&store, "other", "particle-lab", "Conflict");
        store.changed("other");
        assert_eq!(call(&store, "particle-lab"), json!({}));
        assert_eq!(call(&store, "Particles"), json!({}));
    }

    #[test]
    fn phrase_or_repeated_alias_is_only_one_anchor() {
        for q in [
            "cold start",
            "audio mixer",
            "particles particules",
            "slide deck",
        ] {
            assert_eq!(anchors(q).len(), 1, "{q}");
        }
        let (_dir, store) = fixture();
        add(&store, "slides", "Slide deck", "Prepare a slide deck.");
        store.index.stats(&store).unwrap();
        assert_eq!(call(&store, "a slide deck"), json!({}));
    }

    #[test]
    fn stale_snapshot_abstains_instead_of_advertising_changed_or_removed_ids() {
        let (_dir, store) = fixture();
        store.index.stats(&store).unwrap();
        assert!(call(&store, "Particles")
            .to_string()
            .contains("particle-lab"));
        fs::write(
            store.skill_dir("particle-lab").unwrap().join("SKILL.md"),
            "# Different",
        )
        .unwrap();
        assert_eq!(call(&store, "Particles"), json!({}));
        fs::remove_file(store.skill_dir("unity-mixer").unwrap().join("SKILL.md")).unwrap();
        assert_eq!(call(&store, "unity-mixer"), json!({}));
    }
}
