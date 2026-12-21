#!/bin/bash
# Builds the Rust server as a static library for the platform Xcode builds for.
# Xcode runs it before compiling the app (project.yml); by hand: ./build-core.sh iphoneos|iphonesimulator
set -euo pipefail
cd "$(dirname "$0")/.."
platform="${1:-${PLATFORM_NAME:-iphoneos}}"
case "$platform" in
  iphoneos) target=aarch64-apple-ios ;;
  iphonesimulator) target=aarch64-apple-ios-sim ;;
  *) echo "error: neznámá platforma $platform"; exit 1 ;;
esac
# Xcode does not know the PATH of the terminal
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
command -v cargo >/dev/null || { echo "error: chybí Rust (cargo) – nainstaluj ho z https://rustup.rs"; exit 1; }
if command -v rustup >/dev/null && ! rustup target list --installed | grep -qx "$target"; then
  echo "error: chybí cíl Rustu – v Terminálu spusť: rustup target add aarch64-apple-ios aarch64-apple-ios-sim"
  exit 1
fi
# A clean environment: with Xcode's SDKROOT cargo would link its build scripts (they run on the
# Mac) against the iOS SDK
env -i HOME="$HOME" PATH="$PATH" TMPDIR="${TMPDIR:-/tmp}" IPHONEOS_DEPLOYMENT_TARGET=17.0 \
  CARGO_PROFILE_RELEASE_STRIP=none \
  cargo rustc --release --locked --lib --crate-type staticlib --target "$target" --target-dir target/ios
out="target/ios/lib/$platform"
mkdir -p "$out"
cp "target/ios/$target/release/libboxboxbox.a" "$out/libboxboxbox.a"
echo "Rust server pro $platform: $out/libboxboxbox.a"
