//! Modifier une seule entrée dans les fichiers de réglages partagés, sans
//! reformater les autres clés. Serde valide le document avant et après édition.

use std::borrow::Cow;
use std::ops::Range;

use serde::de::IgnoredAny;
use serde_json::{Deserializer, Value};

use crate::models::{AppError, AppResult};

pub(super) struct SettingsJson<'a> {
    original: &'a str,
    json: Cow<'a, str>,
    trailing_commas: Vec<usize>,
}

impl<'a> SettingsJson<'a> {
    pub fn new(format: &str, original: &'a str) -> AppResult<Self> {
        let mut settings = Self {
            original,
            json: Cow::Borrowed(original),
            trailing_commas: Vec::new(),
        };
        if matches!(format, "zed" | "vscode") {
            // Masquer les commentaires JSONC en conservant les positions en octets.
            let mut bytes = original.as_bytes().to_vec();
            let mut i = 0;
            let mut last = None;
            while i < bytes.len() {
                match bytes[i] {
                    b'"' => {
                        i += 1;
                        while i < bytes.len() && bytes[i] != b'"' {
                            i += if bytes[i] == b'\\' { 2 } else { 1 };
                        }
                    }
                    b'/' if bytes.get(i + 1) == Some(&b'/') => {
                        let start = i;
                        while i < bytes.len() && !matches!(bytes[i], b'\r' | b'\n') {
                            i += 1;
                        }
                        bytes[start..i].fill(b' ');
                        continue;
                    }
                    b'/' if bytes.get(i + 1) == Some(&b'*') => {
                        let end = bytes[i + 2..]
                            .windows(2)
                            .position(|w| w == b"*/")
                            .ok_or_else(|| AppError::invalid("Commentaire JSONC non terminé."))?;
                        bytes[i..i + end + 4].fill(b' ');
                        i += end + 4;
                        continue;
                    }
                    b'}' | b']' => {
                        if let Some(comma) = last.filter(|&pos| bytes[pos] == b',') {
                            bytes[comma] = b' ';
                            settings.trailing_commas.push(comma);
                        }
                    }
                    b',' if last.is_some_and(|pos| matches!(bytes[pos], b'{' | b'[' | b',')) => {
                        return Err(AppError::invalid("Virgule JSONC inattendue."));
                    }
                    b' ' | b'\t' | b'\r' | b'\n' => {
                        i += 1;
                        continue;
                    }
                    _ => {}
                }
                last = Some(i);
                i += 1;
            }
            settings.json = Cow::Owned(
                String::from_utf8(bytes)
                    .map_err(|_| AppError::invalid("Encodage JSONC invalide."))?,
            );
        }
        Ok(settings)
    }

    pub fn parse(&self) -> AppResult<Value> {
        Ok(serde_json::from_str(&self.json)?)
    }

    // L'entrée et sa valeur ont des plages distinctes pour remplacer seulement
    // la valeur à la réinstallation et retirer la propriété à la désinstallation.
    fn member(&self, object: usize, name: &str) -> Option<(usize, Range<usize>)> {
        let mut rest = self.json[object..].strip_prefix('{')?.trim_start();
        while !rest.starts_with('}') {
            let key_start = self.json.len() - rest.len();
            let mut keys = Deserializer::from_str(rest).into_iter::<String>();
            let key = keys.next()?.ok()?;
            rest = rest[keys.byte_offset()..]
                .trim_start()
                .strip_prefix(':')?
                .trim_start();
            let value_start = self.json.len() - rest.len();
            let mut values = Deserializer::from_str(rest).into_iter::<IgnoredAny>();
            values.next()?.ok()?;
            let end = value_start + values.byte_offset();
            if key == name {
                return Some((key_start, value_start..end));
            }
            rest = self.json[end..]
                .trim_start()
                .strip_prefix(',')?
                .trim_start();
        }
        None
    }

    pub fn render(
        &self,
        format: &str,
        key: &str,
        server: &str,
        updated: &Value,
    ) -> AppResult<String> {
        if self.original.trim().is_empty() || !matches!(format, "t3code" | "zed" | "amp" | "vscode")
        {
            return Ok(format!("{}\n", serde_json::to_string_pretty(updated)?));
        }
        let root = self.json.len() - self.json.trim_start().len();
        let mut result = self.original.to_owned();
        let (object, name, value) = match self.member(root, key) {
            Some((_, bucket)) => (bucket.start, server, updated[key].get(server)),
            None => (root, key, updated.get(key)),
        };
        match (self.member(object, name), value) {
            (Some((_, range)), Some(value)) => result.replace_range(range, &value.to_string()),
            (None, Some(value)) => {
                let rest = self.json[object + 1..].trim_start();
                let comma = if rest.starts_with('}') { "" } else { "," };
                let name = serde_json::to_string(name)?;
                let indent = if object == root { "  " } else { "    " };
                result.insert_str(object + 1, &format!("\n{indent}{name}: {value}{comma}"));
            }
            (Some((start, range)), None) => {
                let rest = self.json[range.end..].trim_start();
                let next = self.json.len() - rest.len();
                let previous = self.json[..start].trim_end();
                // Retirer une seule virgule, sans effacer un commentaire adjacent.
                let following = if rest.starts_with(',') {
                    Some(next)
                } else {
                    self.trailing_commas
                        .iter()
                        .copied()
                        .find(|pos| (range.end..next).contains(pos))
                };
                if let Some(comma) = following {
                    result.remove(comma);
                }
                result.replace_range(start..range.end, "");
                if following.is_none() && previous.ends_with(',') {
                    result.remove(previous.len() - 1);
                }
            }
            (None, None) => return Err(AppError::invalid("Entrée MCP introuvable.")),
        }
        if SettingsJson::new(format, &result)?.parse()? != *updated {
            return Err(AppError::invalid(
                "La modification des réglages MCP est ambiguë.",
            ));
        }
        Ok(result)
    }
}
