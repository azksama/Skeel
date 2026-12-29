// Keep punctuation boundaries even in labels like Next.js and reverse-engineering.
pub fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_lowercase)
}

pub fn informative(t: &str) -> bool {
    (2..=36).contains(&t.len())
        && !matches!(
            t,
            "and"
                | "or"
                | "to"
                | "in"
                | "en"
                | "the"
                | "for"
                | "an"
                | "by"
                | "is"
                | "of"
                | "it"
                | "as"
                | "at"
                | "on"
                | "use"
                | "with"
                | "how"
                | "this"
                | "using"
                | "dans"
                | "les"
                | "des"
                | "du"
                | "de"
                | "es"
                | "le"
                | "la"
                | "un"
                | "une"
                | "avec"
                | "au"
                | "pour"
                | "ou"
                | "sur"
                | "et"
                | "par"
                | "from"
                | "app"
                | "application"
                | "applications"
                | "create"
                | "build"
                | "write"
                | "code"
                | "faire"
                | "créer"
                | "développer"
                | "écrire"
        )
}
