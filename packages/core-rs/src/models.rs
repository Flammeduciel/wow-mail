//! Types partagés. Port de `packages/core/src/models.ts` (au fil des modules portés).

/// Une adresse e-mail et son nom d'affichage (l'adresse elle-même à défaut de nom).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EmailAddress {
    pub name: String,
    pub address: String,
}
