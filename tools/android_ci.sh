#!/usr/bin/env bash
# Orchestration CI Android instrumentée M9 :
#   1. démarre un émulateur headless (AVD existant) si aucun appareil n'est
#      connecté — KVM vérifié sur Linux ;
#   2. exécute le test d'intégration Flutter (tools/android_integration.sh) ;
#   3. installe l'APK fourni (option --apk) ;
#   4. mesure cold start/gfxinfo/Perfetto/mémoire/taille APK
#      (tools/android_metrics.sh) ;
#   5. exécute un soak court (défaut 120 s, tools/android_soak.sh).
#
# Tolérance émulateur indisponible : avec --allow-skip, si adb/émulateur/AVD/KVM
# manque, le script écrit un rapport SKIP explicite et sort 0. Sans ce drapeau
# il sort en erreur. Le job CI android-instrumented utilise --allow-skip et
# continue-on-error ; un SKIP n'est jamais présenté comme un test réussi.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

usage() {
  cat <<'EOF'
Usage : tools/android_ci.sh [options]

  --avd <nom>          AVD à démarrer si aucun appareil (défaut : pixelity-ci)
  --serial <id>        Sérial adb à utiliser (défaut : appareil connecté ou nouvel émulateur)
  --package <pkg>      Package (défaut : fr.dynatech.pixelity)
  --apk <chemin>       APK à installer avant métriques/soak (optionnel)
  --out <dir>          Répertoire des rapports (défaut : dist/android-ci)
  --duration <durée>   Durée du soak : 120s par défaut (8h, 30m, 120s…)
  --allow-skip         SKIP code 0 si émulateur/appareil indisponible
  --integration-test <chemin>  Test Flutter (défaut : integration_test/m9_android_test.dart)
  -h, --help           Cette aide
EOF
}

fail() {
  printf 'erreur : %s\n' "$1" >&2
  exit 1
}

find_adb() {
  if [[ -n "${ADB:-}" && -x "${ADB}" ]]; then printf '%s\n' "$ADB"; return 0; fi
  if command -v adb >/dev/null 2>&1; then command -v adb; return 0; fi
  local candidates=()
  [[ -n "${ANDROID_HOME:-}" ]] && candidates+=("$ANDROID_HOME/platform-tools/adb")
  [[ -n "${ANDROID_SDK_ROOT:-}" ]] && candidates+=("$ANDROID_SDK_ROOT/platform-tools/adb")
  candidates+=(
    "/opt/homebrew/share/android-commandlinetools/platform-tools/adb"
    "/usr/local/share/android-commandlinetools/platform-tools/adb"
    "$HOME/Library/Android/sdk/platform-tools/adb"
    "${ANDROID_SDK_ROOT:-/opt/android-sdk}/platform-tools/adb"
  )
  local c
  for c in "${candidates[@]}"; do
    if [[ -n "$c" && -x "$c" ]]; then printf '%s\n' "$c"; return 0; fi
  done
  return 1
}

find_emulator() {
  if [[ -n "${EMULATOR:-}" && -x "${EMULATOR}" ]]; then printf '%s\n' "$EMULATOR"; return 0; fi
  if command -v emulator >/dev/null 2>&1; then command -v emulator; return 0; fi
  local candidates=()
  [[ -n "${ANDROID_HOME:-}" ]] && candidates+=("$ANDROID_HOME/emulator/emulator")
  [[ -n "${ANDROID_SDK_ROOT:-}" ]] && candidates+=("$ANDROID_SDK_ROOT/emulator/emulator")
  candidates+=(
    "/opt/homebrew/share/android-commandlinetools/emulator/emulator"
    "/usr/local/share/android-commandlinetools/emulator/emulator"
    "$HOME/Library/Android/sdk/emulator/emulator"
    "${ANDROID_SDK_ROOT:-/opt/android-sdk}/emulator/emulator"
  )
  local c
  for c in "${candidates[@]}"; do
    if [[ -n "$c" && -x "$c" ]]; then printf '%s\n' "$c"; return 0; fi
  done
  return 1
}

AVD="pixelity-ci"
SERIAL="${ANDROID_SERIAL:-}"
PACKAGE="fr.dynatech.pixelity"
APK=""
OUT="$ROOT/dist/android-ci"
SOAK_DURATION="120s"
ALLOW_SKIP=0
TEST="integration_test/m9_android_test.dart"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --avd) AVD="${2:?nom AVD manquant}"; shift 2 ;;
    --serial) SERIAL="${2:?sérial manquant}"; shift 2 ;;
    --package) PACKAGE="${2:?package manquant}"; shift 2 ;;
    --apk) APK="${2:?chemin APK manquant}"; shift 2 ;;
    --out) OUT="${2:?répertoire manquant}"; shift 2 ;;
    --duration) SOAK_DURATION="${2:?durée manquante}"; shift 2 ;;
    --allow-skip) ALLOW_SKIP=1; shift ;;
    --integration-test) TEST="${2:?chemin de test manquant}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) printf 'option inconnue : %s\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
done

mkdir -p "$OUT"

skip_or_fail() {
  local reason="$1"
  if [[ "$ALLOW_SKIP" == "1" ]]; then
    {
      printf 'SKIP : %s\n' "$reason"
      printf 'Les tests instrumentés Android n'\''ont pas été exécutés sur cet hôte.\n'
      printf 'Installer un SDK Android avec émulateur + image système (et KVM sur Linux), ou connecter un appareil.\n'
    } | tee "$OUT/skip.txt"
    cat > "$OUT/summary.txt" <<EOF
Résultat : SKIP (émulateur/appareil indisponible)
Raison : $reason
Date : $(date -u '+%Y-%m-%dT%H:%M:%SZ')
EOF
    exit 0
  fi
  fail "$reason"
}

ADB_BIN="$(find_adb || true)"
[[ -n "$ADB_BIN" ]] || skip_or_fail "adb introuvable (PATH, ADB ou ANDROID_HOME)."

EXISTING_SERIAL="$SERIAL"
if [[ -z "$EXISTING_SERIAL" ]]; then
  EXISTING_SERIAL="$("$ADB_BIN" devices | awk 'NR > 1 && $2 == "device" { print $1; exit }')"
fi

EMU_PID=""
EMULATOR_LOG="$OUT/emulator.log"
EMULATOR_BIN=""
if [[ -z "$EXISTING_SERIAL" ]]; then
  EMULATOR_BIN="$(find_emulator || true)"
  [[ -n "$EMULATOR_BIN" ]] || skip_or_fail "émulateur Android introuvable (binaire emulator absent)."
  if [[ "$(uname -s)" == "Linux" ]]; then
    if [[ ! -e /dev/kvm || ! -r /dev/kvm || ! -w /dev/kvm ]]; then
      skip_or_fail "KVM indisponible (/dev/kvm absent ou non accessible) : émulateur x86 non lançable."
    fi
  fi
  if ! "$EMULATOR_BIN" -list-avds 2>/dev/null | grep -Fxq "$AVD"; then
    skip_or_fail "AVD '$AVD' introuvable (créer avec avdmanager create avd)."
  fi

  printf 'Démarrage de l'\''émulateur %s (headless)…\n' "$AVD"
  "$EMULATOR_BIN" -avd "$AVD" \
    -no-window -no-audio -no-boot-anim -no-snapshot \
    -gpu swiftshader_indirect -camera-back none -camera-front none \
    > "$EMULATOR_LOG" 2>&1 &
  EMU_PID=$!

  cleanup_emulator() {
    if [[ -n "${EMU_PID:-}" ]]; then
      if [[ -n "${SERIAL:-}" ]]; then
        "$ADB_BIN" -s "$SERIAL" emu kill >/dev/null 2>&1 || true
      fi
      sleep 1
      kill "$EMU_PID" >/dev/null 2>&1 || true
      wait "$EMU_PID" 2>/dev/null || true
    fi
  }
  trap cleanup_emulator EXIT INT TERM

  # Attente de l'appareil puis du boot complet.
  BOOT_TIMEOUT=420
  START_BOOT="$(date +%s)"
  SERIAL=""
  while true; do
    if ! kill -0 "$EMU_PID" >/dev/null 2>&1; then
      printf 'Journal émulateur :\n' >&2
      tail -n 40 "$EMULATOR_LOG" >&2 || true
      skip_or_fail "l'émulateur $AVD s'est arrêté pendant le démarrage."
    fi
    if [[ -z "$SERIAL" ]]; then
      SERIAL="$("$ADB_BIN" devices | awk 'NR > 1 && $2 == "device" && $1 ~ /^emulator-/ { print $1; exit }')"
    fi
    if [[ -n "$SERIAL" ]]; then
      booted="$("$ADB_BIN" -s "$SERIAL" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r' || true)"
      pm_ok="$("$ADB_BIN" -s "$SERIAL" shell pm path android 2>/dev/null | tr -d '\r' || true)"
      if [[ "$booted" == "1" && -n "$pm_ok" ]]; then
        break
      fi
    fi
    if (( $(date +%s) - START_BOOT >= BOOT_TIMEOUT )); then
      tail -n 40 "$EMULATOR_LOG" >&2 || true
      skip_or_fail "délai de démarrage émulateur dépassé (${BOOT_TIMEOUT}s)."
    fi
    sleep 2
  done
  "$ADB_BIN" -s "$SERIAL" shell input keyevent KEYCODE_WAKEUP >/dev/null 2>&1 || true
  "$ADB_BIN" -s "$SERIAL" shell wm dismiss-keyguard >/dev/null 2>&1 || true
  printf 'Émulateur prêt : %s\n' "$SERIAL"
else
  SERIAL="$EXISTING_SERIAL"
  STATE="$("$ADB_BIN" -s "$SERIAL" get-state 2>/dev/null | tr -d '\r' || true)"
  [[ "$STATE" == "device" ]] || skip_or_fail "appareil $SERIAL non prêt (état : ${STATE:-inconnu})."
fi

MODEL="$("$ADB_BIN" -s "$SERIAL" shell getprop ro.product.model 2>/dev/null | tr -d '\r' | head -n1 || true)"
SDK="$("$ADB_BIN" -s "$SERIAL" shell getprop ro.build.version.sdk 2>/dev/null | tr -d '\r' | head -n1 || true)"

if [[ -n "$APK" && ! -f "$APK" ]]; then
  fail "APK introuvable : $APK"
fi

OVERALL=0
STEPS_OK=""

# --- 1. Test d'intégration Flutter -------------------------------------------
if "$ROOT/tools/android_integration.sh" --serial "$SERIAL" --test "$TEST" --out "$OUT/integration"; then
  STEPS_OK="${STEPS_OK}integration=pass\n"
else
  STEPS_OK="${STEPS_OK}integration=fail\n"
  OVERALL=1
fi

# --- 2. Installation de l'APK fourni -----------------------------------------
if [[ -n "$APK" ]]; then
  if "$ADB_BIN" -s "$SERIAL" install -r "$APK" > "$OUT/install.log" 2>&1; then
    STEPS_OK="${STEPS_OK}install=pass\n"
  else
    STEPS_OK="${STEPS_OK}install=fail\n"
    OVERALL=1
  fi
else
  STEPS_OK="${STEPS_OK}install=skipped_no_apk\n"
fi

# --- 3. Métriques -------------------------------------------------------------
METRICS_ARGS=(--serial "$SERIAL" --package "$PACKAGE" --out "$OUT/metrics" --runs 3 --perfetto-seconds 5)
if [[ -n "$APK" ]]; then
  METRICS_ARGS+=(--apk "$APK")
fi
if "$ROOT/tools/android_metrics.sh" "${METRICS_ARGS[@]}"; then
  STEPS_OK="${STEPS_OK}metrics=pass\n"
else
  STEPS_OK="${STEPS_OK}metrics=fail\n"
  OVERALL=1
fi

# --- 4. Soak court ------------------------------------------------------------
if "$ROOT/tools/android_soak.sh" --serial "$SERIAL" --package "$PACKAGE" \
  --duration "$SOAK_DURATION" --out "$OUT/soak"; then
  STEPS_OK="${STEPS_OK}soak=pass\n"
else
  STEPS_OK="${STEPS_OK}soak=fail\n"
  OVERALL=1
fi

if [[ "$OVERALL" == "0" ]]; then result="pass"; else result="fail"; fi
{
  printf "Résultat CI Android instrumentée : %s\n" "$result"
  printf 'Date : %s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ')"
  printf 'Appareil : %s · API %s · sérial %s\n' "${MODEL:-inconnu}" "${SDK:-?}" "$SERIAL"
  printf 'Package : %s · APK : %s · soak : %s\n' "$PACKAGE" "${APK:-installé par le test}" "$SOAK_DURATION"
  printf 'Étapes :\n%b' "$STEPS_OK"
} | tee "$OUT/summary.txt"

if [[ "$OVERALL" != "0" ]]; then
  exit 1
fi
