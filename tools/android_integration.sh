#!/usr/bin/env bash
# Exécute le test d'intégration Flutter Android M9 sur un appareil/émulateur
# connecté :
#   cd ui && flutter test integration_test/m9_android_test.dart -d <sérial>
#
# En l'absence d'appareil, renvoie une erreur explicite (ou un SKIP code 0
# avec --allow-skip, utilisé par le job CI tolérant). Pour démarrer
# automatiquement un émulateur, utiliser tools/android_ci.sh.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

usage() {
  cat <<'EOF'
Usage : tools/android_integration.sh [options]

  --serial <id>       Sérial adb (défaut : premier appareil prêt)
  --test <chemin>     Test Flutter relatif à ui/ (défaut : integration_test/m9_android_test.dart)
  --out <dir>         Répertoire des journaux (défaut : dist/android-integration)
  --allow-skip        SKIP propre (code 0) si aucun appareil Android n'est connecté
  -h, --help          Cette aide
EOF
}

fail() {
  printf 'erreur : %s\n' "$1" >&2
  exit 1
}

find_adb() {
  if [[ -n "${ADB:-}" && -x "${ADB}" ]]; then
    printf '%s\n' "$ADB"
    return 0
  fi
  if command -v adb >/dev/null 2>&1; then
    command -v adb
    return 0
  fi
  local candidates=()
  [[ -n "${ANDROID_HOME:-}" ]] && candidates+=("$ANDROID_HOME/platform-tools/adb")
  [[ -n "${ANDROID_SDK_ROOT:-}" ]] && candidates+=("$ANDROID_SDK_ROOT/platform-tools/adb")
  candidates+=(
    "/opt/homebrew/share/android-commandlinetools/platform-tools/adb"
    "/usr/local/share/android-commandlinetools/platform-tools/adb"
    "$HOME/Library/Android/sdk/platform-tools/adb"
    "${ANDROID_SDK_ROOT:-/opt/android-sdk}/platform-tools/adb"
  )
  local candidate
  for candidate in "${candidates[@]}"; do
    if [[ -n "$candidate" && -x "$candidate" ]]; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done
  return 1
}

SERIAL="${ANDROID_SERIAL:-}"
TEST="integration_test/m9_android_test.dart"
OUT="$ROOT/dist/android-integration"
ALLOW_SKIP=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --serial) SERIAL="${2:?sérial manquant}"; shift 2 ;;
    --test) TEST="${2:?chemin de test manquant}"; shift 2 ;;
    --out) OUT="${2:?répertoire manquant}"; shift 2 ;;
    --allow-skip) ALLOW_SKIP=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) printf 'option inconnue : %s\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
done

ADB_BIN="$(find_adb || true)"
if [[ -z "$ADB_BIN" ]]; then
  if [[ "$ALLOW_SKIP" == "1" ]]; then
    mkdir -p "$OUT"
    printf 'SKIP : adb introuvable — test instrumenté Android non exécuté.\n' | tee "$OUT/skip.txt"
    exit 0
  fi
  fail "adb introuvable (PATH, ADB ou ANDROID_HOME)."
fi

if [[ -z "$SERIAL" ]]; then
  SERIAL="$("$ADB_BIN" devices | awk 'NR > 1 && $2 == "device" { print $1; exit }')"
fi

if [[ -z "$SERIAL" ]]; then
  if [[ "$ALLOW_SKIP" == "1" ]]; then
    mkdir -p "$OUT"
    printf 'SKIP : aucun appareil/émulateur Android connecté — test instrumenté non exécuté.\n' \
      | tee "$OUT/skip.txt"
    exit 0
  fi
  fail "aucun appareil Android connecté ; lancer un émulateur (ex. flutter emulators --launch pixelity-m2) ou utiliser --allow-skip."
fi

STATE="$("$ADB_BIN" -s "$SERIAL" get-state 2>/dev/null | tr -d '\r' || true)"
[[ "$STATE" == "device" ]] || fail "appareil $SERIAL non prêt (état : ${STATE:-inconnu})."

FLUTTER_BIN="${FLUTTER:-$(command -v flutter || true)}"
[[ -n "$FLUTTER_BIN" ]] || fail "flutter introuvable dans le PATH."

mkdir -p "$OUT"
log="$OUT/integration-test.log"
printf "Test d'intégration Android M9 — sérial %s — test %s\n" "$SERIAL" "$TEST"

set +e
(
  cd "$ROOT/ui"
  "$FLUTTER_BIN" test --device-id "$SERIAL" "$TEST"
) 2>&1 | tee "$log"
rc=${PIPESTATUS[0]}
set -e

MODEL="$("$ADB_BIN" -s "$SERIAL" shell getprop ro.product.model 2>/dev/null | tr -d '\r' | head -n1 || true)"
SDK="$("$ADB_BIN" -s "$SERIAL" shell getprop ro.build.version.sdk 2>/dev/null | tr -d '\r' | head -n1 || true)"
if [[ "$rc" == "0" ]]; then result="pass"; else result="fail"; fi
cat > "$OUT/summary.txt" <<EOF
Test d'intégration Android M9 : $result
Sérial : $SERIAL · appareil : ${MODEL:-inconnu} · API ${SDK:-?}
Test : $TEST
Journal : $log
EOF
cat "$OUT/summary.txt"
exit "$rc"
