//! Équivalents des primitives JavaScript dont dépendent les ports du TS.
//!
//! Le `\s` et le `trim()` de JS incluent U+FEFF mais pas U+0085, à l'inverse
//! du `\s` de `regex` et de `str::trim` en Rust. Les modules qui traitent du
//! contenu arbitraire (corps HTML) passent par ici pour rester identiques au TS.

/// Classe d'espaces de JS (`\s`), à insérer dans un motif avec `concat!`.
macro_rules! ws {
    () => {
        r"[\s\x{FEFF}--\x{85}]"
    };
}
pub(crate) use ws;

/// Caractère d'espace au sens de JS (`\s`, `String.prototype.trim`).
pub(crate) fn is_ws(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{FEFF}'
}

/// `String.prototype.trim`.
pub(crate) fn trim(value: &str) -> &str {
    value.trim_matches(is_ws)
}

/// `String.prototype.length` : longueur en unités UTF-16.
pub(crate) fn len(value: &str) -> usize {
    value.chars().map(char::len_utf16).sum()
}
