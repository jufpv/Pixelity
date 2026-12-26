# Pixelity

Éditeur d'images par calques pour **macOS** et **Android**.
Cœur métier en **Rust** (architecture hexagonale), interface en **Flutter**.

## État

| Jalon | État |
|---|---|
| M1 — Interface complète (Flutter, session locale) | ✅ |
| M2 — Squelette Rust + pont FFI | ✅ |
| M3 — Domaine document, tuiles, composition, undo | ✅ |
| M4 — Outils de base (sélection, pinceau, recadrage) | ✅ |
| M5 — Couleur et réglages | ✅ |
| M6 — I/O et persistance | ✅ |
| M7 — Vecteur et texte | ✅ |
| M8 — Effets, retouche et automatisation | ✅ intégré et testé sur hôte |
| M9 — Rendu GPU, performance, accessibilité et finition | 🟡 en cours — GPU/zéro-copie validés sur Fold 8, mesures Android complètes et parité 141/141 restantes |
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

### M6 — I/O, formats et persistance

Import réel JPEG/PNG/WebP/TIFF/HEIC (EXIF, orientation, ICC ; HEIC décodé via `heif-oxide`), export réel PNG/JPEG/WebP sans perte/TIFF/SVG, ICC du profil de sortie embarqué PNG/JPEG/WebP/TIFF, format natif `.pixelity` (hérité du schéma `.imgn` 1.0) sans perte (ICC brut, calques/champs PSD additifs), legacy `.imgn` converti sans transformation pixel, autosave WAL avec reprise après crash, SAF et partage Android, pont FFI **0.7.0**. Enregistrer réécrit l'URI système d'un projet enregistré, Enregistrer sous demande toujours un emplacement (désactivé pour un temporaire), les récents enregistrés ne stockent que leur emplacement et les temporaires restent dans le stockage interne avec avertissement ; le retour d'un projet temporaire propose de l'enregistrer ou de le supprimer. Le nom du projet est synchronisé avec le nom du fichier et peut être modifié via Renommer. Mesures hôte (Apple M4, `--release`, rapport [`docs/benchmarks/M6-io.md`](docs/benchmarks/M6-io.md)) : décodage JPEG 12 MP **29,12 ms** médiane (budget 1,5 s), décodage + tuiles **41,23 ms** ; export 12 MP composition + JPEG q0,9 **186,08 ms** (budget 800 ms) ; aller-retour `.pixelity` 12 MP **190,96 ms** écriture / **27,17 ms** lecture. Détails et limites dans [`docs/M6.md`](docs/M6.md).

### M7 — Vecteur, texte et styles

Formes vectorielles (10 formes), plume et plume libre, édition de nœuds et de poignées, opérations booléennes, texte façonné par `cosmic-text`/`swash` avec **20 polices OFL embarquées**, formatage, texte sur tracé et conversion en contour, styles de calque non destructifs (contour, ombres portées, remplissage uni ou dégradés), rendu CPU par assets et extension additive du format `.pixelity` (hérité `.imgn` 1.0), pont FFI **0.7.0**. Vérifié par la suite Rust (`cargo test --workspace`) et Flutter (`flutter test`), incluant les tests FFI Dart. Détails et limites dans [`docs/M7.md`](docs/M7.md).

### M8 — Effets, retouche et automatisation

Pile d'effets non destructive **Rust + FFI + Dart + UI** (31 effets linéaires prémultipliés, `EffectInstance` par calque, contrôles par instance, historique/undo/redo coalescé, `.pixelity`/WAL, panneau Effets avec pile et presets EFF-10 propres mono-effet) ; actions automatiques **AIM-01/02/03/05** intégrées session/FFI/Dart/UI (amélioration par réglages M5 non destructifs, détourage par masque doux annulable, recadrage/redressement affine non destructif, super-résolution Lanczos-3 ×1,5..×4 avec garde 100 MP et undo/redo exacts) ; débruitage bilatéral, débanding Sobel+TPDF, super-résolution M5, retouche PatchMatch 7×7/5 itérations (modes Objet/Réparation/Correcteur) et clonage (`CloneSource`, `aligned`, `sampleAll`). La campagne hôte 12 MP courante tient les budgets M8 (31/31 effets et 11/11 cas de retouche sous 2 s). Limites restantes : `displace` sans carte, presets EFF-10 mono-effet, rastérisation raster seulement, absence de golden PNG et de mesure Android. Détails dans [`docs/M8.md`](docs/M8.md) et [`docs/benchmarks/M8-cpu.md`](docs/benchmarks/M8-cpu.md).

### M9 — GPU, performance et finitions

Moteur `pixelity-render-gpu` (`wgpu`) **actif par défaut** avec repli CPU automatique sur hôte et diagnostic `RendererDiagnostics` ; sur Android, affichage strictement GPU avec surface zéro-copie (`TextureRegistry`/`SurfaceProducer` → `wgpu::Surface`, présentation directe sans readback). Couverture GPU : calques raster, masques, transformations affines, groupes isolés, texte/vecteur/styles/effets prépassés, 27 modes de fusion, réglages ponctuels par LUT ; profils non sRGB, réglages spatiaux et masque racine restent en repli CPU. Halo CPU branché dans `render.rs`, source de clone/`aligned`/`sampleAll` transmis par `session.rs`, retouche sous 2 s sur hôte. Accessibilité (contraste AA, focus visible, cibles ≥ 48 dp), catalogue FR/EN/ES, préférences persistées, tests téléphone/paysage/tablette/safe area et robustesse import. Mesures Android réelles, soak 8 h, parité ΔE00 stricte CPU/GPU sur 20 documents et clôture 141/141 restent ouvertes. Voir [`docs/M9.md`](docs/M9.md), [`docs/GPU.md`](docs/GPU.md), [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md), [`docs/M9-GPU.md`](docs/M9-GPU.md) et [`docs/PARITY.md`](docs/PARITY.md).

### Phase 1.5 — Compatibilité PSD (prérequis terminés, convertisseur non livré)

Phase 1.5 **close** (P0-1..P0-4, PP.1–PP.6) : la revue de sortie est réalisée et le jalon « Go convertisseur » est **validé**. Le **convertisseur PSD est partiellement livré** (2026-12-26) : export PSD RGB/RGBA 8 bits RLE avec proxies texte/vecteur/remplissage/raster stylé et calques de réglage aplatis + rapport d'avertissements, import PSD v1 8/16 bits RVB/gris/indexé/CMJN avec conversions couleur/profondeur tracées, fallback image fusionnée, remplissages couleur unis `SoCo` et dégradés `GdFl` linéaire/radial natifs, réglages Inversion `nvrt`, Niveaux `levl`, Balance couleur `blnc`, Teinte/Saturation `hue2`, Courbes `curv`, Vibrance `vibA`, Noir & blanc `blwh`, Mélangeur `mixr`, Exposition `expA`, Postérisation `post` et Seuil `thrs` natifs, rapport structuré, politiques Strict/Visual/Auto et confirmation/rapport UI, branchés FFI/UI/Android. Restent à faire : modes avancés `GdFl` (angulaire/réfléchi/losange, autres interpolations, bruit), bake natif texte/vecteur/réglages/effets PSD, PSB/32 bits/Lab/ICC CMJN ; P3.5 partiel (fixture psd-tools, mutations/fuzzing déterministe, benchmark 12 MP).

- **PP.1 — ICC/couleur** : ICC brut persistant dans `.pixelity`, conversion d'un ICC arbitraire vers sRGB à l'import, export vers un ICC cible brut arbitraire, injection ICC PNG/JPEG/WebP/TIFF, corpus ΔE00 élargi.
- **PP.2 — réglages PSD** : contrôles structurés `psd.curves.*`, `psd.levels.*`, `psd.hsl.*`, `psd.mixer.*`, `psd.colorBalance.*`, `psd.bw.*` rendus CPU/LUT GPU avec éditeurs UI dédiés (`psd_adjustment_editors.dart`), goldens `pp2_psd_*` et presse-papiers `psd.*`.
- **PP.3 — sémantique de calque PSD** : `fill_opacity`, `clipping`, densité/plume/inversion/lien/désactivation du masque, verrouillages multiples persistés et rendus CPU/GPU (clipping CPU et GPU ; `fill_opacity` séparée des styles/effets).
- **PP.4 — remplissages et masques vectoriels** : calques `LayerKind::Fill` + masque vectoriel (`vector_mask`) avec éditeur `FillLayerEditor`, rendu CPU/GPU et export SVG ; masque vectoriel générique appliqué aux calques non-`Fill` (densité/plume/inversion/désactivation) et export SVG des masques.
- **PP.5 — styles, texte riche et vecteurs enrichis** : `LayerStyle` étendu (contours multiples `strokes`, ombres internes, lueurs externe/interne, biseau, satin, remplissage uni/linéaire/radial) rendu CPU/GPU hérité et panneau Styles ; `RichTextControls` pour les surcharges `characterRuns`/`paragraphRuns` par plage UTF-16 depuis les fenêtres Police/Graisse ; `VectorData.fills`/`strokes` multiples et `PathStroke.opacity` avec rendu CPU multi-remplissages/multi-contours, export SVG multi-`<path>` et DTO/FRB/Dart. Tests dédiés `pp5_extended_styles` (8), `extended_styles_test` (2), `rich_text_ui_test` (6), `pp5_enriched_vectors` (4), `enriched_vectors`, `imgn`, `svg_masks`, parités GPU `parite_styles_etendus`/`parite_vecteurs_enrichis`. Limites : motifs/pattern non modélisés (repli proxy/avertissement convertisseur), SVG n'exporte pas les styles, satin/biseau procéduraux approximatifs, styles de groupe non appliqués, texte riche sans sélection canvas réelle, UI d'édition multi-fills/strokes pas encore complète.
- **PP.6 — sortie** : ADR-0036/0037 rédigées, docs et matrice synchronisées (`FEATURES.md` §15, `PARITY.md` généré depuis `tools/parity_status.json`).

Voir [`docs/adr/0036-format-natif-pixelity-et-convertisseur-psd.md`](docs/adr/0036-format-natif-pixelity-et-convertisseur-psd.md), [`docs/adr/0037-convertisseur-import-psd-et-politique-conversion.md`](docs/adr/0037-convertisseur-import-psd-et-politique-conversion.md) et la matrice de capacités dans [`docs/FEATURES.md`](docs/FEATURES.md).

## Documents

- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — architecture hexagonale, crates, FFI, rendu, persistance
- [`docs/M2.md`](docs/M2.md) — squelette Rust, pont FFI, acteur, vérifications
- [`docs/M3.md`](docs/M3.md) — document, tuiles, composition, historique, viewport
- [`docs/M4.md`](docs/M4.md) — sélections, pinceau/gomme, recadrage, transformations
- [`docs/M5.md`](docs/M5.md) — couleur linéaire et profils ICC, 20 réglages, calques de réglage, presets, avant/après, histogramme
- [`docs/M6.md`](docs/M6.md) — codecs réels et EXIF/HEIC, conteneur `.pixelity` (schéma `.imgn` 1.0, legacy converti), WAL/autosave, SAF/partage Android, pont FFI 0.7.0
- [`docs/M7.md`](docs/M7.md) — formes/plume/nœuds/booléennes, texte et 20 polices OFL, texte sur tracé, styles de calque, `.pixelity` additif, pont FFI 0.7.0
- [`docs/M8.md`](docs/M8.md) — pile d'effets, actions automatiques, retouche, tests et limites
- [`docs/M9.md`](docs/M9.md) — rapport d'état du jalon M9
- [`docs/GPU.md`](docs/GPU.md) — spécification technique du backend GPU et du transport zéro-copie
- [`docs/M9-GPU.md`](docs/M9-GPU.md) — intégration GPU M9 : sélection, repli CPU et chemin zéro-copie
- [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md) — budgets, mesures hôte, architecture du chemin interactif et campagne Android
- [`docs/PARITY.md`](docs/PARITY.md) — tableau de bord de l'inventaire fonctionnel (généré)
- [`docs/FEATURES.md`](docs/FEATURES.md) — inventaire fonctionnel priorisé
- [`docs/ANDROID.md`](docs/ANDROID.md) — build, signature et intégration Android
- [`docs/benchmarks/M3-composition.md`](docs/benchmarks/M3-composition.md) — mesures de composition 12 MP
- [`docs/benchmarks/M4-outils.md`](docs/benchmarks/M4-outils.md) — mesures du trait de pinceau et de la composition
- [`docs/benchmarks/M5-couleur.md`](docs/benchmarks/M5-couleur.md) — mesures des réglages et validation ΔE00
- [`docs/benchmarks/M6-io.md`](docs/benchmarks/M6-io.md) — mesures I/O 12 MP et aller-retour `.pixelity` (schéma `.imgn` 1.0)
- [`docs/benchmarks/M8-cpu.md`](docs/benchmarks/M8-cpu.md) — mesures CPU M8 12 MP
- [`docs/benchmarks/M9-performance.md`](docs/benchmarks/M9-performance.md) — campagne consolidée M9
- [`docs/benchmarks/M9-gpu-drag.md`](docs/benchmarks/M9-gpu-drag.md) — glisser de calque GPU vs CPU
- [`docs/benchmarks/M9-android.md`](docs/benchmarks/M9-android.md) — campagne Android
- [`docs/adr/`](docs/adr/README.md) — décisions d'architecture
- [`docs/adr/0001-pont-rust-flutter.md`](docs/adr/0001-pont-rust-flutter.md) — pont `flutter_rust_bridge` v2
- [`docs/adr/0025-codecs-images-metadonnees-heic.md`](docs/adr/0025-codecs-images-metadonnees-heic.md) — codecs images, métadonnées, orientation et HEIC
- [`docs/adr/0026-format-imgn-zip-versionne.md`](docs/adr/0026-format-imgn-zip-versionne.md) — format natif `.pixelity` (schéma `.imgn` 1.0) ZIP versionné, tuiles brutes `.imgnr`, convertisseur factice `.imgn` → `.pixelity`
- [`docs/adr/0027-autosave-wal-et-reprise.md`](docs/adr/0027-autosave-wal-et-reprise.md) — autosave WAL et reprise après crash
- [`docs/adr/0028-saf-partage-android-et-io-flutter.md`](docs/adr/0028-saf-partage-android-et-io-flutter.md) — SAF, partage Android et échange d'octets Flutter
- [`docs/adr/0029-modele-vectoriel-rasterisation-cpu.md`](docs/adr/0029-modele-vectoriel-rasterisation-cpu.md) — modèle vectoriel pur et rastérisation CPU par assets
- [`docs/adr/0030-texte-cosmic-swash-polices-ofl.md`](docs/adr/0030-texte-cosmic-swash-polices-ofl.md) — texte `cosmic-text`/`swash`, polices OFL embarquées
- [`docs/adr/0031-styles-calque-non-destructifs.md`](docs/adr/0031-styles-calque-non-destructifs.md) — styles de calque non destructifs
- [`docs/adr/0032-edition-noeuds-performance-booleennes.md`](docs/adr/0032-edition-noeuds-performance-booleennes.md) — édition de nœuds et booléennes
- [`docs/adr/0033-retouche-classique-m8-et-effets.md`](docs/adr/0033-retouche-classique-m8-et-effets.md) — retouche classique M8 et effets
- [`docs/adr/0034-rendu-gpu-wgpu-et-zero-copie-android.md`](docs/adr/0034-rendu-gpu-wgpu-et-zero-copie-android.md) — rendu GPU `wgpu` et zéro-copie Android
- [`docs/adr/0035-exception-unsafe-surface-android.md`](docs/adr/0035-exception-unsafe-surface-android.md) — exception `unsafe` pour la surface Android
- [`docs/adr/0036-format-natif-pixelity-et-convertisseur-psd.md`](docs/adr/0036-format-natif-pixelity-et-convertisseur-psd.md) — format natif `.pixelity` et convertisseur PSD (Phase 1.5 close, gate validé, export PSD minimal partiel livré)
- [`docs/adr/0037-convertisseur-import-psd-et-politique-conversion.md`](docs/adr/0037-convertisseur-import-psd-et-politique-conversion.md) — import PSD → `.pixelity` et politique de conversion destructive (gate validé, parseur/import PSD v1 partiels livrés, rapport/politique restant à faire)
- [`docs/analysis/specs/`](docs/analysis/specs/) — spécifications fonctionnelles détaillées

## Structure

```
core/                Workspace Rust (cœur hexagonal)
  pixelity-core/       Domaine pur : document (ICC brut), calques (Fill, vector_mask, clipping, fill_opacity, masques, verrouillages), tuiles, couleur/profils, réglages (dont contrôles PSD structurés), histogramme, composition, historique, sélections, pinceau, recadrage, modèle vectoriel, texte, styles
  pixelity-app/        Cas d'usage + ports (traits), `SessionArchive`, port `DocumentJournal`, gestes transactionnels, recadrage, transformations, réglages/profils, commandes vecteur/texte/styles/fill
  pixelity-render-cpu/ Adaptateur de rendu CPU déterministe, rastérisation vectorielle/texte/styles/fill, 20 polices OFL, goldens et benchmarks
  pixelity-render-gpu/ Adaptateur de rendu temps réel (`wgpu`, clipping/opacité de remplissage/masques, LUT des réglages PSD)
  pixelity-io/         Codecs réels PNG/JPEG/WebP/TIFF + HEIC (heif-oxide), EXIF/orientation/ICC (injection ICC), SVG import/export, conteneur `.pixelity` (legacy `.imgn` converti), journal WAL
  pixelity-color/      Gestion couleur (profils ICC, conversions lcms2 dont ICC arbitraire, validation ΔE00)
  pixelity-ffi/        Pont Flutter (flutter_rust_bridge, contrat 0.7.0 : export réel avec ICC, `.pixelity` (legacy `.imgn` converti), ouverture d'octets/SVG, stockage/reprise WAL `autosave.pixelity.wal`, vecteur/texte/styles/fill, viewport GPU)
  pixelity-bench/      Mesures de latence du cœur et benchmarks
ui/                  Application Flutter (Android d'abord, macOS à venir)
  lib/               core · features · ui
  lib/src/rust/      Bindings Dart générés par flutter_rust_bridge
  lib/data/          FfiSession, MockSession, PlatformIo (canal natif Android), surface zéro-copie
  lib/features/editor/ Canevas, outils vectoriels/texte, panneaux (dont Texte et Styles)
  rust_builder/      Intégration Gradle (cargokit) de la crate FFI
  android/           Projet Android (NDK, SAF + FileProvider, surface zero-copy)
docs/                Architecture, rapports de jalons, spécifications, ADR, benchmarks
tools/               Outillage (génération de parité, comparaison, benchmarks, build Android)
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
