//! Types partagés. Port de `packages/core/src/models.ts` (au fil des modules portés).

/// Une adresse e-mail et son nom d'affichage (l'adresse elle-même à défaut de nom).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EmailAddress {
    pub name: String,
    pub address: String,
}

/// Critère d'une règle de notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleMatchType {
    Sender,
    Domain,
    Subject,
    Vip,
    All,
}

/// Effet d'une règle de notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleAction {
    Notify,
    Silent,
}

/// Vibration d'une notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum VibrationMode {
    Default,
    Short,
    Long,
    None,
}

/// Règle de notification enregistrée par l'utilisateur.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NotificationRule {
    pub id: String,
    /// `None` : s'applique à tous les comptes (règle globale).
    pub account_id: Option<String>,
    pub match_type: RuleMatchType,
    /// `""` pour `All`.
    pub match_value: String,
    pub action: RuleAction,
    pub sound_id: Option<String>,
    pub vibration_mode: VibrationMode,
    pub enabled: bool,
    /// Millisecondes depuis l'époque Unix.
    pub created_at: i64,
}
