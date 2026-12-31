#!/usr/bin/env bash
# Construit un APK signé (ou un bundle) pour Pixelity et dépose les artefacts
# dans `dist/` avec leurs empreintes SHA-256.
#
#   ./tools/build_apk.sh                  # APK universel release (GPU compilé par défaut)
#   ./tools/build_apk.sh --split-per-abi  # un APK par ABI
#   ./tools/build_apk.sh --appbundle      # .aab Play Store
#
# La feature Cargo `gpu` (wgpu) est compilée par défaut par cargokit via
# `core/pixelity-ffi/Cargo.toml` (`default = ["gpu"]`). Le repli CPU reste
# automatique à l'exécution ; pour forcer le CPU au lancement :
#   adb shell am start -n fr.dynatech.pixelity/.MainActivity --es pixelity_renderer cpu
#
# Prérequis : JDK 17, Android SDK + NDK, keystore configuré
# (voir docs/ANDROID.md). Sans ui/android/key.properties, le build signe en debug.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
UI="$ROOT/ui"
DIST="$ROOT/dist"

# --- JDK ---------------------------------------------------------------------
if [[ -z "${JAVA_HOME:-}" ]]; then
  if [[ -d "$(brew --prefix openjdk@17 2>/dev/null)/libexec/openjdk.jdk/Contents/Home" ]]; then
    JAVA_HOME="$(brew --prefix openjdk@17)/libexec/openjdk.jdk/Contents/Home"
  elif /usr/libexec/java_home -v 17 >/dev/null 2>&1; then
    JAVA_HOME="$(/usr/libexec/java_home -v 17)"
  fi
fi
export JAVA_HOME
export PATH="$JAVA_HOME/bin:$PATH"

# --- SDK ---------------------------------------------------------------------
if [[ -z "${ANDROID_HOME:-}" && -z "${ANDROID_SDK_ROOT:-}" ]]; then
  ANDROID_HOME="$(flutter config --list 2>/dev/null | awk -F': ' '/^android-sdk:/{print $2}')"
fi
if [[ -z "${ANDROID_HOME:-}" ]]; then
  for candidate in \
    "/opt/homebrew/share/android-commandlinetools" \
    "/usr/local/share/android-commandlinetools" \
    "$HOME/Library/Android/sdk"; do
    if [[ -d "$candidate" ]]; then
      ANDROID_HOME="$candidate"
      break
    fi
  done
fi
export ANDROID_HOME="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
export ANDROID_SDK_ROOT="${ANDROID_SDK_ROOT:-$ANDROID_HOME}"

echo "JAVA_HOME=${JAVA_HOME:-<non défini>}"
echo "ANDROID_HOME=${ANDROID_HOME:-<non défini>}"

cd "$UI"

if [[ ! -f android/key.properties ]]; then
  echo "⚠️  android/key.properties absent : signature debug." >&2
fi

RAW_VERSION="$(awk -F': ' '/^version:/{print $2; exit}' pubspec.yaml)"
[[ -n "$RAW_VERSION" ]] || { echo "erreur : version introuvable dans ui/pubspec.yaml" >&2; exit 1; }
# Numérotation simplifiée : le pubspec reste un semver Dart valide
# (`0.387.0+387`, avec versionCode Android croissant) tandis que les
# artefacts utilisent le nom court `0.387`.
VERSION="${RAW_VERSION%%+*}"
if [[ "$VERSION" == *.0 ]]; then
  VERSION="${VERSION%.0}"
fi

# Évite de mélanger des APK d'un build précédent (universel / split).
rm -f build/app/outputs/flutter-apk/app-*-release.apk \
      build/app/outputs/flutter-apk/app-release.apk

case "${1:-}" in
  --appbundle)
    flutter build appbundle --release
    ;;
  *)
    flutter build apk --release "$@"
    ;;
esac

mkdir -p "$DIST"
# Ne conserve que les artefacts de la version en cours de construction.
rm -f "$DIST/SHA256SUMS" "$DIST"/pixelity-*.apk "$DIST"/pixelity-*.aab

shopt -s nullglob
if [[ "${1:-}" == "--appbundle" ]]; then
  for f in build/app/outputs/bundle/release/*.aab; do
    cp -f "$f" "$DIST/pixelity-${VERSION}-release.aab"
  done
else
  for f in build/app/outputs/flutter-apk/*.apk; do
    base="$(basename "$f")"
    case "$base" in
      app-release.apk)
        cp -f "$f" "$DIST/pixelity-${VERSION}-universal-release.apk"
        ;;
      app-*-release.apk)
        suffix="${base#app-}"
        suffix="${suffix%-release.apk}"
        cp -f "$f" "$DIST/pixelity-${VERSION}-${suffix}-release.apk"
        ;;
    esac
  done
fi

if compgen -G "$DIST/pixelity-*.apk" >/dev/null || compgen -G "$DIST/pixelity-*.aab" >/dev/null; then
  (
    cd "$DIST"
    files=(pixelity-*.apk pixelity-*.aab)
    shasum -a 256 "${files[@]}" > SHA256SUMS
  )
else
  echo "erreur : aucun artefact produit." >&2
  exit 1
fi

echo
echo "Artefacts déposés dans dist/ :"
ls -lh "$DIST"/pixelity-* "$DIST/SHA256SUMS" | awk '{printf "  %-72s %s\n", $9, $5}'

echo
echo "Vérification de l'embarquement du cœur Rust :"
# Ne pas mettre `unzip | grep -q` sous `pipefail` : grep -q ferme le tube au
# premier match et unzip peut alors sortir en SIGPIPE (141), ce qui ferait
# échouer la vérification à tort. On matérialise la liste d'abord.
shopt -s nullglob
current_apks=("$DIST"/pixelity-"${VERSION}"-*.apk)
if [[ ${#current_apks[@]} -eq 0 ]]; then
  echo "  ❌ aucun APK ${VERSION} à vérifier" >&2
  exit 1
fi
for apk in "${current_apks[@]}"; do
  listing="$(unzip -l "$apk" 2>/dev/null || true)"
  if ! grep -q 'libpixelity_ffi\.so' <<<"$listing"; then
    echo "  ❌ $(basename "$apk") ne contient PAS libpixelity_ffi.so" >&2
    exit 1
  fi
  if [[ -n "${PIXELITY_APK_EXPECT_CPU_ONLY:-}" ]]; then
    echo "  ✅ $(basename "$apk") contient libpixelity_ffi.so"
    continue
  fi
  # Vérifie que la feature `gpu` (wgpu) est bien embarquée : le diagnostic
  # Rust est la seule source fiable, on cherche un marqueur wgpu dans la
  # bibliothèque extraite de l'APK.
  lib_tmp="$(mktemp -d)"
  lib_entry="$(grep -oE 'lib/[^/]+/libpixelity_ffi\.so' <<<"$listing" | head -n 1)"
  if [[ -n "$lib_entry" ]] && unzip -p "$apk" "$lib_entry" > "$lib_tmp/libpixelity_ffi.so" 2>/dev/null; then
    gpu_markers="$(strings "$lib_tmp/libpixelity_ffi.so" | grep -E 'PIXELITY_FFI_GPU_WGPU|wgpu|pixelity-render-gpu' || true)"
    if [[ -n "$gpu_markers" ]]; then
      echo "  ✅ $(basename "$apk") contient libpixelity_ffi.so (feature gpu/wgpu détectée)"
    else
      echo "  ⚠️  $(basename "$apk") : feature gpu non détectée dans le .so (build CPU ?)" >&2
      echo "     utilisez 'PIXELITY_APK_EXPECT_CPU_ONLY=1' pour assumer un APK CPU-only." >&2
      rm -rf "$lib_tmp"
      exit 1
    fi
  fi
  rm -rf "$lib_tmp"
done
