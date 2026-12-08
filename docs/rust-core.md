# Cœur Rust (`packages/core-rs`)

Un cœur Rust partagé, `wow_core`, et une interface native par plateforme.

```
Cargo.toml              workspace Rust
packages/core-rs/       cœur Rust (logique métier), exposé via uniffi
  src/                  ids, subject, threading, mime, sanitize, html_privacy, rules, search (portés de packages/core)
apps/android/           Kotlin + Jetpack Compose, charge libwow_core.so
apps/ios/WowMail/       Swift + SwiftUI
scripts/                build-android.sh, build-ios.sh
```

## Principe

- **Rust** : IMAP/SMTP, MIME, threading, règles, recherche, nettoyage HTML. Écrit une fois, testé avec `cargo test`.
- **Kotlin / Swift** : interface et intégration système (notifications, Keystore/Keychain, service IDLE Android, BGTask iOS).
- **uniffi** génère les bindings `uniffi.wow_core.*` (Kotlin) et `wow_core.swift` (Swift).

À terme, le cœur Rust remplace les portages Kotlin de `apps/android/app/src/main/java/work/flamme/wouahmail/core/`, module par module.

## État du port

| Module TS (`packages/core`) | Rust | Tests |
| --- | --- | --- |
| `ids.ts` | `ids.rs` | identique bit à bit au TS (fixtures générées) |
| `subject.ts` | `subject.rs` | mêmes cas que `subject.test.ts` ; sorties identiques au TS sur 30 000 entrées générées |
| `threading.ts` | `threading.rs` | mêmes cas que `threading.test.ts` ; clés identiques au TS (fixtures et 30 000 entrées générées) |
| `mime.ts` | `mime.rs` (+ `EmailAddress` dans `models.rs`) | mêmes cas que `mime.test.ts` ; sorties identiques au TS sur 30 000 entrées générées |
| `sanitize.ts` | `sanitize.rs` | mêmes cas que `sanitize.test.ts` ; sorties identiques au TS sur 30 000 entrées générées |
| `html-privacy.ts` | `html_privacy.rs` | mêmes cas que `html-privacy.test.ts` ; idem |
| `rules.ts` | `rules.rs` (+ types de règles dans `models.rs`) | mêmes cas que `rules.test.ts` ; décisions identiques au TS sur 30 000 jeux de règles générés |
| `search.ts` | `search.rs` | mêmes cas que `search.test.ts` ; identique au TS sur chaque point de code Unicode, sauf les ajouts d’Unicode 17 (voir Notes) |

Les clés de fil sont **identiques** à celles des apps existantes : une base SQLite existante reste valide.

Prochains modules : `imap` (`async-imap`) et `smtp` (`lettre`), et les autres modules de `packages/core` (`quote`, `contacts`, `highlight`, `attachments`…), dont les équivalents Kotlin sont dans `apps/android`.

## Démarrage

Toutes les commandes se lancent depuis la racine du dépôt.

```bash
# Cœur
cargo test

# Android (NDK requis)
cargo install cargo-ndk
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
./scripts/build-android.sh
# produit apps/android/app/src/main/jniLibs/ et apps/android/app/src/main/java/uniffi/ (non versionnés),
# puis ouvrir apps/android/ dans Android Studio

# iOS (macOS + Xcode)
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
./scripts/build-ios.sh
# Xcode : nouveau projet App SwiftUI « WowMail » dans apps/ios/,
# y ajouter apps/ios/WowMail/*.swift, apps/ios/Generated/wow_core.swift
# et apps/ios/WowCore.xcframework (Embed : Do Not Embed, c'est une lib statique)
```

## Règle d'API : par lot, état côté Rust

Chaque appel Kotlin/Swift vers Rust sérialise ses arguments. On expose donc des opérations **par lot** et on garde l'état **dans Rust** :

```kotlin
val index = ThreadIndex.withKnown(knownFromSqlite)   // une fois
val keys = index.assign(messagesDuLot)                // un appel pour N messages
```

`computeThreadKey` (unitaire) reste disponible pour les tests et les cas isolés. La cible est `sync_folder(compte, dossier)` : IMAP, parsing, threading et écriture SQLite entièrement côté Rust, avec en retour un simple résumé pour l'interface.

## Ajouter une fonction au cœur

1. L'écrire dans `packages/core-rs/src/…` avec `#[uniffi::export]` (structs : `#[derive(uniffi::Record)]`).
2. Ajouter les tests (`cargo test`).
3. Relancer le script de build : elle apparaît en Kotlin et en Swift.

## Régénérer les fixtures de compatibilité TS

`packages/core-rs/src/ids_fixtures.rs` est produit en exécutant `hashString` et `computeThreadKey` de `packages/core` avec Node. Il faut le régénérer si la logique TS change avant la fin de la migration.

## Notes

- Profil release : `opt-level = "z"`, LTO, `strip = "debuginfo"`. Ne pas passer à `strip = true`, car uniffi-bindgen lit les symboles de la bibliothèque.
- Android : dépendance `net.java.dev.jna:jna` et règles ProGuard qui gardent JNA et `uniffi.**`.
- Fidélité au TS : tous les modules passent par `src/js.rs`, qui reproduit le `\s` et le `trim()` de JS (U+FEFF inclus, U+0085 exclu), et les motifs utilisent `(?i-u:…)` / `(?-u:\b)` pour garder l'insensibilité à la casse et les limites de mot ASCII de JS. Seul écart voulu : `build_preview` ne coupe jamais un caractère en deux, là où JS peut laisser une demi-paire de substitution.
- Version Unicode : `regex` (0.8.12) précède Unicode 17, que Node 24 embarque. `build_fts_query` traite donc les caractères ajoutés par Unicode 17 comme des séparateurs (comparaison exhaustive : 4 659 points de code sur 1,1 million, aucun dans des saisies courantes). L'écart disparaîtra avec une mise à jour de `regex`.
