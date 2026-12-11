#!/usr/bin/env bash
# Sets up a fresh Ubuntu 24.04 container for SideNav development.
# Safe to re-run: every step skips work that is already done.
# Usage: sudo ./scripts/setup-container.sh   (or as root)
set -euo pipefail

ANDROID_HOME="${ANDROID_HOME:-/opt/android-sdk}"
# Check https://developer.android.com/studio#command-line-tools-only for the latest build number.
CMDLINE_TOOLS_ZIP="commandlinetools-linux-17093898_latest.zip"
ANDROID_PLATFORM="platforms;android-37.2"
ANDROID_BUILD_TOOLS="build-tools;36.1.0"
# keep in step with ndkVersion in android/app/build.gradle.kts
ANDROID_NDK="ndk;30.0.16248370"
RUST_ANDROID_TARGETS="aarch64-linux-android x86_64-linux-android armv7-linux-androideabi"

echo "== apt packages"
apt-get update
apt-get install -y --no-install-recommends \
  build-essential clang pkg-config git curl unzip zstd ripgrep python3 \
  openjdk-21-jdk-headless ca-certificates

echo "== Rust"
if ! command -v cargo >/dev/null; then
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
  # shellcheck disable=SC1091
  source "$HOME/.cargo/env"
fi
rustup target add $RUST_ANDROID_TARGETS
# prebuilt release binary, no build from source
CARGO_NDK_VERSION="v4.1.2"
if ! command -v cargo-ndk >/dev/null; then
  curl -sSL "https://github.com/bbqsrc/cargo-ndk/releases/download/$CARGO_NDK_VERSION/cargo-ndk-x86_64-unknown-linux-gnu-$CARGO_NDK_VERSION.tgz" \
    | tar xz --strip-components=1 -C "$(dirname "$(command -v cargo)")"
fi

echo "== Android SDK in $ANDROID_HOME"
if [ ! -x "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" ]; then
  tmp=$(mktemp -d)
  curl -sSL -o "$tmp/tools.zip" "https://dl.google.com/android/repository/$CMDLINE_TOOLS_ZIP"
  mkdir -p "$ANDROID_HOME/cmdline-tools"
  unzip -q "$tmp/tools.zip" -d "$tmp"
  mv "$tmp/cmdline-tools" "$ANDROID_HOME/cmdline-tools/latest"
  rm -rf "$tmp"
fi
SDKMANAGER="$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager"
# newer command-line tools no longer need this (yes then ends with SIGPIPE); older ones do
yes | "$SDKMANAGER" --sdk_root="$ANDROID_HOME" --licenses >/dev/null || true
"$SDKMANAGER" --sdk_root="$ANDROID_HOME" \
  "platform-tools" "$ANDROID_PLATFORM" "$ANDROID_BUILD_TOOLS" "$ANDROID_NDK"

# the new SDK tool exits 0 even when a package does not exist (e.g. a preview-only NDK)
test -d "$ANDROID_HOME/ndk/${ANDROID_NDK#ndk;}" || { echo "NDK ${ANDROID_NDK#ndk;} missing: pick a stable one" >&2; exit 1; }
test -d "$ANDROID_HOME/platforms/${ANDROID_PLATFORM#platforms;}" || { echo "$ANDROID_PLATFORM missing" >&2; exit 1; }

echo "== environment (add to your shell profile)"
cat <<EOF
export ANDROID_HOME=$ANDROID_HOME
export ANDROID_NDK_HOME=$ANDROID_HOME/ndk/${ANDROID_NDK#ndk;}
export PATH=\$PATH:\$ANDROID_HOME/cmdline-tools/latest/bin:\$ANDROID_HOME/platform-tools
EOF
