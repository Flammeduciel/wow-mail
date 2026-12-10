#!/usr/bin/env bash
# Compile le cœur Rust pour iOS (appareil + simulateur) et produit
# apps/ios/WowCore.xcframework + apps/ios/Generated/wow_core.swift.
# Prérequis : macOS + Xcode,
#   rustup target add aarch64-apple-ios aarch64-apple-ios-sim
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

cargo build --release -p wow_core --target aarch64-apple-ios
cargo build --release -p wow_core --target aarch64-apple-ios-sim
cargo build --release -p wow_core   # hôte macOS, pour lire les métadonnées

GEN="$ROOT/apps/ios/Generated"
rm -rf "$GEN" "$ROOT/apps/ios/WowCore.xcframework"
mkdir -p "$GEN/headers"

cargo run -q --bin uniffi-bindgen -- generate --no-format \
  --library target/release/libwow_core.dylib --language swift --out-dir "$GEN"

# Xcode attend un module.modulemap à côté de l'en-tête C
mv "$GEN/wow_coreFFI.h" "$GEN/headers/"
mv "$GEN/wow_coreFFI.modulemap" "$GEN/headers/module.modulemap"

xcodebuild -create-xcframework \
  -library target/aarch64-apple-ios/release/libwow_core.a -headers "$GEN/headers" \
  -library target/aarch64-apple-ios-sim/release/libwow_core.a -headers "$GEN/headers" \
  -output "$ROOT/apps/ios/WowCore.xcframework"

echo "OK : glisse apps/ios/WowCore.xcframework et apps/ios/Generated/wow_core.swift dans le projet Xcode."
