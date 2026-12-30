//! Two-stage discovery. Identity uses two B-tree probes. Hybrid queries
//! rerank a union of lexical, spelling and sparse semantic postings.
use crate::{
    models::{AppResult, DiscoveryProfile, SkillCollection, SkillMeta, SkillSearchResult as Hit},
    store::{make_snippet, SkillStore},
    tagger::{self, tokenize},
};
use rusqlite::{params, Connection};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

pub(crate) mod prompt;

type Vector = BTreeMap<String, f32>;
fn fold(s: &str) -> String {
    s.to_lowercase()
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .collect()
}

static CONCEPTS: LazyLock<HashMap<String, &'static str>> = LazyLock::new(|| {
    let mut map = HashMap::new();
    for row in include_str!("../data/concepts.tsv").lines() {
        let (id, terms) = row.split_once('\t').expect("concept row");
        for term in terms.split('|') {
            map.insert(fold(term), id);
        }
    }
    map
});

// A sparse L2-normalized topic embedding, augmented with multilingual
// subtopics. No runtime, network, model download, or external vector store.
pub(crate) fn embedding(text: &str) -> Vector {
    let text = &text[..text.floor_char_boundary(text.len().min(4096))];
    let mut v = tagger::project(text);
    v.retain(|_, w| *w >= 0.35);
    let normalized = fold(text);
    let words = tokenize::words(&normalized).collect::<Vec<_>>();
    let mut add = |s: &str| {
        if let Some(dim) = CONCEPTS.get(s) {
            v.insert(format!("+{dim}"), 2.25);
        }
    };
    for n in 1..=4 {
        for phrase in words.windows(n) {
            add(&phrase.join(" "));
        }
    }
    if normalized.chars().any(|c| c >= '\u{3040}') {
        for (term, dim) in CONCEPTS.iter() {
            if term.chars().any(|c| c >= '\u{3040}') && normalized.contains(term) {
                v.insert(format!("+{dim}"), 2.25);
            }
        }
    }
    let norm = v.values().map(|x| x * x).sum::<f32>().sqrt();
    for x in v.values_mut() {
        *x /= norm;
    }
    v
}

#[derive(Default)]
struct Profile {
    prefs: DiscoveryProfile,
    selected: HashMap<String, f64>,
}

fn key(project: &str) -> Vec<u8> {
    Sha256::digest(project.as_bytes()).to_vec()
}

fn profile(store: &SkillStore, project: &str) -> Option<Profile> {
    #[derive(Deserialize)]
    struct Configuration {
        projects: HashMap<String, DiscoveryProfile>,
        #[serde(default)]
        collections: Vec<SkillCollection>,
    }
    let data = std::fs::read(store.root().parent()?.join("settings.json")).ok()?;
    let mut settings: Configuration = serde_json::from_slice(&data).ok()?;
    let mut prefs = settings.projects.remove(project)?;
    for group in settings.collections {
        if prefs.collections.contains(&group.name) {
            prefs.preferred.extend(group.slugs);
        }
    }
    Some(Profile {
        prefs,
        ..Default::default()
    })
}

pub(crate) fn forget(store: &SkillStore, project: &str) -> AppResult<()> {
    store.index.with(store, |db| {
        db.execute("DELETE FROM selections WHERE project=?", [key(project)])?;
        Ok(())
    })
}

pub(crate) fn selected(store: &SkillStore, project: &str, slug: &str) -> AppResult<()> {
    if !profile(store, project).is_some_and(|p| p.prefs.history) {
        return Ok(());
    }
    store.index.with(store,|db|{
        let id=key(project);
        db.execute("INSERT INTO selections VALUES(?1,?2,1,?3)
            ON CONFLICT(project,slug) DO UPDATE SET uses=min(uses+1,4),last=excluded.last",
            params![id,slug,chrono::Utc::now().timestamp_millis()])?;
        db.execute("DELETE FROM selections WHERE project=?1 AND slug IN
            (SELECT slug FROM selections WHERE project=?1 ORDER BY last DESC,slug LIMIT -1 OFFSET 128)",[id])?;
        Ok(())
    })
}

impl Profile {
    fn boost(&self, meta: &SkillMeta, words: &HashSet<String>) -> f64 {
        let relevant = self
            .prefs
            .technologies
            .iter()
            .chain(&self.prefs.categories)
            .any(|tag| {
                words.contains(&fold(tag)) || meta.tags.iter().any(|s| s.eq_ignore_ascii_case(tag))
            });
        (if relevant { 0.09 } else { 0. })
            + (if self.prefs.preferred.contains(&meta.slug) {
                0.10
            } else {
                0.
            })
            + self.selected.get(&meta.slug).copied().unwrap_or_default()
    }
}

fn hit(meta: SkillMeta, score: f64, snippet: String) -> Hit {
    Hit {
        slug: meta.slug,
        name: meta.name,
        description: meta.description,
        tags: meta.tags,
        files: meta.files,
        scripts: meta.scripts,
        score,
        snippet,
    }
}

#[derive(Clone)]
pub(crate) struct Matches {
    pub hits: Vec<Hit>,
    pub exact: bool,
    pub confident: bool,
}

fn filter(meta: &SkillMeta, tag: Option<&str>) -> bool {
    tag.is_none_or(|t| {
        t.trim().is_empty()
            || meta
                .tags
                .iter()
                .any(|s| s.trim().to_lowercase() == t.trim().to_lowercase())
    })
}

const IDENTITY: &str = "SELECT meta FROM docs WHERE id IN
    (SELECT id FROM docs WHERE slug=?1 UNION SELECT id FROM docs WHERE title=?1)
    ORDER BY title,slug";

fn listing(
    db: &Connection,
    q: &str,
    tag: Option<&str>,
    limit: Option<usize>,
) -> AppResult<Vec<Hit>> {
    let mut stmt = db.prepare_cached(if q.is_empty() {
        "SELECT meta FROM docs ORDER BY title,slug"
    } else {
        IDENTITY
    })?;
    let mut rows = if q.is_empty() {
        stmt.query([])?
    } else {
        stmt.query([q])?
    };
    let mut hits = Vec::new();
    while let Some(row) = rows.next()? {
        if hits.len() >= limit.unwrap_or(usize::MAX) {
            break;
        }
        let meta: SkillMeta = serde_json::from_str(&row.get::<_, String>(0)?)?;
        if filter(&meta, tag) {
            let text = make_snippet("", &[], &meta.description);
            hits.push(hit(meta, if q.is_empty() { 1. } else { 1000. }, text));
        }
    }
    Ok(hits)
}

#[derive(Default)]
struct Evidence {
    bm: f64,
    fuzzy: bool,
}
fn candidates(
    db: &Connection,
    q: &str,
    terms: &[String],
    vector: &Vector,
    cap: i64,
) -> AppResult<BTreeMap<i64, Evidence>> {
    let mut pool = BTreeMap::<i64, Evidence>::new();
    let mut collect = |sql: &str, expr: String, typo: bool| -> AppResult<()> {
        if expr.is_empty() {
            return Ok(());
        }
        let mut stmt = db.prepare_cached(sql)?;
        let mut rows = stmt.query(params![expr, cap])?;
        while let Some(row) = rows.next()? {
            let e = pool.entry(row.get(0)?).or_default();
            if typo {
                e.fuzzy = true;
            } else {
                e.bm = -row.get::<_, f64>(1)?;
            }
        }
        Ok(())
    };
    let query = terms
        .iter()
        .map(|w| {
            if w.chars().count() >= 4 {
                format!("\"{w}\"*")
            } else {
                format!("\"{w}\"")
            }
        })
        .collect::<Vec<_>>()
        .join(" OR ");
    collect(
        "SELECT rowid,rank FROM terms WHERE terms MATCH ?1
        AND rank MATCH 'bm25(9.0,8.0,5.0,4.0,1.0,0.8)' ORDER BY rank LIMIT ?2",
        query,
        false,
    )?;
    // Trigram postings generate a shortlist. A bounded edit distance still
    // has to validate it; sharing three characters is not evidence of intent.
    if q.split_whitespace().count() <= 3 && (3..=96).contains(&q.chars().count()) {
        let chars = q.chars().collect::<Vec<_>>();
        let grams = chars
            .windows(3)
            .filter(|s| s.iter().all(|c| c.is_alphanumeric()))
            .map(|w| format!("\"{}\"", w.iter().collect::<String>()))
            .take(32)
            .collect::<Vec<_>>()
            .join(" OR ");
        collect(
            "SELECT rowid FROM labels WHERE labels MATCH ?1 ORDER BY rank LIMIT ?2",
            grams,
            true,
        )?;
    }
    let mut stmt = db
        .prepare_cached("SELECT doc FROM vectors WHERE dim=?1 ORDER BY weight DESC,doc LIMIT ?2")?;
    let mut dims = vector.iter().collect::<Vec<_>>();
    dims.sort_by(|a, b| b.1.total_cmp(a.1));
    for (dim, _) in dims.into_iter().take(8) {
        for id in stmt.query_map(params![dim, cap.clamp(24, 96)], |r| r.get::<_, i64>(0))? {
            pool.entry(id?).or_default();
        }
    }
    Ok(pool)
}

fn normalize(s: &str) -> String {
    s.trim().to_lowercase().replace([' ', '_'], "-")
}

struct Candidate {
    hit: Hit,
    base: f64,
    anchors: usize,
    coverage: usize,
    similarity: f64,
}

fn tokens(q: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let normalized = fold(q);
    let skill_authoring = tokenize::words(&normalized)
        .any(|s| matches!(s.as_str(), "skill" | "skills"))
        && tokenize::words(&normalized).any(|s| {
            matches!(
                s.as_str(),
                "create"
                    | "creer"
                    | "make"
                    | "write"
                    | "build"
                    | "author"
                    | "design"
                    | "install"
                    | "update"
                    | "manage"
                    | "find"
                    | "discover"
            )
        });
    if skill_authoring {
        return tokenize::words(&normalized)
            .filter(|s| {
                matches!(
                    s.as_str(),
                    "create" | "creer" | "make" | "write" | "build" | "skill" | "skills"
                ) || tokenize::informative(s)
            })
            .take(24)
            .collect();
    }
    tokenize::words(&normalized)
        .filter(|t| {
            tokenize::informative(t)
                && !matches!(
                    t.as_str(),
                    "skill"
                        | "skills"
                        | "please"
                        | "need"
                        | "help"
                        | "my"
                        | "our"
                        | "me"
                        | "can"
                        | "you"
                        | "je"
                        | "mon"
                        | "ma"
                        | "mes"
                        | "un"
                        | "les"
                        | "au"
                        | "une"
                        | "creer"
                        | "faire"
                        | "want"
                        | "would"
                        | "what"
                        | "which"
                        | "some"
                        | "aide"
                        | "make"
                        | "like"
                        | "thanks"
                        | "its"
                        | "do"
                        | "it"
                        | "der"
                        | "die"
                        | "das"
                        | "den"
                        | "mit"
                        | "und"
                        | "fur"
                )
                && seen.insert(t.clone())
        })
        .take(24)
        .collect()
}

fn words(text: &str) -> HashSet<String> {
    tokenize::words(&fold(text)).collect()
}

fn rank(
    db: &Connection,
    q: &str,
    terms: &[String],
    tag: Option<&str>,
    profile: &Profile,
    cap: i64,
) -> AppResult<Vec<Candidate>> {
    let vector = embedding(q);
    let pool = candidates(db, q, terms, &vector, cap)?;
    let mut candidates = Vec::new();
    let mut stmt=db.prepare_cached("SELECT meta,vector,substr(body,1,8192) FROM docs JOIN terms ON docs.id=terms.rowid WHERE docs.id=?1")?;
    let max_bm = pool.values().map(|e| e.bm).fold(0., f64::max).max(1e-12);
    let label = normalize(q);
    for (id, e) in pool {
        let mut rows = stmt.query([id])?;
        let Some(row) = rows.next()? else {
            continue;
        };
        let m: SkillMeta = serde_json::from_str(&row.get::<_, String>(0)?)?;
        if !filter(&m, tag) {
            continue;
        }
        let v: Vector = serde_json::from_str(&row.get::<_, String>(1)?)?;
        let similarity = vector
            .iter()
            .map(|(k, w)| v.get(k).copied().unwrap_or_default() * w)
            .sum::<f32>() as f64;
        let typo = e.fuzzy
            && crate::mcp::similar_label(&label, &normalize(&m.slug))
                .max(crate::mcp::similar_label(&label, &normalize(&m.name)))
                >= 87;
        if !typo && e.bm == 0. && similarity < 0.44 {
            continue;
        }
        let labels = words(&format!("{} {}", m.slug, m.name));
        let tags = words(&m.tags.join(" "));
        let desc = words(&m.description);
        let mut anchors = 0;
        let mut coverage = 0;
        let mut score = 0.;
        for t in terms {
            let matches = |set: &HashSet<String>| {
                set.contains(t)
                    || (t.len() >= 4
                        && set
                            .iter()
                            .any(|w| w.trim_end_matches('s') == t.trim_end_matches('s')))
            };
            let (a, b, c) = (matches(&labels), matches(&tags), matches(&desc));
            if a || b || c {
                coverage += 1;
                if a || c {
                    anchors += 1;
                }
                score += if a {
                    1.45
                } else if b {
                    1.12
                } else {
                    1.
                };
                if c && (a || b) {
                    score += 0.25;
                }
            }
        }
        let lexical = score / (terms.len().max(1) as f64).sqrt();
        let base = lexical
            + 0.85 * similarity
            + 0.72 * (e.bm / max_bm).sqrt()
            + if typo { 3.0 } else { 0. };
        if base < 0.36 && e.bm == 0. {
            continue;
        }
        let body: String = row.get(2)?;
        let snippet = make_snippet(&body, terms, &m.description);
        let adjusted = base * (1. + profile.boost(&m, &labels));
        candidates.push(Candidate {
            hit: hit(m, adjusted, snippet),
            base,
            anchors,
            coverage,
            similarity,
        });
    }
    candidates.sort_by(|a, b| {
        b.hit
            .score
            .total_cmp(&a.hit.score)
            .then_with(|| a.hit.name.to_lowercase().cmp(&b.hit.name.to_lowercase()))
            .then_with(|| a.hit.slug.cmp(&b.hit.slug))
    });
    Ok(candidates)
}

// The auto path is opt-in. A semantic neighbour alone, a typo or a
// personalized boost must never authorize loading a document.
#[derive(Copy, Clone)]
struct Gate {
    min_cosine: f64,
    min_score: f64,
    max_ratio: f64,
}
const AUTO: Gate = Gate {
    min_cosine: 0.65,
    min_score: 3.2,
    max_ratio: 0.60,
};
fn confident(q: &str, terms: &[String], ranked: &[Candidate], gate: Gate) -> bool {
    let Some(top) = ranked.first() else {
        return false;
    };
    if terms.len() < 2
        || terms.len() >= 24
        || top.anchors < 2
        || top.coverage != terms.len()
        || top.similarity < gate.min_cosine
        || top.base < gate.min_score
        || q.contains(['/', ',', ';', '+', '&', '|', '?'])
        || tokenize::words(q).any(|s| {
            matches!(
                s.as_str(),
                "not"
                    | "no"
                    | "without"
                    | "ignore"
                    | "or"
                    | "and"
                    | "et"
                    | "ou"
                    | "sans"
                    | "pas"
                    | "und"
                    | "oder"
                    | "nicht"
            )
        })
    {
        return false;
    }
    ranked
        .iter()
        .skip(1)
        .all(|other| other.base < top.base * gate.max_ratio && other.coverage < terms.len())
}

pub(crate) fn search(
    store: &SkillStore,
    query: &str,
    limit: Option<usize>,
    tag: Option<&str>,
    project: Option<&str>,
    resolve: bool,
) -> AppResult<Matches> {
    store.index.with(store, |db| {
        search_in(db, store, query, limit, tag, project, resolve)
    })
}

// Resolve all intents against one SQLite snapshot. No file reads for unselected hits.
pub(crate) fn batch(
    store: &SkillStore,
    queries: &[String],
    project: Option<&str>,
) -> AppResult<Vec<Matches>> {
    store.index.with(store, |db| {
        let mut unique = HashMap::<String, Matches>::new();
        queries
            .iter()
            .map(|q| {
                let key = q.trim().to_lowercase();
                if let Some(result) = unique.get(&key) {
                    return Ok(result.clone());
                }
                let result = search_in(db, store, &key, None, None, project, true)?;
                unique.insert(key, result.clone());
                Ok(result)
            })
            .collect()
    })
}

fn search_in(
    db: &Connection,
    store: &SkillStore,
    query: &str,
    limit: Option<usize>,
    tag: Option<&str>,
    project: Option<&str>,
    resolve: bool,
) -> AppResult<Matches> {
    let q = query.trim().to_lowercase();
    // Explicit list/detail calls keep broad matches, with literal identities
    // first even when their entire name consists of stop words.
    let mut hits = listing(db, &q, tag, if resolve { Some(5) } else { limit })?;
    if q.is_empty() || (resolve && !hits.is_empty()) || limit == Some(hits.len()) {
        return Ok(Matches {
            hits,
            exact: !q.is_empty(),
            confident: false,
        });
    }
    let mut profile = project
        .and_then(|id| profile(store, id))
        .unwrap_or_default();
    if let Some(id) = project.filter(|_| profile.prefs.history) {
        let mut stmt = db.prepare_cached("SELECT slug,uses FROM selections WHERE project=?")?;
        for row in stmt.query_map([key(id)], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        })? {
            let (s, n) = row?;
            profile.selected.insert(s, n.min(4.) * 0.01);
        }
    }
    let terms = tokens(&q);
    let cap = if tag.is_some() || (!resolve && limit.is_none()) {
        -1
    } else {
        limit.unwrap_or(5).saturating_mul(8).clamp(64, 10000) as i64
    };
    let mut ranked = rank(db, &q, &terms, tag, &profile, cap)?;
    let confident = confident(&q, &terms, &ranked, AUTO);
    if resolve {
        if let Some(best) = ranked.first() {
            let floor = best.hit.score * 0.36;
            ranked.retain(|c| c.hit.score >= floor);
        }
    }
    let identities = hits.iter().map(|h| h.slug.clone()).collect::<HashSet<_>>();
    let remaining = limit.unwrap_or(usize::MAX).saturating_sub(hits.len());
    hits.extend(
        ranked
            .into_iter()
            .map(|c| c.hit)
            .filter(|h| !identities.contains(&h.slug))
            .take(remaining),
    );
    Ok(Matches {
        hits,
        exact: false,
        confident,
    })
}

// Only the process owner can bind a profile to a Codex connection. Never
// turn a caller-supplied project label into a prompt containing private names.
pub(crate) fn codex_guide(store: &SkillStore, project: &str) -> AppResult<Vec<String>> {
    let Some(p) = profile(store, project).filter(|p| p.prefs.codex_guide) else {
        return Ok(Vec::new());
    };
    if p.prefs.preferred.is_empty() {
        return Ok(Vec::new());
    }
    store.index.with(store, |db| {
        let mut uses = HashMap::new();
        if p.prefs.history {
            let mut stmt = db.prepare_cached("SELECT slug,uses FROM selections WHERE project=?")?;
            for row in stmt.query_map([key(project)], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })? {
                let (s, n) = row?;
                uses.insert(s, n);
            }
        }
        let mut names = p.prefs.preferred.iter().collect::<Vec<_>>();
        names.sort_by_key(|s| std::cmp::Reverse(uses.get(*s).copied().unwrap_or(0)));
        let mut remaining = 54;
        let mut guide = vec![];
        for name in names.into_iter().take(128) {
            if name.len() + 1 > remaining
                || crate::store::sanitize_slug(name).as_ref().ok() != Some(name)
            {
                continue;
            }
            let hits = listing(db, name, None, Some(2))?;
            if hits.len() == 1 && hits[0].slug == *name {
                remaining -= name.len() + 1;
                guide.push(name.clone());
                if guide.len() == 4 {
                    break;
                }
            }
        }
        Ok(guide)
    })
}

pub(crate) fn auto_enabled(store: &SkillStore, project: &str) -> bool {
    profile(store, project).is_some_and(|p| p.prefs.auto_resolve)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

    fn add(store: &SkillStore, slug: &str, description: &str) {
        let dir = store.skill_dir(slug).unwrap();
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: Workshop\ndescription: {description}\n---\nPrivate instructions."),
        )
        .unwrap();
    }

    #[test]
    fn identity_never_scans_the_document_table() {
        let home = tempfile::tempdir().unwrap();
        let store = SkillStore::new(home.path().join("skills")).unwrap();
        add(&store, "use", "A common stop word");
        store
            .index
            .with(&store, |db| {
                let mut stmt = db.prepare(&format!("EXPLAIN QUERY PLAN {IDENTITY}"))?;
                let plan = stmt
                    .query_map(["use"], |r| r.get::<_, String>(3))?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                assert!(!plan.iter().any(|s| s.contains("SCAN docs")), "{plan:?}");
                assert!(plan.iter().any(|s| s.contains("by_title")));
                Ok(())
            })
            .unwrap();
        assert_eq!(store.search("use", Some(1), None).unwrap()[0].slug, "use");
    }

    #[test]
    fn history_is_optional_bounded_and_isolated() {
        let home = tempfile::tempdir().unwrap();
        let store = SkillStore::new(home.path().join("skills")).unwrap();
        add(&store, "aa", "Unity particle tools");
        add(&store, "bb", "Unity particle tools");
        fs::write(home.path().join("settings.json"),r#"{"projects":{"game":{"collections":["Favorites"]},"client":{"history":true},"blank":{"history":true}},"collections":[{"name":"Favorites","slugs":["bb"]}]}"#).unwrap();
        let first = |project| {
            let result = search(&store, "unity particle tools", None, None, project, true).unwrap();
            assert!(!result.confident);
            assert_eq!(result.hits.len(), 2);
            result.hits[0].slug.clone()
        };
        assert_eq!(first(None), "aa");
        assert_eq!(first(Some("game")), "bb");
        assert_eq!(first(Some("client")), "aa");
        for _ in 0..8 {
            selected(&store, "client", "bb").unwrap();
        }
        selected(&store, "unknown", "bb").unwrap();
        assert_eq!(first(Some("client")), "bb");
        assert_eq!(first(Some("blank")), "aa");
        store
            .index
            .with(&store, |db| {
                let (n, w): (i64, i64) =
                    db.query_row("SELECT count(*),sum(uses) FROM selections", [], |r| {
                        Ok((r.get(0)?, r.get(1)?))
                    })?;
                assert_eq!((n, w), (1, 4));
                Ok(())
            })
            .unwrap();
        forget(&store, "client").unwrap();
        assert_eq!(first(Some("client")), "aa");
    }

    #[test]
    fn negative_and_tied_intents_are_never_loaded() {
        let home = tempfile::tempdir().unwrap();
        let store = SkillStore::new(home.path().join("skills")).unwrap();
        add(&store, "one", "Docker container images");
        for q in [
            "Docker",
            "not Docker container images",
            "Docker and container images",
            "images?",
            "doker",
        ] {
            assert!(!search(&store, q, None, None, None, true).unwrap().confident);
        }
        add(&store, "two", "Docker container images");
        store.changed("two");
        assert!(
            !search(&store, "docker container images", None, None, None, true)
                .unwrap()
                .confident
        );
    }

    #[test]
    #[ignore = "benchmarks/discovery/calibrate.py creates the synthetic validation corpus"]
    fn calibration_grid() {
        let fixture = std::env::var("SKEEL_VALIDATION_ROOT").unwrap();
        let store = SkillStore::new(Path::new(&fixture).join("skills")).unwrap();
        let rows = include_str!("../../benchmarks/discovery/validation.tsv");
        let mut trials = Vec::new();
        for row in rows.lines() {
            let mut cells = row.split('\t');
            let kind = cells.next().unwrap();
            if matches!(kind, "exact" | "title" | "ambiguity") {
                continue;
            }
            let q = cells.next().unwrap().trim().to_lowercase();
            let expected = cells.next().unwrap();
            let terms = tokens(&q);
            let ranked = store
                .index
                .with(&store, |db| {
                    rank(db, &q, &terms, None, &Profile::default(), 64)
                })
                .unwrap();
            trials.push((q, expected, terms, ranked));
        }
        for min_cosine in [0.30, 0.45, 0.65] {
            for min_score in [2.4, 2.8, 3.2] {
                for max_ratio in [0.45, 0.60, 0.80] {
                    let gate = Gate {
                        min_cosine,
                        min_score,
                        max_ratio,
                    };
                    let mut right = 0;
                    let mut wrong = 0;
                    for (q, expected, terms, ranked) in &trials {
                        if confident(q, terms, ranked, gate) {
                            if ranked[0].hit.slug == *expected {
                                right += 1;
                            } else {
                                wrong += 1;
                            }
                        }
                    }
                    println!("grid {min_cosine} {min_score} {max_ratio} {right} {wrong}");
                }
            }
        }
    }
}
