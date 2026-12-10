#!/usr/bin/env bash
# Compile le cœur Rust pour Android et génère les bindings Kotlin.
# Prérequis : Android NDK (ANDROID_NDK_HOME), `cargo install cargo-ndk`,
#   rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

PROFILE="${PROFILE:-release}"
JNI="$ROOT/apps/android/app/src/main/jniLibs"
SRC="$ROOT/apps/android/app/src/main/java"

# arm64 (téléphones), armv7 (anciens téléphones), x86_64 (émulateur)
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o "$JNI" build --profile "$PROFILE" -p wow_core

# Bindings Kotlin générés depuis la bibliothèque hôte (mêmes métadonnées)
cargo build --profile "$PROFILE" -p wow_core
case "$(uname)" in
  Darwin) LIB=libwow_core.dylib ;;
  MINGW*|MSYS*|CYGWIN*) LIB=wow_core.dll ;;
  *) LIB=libwow_core.so ;;
esac
DIR="$PROFILE"; [ "$PROFILE" = dev ] && DIR=debug
cargo run -q --bin uniffi-bindgen -- generate --no-format \
  --library "target/$DIR/$LIB" --language kotlin --out-dir "$SRC"

echo "OK : .so dans $JNI, bindings dans $SRC/uniffi/wow_core/"
