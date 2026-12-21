#!/usr/bin/env bash
# Soak test Android M9 : monkey + logcat, critère 0 crash / 0 ANR.
#
# Durée par défaut : 8 h (critère M9 « 0 crash sur 8 h »). Mode court pour CI :
#   ./tools/android_soak.sh --short          # 120 s
#   ./tools/android_soak.sh --duration 30m   # 30 min
#
# Chaque tranche exécute `monkey` sur le package, puis alterne la rotation
# portrait/paysage (désactivable par --no-rotation). Les tampons `crash` et
# `events` de logcat sont vidés avant le démarrage puis relus à la fin. Un
# résultat `fail` (crash, ANR, monkey interrompu) renvoie le code 1.
#
# Exemples :
#   ./tools/android_soak.sh --out dist/android-soak
#   ./tools/android_soak.sh --short --serial emulator-5554 --out dist/android-soak-ci
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

usage() {
  cat <<'EOF'
Usage : tools/android_soak.sh [options]

  --serial <id>             Sérial adb (défaut : premier appareil prêt)
  --package <pkg>           Package testé (défaut : fr.dynatech.pixelity)
  --duration <durée>        8h, 30m, 120s ou entier en secondes (défaut : 8h)
  --hours <n> / --minutes <n> / --seconds <n>
  --short                   Raccourci CI : durée 120 s (sauf --duration explicite)
  --throttle <ms>           Délai entre événements monkey (défaut : 300)
  --seed <n>                Graine monkey initiale (défaut : 42)
  --chunk-seconds <n>       Taille d'une tranche monkey (défaut : 60)
  --no-rotation             Désactive l'alternance portrait/paysage
  --out <dir>               Répertoire de sortie (défaut : dist/android-soak)
  -h, --help                Cette aide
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

parse_duration() {
  local raw="$1"
  if [[ "$raw" =~ ^([0-9]+)h$ ]]; then
    printf '%s\n' $((BASH_REMATCH[1] * 3600))
  elif [[ "$raw" =~ ^([0-9]+)m$ ]]; then
    printf '%s\n' $((BASH_REMATCH[1] * 60))
  elif [[ "$raw" =~ ^([0-9]+)s$ ]]; then
    printf '%s\n' "${BASH_REMATCH[1]}"
  elif [[ "$raw" =~ ^[0-9]+$ ]]; then
    printf '%s\n' "$raw"
  else
    return 1
  fi
}

json_escape() {
  printf '%s' "$1" | tr -d '\r\n' | sed 's/\\/\\\\/g; s/"/\\"/g'
}

SERIAL="${ANDROID_SERIAL:-}"
PACKAGE="fr.dynatech.pixelity"
DURATION_RAW=""
SHORT=0
THROTTLE=300
SEED=42
CHUNK_SECONDS=60
ROTATE=1
OUT="$ROOT/dist/android-soak"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --serial) SERIAL="${2:?sérial manquant}"; shift 2 ;;
    --package) PACKAGE="${2:?package manquant}"; shift 2 ;;
    --duration) DURATION_RAW="${2:?durée manquante}"; shift 2 ;;
    --hours) DURATION_RAW="${2:?heures manquantes}h"; shift 2 ;;
    --minutes) DURATION_RAW="${2:?minutes manquantes}m"; shift 2 ;;
    --seconds) DURATION_RAW="${2:?secondes manquantes}s"; shift 2 ;;
    --short) SHORT=1; shift ;;
    --throttle) THROTTLE="${2:?throttle manquant}"; shift 2 ;;
    --seed) SEED="${2:?graine manquante}"; shift 2 ;;
    --chunk-seconds) CHUNK_SECONDS="${2:?durée de tranche manquante}"; shift 2 ;;
    --no-rotation) ROTATE=0; shift ;;
    --out) OUT="${2:?répertoire manquant}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) printf 'option inconnue : %s\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
done

if [[ -z "$DURATION_RAW" ]]; then
  if [[ "$SHORT" == "1" ]]; then DURATION_RAW="120s"; else DURATION_RAW="8h"; fi
fi
DURATION_SECONDS="$(parse_duration "$DURATION_RAW" || true)"
[[ -n "$DURATION_SECONDS" && "$DURATION_SECONDS" =~ ^[1-9][0-9]*$ ]] \
  || fail "durée invalide : $DURATION_RAW (exemples : 8h, 30m, 120s)."
[[ "$THROTTLE" =~ ^[1-9][0-9]*$ ]] || fail "--throttle doit être un entier > 0."
[[ "$SEED" =~ ^[0-9]+$ ]] || fail "--seed doit être un entier >= 0."
[[ "$CHUNK_SECONDS" =~ ^[1-9][0-9]*$ ]] || fail "--chunk-seconds doit être un entier > 0."

ADB_BIN="$(find_adb || true)"
[[ -n "$ADB_BIN" ]] || fail "adb introuvable (PATH, ADB ou ANDROID_HOME)."

if [[ -z "$SERIAL" ]]; then
  SERIAL="$("$ADB_BIN" devices | awk 'NR > 1 && $2 == "device" { print $1; exit }')"
fi
[[ -n "$SERIAL" ]] || fail "aucun appareil Android connecté (adb devices)."

a() {
  "$ADB_BIN" -s "$SERIAL" "$@"
}

STATE="$(a get-state 2>/dev/null | tr -d '\r' || true)"
[[ "$STATE" == "device" ]] || fail "appareil $SERIAL non prêt (état : ${STATE:-inconnu})."
if ! a shell pm path "$PACKAGE" >/dev/null 2>&1; then
  fail "package $PACKAGE absent sur $SERIAL (installer un APK avec adb install -r)."
fi

mkdir -p "$OUT"
: > "$OUT/soak.log"
: > "$OUT/monkey.log"

log() {
  printf '[%s] %s\n' "$(date -u '+%H:%M:%SZ')" "$*" | tee -a "$OUT/soak.log"
}

MODEL="$(a shell getprop ro.product.model 2>/dev/null | tr -d '\r' | head -n1 || true)"
DEVICE="$(a shell getprop ro.product.device 2>/dev/null | tr -d '\r' | head -n1 || true)"
ANDROID_RELEASE="$(a shell getprop ro.build.version.release 2>/dev/null | tr -d '\r' | head -n1 || true)"
ANDROID_SDK="$(a shell getprop ro.build.version.sdk 2>/dev/null | tr -d '\r' | head -n1 || true)"

ORIG_AUTO=""
ORIG_ROT=""
if [[ "$ROTATE" == "1" ]]; then
  ORIG_AUTO="$(a shell settings get system accelerometer_rotation 2>/dev/null | tr -d '\r' | head -n1 || true)"
  ORIG_ROT="$(a shell settings get system user_rotation 2>/dev/null | tr -d '\r' | head -n1 || true)"
fi
cleanup() {
  if [[ "$ROTATE" == "1" ]]; then
    if [[ -n "$ORIG_AUTO" && "$ORIG_AUTO" != "null" ]]; then
      a shell settings put system accelerometer_rotation "$ORIG_AUTO" >/dev/null 2>&1 || true
    fi
    if [[ -n "$ORIG_ROT" && "$ORIG_ROT" != "null" ]]; then
      a shell settings put system user_rotation "$ORIG_ROT" >/dev/null 2>&1 || true
    fi
  fi
}
trap cleanup EXIT INT TERM

a shell input keyevent KEYCODE_WAKEUP >/dev/null 2>&1 || true
a shell wm dismiss-keyguard >/dev/null 2>&1 || true
# Tampons vides avant la campagne.
a logcat -c >/dev/null 2>&1 || true
a logcat -b crash -c >/dev/null 2>&1 || true
a logcat -b events -c >/dev/null 2>&1 || true

a shell am force-stop "$PACKAGE" >/dev/null 2>&1 || true
a shell monkey -p "$PACKAGE" -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1 || true
sleep 2

START_EPOCH="$(date +%s)"
DEADLINE=$((START_EPOCH + DURATION_SECONDS))
log "début soak : package=$PACKAGE · durée=${DURATION_SECONDS}s · throttle=${THROTTLE}ms · seed=$SEED · rotation=$ROTATE"
log "appareil : ${MODEL:-inconnu} (${DEVICE:-inconnu}) · Android ${ANDROID_RELEASE:-?} / API ${ANDROID_SDK:-?} · sérial=$SERIAL"

CHUNKS=0
EVENTS_TOTAL=0
MONKEY_NONZERO=0
while true; do
  NOW="$(date +%s)"
  REMAINING=$((DEADLINE - NOW))
  (( REMAINING <= 0 )) && break
  CHUNK=$CHUNK_SECONDS
  (( CHUNK > REMAINING )) && CHUNK=$REMAINING
  EVENTS=$(((CHUNK * 1000 + THROTTLE - 1) / THROTTLE))
  (( EVENTS < 1 )) && EVENTS=1
  CHUNKS=$((CHUNKS + 1))
  CHUNK_SEED=$((SEED + CHUNKS - 1))
  log "tranche $CHUNKS : ${CHUNK}s · $EVENTS événements · seed=$CHUNK_SEED"

  set +e
  a shell monkey -p "$PACKAGE" -c android.intent.category.LAUNCHER \
    --throttle "$THROTTLE" --seed "$CHUNK_SEED" \
    --ignore-crashes --ignore-timeouts --ignore-security-exceptions \
    --monitor-native-crashes --pct-syskeys 0 -v "$EVENTS" \
    >> "$OUT/monkey.log" 2>&1
  rc=$?
  set -e
  EVENTS_TOTAL=$((EVENTS_TOTAL + EVENTS))
  if (( rc != 0 )); then
    MONKEY_NONZERO=$((MONKEY_NONZERO + 1))
    log "monkey terminé avec code $rc (voir monkey.log)"
    sleep 2
  fi

  if [[ "$ROTATE" == "1" ]]; then
    if (( CHUNKS % 2 == 1 )); then TARGET_ROT=1; else TARGET_ROT=0; fi
    a shell settings put system accelerometer_rotation 0 >/dev/null 2>&1 || true
    a shell settings put system user_rotation "$TARGET_ROT" >/dev/null 2>&1 || true
  fi
done

END_EPOCH="$(date +%s)"
ELAPSED=$((END_EPOCH - START_EPOCH))

# Dump des journaux avant toute analyse (buffer crash + events + logcat courant).
a logcat -d -b crash -v threadtime 2>/dev/null | tr -d '\r' > "$OUT/logcat-crash.txt" || true
a logcat -d -b events -v threadtime 2>/dev/null | tr -d '\r' > "$OUT/logcat-events.txt" || true
a logcat -d -v threadtime 2>/dev/null | tr -d '\r' > "$OUT/logcat.txt" || true
APP_PID_END="$(a shell pidof "$PACKAGE" 2>/dev/null | tr -d '\r' | head -n1 || true)"

count_events() {
  local tag="$1"
  if [[ ! -s "$OUT/logcat-events.txt" ]]; then
    printf '0\n'
    return 0
  fi
  {
    { grep -F "$tag" "$OUT/logcat-events.txt" 2>/dev/null || true; } \
      | { grep -F "$PACKAGE" 2>/dev/null || true; } \
      | wc -l | tr -d ' '
  }
}

count_literal() {
  local needle="$1" file="$2"
  if [[ ! -s "$file" ]]; then
    printf '0\n'
    return 0
  fi
  {
    { grep -F "$needle" "$file" 2>/dev/null || true; } \
      | wc -l | tr -d ' '
  }
}

CRASH_EVENTS="$(count_events am_crash)"
ANR_EVENTS="$(count_events am_anr)"
CRASH_PROCESSES="$(count_literal "Process: $PACKAGE" "$OUT/logcat-crash.txt")"
NATIVE_CRASH_HEADERS="$(count_literal ">>> $PACKAGE <<<" "$OUT/logcat-crash.txt")"
MONKEY_ABORTS="$(count_literal "Monkey aborted" "$OUT/monkey.log")"
MONKEY_NETWORK="$(count_literal "No activities found" "$OUT/monkey.log")"

CRASHES=$CRASH_EVENTS
if (( CRASH_PROCESSES > CRASHES )); then CRASHES=$CRASH_PROCESSES; fi
if (( NATIVE_CRASH_HEADERS > CRASHES )); then CRASHES=$NATIVE_CRASH_HEADERS; fi

RESULT="pass"
if (( CRASHES > 0 || ANR_EVENTS > 0 || MONKEY_NONZERO > 0 || MONKEY_ABORTS > 0 || MONKEY_NETWORK > 0 )); then
  RESULT="fail"
fi

log "fin soak : écoulé=${ELAPSED}s · tranches=$CHUNKS · événements=$EVENTS_TOTAL"
log "crashs=$CRASHES (events=$CRASH_EVENTS, logcat=$CRASH_PROCESSES, natif=$NATIVE_CRASH_HEADERS) · ANR=$ANR_EVENTS · monkey_rc_nonzero=$MONKEY_NONZERO · aborts=$MONKEY_ABORTS"
log "résultat : $RESULT"

cat > "$OUT/soak-summary.json" <<EOF
{
  "generated_at": "$(date -u '+%Y-%m-%dT%H:%M:%SZ')",
  "package": "$(json_escape "$PACKAGE")",
  "device": {
    "serial": "$(json_escape "$SERIAL")",
    "model": "$(json_escape "${MODEL:-}")",
    "device": "$(json_escape "${DEVICE:-}")",
    "android_release": "$(json_escape "${ANDROID_RELEASE:-}")",
    "sdk": ${ANDROID_SDK:-null}
  },
  "requested_duration": "$(json_escape "$DURATION_RAW")",
  "requested_duration_s": $DURATION_SECONDS,
  "elapsed_s": $ELAPSED,
  "short_mode": $([[ "$SHORT" == "1" ]] && echo true || echo false),
  "chunks": $CHUNKS,
  "events_requested": $EVENTS_TOTAL,
  "throttle_ms": $THROTTLE,
  "base_seed": $SEED,
  "rotation_enabled": $([[ "$ROTATE" == "1" ]] && echo true || echo false),
  "app_pid_at_end": "$(json_escape "${APP_PID_END:-}")",
  "crashes": {
    "total": $CRASHES,
    "am_crash_events": $CRASH_EVENTS,
    "crash_log_process": $CRASH_PROCESSES,
    "native_crash_headers": $NATIVE_CRASH_HEADERS
  },
  "anrs": $ANR_EVENTS,
  "monkey": {
    "nonzero_exits": $MONKEY_NONZERO,
    "aborted": $MONKEY_ABORTS,
    "no_activities_found": $MONKEY_NETWORK
  },
  "result": "$RESULT",
  "criterion": "0 crash / 0 ANR"
}
EOF

cat > "$OUT/summary.txt" <<EOF
Android soak M9 — $(date -u '+%Y-%m-%dT%H:%M:%SZ')
Appareil : ${MODEL:-inconnu} (${DEVICE:-inconnu}) · Android ${ANDROID_RELEASE:-?} / API ${ANDROID_SDK:-?} · sérial $SERIAL
Package : $PACKAGE
Durée demandée : ${DURATION_RAW} (${DURATION_SECONDS}s) · écoulée : ${ELAPSED}s · mode court : $SHORT
Tranches : $CHUNKS · événements monkey : $EVENTS_TOTAL · throttle ${THROTTLE}ms · rotation : $ROTATE
Crashs : $CRASHES (am_crash=$CRASH_EVENTS, logcat Process=$CRASH_PROCESSES, en-têtes natifs=$NATIVE_CRASH_HEADERS)
ANR : $ANR_EVENTS
Monkey : rc_nonzero=$MONKEY_NONZERO · aborts=$MONKEY_ABORTS · no_activities=$MONKEY_NETWORK
Résultat : $RESULT (critère 0 crash / 0 ANR)
EOF

cat "$OUT/summary.txt"
printf '\nRapport : %s\n' "$OUT/soak-summary.json"

if [[ "$RESULT" != "pass" ]]; then
  exit 1
fi
