#!/usr/bin/env bash
# Contrôle ciblé de l'intégration GPU M9 (P9) avec repli CPU.
#
# Vérifie le worktree SANS la branche m9-gpu-core (feature `gpu` désactivée) :
#   - formatage + clippy + tests Rust ciblés ;
#   - build de la bibliothèque hôte FFI et tests Dart M9/FFI ;
#   - si le crate imagin-render-gpu expose déjà GpuRenderer, tente aussi
#     `cargo check -p imagin-ffi --features gpu` (sinon signale la limite).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

section() {
  printf '\n\033[1m== %s ==\033[0m\n' "$1"
}

section "Rust — formatage"
(cd "$ROOT/core" && cargo fmt --all -- --check)

section "Rust — clippy ciblé"
(cd "$ROOT/core" && cargo clippy -p imagin-app -p imagin-ffi --all-targets -- -D warnings)

section "Rust — tests imagin-app et imagin-ffi"
(cd "$ROOT/core" && cargo test -p imagin-app -p imagin-ffi)

section "Rust — bibliothèque hôte FFI"
(cd "$ROOT/core" && cargo build -p imagin-ffi)

section "Flutter — tests M9 et FFI"
(cd "$ROOT/ui" && flutter test test/m9_gpu_test.dart test/ffi_session_test.dart)

if grep -q "pub struct GpuRenderer" "$ROOT/core/imagin-render-gpu/src/lib.rs"; then
  section "Rust — feature gpu (imagin-render-gpu présent)"
  (cd "$ROOT/core" && cargo check -p imagin-ffi --features gpu)
else
  section "Feature gpu — en attente de la branche m9-gpu-core"
  echo "imagin-render-gpu n'expose pas encore GpuRenderer : compilation --features gpu reportée."
fi
