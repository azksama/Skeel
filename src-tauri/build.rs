use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};
mod tokenize;

// Rocchio classifier: learn one normalized TF-IDF centroid per label at build time.
fn train() {
    println!("cargo:rerun-if-changed=data/training.tsv");
    println!("cargo:rerun-if-changed=data/topics.tsv");
    println!("cargo:rerun-if-changed=tokenize.rs");
    let mut classes = BTreeMap::<&str, BTreeMap<String, f32>>::new();
    let mut df = BTreeMap::<String, usize>::new();
    let mut n = 0;
    // Each topic contributes labelled words and multi-word expressions. Preserve the
    // distinction between a defining phrase and a term from the surrounding prose.
    let mut cues = BTreeSet::new();
    for row in include_str!("data/topics.tsv").lines() {
        let (tag, phrases) = row.split_once('\t').expect("topic row");
        let vocab = classes.entry(tag).or_default();
        for phrase in phrases.split('|') {
            assert_eq!(
                tokenize::words(phrase).collect::<Vec<_>>().join(" "),
                phrase
            );
            assert!((1..=4).contains(&phrase.split_whitespace().count()));
            if cues.insert((tag, phrase)) {
                vocab.insert(phrase.to_string(), 1.);
                *df.entry(phrase.to_string()).or_default() += 1;
            }
        }
        n += 1;
    }
    for row in include_str!("data/training.tsv").lines() {
        let (tag, doc) = row.split_once('\t').expect("training row");
        let mut vocab = BTreeSet::new();
        for word in tokenize::words(doc).filter(|word| tokenize::informative(word)) {
            *classes
                .entry(tag)
                .or_default()
                .entry(word.clone())
                .or_default() += 1.;
            vocab.insert(word);
        }
        for word in vocab {
            *df.entry(word).or_default() += 1;
        }
        n += 1;
    }
    let mut inverted = BTreeMap::<String, Vec<(&str, f32, bool)>>::new();
    for (tag, mut weights) in classes {
        let idf = |word: &str| 1. + ((n as f32 + 1.) / (df[word] as f32 + 1.)).ln();
        for (word, w) in &mut weights {
            *w = (1. + w.ln()) * idf(word);
        }
        let norm = weights.values().map(|x| x * x).sum::<f32>().sqrt();
        for (word, w) in weights {
            let weight = (w / norm * idf(&word) * 10000.).round() / 10000.;
            let defining = cues.contains(&(tag, word.as_str()));
            inverted
                .entry(word)
                .or_default()
                .push((tag, weight, defining));
        }
    }
    let file = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("topics.json");
    fs::write(file, serde_json::to_vec(&inverted).unwrap()).unwrap();
}

fn main() {
    println!("cargo:rerun-if-changed=../extension");
    train();
    tauri_build::build()
}
