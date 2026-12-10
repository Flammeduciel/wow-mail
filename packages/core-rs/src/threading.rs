//! Regroupement en conversations. Port de `packages/core/src/threading.ts`.
//!
//! Priorité : In-Reply-To, puis References. Le sujet normalisé n'est qu'un
//! dernier recours quand aucun en-tête ne relie le message à un fil connu.

use std::collections::{HashMap, HashSet};

use once_cell::sync::Lazy;
use regex::Regex;

use crate::ids::deterministic_id_of;
use crate::js;
use crate::subject::normalize_subject;

static ANGLE: Lazy<Regex> = Lazy::new(|| Regex::new(r"<([^>]+)>").expect("regex ids"));

/// En-têtes utiles au threading, tels que lus dans le message.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ThreadingInput {
    pub message_id_header: Option<String>,
    pub in_reply_to: Option<String>,
    pub references_header: Option<String>,
    pub subject: String,
}

/// Extrait les message-ids (sans chevrons) d'une valeur d'en-tête.
#[uniffi::export]
pub fn parse_message_ids(header: Option<String>) -> Vec<String> {
    let Some(header) = header.filter(|h| !h.is_empty()) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = ANGLE
        .captures_iter(&header)
        .map(|c| js::trim(&c[1]).to_owned())
        .collect();
    if ids.is_empty() {
        // Certains clients oublient les chevrons : repli sur les espaces.
        ids = header
            .split(js::is_ws)
            .filter(|t| !t.is_empty() && t.contains('@'))
            .map(str::to_owned)
            .collect();
    }
    dedupe(ids)
}

/// Normalise un message-id sous la forme `<id>`.
#[uniffi::export]
pub fn format_message_id(id: String) -> String {
    let trimmed = js::trim(&id);
    if trimmed.starts_with('<') && trimmed.ends_with('>') {
        return trimmed.to_owned();
    }
    let inner = trimmed.strip_prefix('<').unwrap_or(trimmed);
    let inner = inner.strip_suffix('>').unwrap_or(inner);
    format!("<{inner}>")
}

/// Calcule la clé de fil d'un message.
///
/// `known_thread_by_message_id` associe un message-id (sans chevrons) à la clé
/// du fil auquel il appartient déjà.
#[uniffi::export]
pub fn compute_thread_key(
    input: ThreadingInput,
    known_thread_by_message_id: HashMap<String, String>,
) -> String {
    compute_thread_key_ref(&input, &known_thread_by_message_id)
}

/// Variante sans copie de la table, partagée avec [`ThreadIndex`].
fn compute_thread_key_ref(input: &ThreadingInput, known: &HashMap<String, String>) -> String {
    let in_reply_to = parse_message_ids(input.in_reply_to.clone());
    let references = parse_message_ids(input.references_header.clone());

    for parent in in_reply_to.iter().chain(references.iter()) {
        // `if (existing)` en TS : une clé vide ne compte pas.
        if let Some(existing) = known.get(parent).filter(|key| !key.is_empty()) {
            return existing.clone();
        }
    }

    // Le premier id de References est le message d'origine : toutes les
    // réponses retombent sur la même racine, quel que soit l'ordre de relève.
    let root = references
        .first()
        .or_else(|| in_reply_to.first())
        .cloned()
        .or_else(|| parse_message_ids(input.message_id_header.clone()).into_iter().next());

    if let Some(root) = root {
        return format!("msg:{}", deterministic_id_of(&root));
    }

    let normalized = normalize_subject(input.subject.clone());
    let basis = if normalized.is_empty() { "(sans sujet)".to_owned() } else { normalized };
    format!("sub:{}", deterministic_id_of(&basis))
}

/// Préfixe la clé par le compte pour éviter les collisions en boîte unifiée.
#[uniffi::export]
pub fn scoped_thread_id(account_id: String, thread_key: String) -> String {
    format!("{account_id}::{thread_key}")
}

/// Clé nue d'un id de fil stocké (retire tous les préfixes de compte).
#[uniffi::export]
pub fn thread_key_of(thread_id: String) -> String {
    match thread_id.rfind("::") {
        Some(i) => thread_id[i + 2..].to_owned(),
        None => thread_id,
    }
}

fn dedupe(values: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    values
        .into_iter()
        .filter(|v| !v.is_empty() && seen.insert(v.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(mid: Option<&str>, irt: Option<&str>, refs: Option<&str>, subject: &str) -> ThreadingInput {
        ThreadingInput {
            message_id_header: mid.map(Into::into),
            in_reply_to: irt.map(Into::into),
            references_header: refs.map(Into::into),
            subject: subject.into(),
        }
    }

    fn none() -> HashMap<String, String> {
        HashMap::new()
    }

    // Mêmes cas que threading.test.ts
    #[test]
    fn parses_ids() {
        assert_eq!(parse_message_ids(Some("<a@x.com> <b@y.com>".into())), ["a@x.com", "b@y.com"]);
        assert_eq!(parse_message_ids(Some("c@z.com d@w.com".into())), ["c@z.com", "d@w.com"]);
        assert!(parse_message_ids(None).is_empty());
        assert_eq!(parse_message_ids(Some("<a@x.com> <a@x.com>".into())), ["a@x.com"]);
    }

    #[test]
    fn formats_id() {
        assert_eq!(format_message_id("a@x.com".into()), "<a@x.com>");
        assert_eq!(format_message_id("<a@x.com>".into()), "<a@x.com>");
    }

    #[test]
    fn joins_through_in_reply_to() {
        let known = HashMap::from([("parent@x.com".into(), "msg:root".into())]);
        let key = compute_thread_key(input(Some("<child@x.com>"), Some("<parent@x.com>"), None, "Re: Hi"), known);
        assert_eq!(key, "msg:root");
    }

    #[test]
    fn joins_through_references() {
        let known = HashMap::from([("root@x.com".into(), "msg:root".into())]);
        let key = compute_thread_key(
            input(Some("<child@x.com>"), None, Some("<root@x.com> <mid@x.com>"), "Re: Hi"),
            known,
        );
        assert_eq!(key, "msg:root");
    }

    #[test]
    fn early_reply_gets_original_key() {
        let original = compute_thread_key(input(Some("<root@x.com>"), None, None, "Demande"), none());
        let second = compute_thread_key(
            input(Some("<reply2@x.com>"), Some("<reply1@x.com>"), Some("<root@x.com> <reply1@x.com>"), "Re: Demande"),
            none(),
        );
        assert_eq!(second, original);
    }

    #[test]
    fn unwraps_scoped_ids() {
        assert_eq!(thread_key_of("acc::msg:abc".into()), "msg:abc");
        assert_eq!(thread_key_of("acc::acc::acc::msg:abc".into()), "msg:abc");
        assert_eq!(thread_key_of("msg:abc".into()), "msg:abc");
    }

    #[test]
    fn new_key_from_own_id() {
        let key = compute_thread_key(input(Some("<new@x.com>"), None, None, "Bonjour"), none());
        assert!(key.starts_with("msg:"));
    }

    #[test]
    fn distinct_roots_distinct_keys() {
        let a = compute_thread_key(input(Some("<a@x.com>"), None, None, "Bonjour"), none());
        let b = compute_thread_key(input(Some("<b@x.com>"), None, None, "Bonjour"), none());
        assert_ne!(a, b);
    }

    #[test]
    fn subject_fallback() {
        let key = compute_thread_key(input(None, None, None, "Re: Facture 2026"), none());
        assert!(key.starts_with("sub:"));
        let other = compute_thread_key(input(None, None, None, "Fwd: Facture 2026"), none());
        assert_eq!(other, key);
    }

    #[test]
    fn ignores_empty_known_keys_like_javascript() {
        let known = HashMap::from([("a@x".to_owned(), String::new())]);
        let key = compute_thread_key(input(Some("<b@x>"), Some("<a@x>"), None, "Re: A"), known.clone());
        assert_eq!(key, compute_thread_key(input(Some("<b@x>"), Some("<a@x>"), None, "Re: A"), none()));
        let batch = ThreadIndex::with_known(known).assign(vec![input(Some("<b@x>"), Some("<a@x>"), None, "Re: A")]);
        assert_eq!(batch, [key]);
    }

    #[test]
    fn splits_bare_ids_on_javascript_whitespace() {
        assert_eq!(parse_message_ids(Some("a@x\u{FEFF}b@y".into())), ["a@x", "b@y"]);
        assert_eq!(parse_message_ids(Some("a@x\u{85}b@y".into())), ["a@x\u{85}b@y"]);
    }

    #[test]
    fn scopes_per_account() {
        assert_eq!(scoped_thread_id("acc1".into(), "msg:root".into()), "acc1::msg:root");
        assert_ne!(
            scoped_thread_id("acc1".into(), "msg:root".into()),
            scoped_thread_id("acc2".into(), "msg:root".into())
        );
    }

    /// Clés produites par computeThreadKey (TypeScript) : compatibilité des données.
    #[test]
    fn matches_typescript_keys() {
        for (mid, irt, refs, subject, expected) in crate::ids::fixtures::JS_THREAD_KEYS {
            let key = compute_thread_key(input(*mid, *irt, *refs, subject), none());
            assert_eq!(&key, expected, "subject = {subject:?}");
        }
    }
}

// ---------------------------------------------------------------------------
// API par lot : l'état vit côté Rust, une seule traversée FFI par lot.
// ---------------------------------------------------------------------------

/// Index des fils, gardé en mémoire côté Rust.
///
/// Côté natif : on le crée une fois (pré-rempli depuis SQLite), puis on lui
/// passe les messages par lots. La table `message-id -> fil` ne traverse
/// jamais la frontière FFI.
#[derive(uniffi::Object)]
pub struct ThreadIndex {
    known: std::sync::Mutex<HashMap<String, String>>,
}

#[uniffi::export]
impl ThreadIndex {
    /// Index vide.
    #[uniffi::constructor]
    pub fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self { known: std::sync::Mutex::new(HashMap::new()) })
    }

    /// Index pré-rempli (message-id sans chevrons -> clé de fil), lu une fois en base.
    #[uniffi::constructor]
    pub fn with_known(known: HashMap<String, String>) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self { known: std::sync::Mutex::new(known) })
    }

    /// Attribue une clé de fil à chaque message du lot, dans l'ordre reçu.
    ///
    /// Chaque message est enregistré dans l'index dès qu'il est traité : une
    /// réponse présente dans le même lot que son parent rejoint son fil.
    pub fn assign(&self, inputs: Vec<ThreadingInput>) -> Vec<String> {
        let mut known = self.known.lock().expect("index verrouillé");
        inputs
            .into_iter()
            .map(|input| {
                let own_ids = parse_message_ids(input.message_id_header.clone());
                let key = compute_thread_key_ref(&input, &known);
                for id in own_ids {
                    known.entry(id).or_insert_with(|| key.clone());
                }
                key
            })
            .collect()
    }

    /// Nombre de message-ids indexés.
    pub fn len(&self) -> u64 {
        self.known.lock().expect("index verrouillé").len() as u64
    }
}

#[cfg(test)]
mod batch_tests {
    use super::*;

    fn msg(mid: &str, irt: Option<&str>, refs: Option<&str>, subject: &str) -> ThreadingInput {
        ThreadingInput {
            message_id_header: Some(mid.into()),
            in_reply_to: irt.map(Into::into),
            references_header: refs.map(Into::into),
            subject: subject.into(),
        }
    }

    #[test]
    fn same_as_unit_api() {
        let inputs = vec![
            msg("<a@x>", None, None, "A"),
            msg("<b@x>", Some("<a@x>"), Some("<a@x>"), "Re: A"),
            msg("<c@x>", None, None, "C"),
        ];
        let batch = ThreadIndex::new().assign(inputs.clone());
        let unit: Vec<_> = inputs.into_iter().map(|i| compute_thread_key(i, HashMap::new())).collect();
        assert_eq!(batch, unit);
    }

    #[test]
    fn reply_in_same_batch_joins_parent() {
        // Le parent a une clé existante en base ; la réponse arrive dans le même lot
        // qu'un message intermédiaire sans References.
        let index = ThreadIndex::with_known(HashMap::from([("root@x".into(), "msg:existant".into())]));
        let keys = index.assign(vec![
            msg("<mid@x>", Some("<root@x>"), None, "Re: Sujet"),
            msg("<leaf@x>", Some("<mid@x>"), None, "Re: Re: Sujet"),
        ]);
        assert_eq!(keys, ["msg:existant", "msg:existant"]);
        assert_eq!(index.len(), 3);
    }

    #[test]
    fn state_persists_between_batches() {
        let index = ThreadIndex::new();
        let first = index.assign(vec![msg("<p@x>", None, None, "Hello")]);
        let second = index.assign(vec![msg("<r@x>", Some("<p@x>"), None, "Re: Hello")]);
        assert_eq!(first, second);
    }

    #[test]
    fn large_batch() {
        let index = ThreadIndex::new();
        let mut inputs = vec![msg("<m0@x>", None, None, "Fil")];
        for i in 1..5000 {
            inputs.push(msg(&format!("<m{i}@x>"), Some(&format!("<m{}@x>", i - 1)), None, "Re: Fil"));
        }
        let keys = index.assign(inputs);
        assert!(keys.iter().all(|k| k == &keys[0]));
    }
}
