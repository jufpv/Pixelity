# Pixelity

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
| M6 — I/O et persistance | ✅ |
| M7 — Vecteur et texte | ✅ |
| M8 — Retouche assistée | 🟡 intégré sur hôte, limites ciblées |
| M9 — Parité, performance, accessibilité | ⬜ |
| M10 — Portage macOS | ⬜ |
| M11 — Intégration IA locale (facultative) | 🔵 ultérieur |

## Aperçu

| Accueil | Éditeur (tablette) |
|---|---|
| ![Accueil](docs/screenshots/01-accueil.png) | ![Éditeur large](docs/screenshots/02-editeur-large.png) |

| Éditeur (téléphone) | Réglages | Effets | Couleur |
|---|---|---|---|
| ![Éditeur téléphone](docs/screenshots/03-editeur-phone.png) | ![Réglages](docs/screenshots/04-reglages.png) | ![Effets](docs/screenshots/05-effets.png) | ![Couleur](docs/screenshots/06-couleur.png) |

En-tête bord à bord (barre d'état Android + document + zoom dynamique), panneau flottant unique à droite (calques, réglages, effets…) en verre (flou d'arrière-plan, fermables) au-dessus d'un canevas plein cadre — voir [`docs/adr/0009-panneaux-flottants.md`](docs/adr/0009-panneaux-flottants.md).

Captures générées par le code de l'application (`PIXELITY_SCREENSHOTS=1 flutter test --update-goldens test/screenshots_test.dart`).

**M6 est livré** : import réel JPEG/PNG/WebP/TIFF/HEIC (EXIF, orientation, ICC ; HEIC décodé via `heif-oxide`), export réel PNG/JPEG/WebP sans perte/TIFF, format natif `.imgn` 1.0 sans perte, autosave WAL avec reprise après crash, SAF et partage Android, pont FFI **0.6.0**. Chiffres clés hôte (Apple M4, `--release`, rapport [`docs/benchmarks/M6-io.md`](docs/benchmarks/M6-io.md)) : décodage JPEG 12 MP **29,12 ms** médiane (budget 1,5 s, marge 98,1 %) et décodage + tuiles **41,23 ms** ; export 12 MP composition + JPEG q0,9 **186,08 ms** (budget 800 ms, marge 76,7 %) ; aller-retour `.imgn` 12 MP **190,96 ms** écriture / **27,17 ms** lecture, 2,88 Mo, 192 tuiles restituées à l'identique (50 331 648 octets). Limites assumées et détail dans [`docs/M6.md`](docs/M6.md).

**M7 est livré** : formes vectorielles (10 formes), plume et plume libre, édition de nœuds et de poignées, opérations booléennes, texte façonné par `cosmic-text`/`swash` avec **20 polices OFL embarquées**, formatage, texte sur tracé et conversion en contour, styles de calque non destructifs (contour, ombres portées, remplissage uni ou dégradés), rendu CPU par assets et extension additive du format `.imgn` 1.0, pont FFI **0.7.0**. Vérifié localement par **564 tests Rust** et **128 tests Flutter** réussis (+6 captures ignorées), incluant 35 tests FFI Dart ; aucun benchmark dédié M7 (les DoD « 60 fps » d'édition de nœuds et « ±1 px » sur les 20 polices ne sont pas mesurés) et pas de validation sur appareil Android. Limites assumées et détail dans [`docs/M7.md`](docs/M7.md).

**M8 est intégré sur hôte (audit après fusion `bc51d9a`, 2026-12-16 ; limites ciblées restantes)** : pile d'effets non destructive **Rust+FFI+Dart+UI** (31 effets linéaires prémultipliés alignés sur les formules, API tuilée avec halo testée sur 31 effets ≤ 1 niveau, `EffectInstance` par calque, prépass avant opacité/masque/transformation/fusion, commandes ajout/édition/toggle/réordonnancement/suppression/rastérisation, contrôles par instance, historique/undo/redo coalescé, `.imgn`/WAL, cache d'assets renderer, panneau Effets avec pile et presets EFF-10 propres mono-effet) ; actions automatiques **AIM-01/02/03/05** intégrées session/FFI/Dart/UI (amélioration par réglages M5 non destructifs, détourage par masque doux annulable, recadrage/redressement affine non destructif, super-résolution Lanczos-3 ×1,5..×4 avec garde 100 MP, serveur refusé et undo/redo exacts) ; débruitage bilatéral (Rapide 3×3, Qualité/IA locale 5×5), débanding Sobel+3×3+TPDF splitmix64 global et super-résolution M5 réécrits avec contrat `tile_halo`/`apply_buffer_at` ; retouche cœur PatchMatch 7×7/5 itérations avec modes Objet/Réparation/Correcteur et clone `CloneSource`/`aligned`/`sampleAll`. Vérifié sur `bc51d9a` : **124 tests Rust ciblés M8** (`cargo test --workspace` : 697 verts) et **39 tests Flutter M8** (`flutter test` : 247 verts + 6 captures ignorées ; `flutter analyze` sans problème). **Limites restantes explicites** : contrat halo **non branché dans `render.rs`** (calques de réglage spatiaux tuilés sans halo/origine), retouche source/aligned/sampleAll **non transmise depuis `session.rs`** (source automatique, nouvelle instance par geste), `retouche/repair` **3 591 ms > 2 s** dans la campagne 12 MP (à confirmer/optimiser), prépass effets plein buffer (`apply_effect_tiled` non branché renderer, RSS ≈ 646 Mio `gaussian`), rastérisation raster seulement, presets EFF-10 mono-effet sans entrée « Preset — <nom> », `displace` sans carte, effets 12 MP hôte OK (`bokeh` **959,5 ms**, `oil` **324,3 ms**, `gaussian` 375,8 ms, `twirl` 104,7 ms) mais défauts seuls/mono-thread, brosses dodge/burn/sharpen/soften/saturate non mesurées, pas de golden PNG ni de mesure Android. Détail honnête et reste à faire dans [`docs/M8.md`](docs/M8.md), [`docs/clean-room/JOURNAL-M8.md`](docs/clean-room/JOURNAL-M8.md) et [`docs/benchmarks/M8-cpu.md`](docs/benchmarks/M8-cpu.md).

## Documents

- [`docs/PLAN.md`](docs/PLAN.md) — plan directeur : phases, jalons, budget de performance, risques
- [`docs/M2.md`](docs/M2.md) — rapport du jalon M2 : squelette Rust, pont FFI, acteur, vérifications
- [`docs/M3.md`](docs/M3.md) — rapport du jalon M3 : document, tuiles, composition, historique, viewport
- [`docs/M4.md`](docs/M4.md) — rapport du jalon M4 : sélections, pinceau/gomme, recadrage, transformations
- [`docs/M5.md`](docs/M5.md) — rapport du jalon M5 : couleur linéaire et profils ICC, 18 réglages, calques de réglage, presets, avant/après, histogramme
- [`docs/M6.md`](docs/M6.md) — rapport du jalon M6 : codecs réels et EXIF/HEIC, conteneur `.imgn`, WAL/autosave, SAF/partage Android, pont FFI 0.6.0
- [`docs/M7.md`](docs/M7.md) — rapport du jalon M7 : formes/plume/nœuds/booléennes, texte et 20 polices OFL, texte sur tracé, styles de calque, `.imgn` additif, pont FFI 0.7.0
- [`docs/M8.md`](docs/M8.md) — rapport d'état M8 (audit après fusion `bc51d9a`, 2026-12-16) : pile d'effets, actions automatiques, retouche, tests et limites restantes
- [`docs/benchmarks/M3-composition.md`](docs/benchmarks/M3-composition.md) — mesures de composition 12 MP
- [`docs/benchmarks/M4-outils.md`](docs/benchmarks/M4-outils.md) — mesures du trait de pinceau (120 Hz) et de la composition
- [`docs/benchmarks/M5-couleur.md`](docs/benchmarks/M5-couleur.md) — mesures des réglages (preview 30 fps, 12 MP) et validation ΔE00
- [`docs/benchmarks/M6-io.md`](docs/benchmarks/M6-io.md) — mesures I/O 12 MP : ouverture JPEG, export JPEG, aller-retour `.imgn` sans perte
- [`docs/benchmarks/M8-cpu.md`](docs/benchmarks/M8-cpu.md) — mesures CPU M8 12 MP (effets optimisés : bokeh 959 ms, oil 324 ms ; réparation 3 591 ms > 2 s ; retouche/auto)
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — architecture hexagonale, crates, FFI, rendu, persistance
- [`docs/adr/0001-pont-rust-flutter.md`](docs/adr/0001-pont-rust-flutter.md) — décision du pont `flutter_rust_bridge` v2
- [`docs/adr/0025-codecs-images-metadonnees-heic.md`](docs/adr/0025-codecs-images-metadonnees-heic.md) — codecs images, métadonnées, orientation et HEIC (M6)
- [`docs/adr/0026-format-imgn-zip-versionne.md`](docs/adr/0026-format-imgn-zip-versionne.md) — format natif `.imgn` ZIP versionné et tuiles brutes `.imgnr` (M6)
- [`docs/adr/0027-autosave-wal-et-reprise.md`](docs/adr/0027-autosave-wal-et-reprise.md) — autosave WAL et reprise après crash (M6)
- [`docs/adr/0028-saf-partage-android-et-io-flutter.md`](docs/adr/0028-saf-partage-android-et-io-flutter.md) — SAF, partage Android et échange d'octets Flutter (M6)
- [`docs/adr/0029-modele-vectoriel-rasterisation-cpu.md`](docs/adr/0029-modele-vectoriel-rasterisation-cpu.md) — modèle vectoriel pur et rastérisation CPU par assets (M7)
- [`docs/adr/0030-texte-cosmic-swash-polices-ofl.md`](docs/adr/0030-texte-cosmic-swash-polices-ofl.md) — texte `cosmic-text`/`swash`, polices OFL embarquées (M7)
- [`docs/adr/0031-styles-calque-non-destructifs.md`](docs/adr/0031-styles-calque-non-destructifs.md) — styles de calque non destructifs : contour, ombres, remplissage (M7)
- [`docs/adr/0032-edition-noeuds-performance-booleennes.md`](docs/adr/0032-edition-noeuds-performance-booleennes.md) — édition de nœuds côté Flutter, cibles 60 fps et booléennes `i_overlay` (M7)
- [`docs/clean-room/JOURNAL-M6.md`](docs/clean-room/JOURNAL-M6.md) — journal de preuves clean-room M6
- [`docs/clean-room/JOURNAL-M7.md`](docs/clean-room/JOURNAL-M7.md) — journal de preuves clean-room M7
- [`docs/clean-room/JOURNAL-M8.md`](docs/clean-room/JOURNAL-M8.md) — journal de preuves clean-room M8 (avec audit d'état du 2026-12-16)
- [`docs/FEATURES.md`](docs/FEATURES.md) — inventaire fonctionnel priorisé (matrice de parité)
- [`docs/clean-room/PROTOCOL.md`](docs/clean-room/PROTOCOL.md) — règles clean-room et journal de preuves
- [`docs/reference/CAPTURE.md`](docs/reference/CAPTURE.md) — collecte et exploitation des captures de référence
- [`docs/PARITY.md`](docs/PARITY.md) — tableau de bord de parité (à générer aux jalons)

## Structure cible

```
core/                Workspace Rust (cœur hexagonal)
  pixelity-core/       Domaine pur : document, calques, tuiles, couleur/profils, réglages, histogramme, composition, historique, sélections, pinceau, recadrage, modèle vectoriel, texte, styles
  pixelity-app/        Cas d'usage + ports (traits), `SessionArchive`, port `DocumentJournal`, gestes transactionnels, recadrage, transformations, réglages/profils, commandes vecteur/texte/styles
  pixelity-render-cpu/ Adaptateur de rendu de référence (déterministe), rastérisation vectorielle/texte/styles, 20 polices OFL, goldens et benchmarks
  pixelity-render-gpu/ Adaptateur de rendu temps réel (wgpu)
  pixelity-io/         Codecs réels PNG/JPEG/WebP/TIFF + HEIC (heif-oxide), EXIF/orientation/ICC, conteneur `.imgn` 1.0 (champs M7 additifs), journal WAL
  pixelity-color/      Gestion couleur (profils ICC, conversions lcms2, validation ΔE00)
  pixelity-ffi/        Pont Flutter (flutter_rust_bridge, contrat 0.7.0 : export réel, `.imgn`, ouverture d'octets, stockage/reprise WAL, vecteur/texte/styles)
  pixelity-bench/      Mesures de latence du cœur et benchmarks
  tests/golden/      Corpus et images attendues
ui/                  Application Flutter (Android d'abord)
  lib/               core · features · ui
  lib/src/rust/      Bindings Dart générés par flutter_rust_bridge
  lib/data/          FfiSession, MockSession, PlatformIo (canal natif Android)
  lib/features/editor/ Canevas, outils vectoriels/texte, panneaux (dont Texte et Styles)
  rust_builder/      Intégration Gradle (cargokit) de la crate FFI
  android/           Projet Android (NDK, SAF + FileProvider)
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
