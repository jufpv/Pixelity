#!/usr/bin/env bash
# Construit la bibliothèque FFI de Pixelity pour Android, hors Gradle/cargokit.
#
# Sert de diagnostic quand cargokit échoue dans le build Flutter : si cette
# commande produit les .so, le problème vient de l'intégration Gradle ; sinon,
# c'est la chaîne NDK/Rust/cargo-ndk qui est en cause.
#
# Usage :
#   ./tools/build_rust_android.sh              # debug GPU (défaut), arm64-v8a + x86_64
#   ./tools/build_rust_android.sh --release    # release (LTO, strippé)
#   ./tools/build_rust_android.sh --abi arm64-v8a
#   ./tools/build_rust_android.sh --cpu-only   # sans wgpu (--no-default-features)
#
# Sortie : dist/rust/<abi>/libpixelity_ffi.so (dist/ est gitignored).
# Prérequis : Rust stable, cibles Android, cargo-ndk, Android SDK + NDK.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$ROOT/dist/rust"
PREFERRED_NDK="28.2.13676358"

PROFILE="debug"
CARGO_PROFILE_ARGS=()
ABIS=()
GPU_FEATURE=1

usage() {
  cat <<'EOF'
Construit la bibliothèque FFI de Pixelity pour Android, hors Gradle/cargokit.

Usage :
  ./tools/build_rust_android.sh              # debug GPU, arm64-v8a + x86_64
  ./tools/build_rust_android.sh --release    # release (LTO, strippé)
  ./tools/build_rust_android.sh --abi arm64-v8a
  ./tools/build_rust_android.sh --cpu-only   # sans wgpu (--no-default-features)

Sortie : dist/rust/<abi>/libpixelity_ffi.so (dist/ est gitignored).
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --release)
      PROFILE="release"
      CARGO_PROFILE_ARGS=(--release)
      ;;
    --debug)
      PROFILE="debug"
      CARGO_PROFILE_ARGS=()
      ;;
    --abi)
      [[ $# -ge 2 ]] || { echo "erreur : --abi attend une valeur." >&2; exit 1; }
      ABIS+=("$2")
      shift
      ;;
    --cpu-only)
      GPU_FEATURE=0
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "erreur : option inconnue « $1 » (voir --help)." >&2
      exit 1
      ;;
  esac
  shift
done

if [[ ${#ABIS[@]} -eq 0 ]]; then
  ABIS=(arm64-v8a x86_64)
fi

command -v cargo >/dev/null 2>&1 || {
  echo "erreur : cargo introuvable (installer Rust stable)." >&2
  exit 1
}
if ! cargo ndk --version >/dev/null 2>&1; then
  echo "erreur : cargo-ndk introuvable." >&2
  echo "        installer avec : cargo install cargo-ndk" >&2
  exit 1
fi

# --- NDK ---------------------------------------------------------------------
sdk_from_flutter() {
  command -v flutter >/dev/null 2>&1 || return 1
  flutter config --list 2>/dev/null | awk -F': ' '/^android-sdk:/{print $2}'
}

detect_sdk() {
  local candidate
  for candidate in "${ANDROID_HOME:-}" "${ANDROID_SDK_ROOT:-}" "$(sdk_from_flutter || true)" \
    "$HOME/Library/Android/sdk" "/opt/homebrew/share/android-commandlinetools" \
    "/usr/local/share/android-commandlinetools" "$HOME/Android/Sdk"; do
    if [[ -n "$candidate" && -d "$candidate" ]]; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done
  return 1
}

detect_ndk() {
  local sdk="$1" candidate
  for candidate in "${ANDROID_NDK_HOME:-}" "${ANDROID_NDK_ROOT:-}" \
    "$sdk/ndk/$PREFERRED_NDK"; do
    if [[ -n "$candidate" && -d "$candidate" ]]; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done
  # Sinon, la version installée la plus récente.
  if [[ -d "$sdk/ndk" ]]; then
    candidate="$(find "$sdk/ndk" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n 1)"
    if [[ -n "$candidate" ]]; then
      printf '%s\n' "$candidate"
      return 0
    fi
  fi
  return 1
}

if [[ -n "${ANDROID_NDK_HOME:-}" && -d "${ANDROID_NDK_HOME}" ]]; then
  NDK="$ANDROID_NDK_HOME"
else
  SDK="$(detect_sdk)" || {
    echo "erreur : Android SDK introuvable." >&2
    echo "        définir ANDROID_HOME ou renseigner « flutter config --android-sdk »." >&2
    exit 1
  }
  NDK="$(detect_ndk "$SDK")" || {
    echo "erreur : aucun NDK sous $SDK/ndk." >&2
    echo "        installer : sdkmanager \"ndk;$PREFERRED_NDK\"" >&2
    exit 1
  }
fi
export ANDROID_NDK_HOME="$NDK"
echo "NDK : $NDK"

# --- Cibles Rust -------------------------------------------------------------
missing=()
for abi in "${ABIS[@]}"; do
  case "$abi" in
    arm64-v8a) target="aarch64-linux-android" ;;
    x86_64)    target="x86_64-linux-android" ;;
    armeabi-v7a) target="armv7-linux-androideabi" ;;
    x86)       target="i686-linux-android" ;;
    *)
      echo "erreur : ABI inconnue « $abi » (arm64-v8a, x86_64, armeabi-v7a, x86)." >&2
      exit 1
      ;;
  esac
  if command -v rustup >/dev/null 2>&1 &&
    ! rustup target list --installed | grep -qx "$target"; then
    missing+=("$target")
  fi
done
if [[ ${#missing[@]} -gt 0 ]]; then
  echo "erreur : cibles Rust manquantes : ${missing[*]}" >&2
  echo "        installer avec : rustup target add ${missing[*]}" >&2
  exit 1
fi

# --- Build -------------------------------------------------------------------
mkdir -p "$OUT"
targets=()
for abi in "${ABIS[@]}"; do targets+=(-t "$abi"); done

FEATURE_ARGS=()
if [[ "$GPU_FEATURE" == "1" ]]; then
  # La feature est aussi dans `default = ["gpu"]` du Cargo.toml ; on l'explicite
  # pour que le script reste GPU tant que la valeur par défaut change.
  FEATURE_ARGS=(--features gpu)
else
  FEATURE_ARGS=(--no-default-features)
fi

echo "profil : $PROFILE"
echo "features : $([[ "$GPU_FEATURE" == "1" ]] && echo gpu || echo cpu-only)"
echo "sortie : $OUT"
(
  cd "$ROOT/core"
  cargo ndk "${targets[@]}" -o "$OUT" build -p pixelity-ffi "${FEATURE_ARGS[@]}" "${CARGO_PROFILE_ARGS[@]}"
)

echo
echo "Bibliothèques produites :"
status=0
for abi in "${ABIS[@]}"; do
  lib="$OUT/$abi/libpixelity_ffi.so"
  if [[ -f "$lib" ]]; then
    printf '  %-46s %s\n' "$lib" "$(du -h "$lib" | cut -f1)"
  else
    printf '  %-46s MANQUANTE\n' "$lib"
    status=1
  fi
done
exit "$status"
