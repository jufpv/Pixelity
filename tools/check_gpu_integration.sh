#!/usr/bin/env bash
# Contrôle ciblé de l'intégration GPU M9 (P9) avec repli CPU.
#
# Vérifie l'intégration GPU M9 (P9) avec repli CPU :
#   - formatage + clippy + tests Rust ciblés ;
#   - build de la bibliothèque hôte FFI et tests Dart M9/FFI ;
#   - moteur wgpu headless et feature `gpu` du pont FFI.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

section() {
  printf '\n\033[1m== %s ==\033[0m\n' "$1"
}

section "Rust — formatage"
(cd "$ROOT/core" && cargo fmt --all -- --check)

section "Rust — clippy ciblé"
(cd "$ROOT/core" && cargo clippy -p pixelity-app -p pixelity-ffi --all-targets -- -D warnings)

section "Rust — tests pixelity-app et pixelity-ffi"
(cd "$ROOT/core" && cargo test -p pixelity-app -p pixelity-ffi)

section "Rust — bibliothèque hôte FFI"
(cd "$ROOT/core" && cargo build -p pixelity-ffi)

section "Flutter — tests M9 et FFI"
(cd "$ROOT/ui" && flutter test test/m9_gpu_test.dart test/ffi_session_test.dart)

section "Rust — moteur GPU et feature gpu"
(cd "$ROOT/core" && cargo test -p pixelity-render-gpu --quiet)
(cd "$ROOT/core" && cargo test -p pixelity-ffi --features gpu --quiet)
