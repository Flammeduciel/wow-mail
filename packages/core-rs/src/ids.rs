//! Identifiants déterministes. Port de `packages/core/src/ids.ts`.
//!
//! Le hash reproduit **bit pour bit** la version TypeScript (djb2 sur les unités
//! UTF-16, arithmétique int32 de JavaScript) : les clés de fil déjà stockées par
//! l'app Expo restent valides après la migration.

/// Hash djb2 stable, non cryptographique, rendu en base 36.
#[uniffi::export]
pub fn hash_string(input: String) -> String {
    let mut hash: i32 = 5381;
    for unit in input.encode_utf16() {
        // JS : ((hash << 5) + hash) ^ charCode, le tout ramené en int32.
        hash = hash.wrapping_shl(5).wrapping_add(hash) ^ (unit as i32);
    }
    to_base36(hash as u32)
}

/// Identifiant déterministe à partir de plusieurs parties.
#[uniffi::export]
pub fn deterministic_id(parts: Vec<String>) -> String {
    hash_string(parts.join("\u{0}"))
}

pub(crate) fn deterministic_id_of(part: &str) -> String {
    hash_string(part.to_owned())
}

fn to_base36(mut n: u32) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".into();
    }
    let mut buf = Vec::with_capacity(7);
    while n > 0 {
        buf.push(DIGITS[(n % 36) as usize]);
        n /= 36;
    }
    buf.reverse();
    String::from_utf8(buf).expect("ascii")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic() {
        assert_eq!(hash_string("abc".into()), hash_string("abc".into()));
        assert_ne!(hash_string("abc".into()), hash_string("abd".into()));
    }

    /// Valeurs calculées avec `hashString` de la version TypeScript.
    #[test]
    fn matches_typescript() {
        for (input, expected) in crate::ids::fixtures::JS_HASHES {
            assert_eq!(&hash_string((*input).into()), expected, "input = {input:?}");
        }
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    include!("ids_fixtures.rs");
}
