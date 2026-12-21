#!/usr/bin/env bash
# Supprime les caches et artefacts de build régénérables de Pixelity.
#
#   ./tools/clean.sh          # caches de build uniquement (Rust, Flutter, IDE)
#   ./tools/clean.sh --dist   # ajoute le contenu de dist/ (APK/AAB/SHA256SUMS)
#
# Ne touche jamais aux clés de signature, aux fichiers de configuration locaux
# ni aux dépendances versionnées.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CLEAN_DIST=0
for arg in "$@"; do
  case "$arg" in
    --dist) CLEAN_DIST=1 ;;
    -h|--help)
      sed -n '1,8p' "$0"
      exit 0
      ;;
    *)
      printf 'Option inconnue : %s\n' "$arg" >&2
      exit 2
      ;;
  esac
done

cd "$ROOT"

paths=(
  core/target
  tools/compare/rust_session/target
  ui/build
  ui/.dart_tool
  ui/android/.gradle
  ui/android/.kotlin
  ui/macos/Pods
  ui/macos/Flutter/ephemeral
  ui/.flutter-plugins-dependencies
  ui/rust_builder/.dart_tool
  ui/rust_builder/cargokit/build_tool/.dart_tool
  ui/rust_builder/cargokit/build_tool/build
  ui/.idea
  ui/pixelity.iml
  ui/android/pixelity_android.iml
)

for path in "${paths[@]}"; do
  if [[ -e "$path" ]]; then
    printf 'Suppression de %s\n' "$path"
    rm -rf -- "$path"
  fi
done

if [[ "$CLEAN_DIST" -eq 1 && -d dist ]]; then
  printf 'Suppression du contenu de dist/\n'
  find dist -mindepth 1 -maxdepth 1 -exec rm -rf -- {} +
fi

printf 'Nettoyage terminé.\n'
