//! Normalisation des sujets. Port de `packages/core/src/subject.ts`.
//!
//! Sert uniquement de repli pour le threading quand aucun en-tête
//! Message-ID / In-Reply-To / References n'est exploitable.

use once_cell::sync::Lazy;
use regex::Regex;

static PREFIX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(?:re|r[eé]p|r[eé]|fwd?|fw|tr|tr[ae]|aw|sv|vs|antw)\s*(?:\[\d+\])?\s*:\s*")
        .expect("regex préfixe")
});
static LIST_TAG: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\s*(\[[^\]]*\]\s*)").expect("regex tag"));
static SPACES: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").expect("regex espaces"));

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
        // Comme en TS : on découpe sur la longueur du groupe capturé.
        let rest = current[tag.len()..].to_owned();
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
    SPACES.replace_all(&stripped, " ").trim().to_lowercase()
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
}
