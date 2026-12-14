# ImagIN

Éditeur d'images par calques, **clean-room**, destiné à macOS et Android.
Cœur métier en **Rust** (architecture hexagonale), interface en **Flutter**.

> **Périmètre de référence** : les capacités de *Pixelmator Pro* (Apple, macOS 26 / iPadOS 26),
> réimplémentées de façon indépendante à partir de documentation publique et d'observations.
> Aucun code, asset, police, format binaire ou marque de Pixelmator / Apple n'est réutilisé.

## État

| Jalon | État |
|---|---|
| Phase 0 — Cadrage, protocole clean-room, référentiel | 🟡 en cours |
| M1 — Squelette Rust + Flutter + CI Android | ⬜ |
| M2 — Domaine document, tuiles, composition, undo | ⬜ |
| M3 — Outils de base (sélection, pinceau, recadrage) | ⬜ |
| M4 — Couleur et réglages | ⬜ |
| M5 — I/O et persistance | ⬜ |
| M6 — Vecteur et texte | ⬜ |
| M7 — Retouche assistée | ⬜ |
| M8 — Parité, performance, accessibilité | ⬜ |
| M9 — Portage macOS | ⬜ |

## Documents

- [`docs/PLAN.md`](docs/PLAN.md) — plan directeur : phases, jalons, budget de performance, risques
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — architecture hexagonale, crates, FFI, rendu, persistance
- [`docs/FEATURES.md`](docs/FEATURES.md) — inventaire fonctionnel priorisé (matrice de parité)
- [`docs/clean-room/PROTOCOL.md`](docs/clean-room/PROTOCOL.md) — règles clean-room et journal de preuves
- [`docs/reference/CAPTURE.md`](docs/reference/CAPTURE.md) — collecte et exploitation des captures de référence
- [`docs/PARITY.md`](docs/PARITY.md) — tableau de bord de parité (à générer aux jalons)

## Structure cible

```
core/                Workspace Rust (cœur hexagonal)
  imagin-core/       Domaine pur : document, calques, couleur, historique
  imagin-app/        Cas d'usage + ports (traits)
  imagin-render-cpu/ Adaptateur de rendu de référence (déterministe)
  imagin-render-gpu/ Adaptateur de rendu temps réel (wgpu)
  imagin-io/         Décodage/encodage, formats
  imagin-color/      Gestion couleur (ICC)
  imagin-ffi/        Pont Flutter (flutter_rust_bridge)
  tests/golden/      Corpus et images attendues
ui/                  Application Flutter (Android d'abord)
  lib/               core · features · ui
  android/           Projet Android (NDK)
docs/                Plan, architecture, spécifications, ADR
reference/           Captures et matériel de référence — gitignored
tools/               Outillage (capture, comparaison, benchmarks)
```

## Prérequis

- Rust stable récent + `rustup target add aarch64-linux-android x86_64-linux-android`
- Flutter stable + Android SDK/NDK
- `cargo-ndk`, `flutter_rust_bridge_codegen`
- macOS 14+ pour le développement, un appareil Android ou un émulateur API 31+

## Avertissement

Projet indépendant, non affilié à Apple. « Pixelmator » est une marque d'Apple ;
elle n'est utilisée ici que pour désigner la référence fonctionnelle analysée, jamais
comme nom de produit, dans l'UI ou dans la communication.
