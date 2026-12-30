//! Optional client handshake. A successful send is not proof of context retention.
use super::{optional_string, McpServerState, Scope, Value};
use ring::rand::{SecureRandom, SystemRandom};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const CONTEXT: &str = "skeel.azks.fr/context";
const RETAINED: &str = "skeel.azks.fr/retained";
const RECEIPTS: &str = "skeel.azks.fr/receipts";
const MAX: usize = 512;

struct Entry {
    scope: [u8; 32],
    version: [u8; 32],
    receipt: String,
    issued: Instant,
}

#[derive(Default)]
pub(super) struct Book(Mutex<VecDeque<Entry>>);
impl std::fmt::Debug for Book {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReceiptBook")
    }
}

#[derive(Default)]
pub(super) struct Confirmation {
    scope: Option<[u8; 32]>,
    retained: Vec<String>,
    issued: serde_json::Map<String, Value>,
}

fn digest(parts: &[&str]) -> [u8; 32] {
    let mut hash = Sha256::new();
    for s in parts {
        hash.update(s.len().to_le_bytes());
        hash.update(s.as_bytes());
    }
    hash.finalize().into()
}

impl Confirmation {
    pub fn from_request(state: &McpServerState, scope: &Scope, meta: &Value) -> Self {
        let Some(id) = optional_string(meta, CONTEXT).filter(|s| s.len() <= 128) else {
            return Self::default();
        };
        if (!state.stdio && state.session.is_none())
            || meta
                .get("skeel.azks.fr/session")
                .is_some_and(|s| s.as_str().is_none_or(|v| v.is_empty() || v.len() > 128))
        {
            return Self::default();
        }
        let key = digest(&[
            &scope.session,
            scope.project.as_deref().unwrap_or(""),
            &id,
            if state.read_only { "reader" } else { "owner" },
        ]);
        let retained = meta[RETAINED]
            .as_array()
            .into_iter()
            .flatten()
            .take(64)
            .filter_map(|s| s.as_str().filter(|v| v.len() == 32).map(str::to_owned))
            .collect();
        Self {
            scope: Some(key),
            retained,
            issued: Default::default(),
        }
    }

    // Only the resolver can reuse a receipt. Manual read/search always deliver.
    // Hash the *current* main file, so even a same-length edit before a watcher
    // notification cannot suppress the replacement text.
    pub fn record(&mut self, book: &Book, slug: &str, text: &str, reuse: bool) -> bool {
        let Some(scope) = self.scope else {
            return false;
        };
        let version = digest(&[slug, text]);
        let mut entries = book.0.lock().unwrap_or_else(|e| e.into_inner());
        while entries
            .front()
            .is_some_and(|e| e.issued.elapsed() >= Duration::from_secs(1800))
        {
            entries.pop_front();
        }
        if reuse
            && !self.retained.is_empty()
            && entries.iter().any(|e| {
                e.scope == scope && e.version == version && self.retained.contains(&e.receipt)
            })
        {
            return true;
        }
        let mut bytes = [0u8; 16];
        if SystemRandom::new().fill(&mut bytes).is_err() {
            return false;
        }
        let receipt = format!("{:032x}", u128::from_le_bytes(bytes));
        self.issued
            .insert(slug.to_owned(), Value::String(receipt.clone()));
        if entries.len() >= MAX {
            entries.pop_front();
        }
        entries.push_back(Entry {
            scope,
            version,
            receipt,
            issued: Instant::now(),
        });
        false
    }

    pub fn attach(self, response: &mut Value) {
        if !self.issued.is_empty() && response["isError"] == false {
            response["_meta"][RECEIPTS] = Value::Object(self.issued);
        }
    }
}
