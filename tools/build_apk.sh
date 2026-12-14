#!/usr/bin/env bash
# Construit un APK signé (ou un bundle) pour ImagIN.
#
#   ./tools/build_apk.sh                  # APK universel release
#   ./tools/build_apk.sh --split-per-abi  # un APK par ABI
#   ./tools/build_apk.sh --appbundle      # .aab Play Store
#
# Prérequis : JDK 17, Android SDK command-line tools, keystore configuré
# (voir docs/ANDROID.md). Sans ui/android/key.properties, le build signe en debug.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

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

cd "$ROOT/ui"

if [[ ! -f android/key.properties ]]; then
  echo "⚠️  android/key.properties absent : signature debug." >&2
fi

case "${1:-}" in
  --appbundle)
    flutter build appbundle --release
    ;;
  *)
    flutter build apk --release "$@"
    ;;
esac

echo
echo "Artefacts :"
find build/app/outputs -name "*.apk" -o -name "*.aab" | while read -r f; do
  printf '  %-70s %s\n' "$f" "$(du -h "$f" | cut -f1)"
done
