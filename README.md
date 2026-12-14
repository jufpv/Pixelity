# ImagIN

Éditeur d'images par calques, **clean-room**, destiné à macOS et Android.
Cœur métier en **Rust** (architecture hexagonale), interface en **Flutter**.

> **Périmètre de référence** : les capacités de *Pixelmator Pro* (Apple, macOS 26 / iPadOS 26),
> réimplémentées de façon indépendante à partir de documentation publique et d'observations.
> Aucun code, asset, police, format binaire ou marque de Pixelmator / Apple n'est réutilisé.

## État

| Jalon | État |
|---|---|
| Phase 0 — Cadrage, protocole clean-room, référentiel | ✅ |
| M1 — Interface complète (Flutter, session locale) | ✅ |
| M2 — Squelette Rust + pont FFI | ✅ |
| M3 — Domaine document, tuiles, composition, undo | ✅ |
| M4 — Outils de base (sélection, pinceau, recadrage) | ✅ |
| M5 — Couleur et réglages | ✅ |
| M6 — I/O et persistance | ⬜ |
| M7 — Vecteur et texte | ⬜ |
| M8 — Retouche assistée | ⬜ |
| M9 — Parité, performance, accessibilité | ⬜ |
| M10 — Portage macOS | ⬜ |

## Aperçu

| Accueil | Éditeur (tablette) |
|---|---|
| ![Accueil](docs/screenshots/01-accueil.png) | ![Éditeur large](docs/screenshots/02-editeur-large.png) |

| Éditeur (téléphone) | Réglages | Effets | Couleur |
|---|---|---|---|
| ![Éditeur téléphone](docs/screenshots/03-editeur-phone.png) | ![Réglages](docs/screenshots/04-reglages.png) | ![Effets](docs/screenshots/05-effets.png) | ![Couleur](docs/screenshots/06-couleur.png) |

En-tête bord à bord (barre d'état Android + document + zoom dynamique), panneau flottant unique à droite (calques, réglages, effets…) en verre (flou d'arrière-plan, fermables) au-dessus d'un canevas plein cadre — voir [`docs/adr/0009-panneaux-flottants.md`](docs/adr/0009-panneaux-flottants.md).

Captures générées par le code de l'application (`IMAGIN_SCREENSHOTS=1 flutter test --update-goldens test/screenshots_test.dart`).

## Documents

- [`docs/PLAN.md`](docs/PLAN.md) — plan directeur : phases, jalons, budget de performance, risques
- [`docs/M2.md`](docs/M2.md) — rapport du jalon M2 : squelette Rust, pont FFI, acteur, vérifications
- [`docs/M3.md`](docs/M3.md) — rapport du jalon M3 : document, tuiles, composition, historique, viewport
- [`docs/M4.md`](docs/M4.md) — rapport du jalon M4 : sélections, pinceau/gomme, recadrage, transformations
- [`docs/M5.md`](docs/M5.md) — rapport du jalon M5 : couleur linéaire et profils ICC, 18 réglages, calques de réglage, presets, avant/après, histogramme
- [`docs/benchmarks/M3-composition.md`](docs/benchmarks/M3-composition.md) — mesures de composition 12 MP
- [`docs/benchmarks/M4-outils.md`](docs/benchmarks/M4-outils.md) — mesures du trait de pinceau (120 Hz) et de la composition
- [`docs/benchmarks/M5-couleur.md`](docs/benchmarks/M5-couleur.md) — mesures des réglages (preview 30 fps, 12 MP) et validation ΔE00
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — architecture hexagonale, crates, FFI, rendu, persistance
- [`docs/adr/0001-pont-rust-flutter.md`](docs/adr/0001-pont-rust-flutter.md) — décision du pont `flutter_rust_bridge` v2
- [`docs/FEATURES.md`](docs/FEATURES.md) — inventaire fonctionnel priorisé (matrice de parité)
- [`docs/clean-room/PROTOCOL.md`](docs/clean-room/PROTOCOL.md) — règles clean-room et journal de preuves
- [`docs/reference/CAPTURE.md`](docs/reference/CAPTURE.md) — collecte et exploitation des captures de référence
- [`docs/PARITY.md`](docs/PARITY.md) — tableau de bord de parité (à générer aux jalons)

## Structure cible

```
core/                Workspace Rust (cœur hexagonal)
  imagin-core/       Domaine pur : document, calques, tuiles, couleur/profils, réglages, histogramme, composition, historique, sélections, pinceau, recadrage
  imagin-app/        Cas d'usage + ports (traits), gestes transactionnels, recadrage, transformations, réglages/profils
  imagin-render-cpu/ Adaptateur de rendu de référence (déterministe), goldens et benchmarks
  imagin-render-gpu/ Adaptateur de rendu temps réel (wgpu)
  imagin-io/         Décodage/encodage, formats
  imagin-color/      Gestion couleur (profils ICC, conversions lcms2, validation ΔE00)
  imagin-ffi/        Pont Flutter (flutter_rust_bridge, contrat 0.5.0)
  imagin-bench/      Mesures de latence du cœur et benchmarks
  tests/golden/      Corpus et images attendues
ui/                  Application Flutter (Android d'abord)
  lib/               core · features · ui
  lib/src/rust/      Bindings Dart générés par flutter_rust_bridge
  rust_builder/      Intégration Gradle (cargokit) de la crate FFI
  android/           Projet Android (NDK)
docs/                Plan, architecture, spécifications, ADR
reference/           Captures et matériel de référence — gitignored
tools/               Outillage (capture, comparaison, benchmarks)
```

## Build Android

```bash
./tools/build_apk.sh --split-per-abi     # APK signés (arm64, armv7, x86_64)
./tools/build_apk.sh                     # APK universel
```

Signature, keystore, vérification et installation : [`docs/ANDROID.md`](docs/ANDROID.md).
Les APK et leurs empreintes sont déposés dans `dist/` (non versionné).

## Prérequis

- Rust stable récent + `rustup target add aarch64-linux-android x86_64-linux-android`
- Flutter stable + Android SDK/NDK
- `cargo-ndk`, `flutter_rust_bridge_codegen`
- macOS 14+ pour le développement, un appareil Android ou un émulateur API 31+

## Avertissement

Projet indépendant, non affilié à Apple. « Pixelmator » est une marque d'Apple ;
elle n'est utilisée ici que pour désigner la référence fonctionnelle analysée, jamais
comme nom de produit, dans l'UI ou dans la communication.
