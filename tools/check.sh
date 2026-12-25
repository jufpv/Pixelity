#!/usr/bin/env bash
# Porte de qualité M6 pour Pixelity.
#
# Vérifie, dans l'ordre :
#   1. formatage, clippy et tests du workspace Rust ;
#   2. goldens et tests de composition (inclus dans cargo test) ;
#   3. budgets de performance : composition 8 calques 12 MP, trait de pinceau
#      120 Hz, réglages M5 (preview slider 30 fps, application pleine
#      résolution 12 MP) et E/S M6 (ouverture 12 MP < 1,5 s, export JPEG
#      qualité 0,9 12 MP < 800 ms, aller-retour .pixelity sans perte) avec --bench ;
#   4. build de la bibliothèque hôte du pont FFI ;
#   5. analyse statique et tests Flutter (MockSession, UI) ;
#   6. test d'intégration FFI si la bibliothèque et le test existent.
#
# Usage :
#   ./tools/check.sh
#   ./tools/check.sh --bench
#   PIXELITY_FFI_LIB=/chemin/libpixelity_ffi.dylib ./tools/check.sh
#
# Compatible macOS et Linux. N'effectue aucun build Android.
BENCH=0
for arg in "$@"; do
  case "$arg" in
    --bench) BENCH=1 ;;
    *) ;;
  esac
done
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

section() {
  printf '\n\033[1m== %s ==\033[0m\n' "$1"
}

fail() {
  printf '\033[31merreur : %s\033[0m\n' "$1" >&2
  exit 1
}

command -v cargo >/dev/null 2>&1 || fail "cargo introuvable (installer Rust stable)."
command -v flutter >/dev/null 2>&1 || fail "flutter introuvable (installer Flutter stable)."

# --- 1. Rust -----------------------------------------------------------------
section "Rust — formatage (cargo fmt)"
(
  cd "$ROOT/core"
  cargo fmt --all -- --check
)

section "Rust — clippy (warnings = erreurs)"
(
  cd "$ROOT/core"
  cargo clippy --workspace --all-targets -- -D warnings
)

section "Rust — tests"
(
  cd "$ROOT/core"
  cargo test --workspace
)

if [[ "$BENCH" == "1" ]]; then
  section "Rust — composition 8 calques 12 MP (release, budget 120 ms)"
  (
    cd "$ROOT/core"
    cargo run -p pixelity-render-cpu --release --example compose_bench -- --budget-ms 120
  )
  section "Rust — trait de pinceau 2048² à 120 Hz (release, budget 8,33 ms/échantillon)"
  (
    cd "$ROOT/core"
    cargo run -p pixelity-render-cpu --release --example stroke_bench -- --budget-ms 8.33
  )
  section "Rust — réglages M5 : preview 30 fps et pleine résolution 12 MP (release, budgets 33,33 ms / 300 ms)"
  (
    cd "$ROOT/core"
    cargo run -p pixelity-render-cpu --release --example adjustment_bench -- --preview-budget-ms 33.33 --full-budget-ms 300
  )
  section "Rust — E/S M6 : ouverture et export 12 MP, aller-retour .pixelity (release, budgets 1500 ms / 800 ms)"
  (
    cd "$ROOT/core"
    cargo run -p pixelity-io --release --example io_bench -- --decode-budget-ms 1500 --export-budget-ms 800
  )
fi

if command -v cargo-deny >/dev/null 2>&1; then
  section "Rust — licences, avis et sources (cargo deny)"
  (
    cd "$ROOT/core"
    cargo deny check
  )
else
  section "Rust — cargo deny (facultatif)"
  echo "cargo-deny absent — installer avec 'cargo install cargo-deny --locked' pour l'exécuter."
fi

# --- 2. Bibliothèque hôte ----------------------------------------------------
case "$(uname -s)" in
  Darwin) HOST_LIB="$ROOT/core/target/debug/libpixelity_ffi.dylib" ;;
  Linux)  HOST_LIB="$ROOT/core/target/debug/libpixelity_ffi.so" ;;
  *)      HOST_LIB="" ;;
esac

section "Rust — bibliothèque hôte du pont FFI"
(
  cd "$ROOT/core"
  cargo build -p pixelity-ffi
)
if [[ -n "$HOST_LIB" && -f "$HOST_LIB" ]]; then
  printf 'bibliothèque : %s\n' "$HOST_LIB"
else
  printf 'bibliothèque hôte non trouvée (attendu : %s)\n' "${HOST_LIB:-plateforme inconnue}"
fi

# --- 3. Flutter --------------------------------------------------------------
section "Flutter — dépendances"
(
  cd "$ROOT/ui"
  flutter pub get
)

section "Flutter — analyse statique"
(
  cd "$ROOT/ui"
  flutter analyze
)

section "Flutter — tests (MockSession, UI)"
(
  cd "$ROOT/ui"
  flutter test
)

# --- 4. Test FFI -------------------------------------------------------------
FFI_LIB="${PIXELITY_FFI_LIB:-}"
if [[ -z "$FFI_LIB" && -n "$HOST_LIB" && -f "$HOST_LIB" ]]; then
  FFI_LIB="$HOST_LIB"
fi

section "Flutter — test d'intégration FFI"
if [[ ! -f "$ROOT/ui/test/ffi_session_test.dart" ]]; then
  echo "test ui/test/ffi_session_test.dart absent — étape ignorée."
elif [[ -z "$FFI_LIB" || ! -f "$FFI_LIB" ]]; then
  echo "PIXELITY_FFI_LIB non défini et lib hôte introuvable — étape ignorée."
  echo "définir PIXELITY_FFI_LIB=/chemin/vers/libpixelity_ffi.{dylib,so} pour l'exécuter."
else
  (
    cd "$ROOT/ui"
    PIXELITY_FFI_LIB="$FFI_LIB" flutter test test/ffi_session_test.dart
  )
fi

printf '\n\033[32mPorte M6 : toutes les vérifications disponibles sont passées.\033[0m\n'
