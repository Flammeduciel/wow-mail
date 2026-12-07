//! Cœur partagé de Wow Mail.
//!
//! Toute la logique métier vit ici et est exposée à Kotlin (Android) et Swift
//! (iOS/macOS) via uniffi. Les interfaces natives ne font que l'affichage et
//! l'intégration système (notifications, stockage sécurisé, arrière-plan).
//!
//! Modules portés depuis `packages/core` : ids, subject, threading, mime.
//! Prochains : sanitize, rules, search, puis imap/smtp.

uniffi::setup_scaffolding!();

pub mod ids;
pub mod mime;
pub mod models;
pub mod subject;
pub mod threading;

/// Version du cœur, pratique pour vérifier le branchement côté natif.
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}
