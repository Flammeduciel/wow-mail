//! Normalisation des sujets. Port de `packages/core/src/subject.ts`.
//!
//! Sert uniquement de repli pour le threading quand aucun en-tête
//! Message-ID / In-Reply-To / References n'est exploitable.

use once_cell::sync::Lazy;
use regex::Regex;

use crate::js::{self, ws};

// `/i` de JS : ASCII et é/É seulement (pas ſ ni K) ; `\d` ASCII.
static PREFIX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(concat!(
        r"^(?:(?i-u:re)|(?i-u:r)[eéÉ](?i-u:p)|(?i-u:r)[eéÉ]|(?i-u:fwd?|fw|tr|tr[ae]|aw|sv|vs|antw))",
        ws!(),
        r"*(?:\[[0-9]+\])?",
        ws!(),
        "*:",
        ws!(),
        "*"
    ))
    .expect("regex préfixe")
});
static LIST_TAG: Lazy<Regex> =
    Lazy::new(|| Regex::new(concat!("^", ws!(), r"*(\[[^\]]*\]", ws!(), "*)")).expect("regex tag"));
static SPACES: Lazy<Regex> = Lazy::new(|| Regex::new(concat!(ws!(), "+")).expect("regex espaces"));

/// Retire tous les préfixes de réponse/transfert en tête ("Re:", "Fwd:", "TR:"…).
#[uniffi::export]
pub fn strip_subject_prefixes(subject: String) -> String {
    let mut current = subject;
    // Garde-fou : chaque tour retire strictement des caractères.
    for _ in 0..20 {
        let tag = LIST_TAG
            .captures(&current)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_owned())
            .unwrap_or_default();
        // Comme en TS : on découpe sur la longueur (UTF-16) du groupe capturé,
        // espaces de tête exclus. Une coupe dans un caractère laisserait en JS
        // une demi-paire en tête, où aucun préfixe ne peut correspondre.
        let Some(rest) = js::slice_from(&current, js::len(&tag)).map(str::to_owned) else { break };
        let Some(prefix) = PREFIX.find(&rest) else { break };
        current = format!("{tag}{}", &rest[prefix.end()..]);
    }
    current
}

/// Sujet normalisé pour le regroupement : préfixes retirés, minuscules,
/// espaces compactés, tags de liste `[tag]` conservés.
#[uniffi::export]
pub fn normalize_subject(subject: String) -> String {
    let stripped = strip_subject_prefixes(subject);
    js::trim(&SPACES.replace_all(&stripped, " ")).to_lowercase()
}

/// Le sujet porte-t-il déjà un préfixe de réponse/transfert ?
#[uniffi::export]
pub fn has_subject_prefix(subject: String) -> bool {
    PREFIX.is_match(&subject)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mêmes cas que subject.test.ts
    #[test]
    fn strips_common_prefixes() {
        assert_eq!(strip_subject_prefixes("Re: Fwd: RE:   Hello world".into()), "Hello world");
    }

    #[test]
    fn strips_french_prefixes() {
        assert_eq!(strip_subject_prefixes("Rép : Bonjour".into()), "Bonjour");
        assert_eq!(strip_subject_prefixes("TR: Bonjour".into()), "Bonjour");
    }

    #[test]
    fn keeps_list_tags() {
        assert_eq!(normalize_subject("[projet] Fwd: Suivi".into()), "[projet] suivi");
    }

    #[test]
    fn normalises_case_and_spaces() {
        assert_eq!(normalize_subject("  HELLO    World ".into()), "hello world");
    }

    #[test]
    fn detects_prefixes() {
        assert!(has_subject_prefix("Re: x".into()));
        assert!(!has_subject_prefix("Bonjour".into()));
    }

    // Cas limites, comportement vérifié contre subject.ts
    #[test]
    fn folds_case_like_javascript() {
        assert_eq!(strip_subject_prefixes("RÉP : x".into()), "x");
        // `/i` de JS ne replie pas ſ sur s, ni le chiffre arabe ١ sur `\d`.
        assert!(!has_subject_prefix("ſv: x".into()));
        assert!(!has_subject_prefix("Re[١]: x".into()));
    }

    #[test]
    fn treats_whitespace_like_javascript() {
        assert_eq!(normalize_subject("Re:\u{FEFF}Point\u{FEFF}".into()), "point");
        assert_eq!(normalize_subject("a\u{85}b".into()), "a\u{85}b");
    }

    #[test]
    fn never_panics_on_multibyte_space_before_a_list_tag() {
        // L'ancienne coupe en octets tombait au milieu de U+2028 (panic, donc abort en release).
        // Comme en TS, un espace avant le tag décale la coupe : le préfixe reste.
        for subject in ["\u{2028}[x] Re: a", "\u{a0}[😀]Re: a", "\u{a0}[x]Re: a"] {
            assert_eq!(strip_subject_prefixes(subject.into()), subject);
        }
    }
}
