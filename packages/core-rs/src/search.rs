//! Requêtes de recherche plein texte. Port de `packages/core/src/search.ts`.
//!
//! Le `MATCH` de SQLite FTS5 a sa propre grammaire (opérateurs, filtres de
//! colonne, guillemets) : la saisie ne doit jamais l'atteindre telle quelle, sinon
//! un `"` ou un `NEAR` isolé ferait échouer la requête ou en changerait le sens.
//! On découpe la saisie, on garde lettres et chiffres (plus `@` et `.` pour que
//! les adresses restent cherchables), chaque mot entre guillemets, et le dernier
//! en préfixe : la recherche au fil de la frappe.

use once_cell::sync::Lazy;
use regex::Regex;

/// Tout sauf les lettres et chiffres Unicode, `@`, `.`, `_` et `-`.
///
/// Les tables de `regex` (0.8.12) précèdent Unicode 17 : les 4 659 caractères
/// ajoutés depuis (idéogrammes CJK de l'extension J, etc.) y sont des séparateurs,
/// alors que Node 24 les garde. La requête reste sûre (mots entre guillemets).
static SEPARATORS: Lazy<Regex> = Lazy::new(|| Regex::new(r"[^\p{L}\p{N}@._-]+").expect("regex séparateurs"));

/// Requête FTS5 sûre, ou `None` quand la saisie ne contient aucun mot.
#[uniffi::export]
pub fn build_fts_query(input: String) -> Option<String> {
    let lower = input.to_lowercase();
    let tokens: Vec<&str> = SEPARATORS.split(&lower).filter(|token| !token.is_empty()).collect();
    let last = tokens.len().checked_sub(1)?;
    let quoted: Vec<String> = tokens
        .iter()
        .enumerate()
        .map(|(index, token)| {
            let quoted = format!("\"{}\"", token.replace('"', ""));
            if index == last { quoted + "*" } else { quoted }
        })
        .collect();
    Some(quoted.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(input: &str) -> Option<String> {
        build_fts_query(input.into())
    }

    // Mêmes cas que search.test.ts
    #[test]
    fn returns_none_for_empty_or_separator_only_input() {
        assert_eq!(query(""), None);
        assert_eq!(query("   "), None);
        assert_eq!(query("***"), None);
    }

    #[test]
    fn quotes_tokens_and_makes_the_last_one_a_prefix_query() {
        assert_eq!(query("quarterly invoice").as_deref(), Some(r#""quarterly" "invoice"*"#));
    }

    #[test]
    fn keeps_email_addresses_and_domains_searchable() {
        assert_eq!(query("claire@atelier-nord.fr").as_deref(), Some(r#""claire@atelier-nord.fr"*"#));
    }

    #[test]
    fn strips_characters_that_are_meaningful_to_fts_syntax() {
        assert_eq!(query(r#""NEAR OR AND"#).as_deref(), Some(r#""near" "or" "and"*"#));
    }

    #[test]
    fn collapses_repeated_separators() {
        assert_eq!(query("facture   janvier").as_deref(), Some(r#""facture" "janvier"*"#));
    }

    // Mêmes cas que CoreTest.kt (apps/android)
    #[test]
    fn keeps_hyphenated_words_and_lowercases() {
        assert_eq!(query("Rendez-vous").as_deref(), Some(r#""rendez-vous"*"#));
        assert_eq!(query("Claire  Mar").as_deref(), Some(r#""claire" "mar"*"#));
    }

    #[test]
    fn keeps_unicode_letters_and_digits() {
        assert_eq!(query("Élodie 名前 ٣").as_deref(), Some(r#""élodie" "名前" "٣"*"#));
    }
}
