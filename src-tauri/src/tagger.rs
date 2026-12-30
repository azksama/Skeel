//! Offline multi-label classification. The source documents never leave the device.
use crate::store::ParsedFrontmatter;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{LazyLock, Mutex},
};
#[path = "../tokenize.rs"]
pub(crate) mod tokenize;

type Weights = HashMap<&'static str, Vec<(&'static str, f32, bool)>>;
static MODEL: LazyLock<Weights> = LazyLock::new(|| {
    serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/topics.json")))
        .expect("built-in tagger")
});
type Cache = HashMap<([u8; 32], String), Vec<String>>;
static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Default::default);

fn east_asian(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}')
}

// Features are collected once per field. Repeating an incidental word in a
// long tutorial must not outweigh the advertised purpose of the skill.
fn features(text: &str) -> HashSet<&'static str> {
    let mut found = HashSet::new();
    let mut add = |s: &str| {
        if let Some((key, _)) = MODEL.get_key_value(s) {
            found.insert(*key);
        }
    };
    for line in text.lines() {
        let cleaned = line
            .split_whitespace()
            .filter(|t| !t.contains("://") && !t.contains("]("))
            .collect::<Vec<_>>()
            .join(" ");
        let words = tokenize::words(&cleaned).collect::<Vec<_>>();
        let mut phrase = String::new();
        for (i, word) in words.iter().enumerate() {
            if tokenize::informative(word) {
                add(word);
            }
            phrase.clear();
            for w in words.iter().skip(i).take(4) {
                if w.len() > 40 {
                    break;
                }
                if !phrase.is_empty() {
                    phrase.push(' ');
                }
                phrase.push_str(w);
                if phrase.len() > word.len() {
                    add(&phrase);
                }
            }
            // Also match terms inside unsegmented Han, Kana and Hangul text.
            if word.chars().any(east_asian) {
                let mut offsets = word.char_indices().map(|(i, _)| i).collect::<Vec<_>>();
                offsets.push(word.len());
                for (i, &start) in offsets.iter().enumerate() {
                    for &end in offsets.iter().skip(i + 2).take(7) {
                        add(&word[start..end]);
                    }
                }
            }
        }
    }
    found
}

// Project onto the same learned topic centroids as classification, before
// the display threshold. Keep weak, ambiguous training cues small.
pub(crate) fn project(text: &str) -> BTreeMap<String, f32> {
    let mut scores = BTreeMap::<String, f32>::new();
    let mut signals = features(text).into_iter().collect::<Vec<_>>();
    signals.sort_unstable();
    for term in signals {
        for &(topic, weight, defining) in &MODEL[term] {
            let value = if defining {
                1.0 + weight.min(1.) * 0.25
            } else {
                weight.min(1.) * 0.3
            };
            let score = scores.entry(topic.to_owned()).or_default();
            *score = (*score + value).min(2.);
        }
    }
    scores
}

fn excerpt(text: &str, max: usize) -> &str {
    &text[..text.floor_char_boundary(max.min(text.len()))]
}

#[derive(Default)]
struct Evidence {
    score: f32,
    defining: f32,
    cues: usize,
    terms: usize,
}

fn infer(slug: &str, doc: &ParsedFrontmatter) -> Vec<String> {
    let title = format!(
        "{}\n{}",
        slug,
        excerpt(doc.name.as_deref().unwrap_or_default(), 512)
    );
    let summary = excerpt(doc.description.as_deref().unwrap_or_default(), 2048);
    // Later sentences often list integrations or counterexamples rather than the task.
    let (lead, detail) = summary.split_once(". ").unwrap_or((summary, ""));
    let mut prose = String::new();
    let mut fence = false;
    for line in excerpt(&doc.body, 6144).lines().map(str::trim) {
        if line.starts_with("```") || line.starts_with("~~~") {
            fence = !fence;
        } else if !fence && !line.starts_with(['|', '>', '$']) {
            prose.push_str(line);
            prose.push('\n');
        }
    }
    let mut signals = BTreeMap::<&str, f32>::new();
    for (text, weight) in [
        (title.as_str(), 2.0),
        (lead, 1.0),
        (detail, 0.62),
        (prose.as_str(), 0.18),
    ] {
        for term in features(text) {
            let priority = signals.entry(term).or_default();
            if *priority == 0. {
                *priority = weight;
            } else {
                *priority += weight * 0.35;
            }
        }
    }
    let mut scores = BTreeMap::<&str, Evidence>::new();
    for (term, priority) in signals {
        for &(tag, tfidf, defining) in &MODEL[term] {
            let evidence = scores.entry(tag).or_default();
            let strength = if defining {
                let specificity = if term.contains(' ') { 1.4 } else { 1.0 };
                evidence.defining = evidence.defining.max(specificity * priority);
                evidence.cues += 1;
                specificity * (1.0 + tfidf.min(1.0) * 0.35)
            } else {
                tfidf.min(1.0) * 0.45
            };
            evidence.terms += 1;
            evidence.score += strength * priority;
        }
    }
    let mut ranked = scores
        .into_iter()
        .filter_map(|(tag, e)| {
            // A body-only mention is never enough. Only several related terms
            // can support an inference outside the title or opening sentence.
            if e.defining < 1.
                && !(e.terms >= 3 && e.score >= 1.35 && e.cues >= 1
                    || e.terms >= 4 && e.score >= 2.8)
            {
                return None;
            }
            Some((tag, e.defining * 1.6 + e.score.min(5.)))
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|(a, x), (b, y)| y.total_cmp(x).then(a.cmp(b)));
    let cutoff = ranked.first().map_or(2.35, |v| (v.1 * 0.40).max(2.35));
    ranked
        .into_iter()
        .take_while(|(_, score)| *score >= cutoff)
        .filter(|(tag, _)| {
            !doc.tags.iter().any(|t| {
                t.eq_ignore_ascii_case(tag)
                    || (*tag == "docs"
                        && matches!(
                            t.to_ascii_lowercase().as_str(),
                            "documents" | "documentation"
                        ))
            })
        })
        .take(3)
        .map(|(tag, _)| tag.to_owned())
        .collect()
}

pub fn classify(slug: &str, doc: &ParsedFrontmatter, raw: &[u8]) -> Vec<String> {
    use sha2::{Digest, Sha256};
    let key = (Sha256::digest(raw).into(), slug.to_owned());
    if let Some(tags) = CACHE.lock().unwrap().get(&key) {
        return tags.clone();
    }
    let tags = infer(slug, doc);
    let mut cache = CACHE.lock().unwrap();
    if cache.len() >= 1024 {
        cache.clear();
    }
    cache.insert(key, tags.clone());
    tags
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn title_beats_usage_examples_and_unrelated_links() {
        let doc = ParsedFrontmatter {
            description: Some("Reverse engineer firmware packages and inspect native binaries.".into()),
            body: "[Examples](https://github.com/acme/python)\n```python\nimport sqlite3\n# server api tests\n```".repeat(12),
            ..Default::default()
        };
        assert_eq!(infer("binary-inspector", &doc), ["reverse-engineering"]);
        let tags = infer(
            "unity-cli",
            &ParsedFrontmatter {
                description: Some("Control the Unity editor from a terminal.".into()),
                ..Default::default()
            },
        );
        assert!(tags.contains(&"unity".into()) && tags.contains(&"cli".into()));
        let other = ParsedFrontmatter {
            description: Some("Affiche la vue générale du compte rendu.".into()),
            body:
                "Read https://github.com/acme/demo and see the example.\n```rust\nuse cargo;\n```"
                    .into(),
            ..Default::default()
        };
        assert!(infer("example", &other).is_empty());
    }
    #[test]
    fn localized_and_compound_terms() {
        for (text, expected) in [
            ("Réorganiser les données de mon tableur", "spreadsheets"),
            ("Build a REST API endpoint", "api"),
            (
                "Überprüfe die Barrierefreiheit der Navigation",
                "accessibility",
            ),
            ("创建网站的浏览器自动化流程", "browser-automation"),
            ("使用試算表整理客戶資料", "spreadsheets"),
            ("動画の編集と書き出し", "video"),
            ("접근성에 맞는 메뉴", "accessibility"),
        ] {
            let doc = ParsedFrontmatter {
                description: Some(text.into()),
                ..Default::default()
            };
            assert!(infer("demo", &doc).iter().any(|t| t == expected), "{text}");
        }
    }
    #[test]
    fn held_out_bilingual_queries() {
        for (text, label) in [
            (
                "Inspect Android Gradle project and compile an APK",
                "android",
            ),
            ("Playwright regression tests with coverage", "tests"),
            ("Reprendre le montage d’une vidéo avec FFmpeg", "video"),
            ("Rédiger une documentation technique", "docs"),
            ("Gestion SQL des index et migrations SQLite", "sql"),
            (
                "Optimiser le rendu de composants React et les hooks",
                "react",
            ),
            ("Fix CI failures in GitHub Actions workflows", "github"),
            ("Mixer la voix et les bruitages audio", "audio"),
            (
                "Investigate memory latency and FPS with profiling",
                "performance",
            ),
            ("Chiffres PDF et texte OCR", "pdf"),
            ("Implémenter un serveur MCP en stdio", "mcp"),
            ("Contrôler le contraste WCAG et le clavier", "accessibility"),
        ] {
            let doc = ParsedFrontmatter {
                description: Some(text.into()),
                ..Default::default()
            };
            let tags = classify("example", &doc, text.as_bytes());
            assert!(tags.iter().any(|t| t == label), "{text}: {tags:?}");
        }
    }
    #[test]
    fn preserves_labels_and_abstains_without_evidence() {
        let doc = ParsedFrontmatter {
            name: Some("Android".into()),
            tags: vec!["ANDROID".into()],
            ..Default::default()
        };
        assert!(!classify("android", &doc, b"Android").contains(&"android".into()));
        assert!(classify("zzz", &Default::default(), b"Lorem ipsum").is_empty());
    }
}
