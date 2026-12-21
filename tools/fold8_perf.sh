#!/usr/bin/env bash
# Benchmark reproductible Fold 8 (SM-F971B, Android 17, 120 Hz, Adreno 840).
#
# Scénario :
#   1. vérifie l'appareil (modèle, écran, fréquence de rafraîchissement) ;
#   2. installe éventuellement l'APK (--install), force-stop, vide logcat et
#      lance l'application ; capture les lignes de diagnostic du renderer ;
#   3. vérifie honnêtement le chemin GPU / zéro-copie (backend, fallback,
#      erreurs JNI / zéro-copie dans logcat) ;
#   4. ouvre un document et l'outil pinceau par taps, puis mesure des deltas
#      `dumpsys SurfaceFlinger --timestats -dump` autour de gestes minutés :
#      trait pinceau, déplacement main (pan), sauts de zoom 50/100/200 %
#      (via uiautomator dump, meilleur effort) ;
#   5. capture `top -H` par thread pendant une passe et `dumpsys meminfo` ;
#   6. écrit les fichiers bruts, `metrics.json` et `summary.txt` dans <out>.
#
# Prérequis : adb (PATH, ADB, ADB_BIN, ANDROID_HOME/ANDROID_SDK_ROOT) et
# python3. Ne pas lancer pendant une autre mesure sur le même appareil.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

usage() {
  cat <<'EOF'
Usage : tools/fold8_perf.sh [options]

  --serial <id>          Sérial adb (défaut : ANDROID_SERIAL ou premier appareil prêt)
  --out <dir>            Répertoire de sortie (défaut : dist/fold8-perf)
  --apk <chemin>         APK release arm64 (requis avec --install s'il n'est pas auto-détecté)
  --install              Installe l'APK avec `adb install -r` avant le test
  --runs <n>             Nombre de passes pinceau + pan (défaut : 3)
  --stroke-ms <ms>       Durée des gestes `input swipe` en ms (défaut : 2000)
  --startup-wait <s>     Attente après lancement avant lecture logcat (défaut : 5)
  --package <pkg>        Package mesuré (défaut : fr.dynatech.pixelity)
  --no-zoom              Désactive les sauts de zoom (uiautomator)
  --no-fail              Sort 0 même en cas d'échec critique (renderer/erreurs)
  -h, --help             Cette aide

Vérifications GPU : le script échoue (code 1) si la ligne PIXELITY_RENDERER est
absente, si backend != gpu, si fallback=true, ou si logcat contient
UnsatisfiedLinkError / ZeroCopyTexturePlugin.*indisponible /
« Surface zéro-copie indisponible ». `--no-fail` conserve les mesures et le
rapport mais force le code de sortie à 0.

Coordonnées UI par défaut (écran déplié 2448x1848, 420 dpi) :
  accueil carte récente (325,1095) · pinceau (1766,1460) · main (81,1150)
  puce zoom (1632,186) · trait pinceau (450,1050)->(800,1400)
  pan main (700,1200)->(400,1400)

Sorties principales : summary.txt, metrics.json, measurements.jsonl,
startup_logcat.txt, logcat_final.txt, errors_found.txt, device_info.txt,
sf_layers.txt, <test>_run<k>_{before,after}.txt, top_threads.txt,
meminfo.txt, zoom_ui_*.xml.
EOF
}

fail() {
  printf 'erreur : %s\n' "$1" >&2
  exit 1
}

find_adb() {
  if [[ -n "${ADB:-}" && -x "${ADB}" ]]; then printf '%s\n' "$ADB"; return 0; fi
  if [[ -n "${ADB_BIN:-}" && -x "${ADB_BIN}" ]]; then printf '%s\n' "$ADB_BIN"; return 0; fi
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
  local candidate
  for candidate in "${candidates[@]}"; do
    if [[ -n "$candidate" && -x "$candidate" ]]; then printf '%s\n' "$candidate"; return 0; fi
  done
  return 1
}

now_ms() {
  python3 -c 'import time; print(int(time.time() * 1000))'
}

PACKAGE="fr.dynatech.pixelity"
SERIAL="${ANDROID_SERIAL:-}"
OUT="$ROOT/dist/fold8-perf"
APK=""
INSTALL=0
RUNS=3
STROKE_MS=2000
STARTUP_WAIT=5
ZOOM=1
NO_FAIL=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --serial) SERIAL="${2:?sérial manquant}"; shift 2 ;;
    --out) OUT="${2:?répertoire manquant}"; shift 2 ;;
    --apk) APK="${2:?chemin APK manquant}"; shift 2 ;;
    --install) INSTALL=1; shift ;;
    --runs) RUNS="${2:?nombre de passes manquant}"; shift 2 ;;
    --stroke-ms) STROKE_MS="${2:?durée de geste manquante}"; shift 2 ;;
    --startup-wait) STARTUP_WAIT="${2:?attente manquante}"; shift 2 ;;
    --package) PACKAGE="${2:?package manquant}"; shift 2 ;;
    --no-zoom) ZOOM=0; shift ;;
    --no-fail) NO_FAIL=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) printf 'option inconnue : %s\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
done

[[ "$RUNS" =~ ^[1-9][0-9]*$ ]] || fail "--runs doit être un entier positif."
[[ "$STROKE_MS" =~ ^[1-9][0-9]*$ ]] || fail "--stroke-ms doit être un entier positif."
[[ "$STARTUP_WAIT" =~ ^[0-9]+$ ]] || fail "--startup-wait doit être un entier >= 0."
command -v python3 >/dev/null 2>&1 || fail "python3 introuvable."

ADB_BIN="$(find_adb || true)"
[[ -n "$ADB_BIN" ]] || fail "adb introuvable (PATH, ADB, ADB_BIN ou ANDROID_HOME/platform-tools/adb)."

if [[ -z "$SERIAL" ]]; then
  SERIAL="$("$ADB_BIN" devices | tr -d '\r' | awk 'NR > 1 && $2 == "device" { print $1; exit }')"
fi
[[ -n "$SERIAL" ]] || fail "aucun appareil Android connecté (adb devices)."

a() {
  "$ADB_BIN" -s "$SERIAL" "$@"
}

STATE="$(a get-state 2>/dev/null | tr -d '\r' || true)"
[[ "$STATE" == "device" ]] || fail "appareil $SERIAL non prêt (état : ${STATE:-inconnu})."

mkdir -p "$OUT"
chmod 755 "$OUT" 2>/dev/null || true
: > "$OUT/measurements.jsonl"
: > "$OUT/parse_errors.log"

# --- Informations appareil -----------------------------------------------------
prop() {
  a shell getprop "$1" 2>/dev/null | tr -d '\r' | head -n1 || true
}
MODEL="$(prop ro.product.model)"
DEVICE="$(prop ro.product.device)"
ANDROID_RELEASE="$(prop ro.build.version.release)"
ANDROID_SDK="$(prop ro.build.version.sdk)"
ABI="$(prop ro.product.cpu.abi)"
WM_SIZE="$(a shell wm size 2>/dev/null | tr -d '\r' | tr '\n' ' ' | sed 's/[[:space:]]*$//' || true)"
WM_DENSITY="$(a shell wm density 2>/dev/null | tr -d '\r' | tr '\n' ' ' | sed 's/[[:space:]]*$//' || true)"
PEAK_REFRESH="$(a shell settings get system peak_refresh_rate 2>/dev/null | tr -d '\r' | head -n1 || true)"
MIN_REFRESH="$(a shell settings get system min_refresh_rate 2>/dev/null | tr -d '\r' | head -n1 || true)"
a shell dumpsys display 2>/dev/null | tr -d '\r' | grep -iE 'mRefreshRate|refreshRate|fps|DisplayMode' | head -n 25 > "$OUT/display_info.txt" || true

{
  printf 'serial=%s\n' "$SERIAL"
  printf 'model=%s\n' "${MODEL:-}"
  printf 'device=%s\n' "${DEVICE:-}"
  printf 'android_release=%s\n' "${ANDROID_RELEASE:-}"
  printf 'sdk=%s\n' "${ANDROID_SDK:-}"
  printf 'abi=%s\n' "${ABI:-}"
  printf 'wm_size=%s\n' "${WM_SIZE:-}"
  printf 'wm_density=%s\n' "${WM_DENSITY:-}"
  printf 'peak_refresh_rate=%s\n' "${PEAK_REFRESH:-}"
  printf 'min_refresh_rate=%s\n' "${MIN_REFRESH:-}"
} > "$OUT/device_info.txt"

CRITICAL=0
CRITICAL_COUNT=0
WARNING_COUNT=0
CRITICAL_REASONS=()
WARNINGS=()
critical() {
  CRITICAL=1
  CRITICAL_COUNT=$((CRITICAL_COUNT + 1))
  CRITICAL_REASONS+=("$1")
  printf 'CRITIQUE : %s\n' "$1" >&2
}
warn() {
  WARNING_COUNT=$((WARNING_COUNT + 1))
  WARNINGS+=("$1")
  printf 'avertissement : %s\n' "$1" >&2
}

if [[ "${MODEL:-}" != *"SM-F971B"* ]]; then
  warn "modèle inattendu (${MODEL:-inconnu}) — cible Fold 8 SM-F971B"
fi
REFRESH_OK=0
if [[ "${PEAK_REFRESH:-}" =~ ^120($|\.0*$) ]] || grep -qE '120(\.0+)?[[:space:]]*(Hz|fps)|refreshRate=120' "$OUT/display_info.txt" 2>/dev/null; then
  REFRESH_OK=1
elif [[ -z "${PEAK_REFRESH:-}" || "$PEAK_REFRESH" == "null" ]]; then
  warn "fréquence de rafraîchissement non lue (peak_refresh_rate absente)"
else
  warn "pic de rafraîchissement lu : ${PEAK_REFRESH} (attendu 120 Hz)"
fi

# --- Installation APK optionnelle ---------------------------------------------
APK_INSTALLED="false"
if (( INSTALL == 1 )); then
  if [[ -z "$APK" ]]; then
    APK="$(ls -t "$ROOT"/dist/*arm64-v8a*release*.apk "$ROOT"/ui/build/app/outputs/flutter-apk/app-release.apk 2>/dev/null | head -n1 || true)"
  fi
  [[ -n "$APK" && -f "$APK" ]] || fail "--install : APK introuvable (fournir --apk <chemin>)."
  printf 'Installation de %s...\n' "$APK"
  if ! a install -r "$APK" > "$OUT/install.txt" 2>&1; then
    cat "$OUT/install.txt" >&2
    fail "adb install -r a échoué."
  fi
  APK_INSTALLED="true"
elif [[ -n "$APK" ]]; then
  [[ -f "$APK" ]] || fail "APK introuvable : $APK"
fi

if ! a shell pm path "$PACKAGE" >/dev/null 2>&1 || [[ -z "$(a shell pm path "$PACKAGE" 2>/dev/null | tr -d '\r' || true)" ]]; then
  fail "package $PACKAGE absent sur $SERIAL (utiliser --install --apk <chemin>)."
fi

# --- Démarrage propre + capture logcat ----------------------------------------
a shell am force-stop "$PACKAGE" >/dev/null 2>&1 || true
sleep 1
a logcat -c >/dev/null 2>&1 || true
if ! a shell monkey -p "$PACKAGE" -c android.intent.category.LAUNCHER 1 > "$OUT/launch.txt" 2>&1; then
  critical "lancement de $PACKAGE via monkey impossible"
fi
sleep "$STARTUP_WAIT"

PID="$(a shell pidof "$PACKAGE" 2>/dev/null | tr -d '\r' | awk '{ print $1 }' || true)"
if [[ -z "$PID" ]]; then
  sleep 1
  PID="$(a shell pidof "$PACKAGE" 2>/dev/null | tr -d '\r' | awk '{ print $1 }' || true)"
fi
[[ -n "$PID" ]] || critical "processus $PACKAGE introuvable après lancement (pidof vide)"
printf '%s\n' "${PID:-}" > "$OUT/pid.txt"

LOGCAT_FILTER='PIXELITY_RENDERER|UnsatisfiedLinkError|ZeroCopy|Surface zéro-copie'
a logcat -d -v threadtime 2>/dev/null | tr -d '\r' | grep -E -A2 "$LOGCAT_FILTER" > "$OUT/startup_logcat.txt" || true

# --- Vérification honnête GPU / zéro-copie -----------------------------------
ERROR_PATTERN='UnsatisfiedLinkError|ZeroCopyTexturePlugin.*indisponible|Surface zéro-copie indisponible'
grep -m1 -E 'PIXELITY_RENDERER=' "$OUT/startup_logcat.txt" > "$OUT/renderer_line.txt" 2>/dev/null || true
RENDERER_LINE="$(head -n1 "$OUT/renderer_line.txt" 2>/dev/null || true)"
RENDERER_BACKEND="$(grep -oE 'backend=[A-Za-z0-9_-]+' "$OUT/startup_logcat.txt" 2>/dev/null | head -n1 | cut -d= -f2 || true)"
RENDERER_FALLBACK="$(grep -oE 'fallback=[A-Za-z0-9_-]+' "$OUT/startup_logcat.txt" 2>/dev/null | head -n1 | cut -d= -f2 || true)"
RENDERER_ZERO_COPY="$(grep -oE 'zero_copy=[A-Za-z0-9_-]+' "$OUT/startup_logcat.txt" 2>/dev/null | head -n1 | cut -d= -f2 || true)"

if [[ -z "$RENDERER_LINE" ]]; then
  critical "ligne PIXELITY_RENDERER absente du logcat de démarrage"
else
  if [[ -z "$RENDERER_BACKEND" ]]; then
    critical "champ backend= absent de la ligne PIXELITY_RENDERER"
  elif [[ "$RENDERER_BACKEND" == "cpu" ]]; then
    critical "backend=cpu détecté (chemin GPU inactif)"
  elif [[ "$RENDERER_BACKEND" != "gpu" ]]; then
    critical "backend inattendu : $RENDERER_BACKEND (attendu gpu)"
  fi
  if [[ "$RENDERER_FALLBACK" == "true" ]]; then
    critical "fallback=true détecté (repli hors GPU/zéro-copie)"
  elif [[ -z "$RENDERER_FALLBACK" ]]; then
    warn "champ fallback= absent de la ligne PIXELITY_RENDERER"
  fi
  if [[ "$RENDERER_ZERO_COPY" == "false" ]]; then
    warn "zero_copy=false dans le diagnostic (chemin zéro-copie inactif)"
  elif [[ -z "$RENDERER_ZERO_COPY" ]]; then
    warn "champ zero_copy= absent de la ligne PIXELITY_RENDERER"
  fi
fi

STARTUP_ERROR_CRITICAL=0
if grep -E "$ERROR_PATTERN" "$OUT/startup_logcat.txt" > "$OUT/errors_found.txt" 2>/dev/null; then
  STARTUP_ERROR_CRITICAL=1
  critical "erreur JNI/zéro-copie dans le logcat de démarrage (voir errors_found.txt)"
else
  : > "$OUT/errors_found.txt"
fi

# --- Résolution du layer SurfaceFlinger ---------------------------------------
LAYER_ID=""
LAYER_NAME=""
find_layer_id() {
  a shell dumpsys SurfaceFlinger --list 2>/dev/null | tr -d '\r' > "$OUT/sf_layers.txt" || true
  LAYER_NAME="$(grep -F "SurfaceView[$PACKAGE" "$OUT/sf_layers.txt" 2>/dev/null | grep -v 'Background' | head -n1 || true)"
  if [[ -n "$LAYER_NAME" ]]; then
    LAYER_ID="$(printf '%s\n' "$LAYER_NAME" | sed -nE 's/.*#([0-9]+).*/\1/p' | tail -n1 || true)"
  fi
}

if [[ -z "$PID" ]]; then
  # Sans processus, on évite des taps et des dumps inutiles.
  LAYER_NAME=""
else
  for attempt in 1 2 3 4 5; do
    find_layer_id
    [[ -n "$LAYER_ID" ]] && break
    sleep 1
  done
  if [[ -z "$LAYER_ID" ]]; then
    critical "layer SurfaceView[$PACKAGE… non trouvé dans SurfaceFlinger --list (voir sf_layers.txt)"
  else
    printf '%s\n' "$LAYER_ID" > "$OUT/layer_id.txt"
    printf '%s\n' "$LAYER_NAME" > "$OUT/layer_name.txt"
    a shell dumpsys SurfaceFlinger --timestats -enable >/dev/null 2>&1 || true
  fi
fi

# --- Fonctions de mesure -------------------------------------------------------
sf_snapshot() {
  local dest="$1"
  a shell dumpsys SurfaceFlinger --timestats -dump 2>/dev/null | tr -d '\r' > "$dest" || true
}

tap() {
  a shell input tap "$1" "$2" >/dev/null 2>&1 || true
}

swipe() {
  a shell input swipe "$1" "$2" "$3" "$4" "$5" >/dev/null 2>&1 || true
}

record_skip() {
  local label="$1" run="$2" reason="$3"
  python3 - "$label" "$run" "$reason" <<'PY' >> "$OUT/measurements.jsonl" || true
import json, sys
label, run, reason = sys.argv[1], int(sys.argv[2]), sys.argv[3]
print(json.dumps({"label": label, "test": label.split("_", 1)[0], "run": run, "skipped": True, "reason": reason}, ensure_ascii=False))
PY
}

measure_snapshot() {
  local label="$1" run="$2" before="$3" after="$4" duration_ms="$5"
  local rc=0
  python3 - "$label" "$run" "$before" "$after" "$LAYER_ID" "$duration_ms" \
    >> "$OUT/measurements.jsonl" 2>> "$OUT/parse_errors.log" <<'PY' || rc=$?
import json, re, sys

label, run, before_path, after_path, layer_id, duration_ms = sys.argv[1:7]
run = int(run)
duration_ms = float(duration_ms)

def parse_layer(path, layer_id):
    sections = []
    current = None
    in_p2p = False
    layer_re = re.compile(r"#" + re.escape(layer_id) + r"(?:\s|$)")
    with open(path, "r", encoding="utf-8", errors="replace") as handle:
        for raw in handle:
            line = raw.rstrip("\r\n")
            stripped = line.strip()
            if stripped.startswith("layerName = "):
                name = stripped[len("layerName = "):]
                if layer_re.search(name):
                    current = {"layerName": name, "totalFrames": 0,
                               "droppedFrames": 0, "hist": {}}
                    sections.append(current)
                else:
                    current = None
                in_p2p = False
                continue
            if current is None:
                continue
            if stripped.startswith("present2present histogram"):
                in_p2p = True
                continue
            if in_p2p:
                pairs = re.findall(r"(\d+)\s*ms\s*=\s*(\d+)", stripped)
                if pairs:
                    for bucket, count in pairs:
                        b, c = int(bucket), int(count)
                        current["hist"][b] = current["hist"].get(b, 0) + c
                    continue
                in_p2p = False
            match = re.match(r"totalFrames\s*=\s*(\d+)", stripped)
            if match:
                current["totalFrames"] += int(match.group(1))
                continue
            match = re.match(r"droppedFrames\s*=\s*(\d+)", stripped)
            if match:
                current["droppedFrames"] += int(match.group(1))
    if not sections:
        raise SystemExit(f"section layer #{layer_id} introuvable dans {path}")
    total_frames = sum(s["totalFrames"] for s in sections)
    dropped = sum(s["droppedFrames"] for s in sections)
    hist = {}
    for section in sections:
        for bucket, count in section["hist"].items():
            hist[bucket] = hist.get(bucket, 0) + count
    return {"sections": len(sections), "totalFrames": total_frames,
            "droppedFrames": dropped, "hist": hist,
            "layerName": sections[0]["layerName"]}

before = parse_layer(before_path, layer_id)
after = parse_layer(after_path, layer_id)
frames_delta = after["totalFrames"] - before["totalFrames"]
if frames_delta < 0:
    raise SystemExit(f"totalFrames en recul ({before['totalFrames']} -> {after['totalFrames']}) pour {label} run {run}")
dropped_delta = after["droppedFrames"] - before["droppedFrames"]
buckets = sorted(set(before["hist"]) | set(after["hist"]))
hist_delta = {}
for bucket in buckets:
    delta = after["hist"].get(bucket, 0) - before["hist"].get(bucket, 0)
    if delta < 0:
        delta = 0
    if delta:
        hist_delta[str(bucket)] = delta
intervals = sum(hist_delta.values())
le9 = sum(count for bucket, count in hist_delta.items() if int(bucket) <= 9)
mid = sum(count for bucket, count in hist_delta.items() if 10 <= int(bucket) <= 18)
jank = sum(count for bucket, count in hist_delta.items() if int(bucket) > 18)

def pct(count):
    return round(100.0 * count / intervals, 2) if intervals else None

if hist_delta:
    max_bucket = max(hist_delta.items(), key=lambda kv: (kv[1], -int(kv[0])))
    max_bin_ms = int(max_bucket[0])
    max_bin_frames = max_bucket[1]
else:
    max_bin_ms = None
    max_bin_frames = 0

avg_fps = round(frames_delta * 1000.0 / duration_ms, 2) if duration_ms > 0 else None
record = {
    "label": label,
    "test": label.split("_", 1)[0],
    "run": run,
    "skipped": False,
    "duration_ms": round(duration_ms, 1),
    "frames": frames_delta,
    "intervals": intervals,
    "average_fps": avg_fps,
    "le9_ms": le9,
    "ms10_18": mid,
    "gt18_ms": jank,
    "le9_pct": pct(le9),
    "ms10_18_pct": pct(mid),
    "gt18_pct": pct(jank),
    "max_bin_ms": max_bin_ms,
    "max_bin_frames": max_bin_frames,
    "dropped_frames_delta": dropped_delta,
    "before_total_frames": before["totalFrames"],
    "after_total_frames": after["totalFrames"],
    "layer_id": layer_id,
    "histogram_delta": hist_delta,
}
print(json.dumps(record, ensure_ascii=False))
PY
  if (( rc != 0 )); then
    critical "analyse SurfaceFlinger impossible pour $label (run $run) — voir parse_errors.log"
  fi
}

dump_ui() {
  local dest="$1"
  local remote="/data/local/tmp/pixelity_perf_ui_$$.xml"
  a shell uiautomator dump "$remote" >/dev/null 2>&1 || true
  a shell cat "$remote" 2>/dev/null | tr -d '\r' > "$dest" || true
  a shell rm -f "$remote" >/dev/null 2>&1 || true
}

ui_tap_center() {
  local xml="$1" target="$2"
  python3 - "$xml" "$target" <<'PY' 2>/dev/null || true
import re, sys, xml.etree.ElementTree as ET
path, target = sys.argv[1], sys.argv[2]
want = re.sub(r"\s+", "", target)
try:
    root = ET.parse(path).getroot()
except Exception:
    sys.exit(1)
fallback = None
for node in root.iter("node"):
    labels = [node.get("text") or "", node.get("content-desc") or ""]
    if not any(re.sub(r"\s+", "", label) == want for label in labels):
        continue
    match = re.fullmatch(r"\[(\d+),(\d+)\]\[(\d+),(\d+)\]", node.get("bounds") or "")
    if not match:
        continue
    x1, y1, x2, y2 = map(int, match.groups())
    cx, cy = (x1 + x2) // 2, (y1 + y2) // 2
    # Évite la puce de zoom dans l'en-tête (y ~ 186) si un élément du menu existe plus bas.
    if cy > 220:
        print(cx, cy)
        sys.exit(0)
    if fallback is None:
        fallback = (cx, cy)
if fallback:
    print(*fallback)
    sys.exit(0)
sys.exit(1)
PY
}

# --- Ouverture document + outil pinceau ----------------------------------------
if [[ -n "$PID" && -n "$LAYER_ID" ]]; then
  # Carte récente de l'accueil -> document ; rail droite -> pinceau.
  tap 325 1095
  sleep 2
  tap 1766 1460
  sleep 1
fi

TOP_PID=""
for ((run = 1; run <= RUNS; run++)); do
  if [[ -z "$PID" || -z "$LAYER_ID" ]]; then
    record_skip "brush" "$run" "pid ou layer SurfaceFlinger indisponible"
    record_skip "pan" "$run" "pid ou layer SurfaceFlinger indisponible"
    continue
  fi

  # --- Trait pinceau ---
  tap 1766 1460
  sleep 1
  before="$OUT/brush_run${run}_before.txt"
  after="$OUT/brush_run${run}_after.txt"
  sf_snapshot "$before"
  if (( run == 1 )); then
    a shell top -b -n 10 -d 0.2 -H -p "$PID" > "$OUT/top_threads.txt" 2>&1 &
    TOP_PID=$!
  fi
  t0="$(now_ms)"
  swipe 450 1050 800 1400 "$STROKE_MS"
  t1="$(now_ms)"
  sf_snapshot "$after"
  if [[ -n "$TOP_PID" ]]; then
    wait "$TOP_PID" 2>/dev/null || true
    TOP_PID=""
  fi
  measure_snapshot "brush" "$run" "$before" "$after" "$((t1 - t0))"
  sleep 0.5

  # --- Pan avec l'outil Main ---
  tap 81 1150
  sleep 1
  before="$OUT/pan_run${run}_before.txt"
  after="$OUT/pan_run${run}_after.txt"
  sf_snapshot "$before"
  t0="$(now_ms)"
  swipe 700 1200 400 1400 "$STROKE_MS"
  t1="$(now_ms)"
  sf_snapshot "$after"
  measure_snapshot "pan" "$run" "$before" "$after" "$((t1 - t0))"
  sleep 0.5

  # --- Sauts de zoom (meilleur effort via uiautomator, passe 1) ---
  if (( ZOOM == 1 && run == 1 )); then
    zoom_done=0
    for target in "50%" "100%" "200%"; do
      tap 1632 186
      sleep 0.6
      ui="$OUT/zoom_ui_$(printf '%s' "$target" | tr -d '%')pct.xml"
      dump_ui "$ui"
      coords="$(ui_tap_center "$ui" "$target")"
      if [[ -z "$coords" ]]; then
        record_skip "zoom_$(printf '%s' "$target" | tr -d '%')pct" "$run" \
          "entrée de menu $target introuvable dans uiautomator dump (voir $(basename "$ui"))"
        a shell input keyevent KEYCODE_BACK >/dev/null 2>&1 || true
        sleep 0.3
        zoom_done=1
        break
      fi
      read -r zx zy <<<"$coords"
      label="zoom_$(printf '%s' "$target" | tr -d '%')pct"
      before="$OUT/${label}_run${run}_before.txt"
      after="$OUT/${label}_run${run}_after.txt"
      sf_snapshot "$before"
      t0="$(now_ms)"
      tap "$zx" "$zy"
      sleep 0.8
      t1="$(now_ms)"
      sf_snapshot "$after"
      measure_snapshot "$label" "$run" "$before" "$after" "$((t1 - t0))"
      sleep 0.4
      zoom_done=1
    done
    if (( zoom_done == 0 )); then
      record_skip "zoom" "$run" "menu de zoom non mesuré"
    fi
  fi
done

if [[ -n "$TOP_PID" ]]; then
  wait "$TOP_PID" 2>/dev/null || true
  TOP_PID=""
fi

# --- Logcat final + mémoire ----------------------------------------------------
a logcat -d -v threadtime 2>/dev/null | tr -d '\r' | grep -E -A2 "$LOGCAT_FILTER" > "$OUT/logcat_final.txt" || true
grep -h -E "$ERROR_PATTERN" "$OUT/startup_logcat.txt" "$OUT/logcat_final.txt" 2>/dev/null \
  | awk 'NF && !seen[$0]++' > "$OUT/errors_found.txt" || true
if [[ -s "$OUT/errors_found.txt" && "$STARTUP_ERROR_CRITICAL" != "1" ]]; then
  critical "erreur JNI/zéro-copie dans le logcat final (voir errors_found.txt)"
fi

if [[ -n "$PID" ]]; then
  a shell dumpsys meminfo "$PACKAGE" 2>/dev/null | tr -d '\r' > "$OUT/meminfo.txt" || true
else
  : > "$OUT/meminfo.txt"
fi
if [[ ! -s "$OUT/top_threads.txt" ]]; then
  : > "$OUT/top_threads.txt"
fi

# --- Rapport final (Python embarqué) ------------------------------------------
if (( CRITICAL_COUNT > 0 )); then
  F8_CRITICAL="$(printf '%s\n' "${CRITICAL_REASONS[@]}")"
else
  F8_CRITICAL=""
fi
if (( WARNING_COUNT > 0 )); then
  F8_WARNINGS="$(printf '%s\n' "${WARNINGS[@]}")"
else
  F8_WARNINGS=""
fi

F8_OUT="$OUT" \
F8_SERIAL="$SERIAL" \
F8_PACKAGE="$PACKAGE" \
F8_MODEL="$MODEL" \
F8_DEVICE="$DEVICE" \
F8_ANDROID_RELEASE="$ANDROID_RELEASE" \
F8_SDK="$ANDROID_SDK" \
F8_ABI="$ABI" \
F8_WM_SIZE="$WM_SIZE" \
F8_WM_DENSITY="$WM_DENSITY" \
F8_PEAK_REFRESH="$PEAK_REFRESH" \
F8_MIN_REFRESH="$MIN_REFRESH" \
F8_REFRESH_OK="$REFRESH_OK" \
F8_APK="$APK" \
F8_APK_INSTALLED="$APK_INSTALLED" \
F8_RUNS="$RUNS" \
F8_STROKE_MS="$STROKE_MS" \
F8_PID="$PID" \
F8_LAYER_ID="$LAYER_ID" \
F8_LAYER_NAME="$LAYER_NAME" \
F8_RENDERER_LINE="$RENDERER_LINE" \
F8_RENDERER_BACKEND="$RENDERER_BACKEND" \
F8_RENDERER_FALLBACK="$RENDERER_FALLBACK" \
F8_RENDERER_ZERO_COPY="$RENDERER_ZERO_COPY" \
F8_CRITICAL="$F8_CRITICAL" \
F8_WARNINGS="$F8_WARNINGS" \
python3 - <<'PY'
import datetime, json, os, re
from pathlib import Path

out = Path(os.environ["F8_OUT"])
env = os.environ

def lines_from(name):
    value = env.get(name, "")
    return [line for line in value.splitlines() if line.strip()]

records = []
for line in (out / "measurements.jsonl").read_text(encoding="utf-8").splitlines():
    line = line.strip()
    if not line:
        continue
    try:
        records.append(json.loads(line))
    except json.JSONDecodeError:
        pass

errors = [line for line in (out / "errors_found.txt").read_text(encoding="utf-8", errors="replace").splitlines() if line.strip()]
critical = lines_from("F8_CRITICAL")
warnings = lines_from("F8_WARNINGS")

meminfo = (out / "meminfo.txt").read_text(encoding="utf-8", errors="replace") \
    if (out / "meminfo.txt").exists() else ""
pss_kb = None
rss_kb = None
match = re.search(r"TOTAL PSS:\s*(\d+)", meminfo)
if match:
    pss_kb = int(match.group(1))
else:
    match = re.search(r"^\s*TOTAL\s+(\d+)", meminfo, re.MULTILINE)
    if match:
        pss_kb = int(match.group(1))
match = re.search(r"TOTAL RSS:\s*(\d+)", meminfo)
if match:
    rss_kb = int(match.group(1))
pss_mib = round(pss_kb / 1024.0, 1) if pss_kb is not None else None
rss_mib = round(rss_kb / 1024.0, 1) if rss_kb is not None else None

renderer_ok = bool(env.get("F8_RENDERER_LINE", "").strip()) and \
    env.get("F8_RENDERER_BACKEND", "") == "gpu" and \
    env.get("F8_RENDERER_FALLBACK", "") != "true" and not errors

layer_name = env.get("F8_LAYER_NAME", "")
metrics = {
    "generated_at": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "tool": "tools/fold8_perf.sh",
    "package": env.get("F8_PACKAGE", ""),
    "device": {
        "serial": env.get("F8_SERIAL", ""),
        "model": env.get("F8_MODEL", ""),
        "device": env.get("F8_DEVICE", ""),
        "android_release": env.get("F8_ANDROID_RELEASE", ""),
        "sdk": env.get("F8_SDK", ""),
        "abi": env.get("F8_ABI", ""),
        "wm_size": env.get("F8_WM_SIZE", ""),
        "wm_density": env.get("F8_WM_DENSITY", ""),
        "peak_refresh_rate": env.get("F8_PEAK_REFRESH", ""),
        "min_refresh_rate": env.get("F8_MIN_REFRESH", ""),
        "refresh_120_detected": env.get("F8_REFRESH_OK", "0") == "1",
    },
    "apk": {
        "path": env.get("F8_APK", ""),
        "installed": env.get("F8_APK_INSTALLED", "false") == "true",
    },
    "config": {
        "runs": int(env.get("F8_RUNS", "0")),
        "stroke_ms": int(env.get("F8_STROKE_MS", "0")),
    },
    "process": {"pid": env.get("F8_PID", "")},
    "layer": {
        "id": env.get("F8_LAYER_ID", ""),
        "name": layer_name,
    },
    "renderer": {
        "line": env.get("F8_RENDERER_LINE", ""),
        "backend": env.get("F8_RENDERER_BACKEND", ""),
        "fallback": env.get("F8_RENDERER_FALLBACK", ""),
        "zero_copy": env.get("F8_RENDERER_ZERO_COPY", ""),
        "error_lines": errors,
        "ok": renderer_ok,
    },
    "measurements": records,
    "memory": {
        "total_pss_kb": pss_kb,
        "total_pss_mib": pss_mib,
        "total_rss_kb": rss_kb,
        "total_rss_mib": rss_mib,
    },
    "cpu": {
        "top_file": "top_threads.txt",
        "note": "top -b -n 10 -d 0.2 -H -p pid capturé pendant le trait pinceau de la passe 1",
    },
    "critical_failures": critical,
    "warnings": warnings,
    "status": "failed" if critical else "ok",
}
(out / "metrics.json").write_text(json.dumps(metrics, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

def fmt_num(value, digits=2):
    return "n/a" if value is None else f"{value:.{digits}f}"

summary = []
summary.append(f"Fold 8 perf — {metrics['generated_at']}")
summary.append(
    "Appareil : {model} ({device}) · sérial {serial} · Android {release} / API {sdk} · {abi}".format(
        model=metrics["device"]["model"] or "inconnu",
        device=metrics["device"]["device"] or "inconnu",
        serial=metrics["device"]["serial"],
        release=metrics["device"]["android_release"] or "?",
        sdk=metrics["device"]["sdk"] or "?",
        abi=metrics["device"]["abi"] or "?",
    )
)
summary.append(
    "Écran : {size} · {dens} · peak_refresh={peak} · min_refresh={minr} · 120Hz détecté={ok}".format(
        size=metrics["device"]["wm_size"] or "n/a",
        dens=metrics["device"]["wm_density"] or "n/a",
        peak=metrics["device"]["peak_refresh_rate"] or "n/a",
        minr=metrics["device"]["min_refresh_rate"] or "n/a",
        ok="oui" if metrics["device"]["refresh_120_detected"] else "non",
    )
)
apk_desc = metrics["apk"]["path"] or "non fourni"
if metrics["apk"]["installed"]:
    apk_desc += " (installé via adb install -r)"
summary.append(f"APK : {apk_desc}")
summary.append(
    "Renderer : {status} backend={backend} fallback={fallback} zero_copy={zc} erreurs={nerr}".format(
        status="OK" if renderer_ok else "ÉCHEC",
        backend=metrics["renderer"]["backend"] or "n/a",
        fallback=metrics["renderer"]["fallback"] or "n/a",
        zc=metrics["renderer"]["zero_copy"] or "n/a",
        nerr=len(errors),
    )
)
if metrics["renderer"]["line"]:
    summary.append(f"  log : {metrics['renderer']['line']}")
if errors:
    for error in errors[:5]:
        summary.append(f"  erreur : {error}")
summary.append(
    f"Layer SurfaceFlinger : #{metrics['layer']['id'] or '?'} {metrics['layer']['name']}".rstrip()
)
summary.append(f"Processus : pid {metrics['process']['pid'] or 'n/a'} · top thread : top_threads.txt")
for label_prefix in ("brush", "pan", "zoom"):
    for rec in records:
        if rec.get("test") != label_prefix:
            continue
        if rec.get("skipped"):
            summary.append(f"  {rec['label']} run {rec['run']} : ignoré ({rec.get('reason', '?)')})")
            continue
        summary.append(
            "  {label} run {run} : frames={frames} durée={dur}ms avg_fps={fps} | "
            "<=9ms={le9}% (n={len9}) 10-18ms={mid}% (n={nmid}) >18ms={jank}% (n={njank}) | "
            "max_bin={maxb}ms x{maxn} | dropped_delta={drop}".format(
                label=rec["label"], run=rec["run"], frames=rec["frames"],
                dur=rec["duration_ms"], fps=fmt_num(rec.get("average_fps"), 1),
                le9=fmt_num(rec.get("le9_pct"), 2), len9=rec["le9_ms"],
                mid=fmt_num(rec.get("ms10_18_pct"), 2), nmid=rec["ms10_18"],
                jank=fmt_num(rec.get("gt18_pct"), 2), njank=rec["gt18_ms"],
                maxb=rec.get("max_bin_ms") if rec.get("max_bin_ms") is not None else "n/a",
                maxn=rec.get("max_bin_frames", 0),
                drop=rec.get("dropped_frames_delta", 0),
            )
        )
summary.append(
    f"Mémoire : TOTAL PSS {fmt_num(pss_mib, 1)} MiB ({pss_kb if pss_kb is not None else 'n/a'} kB) · "
    f"TOTAL RSS {fmt_num(rss_mib, 1)} MiB"
)
if warnings:
    summary.append("Avertissements :")
    for warning in warnings:
        summary.append(f"  - {warning}")
if critical:
    summary.append("ÉCHECS CRITIQUES :")
    for reason in critical:
        summary.append(f"  - {reason}")
summary.append(f"Statut : {'OK' if not critical else 'ÉCHEC'}")

summary_text = "\n".join(summary) + "\n"
(out / "summary.txt").write_text(summary_text, encoding="utf-8")
print(summary_text, end="")
PY

printf '\nRapport : %s\n' "$OUT/metrics.json"
if (( CRITICAL == 1 && NO_FAIL == 0 )); then
  exit 1
fi
exit 0
