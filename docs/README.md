# Documentation technique — Pixelity

Présentation de l'application et guide de démarrage : [`../README.md`](../README.md).

## Architecture, spécifications et état

| Document | Contenu |
|---|---|
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | Architecture hexagonale, crates, pont FFI, rendu, persistance |
| [`FEATURES.md`](FEATURES.md) | Inventaire fonctionnel priorisé |
| [`PARITY.md`](PARITY.md) | Tableau de bord de la parité fonctionnelle (généré) |
| [`GPU.md`](GPU.md) | Spécification du backend GPU et du transport zéro-copie Android |
| [`PERFORMANCE.md`](PERFORMANCE.md) | Budgets de performance, mesures hôte et campagne Android |
| [`ANDROID.md`](ANDROID.md) | Build, signature, vérification et intégration Android |
| [`M9.md`](M9.md) | État du jalon M9 (GPU, performance, accessibilité, finition) |
| [`M9-GPU.md`](M9-GPU.md) | Intégration GPU M9 : sélection, repli CPU, chemin zéro-copie |

## Jalons

- [`M2.md`](M2.md) — squelette Rust, pont FFI, acteur de session
- [`M3.md`](M3.md) — document, tuiles, composition, historique, viewport
- [`M4.md`](M4.md) — sélections, pinceau/gomme, recadrage, transformations
- [`M5.md`](M5.md) — couleur linéaire, profils ICC, réglages, presets, histogramme
- [`M6.md`](M6.md) — codecs, `.pixelity`, WAL/autosave, SAF et partage Android
- [`M7.md`](M7.md) — vecteurs, texte et styles de calque
- [`M8.md`](M8.md) — effets, retouche classique et automatisation
- [`M9.md`](M9.md) — parité, performances et finition

## Décisions d'architecture (ADR)

Index complet : [`adr/README.md`](adr/README.md).

## Spécifications fonctionnelles

[`analysis/specs/`](analysis/specs/) regroupe les fiches détaillées par jalon (M4 à M8).

## Mesures et benchmarks

Rapports dans [`benchmarks/`](benchmarks/) :

- [`M3-composition.md`](benchmarks/M3-composition.md), [`M4-outils.md`](benchmarks/M4-outils.md),
  [`M5-couleur.md`](benchmarks/M5-couleur.md), [`M6-io.md`](benchmarks/M6-io.md),
  [`M8-cpu.md`](benchmarks/M8-cpu.md)
- [`M9-performance.md`](benchmarks/M9-performance.md), [`M9-gpu-drag.md`](benchmarks/M9-gpu-drag.md),
  [`M9-android.md`](benchmarks/M9-android.md), [`FOLD8.md`](benchmarks/FOLD8.md)
- [`PSD.md`](benchmarks/PSD.md)

## Captures d'écran

[`screenshots/`](screenshots/) contient les captures générées par les tests golden de
l'application. Voir [`screenshots/README.md`](screenshots/README.md) pour la régénération.

## Autres composants

- [`../core/README.md`](../core/README.md) — cœur Rust : rôle des crates et commandes
- [`../ui/README.md`](../ui/README.md) — application Flutter
- [`../tools/README.md`](../tools/README.md) — outillage de parité et de comparaison
- [`../website/README.md`](../website/README.md) — site vitrine et visuels Google Play
- [`../psd_compatibility.md`](../psd_compatibility.md) — analyse de compatibilité PSD
