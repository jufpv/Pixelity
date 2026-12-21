#!/usr/bin/env bash
# Mesures Android M9 sur un appareil ou un émulateur connecté :
#   - cold start (`am start -W`, plusieurs lancements à froid) ;
#   - stats de frames (`dumpsys gfxinfo`) et trace Perfetto optionnelle ;
#   - mémoire du processus (`dumpsys meminfo`, TOTAL PSS/RSS) ;
#   - taille de l'APK fourni ou détecté dans ui/build.
#
# Sortie : <out>/metrics.json, summary.txt, fichiers bruts (cold_start_run_*.txt,
# gfxinfo.txt, gfxinfo_framestats.txt, meminfo.txt, perfetto.trace).
#
# Exemples :
#   ./tools/android_metrics.sh --apk dist/pixelity-0.8.63+114-arm64-v8a-release.apk
#   ./tools/android_metrics.sh --serial emulator-5554 --runs 5 --out dist/android-metrics
#   ./tools/android_metrics.sh --gate --apk ...   # échoue si un budget de performance mesuré est dépassé
#
# Prérequis : adb dans le PATH ou ANDROID_HOME/ANDROID_SDK_ROOT/ADB défini,
# application installée (`adb install -r <apk>`). Les valeurs `--gate` sont
# indicatives sur émulateur ; la référence reste une tablette Android API 31+.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

usage() {
  cat <<'EOF'
Usage : tools/android_metrics.sh [options]

  --serial <id>             Sérial adb (défaut : premier appareil prêt)
  --package <pkg>           Package mesuré (défaut : fr.dynatech.pixelity)
  --activity <nom>          Activité (défaut : .MainActivity)
  --apk <chemin>            APK à mesurer (sinon détection ui/build/app/outputs/flutter-apk)
  --runs <n>                Lancements à froid (défaut : 5)
  --perfetto-seconds <n>    Durée de la trace Perfetto en s ; 0 désactive (défaut : 5)
  --out <dir>               Répertoire de sortie (défaut : dist/android-metrics)
  --gate                    Code retour 1 si un budget de performance mesuré est dépassé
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

json_escape() {
  printf '%s' "$1" | tr -d '\r\n' | sed 's/\\/\\\\/g; s/"/\\"/g'
}

series_stats() {
  if [[ $# -eq 0 ]]; then
    printf 'null null null\n'
    return 0
  fi
  printf '%s\n' "$@" | sort -n | awk '
    { a[NR] = $1 }
    END {
      min = a[1]; max = a[NR];
      if (NR % 2 == 1) med = a[(NR + 1) / 2];
      else med = (a[NR / 2] + a[NR / 2 + 1]) / 2;
      printf "%.2f %.2f %.2f\n", med, min, max;
    }'
}

num_from_gfx() {
  local pattern="$1" file="$2"
  grep -m1 -E "$pattern" "$file" 2>/dev/null \
    | awk -F: '{gsub(/[^0-9.]/, "", $2); print $2; exit}' || true
}

SERIAL="${ANDROID_SERIAL:-}"
PACKAGE="fr.dynatech.pixelity"
ACTIVITY=".MainActivity"
APK=""
OUT="$ROOT/dist/android-metrics"
RUNS=5
PERFETTO_SECONDS=5
GATE=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --serial) SERIAL="${2:?sérial manquant}"; shift 2 ;;
    --package) PACKAGE="${2:?package manquant}"; shift 2 ;;
    --activity) ACTIVITY="${2:?activité manquante}"; shift 2 ;;
    --apk) APK="${2:?chemin APK manquant}"; shift 2 ;;
    --out) OUT="${2:?répertoire manquant}"; shift 2 ;;
    --runs) RUNS="${2:?nombre de passes manquant}"; shift 2 ;;
    --perfetto-seconds) PERFETTO_SECONDS="${2:?durée manquante}"; shift 2 ;;
    --gate) GATE=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) printf 'option inconnue : %s\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
done

[[ "$RUNS" =~ ^[1-9][0-9]*$ ]] || fail "--runs doit être un entier positif."
[[ "$PERFETTO_SECONDS" =~ ^[0-9]+$ ]] || fail "--perfetto-seconds doit être un entier >= 0."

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

mkdir -p "$OUT"

if ! a shell pm path "$PACKAGE" >/dev/null 2>&1; then
  fail "package $PACKAGE absent sur $SERIAL (installer un APK avec adb install -r)."
fi

component="$ACTIVITY"
if [[ "$component" == .* ]]; then
  component="${PACKAGE}${component}"
fi

MODEL="$(a shell getprop ro.product.model 2>/dev/null | tr -d '\r' | head -n1 || true)"
DEVICE="$(a shell getprop ro.product.device 2>/dev/null | tr -d '\r' | head -n1 || true)"
ANDROID_RELEASE="$(a shell getprop ro.build.version.release 2>/dev/null | tr -d '\r' | head -n1 || true)"
ANDROID_SDK="$(a shell getprop ro.build.version.sdk 2>/dev/null | tr -d '\r' | head -n1 || true)"
ABI="$(a shell getprop ro.product.cpu.abi 2>/dev/null | tr -d '\r' | head -n1 || true)"
WM_SIZE="$(a shell wm size 2>/dev/null | tr -d '\r' | tr '\n' ' ' | sed 's/[[:space:]]*$//' || true)"
WM_DENSITY="$(a shell wm density 2>/dev/null | tr -d '\r' | tr '\n' ' ' | sed 's/[[:space:]]*$//' || true)"

# --- Taille APK ---------------------------------------------------------------
if [[ -z "$APK" ]]; then
  for candidate in \
    "$ROOT/ui/build/app/outputs/flutter-apk/app-release.apk" \
    "$ROOT/ui/build/app/outputs/flutter-apk/app-debug.apk"; do
    if [[ -f "$candidate" ]]; then
      APK="$candidate"
      break
    fi
  done
fi
APK_BYTES="null"
APK_MIB="null"
APK_OK="null"
if [[ -n "$APK" ]]; then
  [[ -f "$APK" ]] || fail "APK introuvable : $APK"
  APK_BYTES="$(wc -c < "$APK" | tr -d ' ')"
  APK_MIB="$(awk -v b="$APK_BYTES" 'BEGIN { printf "%.2f", b / 1048576 }')"
  if (( APK_BYTES <= 45 * 1024 * 1024 )); then APK_OK="true"; else APK_OK="false"; fi
fi

# --- Cold start (am start -W) --------------------------------------------------
CS_SAMPLES=()
for ((i = 1; i <= RUNS; i++)); do
  a shell am force-stop "$PACKAGE" >/dev/null 2>&1 || true
  sleep 1
  start_out="$(a shell am start -W -n "$component" 2>&1 | tr -d '\r' || true)"
  printf '%s\n' "$start_out" > "$OUT/cold_start_run_${i}.txt"
  total="$(printf '%s\n' "$start_out" | awk -F: '/^TotalTime:/ { gsub(/[^0-9]/, "", $2); print $2; exit }')"
  if [[ -z "$total" ]]; then
    cat "$OUT/cold_start_run_${i}.txt" >&2
    fail "cold start impossible au lancement $i (TotalTime absent)."
  fi
  CS_SAMPLES+=("$total")
done
read -r CS_MEDIAN CS_MIN CS_MAX < <(series_stats "${CS_SAMPLES[@]}")
CS_CSV="$(IFS=,; printf '%s' "${CS_SAMPLES[*]}")"
CS_OK="null"
if awk -v med="$CS_MEDIAN" 'BEGIN { exit !(med <= 1200) }'; then CS_OK="true"; else CS_OK="false"; fi

# --- Frame stats (dumpsys gfxinfo) --------------------------------------------
a shell dumpsys gfxinfo "$PACKAGE" reset >/dev/null 2>&1 || true
a shell am force-stop "$PACKAGE" >/dev/null 2>&1 || true
sleep 1
a shell am start -n "$component" >/dev/null 2>&1 || true
sleep 2
# Interaction légère pour produire quelques frames (ignorée si les coordonnées
# ne correspondent pas à celles de l'appareil).
a shell input swipe 400 900 400 600 300 >/dev/null 2>&1 || true
sleep 1
a shell dumpsys gfxinfo "$PACKAGE" 2>/dev/null | tr -d '\r' > "$OUT/gfxinfo.txt" || true
a shell dumpsys gfxinfo "$PACKAGE" framestats 2>/dev/null | tr -d '\r' > "$OUT/gfxinfo_framestats.txt" || true

GFX_TOTAL_FRAMES="$(num_from_gfx 'Total frames rendered:' "$OUT/gfxinfo.txt")"
JANKY_LINE="$(grep -m1 'Janky frames:' "$OUT/gfxinfo.txt" 2>/dev/null || true)"
JANKY_COUNT="$(sed -nE 's/.*Janky frames:[[:space:]]*([0-9]+).*/\1/p' <<<"$JANKY_LINE" || true)"
JANKY_PCT="$(sed -nE 's/.*\(([0-9.]+)%.*/\1/p' <<<"$JANKY_LINE" || true)"
GFX_P50_MS="$(num_from_gfx '50th percentile:' "$OUT/gfxinfo.txt")"
GFX_P90_MS="$(num_from_gfx '90th percentile:' "$OUT/gfxinfo.txt")"
GFX_P95_MS="$(num_from_gfx '95th percentile:' "$OUT/gfxinfo.txt")"
GFX_P99_MS="$(num_from_gfx '99th percentile:' "$OUT/gfxinfo.txt")"
GFX_MISSED_VSYNC="$(num_from_gfx 'Number Missed Vsync:' "$OUT/gfxinfo.txt")"
GFX_SLOW_UI="$(num_from_gfx 'Number Slow UI thread:' "$OUT/gfxinfo.txt")"
GFX_SLOW_DRAW="$(num_from_gfx 'Number Slow issue draw commands:' "$OUT/gfxinfo.txt")"

# --- Perfetto (optionnel, API 28+) --------------------------------------------
PERFETTO_STATUS="skipped"
PERFETTO_FILE="null"
if (( PERFETTO_SECONDS > 0 )); then
  if a shell 'command -v perfetto' >/dev/null 2>&1; then
    PERFETTO_MS=$((PERFETTO_SECONDS * 1000))
    cat > "$OUT/perfetto_config.pbtxt" <<EOF
buffers: { size_kb: 32768 fill_policy: RING_BUFFER }
data_sources: {
  config {
    name: "linux.ftrace"
    ftrace_config {
      ftrace_events: "sched/sched_switch"
      ftrace_events: "power/cpu_frequency"
      ftrace_events: "binder/binder_transaction"
    }
  }
}
data_sources: { config { name: "android.surfaceflinger.frametimeline" } }
duration_ms: ${PERFETTO_MS}
EOF
    REMOTE_TRACE="/data/misc/perfetto-traces/pixelity_m9_$$.perfetto-trace"
    a shell perfetto -c - --txt -o "$REMOTE_TRACE" \
      < "$OUT/perfetto_config.pbtxt" > "$OUT/perfetto.log" 2>&1 &
    PERFETTO_PID=$!
    sleep 1
    a shell input swipe 500 800 500 500 400 >/dev/null 2>&1 || true
    wait "$PERFETTO_PID" 2>/dev/null || true
    if a shell test -s "$REMOTE_TRACE" >/dev/null 2>&1; then
      if a pull "$REMOTE_TRACE" "$OUT/perfetto.trace" >/dev/null 2>&1; then
        PERFETTO_FILE="\"perfetto.trace\""
        PERFETTO_STATUS="captured"
      else
        PERFETTO_STATUS="pull_failed"
      fi
    else
      PERFETTO_STATUS="unavailable"
    fi
    a shell rm -f "$REMOTE_TRACE" >/dev/null 2>&1 || true
  else
    PERFETTO_STATUS="unsupported"
  fi
fi

# --- Mémoire (dumpsys meminfo) -------------------------------------------------
a shell dumpsys meminfo "$PACKAGE" 2>/dev/null | tr -d '\r' > "$OUT/meminfo.txt" || true

MEM_PSS_KB="$(sed -nE 's/.*TOTAL PSS:[[:space:]]*([0-9]+).*/\1/p' "$OUT/meminfo.txt" | head -n1 || true)"
if [[ -z "$MEM_PSS_KB" ]]; then
  MEM_PSS_KB="$(awk '/^[[:space:]]*TOTAL[[:space:]]+[0-9]+/ { print $2; exit }' "$OUT/meminfo.txt" || true)"
fi
MEM_RSS_KB="$(sed -nE 's/.*TOTAL RSS:[[:space:]]*([0-9]+).*/\1/p' "$OUT/meminfo.txt" | head -n1 || true)"
MEM_PSS_MIB="null"
MEM_RSS_MIB="null"
MEM_OK="null"
if [[ -n "$MEM_PSS_KB" ]]; then
  MEM_PSS_MIB="$(awk -v kb="$MEM_PSS_KB" 'BEGIN { printf "%.1f", kb / 1024 }')"
  if (( MEM_PSS_KB <= 1536 * 1024 )); then MEM_OK="true"; else MEM_OK="false"; fi
fi
if [[ -n "$MEM_RSS_KB" ]]; then
  MEM_RSS_MIB="$(awk -v kb="$MEM_RSS_KB" 'BEGIN { printf "%.1f", kb / 1024 }')"
fi

# --- Résumé et JSON ------------------------------------------------------------
GENERATED_AT="$(date -u '+%Y-%m-%dT%H:%M:%SZ')"
APK_JSON="null"
if [[ -n "$APK" ]]; then
  APK_JSON="\"$(json_escape "$APK")\""
fi
CS_ARRAY="[$CS_CSV]"

cat > "$OUT/summary.txt" <<EOF
Android metrics M9 — $GENERATED_AT
Appareil : ${MODEL:-inconnu} (${DEVICE:-inconnu}) · Android ${ANDROID_RELEASE:-?} / API ${ANDROID_SDK:-?} · ${ABI:-?}
Sérial : $SERIAL
Package : $PACKAGE ($component)
APK : ${APK:-non fourni} · ${APK_BYTES} octets (${APK_MIB} MiB) · budget ≤ 45 Mo : $APK_OK
Cold start am start -W : ${CS_CSV} ms · médiane ${CS_MEDIAN} ms · min ${CS_MIN} ms · max ${CS_MAX} ms · budget ≤ 1200 ms : $CS_OK
Frames gfxinfo : total ${GFX_TOTAL_FRAMES:-n/a} · janky ${JANKY_COUNT:-n/a} (${JANKY_PCT:-n/a}%) · p50 ${GFX_P50_MS:-n/a} ms · p90 ${GFX_P90_MS:-n/a} ms · p95 ${GFX_P95_MS:-n/a} ms · p99 ${GFX_P99_MS:-n/a} ms
  Missed Vsync ${GFX_MISSED_VSYNC:-n/a} · Slow UI ${GFX_SLOW_UI:-n/a} · Slow draw ${GFX_SLOW_DRAW:-n/a}
Perfetto : $PERFETTO_STATUS
Mémoire : TOTAL PSS ${MEM_PSS_MIB} MiB (${MEM_PSS_KB:-?} kB) · TOTAL RSS ${MEM_RSS_MIB} MiB · budget PSS ≤ 1536 MiB : $MEM_OK
  (mesure sur l'accueil/éditeur léger ; le scénario 24 MP / 8 calques exige d'ouvrir la fixture dédiée)
EOF

cat > "$OUT/metrics.json" <<EOF
{
  "generated_at": "$GENERATED_AT",
  "package": "$(json_escape "$PACKAGE")",
  "component": "$(json_escape "$component")",
  "device": {
    "serial": "$(json_escape "$SERIAL")",
    "model": "$(json_escape "${MODEL:-}")",
    "device": "$(json_escape "${DEVICE:-}")",
    "android_release": "$(json_escape "${ANDROID_RELEASE:-}")",
    "sdk": ${ANDROID_SDK:-null},
    "abi": "$(json_escape "${ABI:-}")",
    "wm_size": "$(json_escape "${WM_SIZE:-}")",
    "wm_density": "$(json_escape "${WM_DENSITY:-}")"
  },
  "apk": {
    "path": $APK_JSON,
    "bytes": $APK_BYTES,
    "mib": $APK_MIB,
    "under_45_mib_budget": $APK_OK
  },
  "cold_start": {
    "method": "am start -W (force-stop entre chaque passe)",
    "runs": $RUNS,
    "samples_ms": $CS_ARRAY,
    "median_ms": $CS_MEDIAN,
    "min_ms": $CS_MIN,
    "max_ms": $CS_MAX,
    "under_1200_ms_budget": $CS_OK
  },
  "frames": {
    "total_frames_rendered": ${GFX_TOTAL_FRAMES:-null},
    "janky_frames": ${JANKY_COUNT:-null},
    "janky_percent": ${JANKY_PCT:-null},
    "p50_ms": ${GFX_P50_MS:-null},
    "p90_ms": ${GFX_P90_MS:-null},
    "p95_ms": ${GFX_P95_MS:-null},
    "p99_ms": ${GFX_P99_MS:-null},
    "missed_vsync": ${GFX_MISSED_VSYNC:-null},
    "slow_ui_thread": ${GFX_SLOW_UI:-null},
    "slow_draw_commands": ${GFX_SLOW_DRAW:-null},
    "perfetto_status": "$PERFETTO_STATUS",
    "perfetto_trace": $PERFETTO_FILE
  },
  "memory": {
    "total_pss_kb": ${MEM_PSS_KB:-null},
    "total_pss_mib": $MEM_PSS_MIB,
    "total_rss_kb": ${MEM_RSS_KB:-null},
    "total_rss_mib": $MEM_RSS_MIB,
    "pss_under_1536_mib_budget": $MEM_OK
  }
}
EOF

cat "$OUT/summary.txt"
printf '\nRapport : %s\n' "$OUT/metrics.json"

if [[ "$GATE" == "1" ]]; then
  failed=0
  [[ "$CS_OK" == "false" ]] && { printf 'budget dépassé : cold start médian %s ms > 1200 ms\n' "$CS_MEDIAN" >&2; failed=1; }
  [[ "$APK_OK" == "false" ]] && { printf 'budget dépassé : APK %s MiB > 45 MiB\n' "$APK_MIB" >&2; failed=1; }
  [[ "$MEM_OK" == "false" ]] && { printf 'budget dépassé : PSS %s MiB > 1536 MiB\n' "$MEM_PSS_MIB" >&2; failed=1; }
  if [[ "$failed" == "1" ]]; then
    exit 1
  fi
fi
