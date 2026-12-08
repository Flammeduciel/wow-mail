//! Cœur partagé de Wow Mail.
//!
//! Toute la logique métier vit ici et est exposée à Kotlin (Android) et Swift
//! (iOS/macOS) via uniffi. Les interfaces natives ne font que l'affichage et
//! l'intégration système (notifications, stockage sécurisé, arrière-plan).
//!
//! Modules portés depuis `packages/core` : ids, subject, threading, mime, sanitize, html-privacy, rules, search.
//! Prochains : imap/smtp, et les autres modules de packages/core.

uniffi::setup_scaffolding!();

pub mod html_privacy;
pub mod ids;
pub mod mime;
pub mod models;
pub mod rules;
pub mod sanitize;
pub mod search;
pub mod subject;
pub mod threading;

mod js;

/// Version du cœur, pratique pour vérifier le branchement côté natif.
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}
