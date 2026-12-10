//! Équivalents des primitives JavaScript dont dépendent les ports du TS.
//!
//! Le `\s` et le `trim()` de JS incluent U+FEFF mais pas U+0085, à l'inverse
//! du `\s` de `regex` et de `str::trim` en Rust ; le `.` de JS exclut aussi
//! `\r`, U+2028 et U+2029. Les ports passent par ici pour rester identiques au TS.
//!
//! Dans les motifs, `\d`, `\w` et `\b` de JS sont ASCII (`[0-9]`, `(?-u:\b)`…),
//! et `/i` ne replie que l'ASCII et les lettres comme é/É : `(?i-u:…)` sur les
//! parties ASCII, jamais un `(?i)` global (qui ferait correspondre ſ à s, K à k).

/// Classe d'espaces de JS (`\s`), à insérer dans un motif avec `concat!`.
macro_rules! ws {
    () => {
        r"[\s\x{FEFF}--\x{85}]"
    };
}
pub(crate) use ws;

/// `.` de JS (sans drapeau `s`) : tout sauf les fins de ligne `\n`, `\r`, U+2028 et U+2029.
macro_rules! dot {
    () => {
        r"[^\n\r\x{2028}\x{2029}]"
    };
}
pub(crate) use dot;

/// Caractère d'espace au sens de JS (`\s`, `String.prototype.trim`).
pub(crate) fn is_ws(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{FEFF}'
}

/// `String.prototype.trim`.
pub(crate) fn trim(value: &str) -> &str {
    value.trim_matches(is_ws)
}

/// `value.slice(units)` : suffixe à partir de `units` unités UTF-16. `None` quand
/// la coupe tombe au milieu d'un caractère (JS laisserait une demi-paire de substitution).
pub(crate) fn slice_from(value: &str, units: usize) -> Option<&str> {
    let mut seen = 0;
    for (index, c) in value.char_indices() {
        if seen == units {
            return Some(&value[index..]);
        }
        seen += c.len_utf16();
        if seen > units {
            return None;
        }
    }
    Some("")
}

/// `String.prototype.length` : longueur en unités UTF-16.
pub(crate) fn len(value: &str) -> usize {
    value.chars().map(char::len_utf16).sum()
}
