//! Offline multi-label classification. The source documents never leave the device.
use crate::store::ParsedFrontmatter;
use std::{
    collections::{HashMap, HashSet},
    sync::{LazyLock, Mutex},
};
#[path = "../tokenize.rs"]
mod tokenize;

type Weights = HashMap<&'static str, Vec<(&'static str, f32)>>;
static MODEL: LazyLock<Weights> = LazyLock::new(|| {
    serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/topics.json")))
        .expect("built-in tagger")
});
type Cache = HashMap<([u8; 32], String), Vec<String>>;
static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Default::default);

pub fn classify(slug: &str, doc: &ParsedFrontmatter, raw: &[u8]) -> Vec<String> {
    use sha2::{Digest, Sha256};
    let key = (Sha256::digest(raw).into(), slug.to_owned());
    if let Some(tags) = CACHE.lock().unwrap().get(&key) {
        return tags.clone();
    }
    let mut scores: HashMap<&str, f32> = HashMap::new();
    let mut weighted_terms = HashMap::<String, f32>::new();
    let body = &doc.body[..doc.body.floor_char_boundary(8192.min(doc.body.len()))];
    for (s, boost) in [
        (slug, 4.),
        (doc.name.as_deref().unwrap_or_default(), 3.),
        (doc.description.as_deref().unwrap_or_default(), 2.5),
        (body, 0.55),
    ] {
        for word in tokenize::terms(s).collect::<HashSet<_>>() {
            if MODEL.contains_key(word.as_str()) {
                *weighted_terms.entry(word).or_default() += boost;
            }
        }
    }
    for (word, tf) in weighted_terms {
        for &(tag, w) in &MODEL[word.as_str()] {
            *scores.entry(tag).or_default() += tf * w;
        }
    }
    let mut ranked = scores.into_iter().collect::<Vec<_>>();
    ranked.sort_by(|(a, x), (b, y)| y.total_cmp(x).then(a.cmp(b)));
    let cutoff = ranked.first().map_or(1.0, |v| (v.1 * 0.30).max(1.1));
    let tags: Vec<_> = ranked
        .into_iter()
        .take_while(|(_, s)| *s >= cutoff)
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
        .collect();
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
