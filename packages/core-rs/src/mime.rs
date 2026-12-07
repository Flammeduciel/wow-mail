//! Listes d'adresses : lecture et formatage. Port de `packages/core/src/mime.ts`.
//!
//! Volontairement pas un parseur RFC 5322 complet : il couvre les formes vues
//! dans les vrais en-têtes, pour l'affichage et les règles : `Nom <addr@hote>`,
//! `"Nom, entre guillemets" <addr@hote>`, `addr@hote` nu, listes séparées par des virgules.

use once_cell::sync::Lazy;
use regex::Regex;

use crate::js::{self, dot, ws};
use crate::models::EmailAddress;

static ANGLE_ADDRESS: Lazy<Regex> =
    Lazy::new(|| Regex::new(concat!("^(", dot!(), "*?)<([^>]+)>", ws!(), "*$")).expect("regex chevrons"));
static QUOTED: Lazy<Regex> = Lazy::new(|| Regex::new(concat!(r#"^"("#, dot!(), r#"*)"$"#)).expect("regex guillemets"));
static ESCAPED: Lazy<Regex> = Lazy::new(|| Regex::new(concat!(r"\\(", dot!(), ")")).expect("regex échappement"));
static FIRST_ANGLE: Lazy<Regex> = Lazy::new(|| Regex::new(r"<([^>]+)>").expect("regex chevrons"));
static TRAILING: Lazy<Regex> = Lazy::new(|| Regex::new(r"[>\s\x{FEFF}--\x{85}]+$").expect("regex fin"));

/// Découpe un en-tête sur les virgules hors guillemets et hors chevrons.
fn split_top_level(value: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut in_angle = false;
    let mut previous = None;

    for c in value.chars() {
        match c {
            '"' if previous != Some('\\') => {
                in_quotes = !in_quotes;
                current.push(c);
            }
            '<' if !in_quotes => {
                in_angle = true;
                current.push(c);
            }
            '>' if !in_quotes => {
                in_angle = false;
                current.push(c);
            }
            ',' if !in_quotes && !in_angle => parts.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
        previous = Some(c);
    }
    if !js::trim(&current).is_empty() {
        parts.push(current);
    }
    parts
}

/// Lit une adresse seule. `None` quand aucune adresse n'est présente.
#[uniffi::export]
pub fn parse_address(value: String) -> Option<EmailAddress> {
    let token = js::trim(&value);
    if token.is_empty() {
        return None;
    }

    if let Some(angle) = ANGLE_ADDRESS.captures(token) {
        let name = QUOTED.replace(js::trim(&angle[1]), "$1");
        let name = ESCAPED.replace_all(&name, "$1").into_owned();
        let address = js::trim(&angle[2]).to_owned();
        if address.is_empty() {
            return None;
        }
        let name = if name.is_empty() { address.clone() } else { name };
        return Some(EmailAddress { name, address });
    }

    let address = js::trim(&QUOTED.replace(token, "$1")).to_owned();
    address.contains('@').then(|| EmailAddress { name: address.clone(), address })
}

/// Lit un en-tête de liste d'adresses complet. N'échoue jamais.
#[uniffi::export]
pub fn parse_address_list(header: Option<String>) -> Vec<EmailAddress> {
    match header {
        Some(header) if !header.is_empty() => {
            split_top_level(&header).into_iter().filter_map(parse_address).collect()
        }
        _ => Vec::new(),
    }
}

/// Rend une adresse pour un en-tête ou un libellé d'interface.
#[uniffi::export]
pub fn format_address(address: EmailAddress) -> String {
    let name = js::trim(&address.name);
    if name.is_empty() || name.to_lowercase() == address.address.to_lowercase() {
        return address.address;
    }
    format!("{name} <{}>", address.address)
}

/// Domaine en minuscules (sans le `@`), `""` s'il n'y en a pas.
/// Accepte une adresse nue comme une valeur `Nom <addr>`.
#[uniffi::export]
pub fn extract_domain(address: String) -> String {
    let raw = js::trim(&address);
    let bare = js::trim(FIRST_ANGLE.captures(raw).map_or(raw, |c| c.get(1).map_or(raw, |m| m.as_str())));
    let Some(at) = bare.rfind('@') else { return String::new() };
    js::trim(&TRAILING.replace(&bare[at + 1..], "")).to_lowercase()
}

/// Compare deux adresses sans tenir compte de la casse.
#[uniffi::export]
pub fn is_same_address(a: String, b: String) -> bool {
    js::trim(&a).to_lowercase() == js::trim(&b).to_lowercase()
}

/// L'adresse appartient-elle à l'identité donnée (soi-même) ?
#[uniffi::export]
pub fn is_self(address: String, self_address: String) -> bool {
    is_same_address(address, self_address)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addr(name: &str, address: &str) -> EmailAddress {
        EmailAddress { name: name.into(), address: address.into() }
    }

    // Mêmes cas que mime.test.ts
    #[test]
    fn parses_a_named_address() {
        assert_eq!(
            parse_address("Alice Dupont <alice@example.com>".into()),
            Some(addr("Alice Dupont", "alice@example.com"))
        );
    }

    #[test]
    fn parses_a_quoted_name_containing_a_comma() {
        assert_eq!(
            parse_address(r#""Dupont, Alice" <alice@example.com>"#.into()),
            Some(addr("Dupont, Alice", "alice@example.com"))
        );
    }

    #[test]
    fn parses_a_bare_address() {
        assert_eq!(parse_address("bob@example.com".into()), Some(addr("bob@example.com", "bob@example.com")));
    }

    #[test]
    fn returns_none_for_an_empty_token() {
        assert_eq!(parse_address("   ".into()), None);
    }

    #[test]
    fn splits_a_list_on_top_level_commas_only() {
        let list = parse_address_list(Some(r#"Alice <a@x.com>, "B, C" <b@y.com>, c@z.com"#.into()));
        let addresses: Vec<_> = list.into_iter().map(|a| a.address).collect();
        assert_eq!(addresses, ["a@x.com", "b@y.com", "c@z.com"]);
    }

    #[test]
    fn handles_missing_headers() {
        assert_eq!(parse_address_list(None), []);
        assert_eq!(parse_address_list(Some(String::new())), []);
    }

    #[test]
    fn formats_addresses() {
        assert_eq!(format_address(addr("Alice", "a@x.com")), "Alice <a@x.com>");
        assert_eq!(format_address(addr("a@x.com", "a@x.com")), "a@x.com");
    }

    #[test]
    fn extracts_domains_and_compares_addresses() {
        assert_eq!(extract_domain("Alice <alice@Example.COM>".into()), "example.com");
        assert_eq!(extract_domain("no-at-sign".into()), "");
        assert!(is_same_address("A@x.com".into(), "a@X.COM".into()));
        assert!(is_self("me@x.com".into(), "ME@x.com".into()));
    }

    // Cas limites, comportement vérifié contre mime.ts
    #[test]
    fn unescapes_quoted_names() {
        assert_eq!(
            parse_address(r#""Al \"Bob\" Ice" <a@x.com>"#.into()),
            Some(addr(r#"Al "Bob" Ice"#, "a@x.com"))
        );
    }

    #[test]
    fn falls_back_to_the_address_as_name() {
        assert_eq!(parse_address("<a@x.com>".into()), Some(addr("a@x.com", "a@x.com")));
        assert_eq!(parse_address(r#""" <a@x.com>"#.into()), Some(addr("a@x.com", "a@x.com")));
    }

    #[test]
    fn rejects_tokens_without_address() {
        assert_eq!(parse_address("Alice <  >".into()), None);
        assert_eq!(parse_address("undisclosed-recipients:;".into()), None);
    }

    #[test]
    fn treats_line_breaks_and_whitespace_like_javascript() {
        // `.` de JS ne traverse pas `\r` : pas de forme `Nom <addr>`, le jeton entier passe pour une adresse nue.
        assert_eq!(parse_address("Al\rice <a@x.com>".into()), Some(addr("Al\rice <a@x.com>", "Al\rice <a@x.com>")));
        assert_eq!(parse_address("\u{FEFF}a@x.com\u{FEFF}".into()), Some(addr("a@x.com", "a@x.com")));
    }
}
