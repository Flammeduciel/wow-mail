//! Règles de notification. Port de `packages/core/src/rules.ts`.
//!
//! Parmi les règles actives, [`evaluate_rules`] retient la plus spécifique qui
//! correspond au message, puis résout la décision finale (notifier ou non, son,
//! vibration). Pur et synchrone : appelable sur le chemin de synchronisation.

use crate::js;
use crate::mime::{extract_domain, is_same_address};
use crate::models::{NotificationRule, RuleAction, RuleMatchType, VibrationMode};

/// Ce qu'on sait du message entrant pour choisir une règle.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleContext {
    pub sender_address: String,
    pub subject: String,
    #[uniffi(default = false)]
    pub is_vip: bool,
}

/// Décision de notification et la règle qui l'a produite.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleDecision {
    pub notify: bool,
    pub sound_id: Option<String>,
    pub vibration_mode: VibrationMode,
    pub specificity: i32,
    pub matched_rule_id: Option<String>,
    pub reason: String,
}

/// La plus haute spécificité l'emporte : une règle d'expéditeur bat toujours une règle `All`.
#[uniffi::export]
pub fn rule_specificity(match_type: RuleMatchType) -> i32 {
    match match_type {
        RuleMatchType::Sender => 5,
        RuleMatchType::Vip => 4,
        RuleMatchType::Domain => 3,
        RuleMatchType::Subject => 2,
        RuleMatchType::All => 1,
    }
}

/// Libellé utilisé dans la raison lisible de la décision.
fn match_label(match_type: RuleMatchType) -> &'static str {
    match match_type {
        RuleMatchType::Sender => "expéditeur",
        RuleMatchType::Domain => "domaine",
        RuleMatchType::Subject => "objet",
        RuleMatchType::Vip => "VIP",
        RuleMatchType::All => "globale",
    }
}

/// La règle correspond-elle au message ?
#[uniffi::export]
pub fn match_rule(rule: &NotificationRule, ctx: &RuleContext) -> bool {
    match rule.match_type {
        RuleMatchType::Sender => is_same_address(ctx.sender_address.clone(), rule.match_value.clone()),
        RuleMatchType::Domain => {
            let value = js::trim(&rule.match_value);
            let expected = value.strip_prefix('@').unwrap_or(value).to_lowercase();
            !expected.is_empty() && extract_domain(ctx.sender_address.clone()) == expected
        }
        RuleMatchType::Subject => {
            ctx.subject.to_lowercase().contains(&js::trim(&rule.match_value).to_lowercase())
        }
        RuleMatchType::Vip => ctx.is_vip,
        RuleMatchType::All => true,
    }
}

/// Retient la règle gagnante (plus spécifique, puis plus récemment créée) et
/// résout la décision. Sans correspondance, les réglages par défaut s'appliquent.
#[uniffi::export]
pub fn evaluate_rules(
    rules: Vec<NotificationRule>,
    ctx: RuleContext,
    default_sound_id: Option<String>,
    default_vibration_mode: VibrationMode,
) -> RuleDecision {
    let mut winner: Option<&NotificationRule> = None;
    let mut specificity = 0;

    for rule in &rules {
        if !rule.enabled || !match_rule(rule, &ctx) {
            continue;
        }
        let candidate = rule_specificity(rule.match_type);
        let beats_winner = match winner {
            None => true,
            Some(w) => candidate > specificity || (candidate == specificity && rule.created_at > w.created_at),
        };
        if beats_winner {
            winner = Some(rule);
            specificity = candidate;
        }
    }

    let Some(winner) = winner else {
        return RuleDecision {
            notify: true,
            sound_id: default_sound_id,
            vibration_mode: default_vibration_mode,
            specificity: 0,
            matched_rule_id: None,
            reason: "Réglages par défaut".into(),
        };
    };

    if winner.action == RuleAction::Silent {
        return RuleDecision {
            notify: false,
            sound_id: None,
            vibration_mode: VibrationMode::None,
            specificity,
            matched_rule_id: Some(winner.id.clone()),
            reason: format!("Silencieux via règle {}", match_label(winner.match_type)),
        };
    }

    RuleDecision {
        notify: true,
        sound_id: winner.sound_id.clone().or(default_sound_id),
        vibration_mode: winner.vibration_mode,
        specificity,
        matched_rule_id: Some(winner.id.clone()),
        reason: format!("Règle {} appliquée", match_label(winner.match_type)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT_SOUND: &str = "default-sound";

    fn rule(id: &str, match_type: RuleMatchType, match_value: &str) -> NotificationRule {
        NotificationRule {
            id: id.into(),
            account_id: None,
            match_type,
            match_value: match_value.into(),
            action: RuleAction::Notify,
            sound_id: None,
            vibration_mode: VibrationMode::Default,
            enabled: true,
            created_at: 0,
        }
    }

    fn ctx() -> RuleContext {
        RuleContext { sender_address: "Alice@Example.com".into(), subject: "Bonjour le monde".into(), is_vip: false }
    }

    fn evaluate(rules: Vec<NotificationRule>, ctx: RuleContext) -> RuleDecision {
        evaluate_rules(rules, ctx, Some(DEFAULT_SOUND.into()), VibrationMode::Default)
    }

    // Mêmes cas que rules.test.ts
    #[test]
    fn exposes_the_documented_specificity_scale() {
        assert_eq!(rule_specificity(RuleMatchType::Sender), 5);
        assert_eq!(rule_specificity(RuleMatchType::Vip), 4);
        assert_eq!(rule_specificity(RuleMatchType::Domain), 3);
        assert_eq!(rule_specificity(RuleMatchType::Subject), 2);
        assert_eq!(rule_specificity(RuleMatchType::All), 1);
    }

    #[test]
    fn prefers_sender_over_domain_subject_and_all() {
        let decision = evaluate(
            vec![
                rule("all", RuleMatchType::All, ""),
                rule("subject", RuleMatchType::Subject, "bonjour"),
                rule("domain", RuleMatchType::Domain, "example.com"),
                rule("sender", RuleMatchType::Sender, "alice@example.com"),
            ],
            ctx(),
        );
        assert_eq!(decision.matched_rule_id.as_deref(), Some("sender"));
        assert_eq!(decision.specificity, 5);
        assert_eq!(decision.reason, "Règle expéditeur appliquée");
    }

    #[test]
    fn prefers_domain_over_subject_and_all_when_no_sender_matches() {
        let decision = evaluate(
            vec![
                rule("all", RuleMatchType::All, ""),
                rule("subject", RuleMatchType::Subject, "bonjour"),
                rule("domain", RuleMatchType::Domain, "example.com"),
            ],
            ctx(),
        );
        assert_eq!(decision.matched_rule_id.as_deref(), Some("domain"));
        assert_eq!(decision.specificity, 3);
    }

    #[test]
    fn prefers_subject_over_all_when_nothing_more_specific_matches() {
        let decision =
            evaluate(vec![rule("all", RuleMatchType::All, ""), rule("subject", RuleMatchType::Subject, "bonjour")], ctx());
        assert_eq!(decision.matched_rule_id.as_deref(), Some("subject"));
        assert_eq!(decision.specificity, 2);
    }

    #[test]
    fn silences_the_notification_through_a_matching_rule() {
        let silent = NotificationRule {
            action: RuleAction::Silent,
            sound_id: Some("loud".into()),
            vibration_mode: VibrationMode::Long,
            ..rule("silent", RuleMatchType::Sender, "alice@example.com")
        };
        let decision = evaluate(vec![silent], ctx());
        assert!(!decision.notify);
        assert_eq!(decision.sound_id, None);
        assert_eq!(decision.vibration_mode, VibrationMode::None);
        assert_eq!(decision.matched_rule_id.as_deref(), Some("silent"));
        assert_eq!(decision.reason, "Silencieux via règle expéditeur");
    }

    #[test]
    fn ignores_disabled_rules() {
        let off = NotificationRule {
            action: RuleAction::Silent,
            enabled: false,
            ..rule("off", RuleMatchType::Sender, "alice@example.com")
        };
        let decision = evaluate(vec![off], ctx());
        assert_eq!(decision.matched_rule_id, None);
        assert!(decision.notify);
        assert_eq!(decision.reason, "Réglages par défaut");
    }

    #[test]
    fn matches_vip_rules_only_for_vip_senders() {
        let vip = rule("vip", RuleMatchType::Vip, "");
        assert!(match_rule(&vip, &RuleContext { is_vip: true, ..ctx() }));
        assert!(!match_rule(&vip, &ctx()));

        let decision = evaluate(vec![vip], RuleContext { is_vip: true, ..ctx() });
        assert_eq!(decision.matched_rule_id.as_deref(), Some("vip"));
        assert_eq!(decision.specificity, 4);
    }

    #[test]
    fn matches_subject_as_a_case_insensitive_substring() {
        assert!(match_rule(&rule("r", RuleMatchType::Subject, "MONDE"), &ctx()));
        assert!(match_rule(&rule("r", RuleMatchType::Subject, "le mo"), &ctx()));
        assert!(!match_rule(&rule("r", RuleMatchType::Subject, "absent"), &ctx()));
    }

    #[test]
    fn matches_sender_case_insensitively() {
        assert!(match_rule(&rule("r", RuleMatchType::Sender, "ALICE@example.COM"), &ctx()));
        assert!(!match_rule(&rule("r", RuleMatchType::Sender, "bob@example.com"), &ctx()));
    }

    #[test]
    fn accepts_a_domain_written_with_or_without_a_leading_at() {
        assert!(match_rule(&rule("r", RuleMatchType::Domain, "@example.com"), &ctx()));
        assert!(match_rule(&rule("r", RuleMatchType::Domain, "example.com"), &ctx()));
        assert!(!match_rule(&rule("r", RuleMatchType::Domain, "@other.com"), &ctx()));
    }

    #[test]
    fn returns_the_defaults_when_nothing_matches() {
        assert_eq!(
            evaluate(vec![], ctx()),
            RuleDecision {
                notify: true,
                sound_id: Some(DEFAULT_SOUND.into()),
                vibration_mode: VibrationMode::Default,
                specificity: 0,
                matched_rule_id: None,
                reason: "Réglages par défaut".into(),
            }
        );
    }

    #[test]
    fn falls_back_to_the_default_sound_when_a_notify_rule_defines_none() {
        let decision = evaluate(vec![rule("quiet", RuleMatchType::Sender, "alice@example.com")], ctx());
        assert!(decision.notify);
        assert_eq!(decision.sound_id.as_deref(), Some(DEFAULT_SOUND));
        assert_eq!(decision.vibration_mode, VibrationMode::Default);
    }

    #[test]
    fn uses_the_rule_sound_and_vibration_when_defined() {
        let custom = NotificationRule {
            sound_id: Some("chime".into()),
            vibration_mode: VibrationMode::Short,
            ..rule("custom", RuleMatchType::Sender, "alice@example.com")
        };
        let decision = evaluate(vec![custom], ctx());
        assert_eq!(decision.sound_id.as_deref(), Some("chime"));
        assert_eq!(decision.vibration_mode, VibrationMode::Short);
    }

    #[test]
    fn breaks_a_specificity_tie_with_the_most_recently_created_rule() {
        let older = NotificationRule {
            action: RuleAction::Silent,
            created_at: 1,
            ..rule("older", RuleMatchType::Sender, "alice@example.com")
        };
        let newer = NotificationRule { created_at: 2, ..rule("newer", RuleMatchType::Sender, "alice@example.com") };
        let decision = evaluate(vec![older, newer], ctx());
        assert_eq!(decision.matched_rule_id.as_deref(), Some("newer"));
        assert!(decision.notify);
        assert_eq!(decision.specificity, 5);
    }
}
