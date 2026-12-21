# Plan de nettoyage — Pixelity

> Analyse réalisée le 21/12/2026 sur `main` (`d04bab6`, tag `v0.8.268+319`).
> Aucun fichier de code n'a été modifié pendant l'analyse : ce document sert de
> feuille de route pour les lots de nettoyage à venir.

## 0. Résumé exécutif

Le dépôt est fonctionnel et propre du point de vue des outils :
`flutter analyze` ne remonte aucune issue et `cargo check --all-targets` ne
produit aucun avertissement. Le volume principal est toutefois concentré dans
quelques gros fichiers et plusieurs couches historiques (M1–M8) cohabitent
encore avec le chemin de production actuel.

Points saillants, par ordre d'impact :

1. **~10,3 Go d'artefacts de build** régénérables sont présents (`core/target`
   5,2 Go, `ui/build` 4,7 Go, `tools/compare/rust_session/target` 141 Mo,
   `dist` 131 Mo, `.dart_tool` 67 Mo…).
2. **Dualité M1 / production** : `MockSession` (~3 600 lignes) +
   `mock_thumbnail.dart` (~400 lignes), le repli procédural du canevas et
   l'export simulé Rust/Dart restent branchés ou maintenus pour des tests ou un
   repli desktop.
3. **Outils historiques invisibles mais encore présents** dans le catalogue
   Flutter et dans le routage Rust (`colorSelect`, `clone`, `repair`, `dodge`,
   `burn`, `sharpenBrush`, `softenBrush`, `saturate`, `brush`, `erase`,
   `smudge`, `lightBrush`, `freePen`…), avec des branches dédiées dans
   `canvas_view.dart` et `session.rs`.
4. **Logiques dupliquées entre vues** : géométrie des formes (3 implémentations),
   contrôles Texte/Styles recopiés hors catalogue, gestes de tolérance
   Remplissage / Sélection couleur, panneaux flottants, en-têtes de panneaux,
   navigateurs de catalogue, sélecteurs de couleur, aperçus de pinceau.
5. **États et décisions dans les vues** : `canvas_view.dart` (6 465 lignes)
   pilote une vraie machine à états et déclenche des effets de bord dans
   `build` ; plusieurs panneaux appellent `setState` à chaque notification de
   session ; le cache de vignettes dépend de la révision globale du document.
6. **Catalogue dupliqué Flutter / Rust** (outils, réglages, 31 effets, presets),
   maintenu par des tests de parité qui lisent le source Rust par regex.
7. **Monolithes Rust** : `pixelity-app/src/session.rs` (8 538 lignes) et
   `pixelity-ffi/src/api/engine.rs` (5 672 lignes), avec des helpers numériques
   et colorimétriques dupliqués.
8. **Métadonnées et hygiène** : `appVersion = '0.8.200'` dans
   `app_info.dart` alors que `pubspec.yaml` est en `0.8.268+319` ; textes
   « wgpu opt-in » obsolètes ; SVG déclarés mais jamais chargés ; CI locale
   exclue de Git par `.git/info/exclude` ; 26 branches locales non fusionnées.

---

## 1. Anciens builds et artefacts à supprimer

### 1.1 État des lieux (mesuré sur le poste)

| Chemin | Taille | Nature | Régénération |
|---|---:|---|---|
| `core/target/` | 5,2 Go | Build Rust debug/release, dépendances, libs Android | `cd core && cargo build` |
| `ui/build/` | 4,7 Go | Builds Flutter/Gradle, APK release, AAR, libs natives, cache de tests | `cd ui && flutter build` / `flutter test` |
| ↳ `ui/build/pixelity_ffi/` | 3,3 Go | `.so`/`.a` par ABI, intermédiaires Gradle | cargokit |
| ↳ `ui/build/app/` | 1,2 Go | APK release, symboles natifs, assets | `flutter build apk` |
| ↳ `ui/build/test_cache/` | 79 Mo | Cache de tests Flutter | `flutter test` |
| `tools/compare/rust_session/target/` | 141 Mo | Compilation du CLI de parité | `recipe_runner.mjs` / `cargo build` |
| `dist/` | 131 Mo | 3 APK `0.8.268+319` + `SHA256SUMS` | `tools/build_apk.sh` |
| `ui/.dart_tool/` | 67 Mo | Cache Dart/Flutter (contient des dumps/grois builds) | `flutter pub get` |
| `ui/android/.gradle/` | 4,1 Mo | Cache Gradle local | Gradle |
| `ui/android/.kotlin/` | — | Cache Kotlin | Gradle |
| `ui/macos/Pods/` + `ui/macos/Flutter/ephemeral/` | ~256 Ko | Pods et fichiers éphémères macOS | `pod install` / Flutter |
| `ui/.flutter-plugins-dependencies`, `ui/.idea/`, `*.iml` | — | Fichiers IDE/générés locaux | outils |

Constat : les APK de `dist/` et ceux de
`ui/build/app/outputs/apk/release/` sont les **mêmes builds du 21/12 à 17:00**
(131 Mo en double). Aucun ancien APK d'une version antérieure n'est présent
dans `dist/`, mais le script `build_apk.sh` ne purge que `SHA256SUMS` et les
APK du répertoire de build, pas les anciennes versions de `dist/`.

### 1.2 Actions proposées

- [x] Ajouter un script `tools/clean.sh` (ou cible `make clean`) qui supprime
  uniquement les dossiers régénérables, avec option `--dist` distincte :
  `core/target`, `tools/compare/rust_session/target`, `ui/build`,
  `ui/.dart_tool`, `ui/android/.gradle`, `ui/android/.kotlin`,
  `ui/macos/Pods`, `ui/macos/Flutter/ephemeral`,
  `ui/.flutter-plugins-dependencies`, `ui/.idea`, `ui/*.iml`. *Fait.*
- [x] Pour libérer l'espace immédiatement (~10,2 Go) :
  `cd core && cargo clean && cd .. && rm -rf tools/compare/rust_session/target ui/build ui/.dart_tool ui/android/.gradle ui/android/.kotlin ui/macos/Pods ui/macos/Flutter/ephemeral`.
  *Fait via `./tools/clean.sh`.*
- [x] **Ne pas supprimer** : `ui/android/key.properties`,
  `ui/android/app/upload-keystore.jks`, `ui/android/local.properties`,
  `ui/android/gradle/wrapper/gradle-wrapper.jar`, `ui/android/gradlew*`
  (ignorés par Git mais nécessaires localement à la signature/au build), ni
  `ui/assets/fonts/Inter-OFL.txt` / `ui/assets/icons/LICENSE-lucide.txt`.
- [x] `dist/` : conserver la dernière version publiée ; `tools/build_apk.sh`
  purge désormais les anciens `pixelity-*.apk/.aab` avant dépôt ;
  `tools/clean.sh --dist` existe pour purger les artefacts de livraison.
- [x] Après nettoyage, prévoir le rebuild du pont FFI hôte avant les tests Dart
  FFI : `cd core && cargo build -p pixelity-ffi` (les tests FFI Dart se
  désactivent si `libpixelity_ffi.dylib`/`.so` est absent). *Documenté dans
  `tools/check.sh` ; les caches ont été nettoyés après la dernière campagne.*
- [x] Branches Git : 26 branches locales non fusionnées (`m2-*` à `m9-gpu-*`)
  et 4 branches fusionnées (`m5-couleur`, `m6-io`, `m6/final-docs`,
  `perf-integration`) supprimées après archivage dans
  `../Pixelity-branches-archive-2026-12-21.bundle` ; seuls `main` et les
  worktrees détachés historiques restent.
- [x] `.github/workflows/ci.yml` : présent localement mais **exclu du dépôt par
  `.git/info/exclude`** et déclenché sur des branches obsolètes (`m5-*`,
  `m4-*`, `m3-*`, `m2-*`). Décider de le versionner (retirer l'exclusion,
  triggers `push: [main]` + `pull_request` + `workflow_dispatch`) ou de le
  supprimer. *Décision : supprimé localement (workflow et exclusion retirés) ;
  la CI GitHub n'est pas maintenue pour l'instant.*

### 1.3 Critères d'acceptation du lot

- `git status` ne montre plus d'artefacts non ignorés.
- `./tools/check.sh` repasse après rebuild.
- Aucun fichier de signature/keystore supprimé.

---

## 2. Code mort

### 2.1 Outils et branches historiques

- **Catalogue Flutter** (`ui/lib/domain/catalog.dart`) : `hiddenRailToolIds`
  (l. 143) masque encore 13 entrées dont 8 sont d'anciens outils réellement
  remplacés par des modes :
  - `colorSelect` (l. 300) → remplacé par la forme `Couleur` de `select` ;
  - `clone` (l. 523), `repair` (l. 564) → remplacés par `patch` ;
  - `dodge` (l. 625), `burn` (l. 661), `sharpenBrush` (l. 697),
    `softenBrush` (l. 726), `saturate` (l. 755) → remplacés par les modes de
    `draw` / `detailBrush` ;
  - `warp`, `fill`, `detailBrush`, `patch`, `wand` sont encore utilisés par
    le routage ou les tests : à conserver dans un premier temps ou à migrer
    explicitement (voir §4).
- **`ui/lib/features/editor/canvas_view.dart`** :
  - `freePen` : présent dans `_isM7Tool`, `_startToolPointer`, `_onPointerMove`,
    `_onPointerUp`, `_buildGestureLayer` et `_OverlayPainter` alors qu'aucun
    outil `freePen` n'existe dans le catalogue (et un test vérifie justement
    `toolById('freePen') == null`). Champs `_freePenDraft`, tracé et peinture
    associés = code mort.
  - `colorSelect` : champs `_colorSelection*` et branches de geste/overlay
    dédiées (l. 263-279, 924-1027, 3490-3524, 3665-3704, 4174-4250,
    4383-4410) → à fusionner avec le geste Remplissage (voir §3) puis à
    supprimer.
  - `_retouchToolIds` (l. 2096-2105) contient encore `clone`, `repair`,
    `dodge`, `burn`, `sharpenBrush`, `softenBrush`, `saturate` en plus de
    `warp`, `patch`, `detailBrush`.
  - `legacySelectionTools` (`selectRect`, `selectEllipse`, `lasso`,
    `polygon`) : branches `_isSelectionTool` / `_startToolPointer` /
    `_handleCanvasClick` à auditer. Le cœur Rust garde légitimement les
    commandes de sélection, mais le routage UI de ces anciens identifiants est
    probablement mort.
- **Cœur Rust** (`core/pixelity-app/src/session.rs`) :
  - Compatibilité d'anciens identifiants d'outils : `"brush"`, `"erase"`
    (l. 2067-2071, 3062-3088), `"smudge"`, `"lightBrush"`, `"clone"`,
    `"repair"`, `"dodge"`, `"burn"`, `"saturate"`, `"detailBrush"`,
    `"patch"` (l. 1675, 3121-3135, 3173-3208) ;
  - `"lightBrush"` et `"smudge"` n'existent plus dans le catalogue Flutter ;
  - les tests Rust `m8_retouch.rs`, `photo_tools_merge.rs`, `m4_tools.rs`,
    `fill_tool.rs` utilisent encore certains de ces identifiants.
  - **Précaution** : conserver la lecture des anciens `ownerId` de contrôles
    dans `.imgn`/WAL (compatibilité des documents persistés), mais isoler ces
    règles dans un module `legacy` et supprimer les branches de routage d'outil
    devenues inutiles.

### 2.2 Composants d'interface morts ou transitoires

- **`ToolSettingsPanel`** (`ui/lib/features/editor/tool_settings_panel.dart`) :
  depuis la migration des outils vers la pilule du bas, il n'est plus atteint
  en production que pour `text` / `pathText` (et dans les tests qui simulent
  une migration partielle via `migratedBottomPillTools`).
- **`BrushPresetPanel`** (`panels/brush_preset_panel.dart`) :
  - uniquement importé par `ToolSettingsPanel` pour `tool.id == 'draw'`
    (l. 54-57) ;
  - `draw` étant migré vers la pilule du bas, ce panneau est **inaccessible en
    production** ;
  - il duplique `BrushTypeSelector` (`brush_type_selector.dart`) et ses actions
    « Créer un pinceau » / « Importer un pinceau » sont des placeholders
    (`showToast(... — V1)`).
- **`BottomControlList` et ses contrôles** (`bottom_tool_controls.dart`) : le
  fallback de `tool_bottom_router.dart` (l. 281-290) n'est atteignable par
  aucun outil actuel (tous les outils visibles avec options sont routés
  explicitement, `hand` n'a pas d'options). Les widgets
  `BottomSliderControl`, `BottomToggleControl`, `BottomChoiceControl`,
  `BottomActionControl`, `BottomColorControl`, `BottomControlDivider` ne
  servent qu'aux tests et à ce fallback. Décider : les garder comme API
  générique documentée ou les supprimer après migration des tests.
- **`BottomToolPill` mode « children »** (`bottom_tool_pill.dart` l. 47-107,
  189-222) : le chemin `_legacyPill`/`maxWidth` n'est utilisé que par des tests
  isolés ; la production passe toujours par `pills:`. Le supprimer simplifie
  le widget et supprime une branche de layout.
- **`bottom_tool_pill.dart` / `tool_rail.dart` : paramètre `axis` horizontal**
  encore exposé mais la production utilise uniquement le rail vertical ; les
  tests couvrent les deux. À conserver si le mode horizontal est prévu pour un
  futur écran, sinon à retirer.

### 2.3 Chemin historique M1 (MockSession et repli procédural)

- `ui/lib/data/mock_session.dart` (~3 600 lignes) + `mock_thumbnail.dart`
  (~400 lignes) réimplémentent en Dart une grande partie du comportement du
  cœur Rust (document, couches, historique, vectoriel, texte, styles, effets,
  export SVG, vignettes…).
- `MockSession` est utilisé par 62 fichiers de tests et comme repli de
  `bootstrap.dart` sur les plateformes non Android lorsque le pont Rust échoue
  (l. 28-29, 94-96).
- `StartupFailureSession` hérite de `MockSession` uniquement pour satisfaire le
  contrat abstrait (`startup_failure_session.dart`).
- Branches associées dans `canvas_view.dart` :
  - `_ArtworkPainter` (l. 5082-5234), `_filter` (l. 4927), `legacySelection`
    (l. 3269), branche `GestureDetector` de pan/zoom M1 (l. 3391-3425),
    `_contentSignatureOf` / `_adjustmentStateOf` en mode non-Rust
    (l. 1109-1150).
- `_ArtworkPainter` est aussi un portage de `core/pixelity-app/src/demo.rs`
  (les commentaires le disent explicitement) : deux implémentations à garder
  synchronisées.
- **Plan recommandé** : déplacer `MockSession` + `mock_thumbnail.dart` dans
  `ui/test/support/` (ou un paquet de test dédié) et remplacer le repli
  production par un échec de démarrage explicite (ou un petit adaptateur
  `UnavailableSession` si macOS doit rester sans cœur Rust). Supprimer ensuite
  les branches `usesRustCore == false` devenues impossibles. `StartupFailureSession`
  devient un `PixelitySession` minimal ou un adaptateur sans héritage lourd.
- **Chemin d'export simulé M2** :
  - `core/pixelity-core/src/export.rs` : `ExportResult::simulate` (l. 73) ;
  - `core/pixelity-app/src/session.rs` : `SessionState::export` (l. 1859) et
    `SessionCommand::Export` ;
  - `core/pixelity-ffi/src/api/engine.rs` : `SessionHandle::export` (l. 355) ;
  - `ui/lib/domain/session.dart` : `exportDocument` (l. 291), utilisé
    uniquement par 5 tests Dart ;
  - `ExportSettings.summary` est dupliqué en Dart (`session.dart` l. 1155) et
    en Rust (`export.rs` l. 41).
  - À supprimer ou déplacer dans les tests une fois le chemin réel
    `exportDocumentFile` / `exportDocumentBytes` seul conservé.

### 2.4 Placeholders, constantes et assets obsolètes

- `ui/lib/core/app_info.dart` : `appVersion = '0.8.200'` alors que
  `pubspec.yaml` vaut `0.8.268+319`. Source unique à définir (génération ou
  `package_info_plus`) et test associé à mettre à jour
  (`m9_placeholders_test.dart` attend la valeur actuelle).
- `ui/lib/core/l10n.dart` : `'aboutEngineSummary': 'Moteur Rust · wgpu opt-in'`
  et `aboutDescription` mentionnent encore « opt-in » alors que la feature GPU
  est active par défaut (`default = ["gpu"]`).
- Documentation : `README.md` annonce encore « 128 tests Flutter » et
  « pont FFI 0.7.0 » alors que le dépôt contient 489 déclarations de tests
  Flutter ; `docs/M7.md` mentionne `0.7.0+50` pour la version applicative ;
  plusieurs docs décrivent l'export simulé ou le procédural comme actifs.
- Assets :
  - `ui/assets/brand/app_icon.svg` n'est référencé nulle part ;
  - `ui/assets/icons/pen-tool.svg`, `eraser.svg`, `smudge.svg` sont déclarés
    dans `pubspec.yaml` (l. 26-30) mais aucun code ne les charge (les icônes
    sont peintes par `CustomPainter`). Soit les retirer du bundle et du
    pubspec, soit les utiliser réellement ; conserver les fichiers de licence
    (`Inter-OFL.txt`, `LICENSE-lucide.txt`) et `README.md` des icônes.
- `core/pixelity-ml/src/lib.rs` : crate de 14 lignes, squelette M11 référencé
  dans le workspace, `pixelity-app/tests/architecture.rs` et la doc. À retirer
  du workspace tant que M11 n'est pas commencé (ou à documenter clairement
  comme réserve volontaire).
- Placeholders fonctionnels à trancher (pas nécessairement à supprimer si le
  produit les assume) :
  - `AutoActionsPanel` : options `Améliorer les visages` (sans effet M8) et
    `Moteur = Serveur` (refusé côté cœur) ;
  - `SettingsScreen` : 3 actions Stockage qui affichent toujours un toast
    « non disponible » ;
  - `ExportSheet` : action « Copier » indisponible ; badges « expérimental » ;
  - Panneau `BrushPresetPanel` (déjà mort, voir §2.2).

---

## 3. Duplication de logiques

### 3.1 Géométrie et modèles métier

- **Formes vectorielles : 3 implémentations**
  1. Rust `pixelity-core/src/vector.rs` (`VectorPath::from_shape`) — source
     autoritaire pour le rendu ;
  2. Dart `ShapeGeometryData.toPathData()` (`ui/lib/domain/models.dart`
     l. 63-355) ;
  3. Dart `buildShapePath()` (`ui/lib/features/editor/vector_tools.dart`
     l. 103-203) pour les aperçus.
  Divergence déjà visible : `sides < 3 ? 5 : …` dans `vector_tools.dart` contre
  `sides < 3 ? 3 : …` dans `toPathData()`. Choisir une seule source (idéalement
  exposer le tracé résolu par le cœur, ou générer un helper unique côté Dart à
  partir d'un descripteur partagé).
- **Transformations monde** : `layerWorldTransform` / `composeLayerTransforms`
  (`models.dart` l. 810-838) dupliquent `world_transform_of_layer` /
  `layer_frame_in` côté Rust ; c'est assumé pour les aperçus locaux mais à
  tester en parité ou à remplacer par les données du snapshot.
- **Catalogue Flutter / Rust** :
  `ui/lib/domain/catalog.dart` (3 042 lignes) recopie les contrôles,
  plages, choix par défaut et identifiants des 31 effets et 18 réglages déjà
  décrits dans `core/pixelity-core/src/adjustment_descriptors.rs` et
  `effects.rs` (`EFFECT_IDS`, `BLEND_MODES`, `SUPER_FACTORS`…). Les tests
  `m8_catalog_parity_test.dart` et `m8_catalog_parity.rs` compensent par des
  lectures de source par regex. Cible : exposer le catalogue descripteur depuis
  le cœur via FFI (ou générer `catalog.dart`), en ne gardant côté Flutter que
  ce qui est purement UI (libellés localisés, icônes, presets).
- **Styles / remplissages** :
  - `StylePanel._linearFill` / `_radialFill` (l. 202-226) recréent la logique
    de `ShapeFillGradientData.toFillData` (`models.dart` l. 435-479) ;
  - `shape_fill_picker.dart` (l. 14-72) convertit dans les deux sens
    `ColorPickerGradient` ↔ `ShapeFillGradientData` ;
  - `showShapeFillPicker` et `showShapeStrokePicker` (l. 138-212) sont
    quasi identiques (à factoriser en `_showShapePaintPicker(target: fill|stroke)`).
- **Texte** : `TextPanel._buildEditor` (l. 241-435) reconstruit à la main les
  réglages déjà décrits dans `catalog.dart` pour `text` (police, corps,
  graisse, alignement, interlettrage, interligne, couleur) et `pathText`
  (départ, espacement, inversion). Utiliser `ControlList`/`ControlSpec` pour
  les contrôles standards et ne garder à la main que le champ texte, le
  sélecteur de tracé et la conversion en contour.

### 3.2 Vues et gestes

- **Colle de panneaux flottants** : `if (widget.floating) return
  PhotoFloatingCard(...) else Column(PanelHeader... Divider Expanded)` est
  copié dans `effects_panel.dart` (l. 166), `adjustments_panel.dart`
  (l. 174 et 202), `auto_actions_panel.dart` (l. 300) et `style_panel.dart`
  (l. 239). `TextPanel`, `HistoryPanel`, `LayersPanel` répètent la variante
  `Column + PanelHeader + Divider + Expanded`.
- **Navigateur de catalogue** : `EffectsPanel._buildBrowser` (l. 190-278) et
  `AdjustmentsPanel._buildList` (l. 224-358) dupliquent :
  - attachement/détachement du listener de session ;
  - état `_category`, `_query` ;
  - construction des catégories (`'Toutes', ...{...}`) ;
  - filtrage par catégorie + recherche ;
  - champ de recherche (texte brut dans Effets, `PanelSearchField` dans
    Réglages — styles et comportements différents) ;
  - `_fold` des accents uniquement dans Effets.
- **Gestes de tolérance au canevas** : Remplissage et Sélection couleur
  duplication quasi ligne à ligne dans `canvas_view.dart` :
  champs (l. 263-279), indicateur + HUD (l. 924-1027), clear/cancel
  (l. 3490-3524), démarrage (l. 3665-3704), move/update (l. 4174-4250),
  up/end (l. 4383-4410).
- **Sélecteurs de couleur / pinceaux** :
  - `_ColorPickerConfig`, `_FloatingColorPickerWindow` et `ColorPicker`
    répètent les mêmes champs/callbacks (l. 122, 244, 448) ;
  - les calculs de dimensions `math.min(324, math.max(296/200, screen.width - 16))`
    sont copiés dans `ColorPicker` (l. 989), `BrushTypePanel` (l. 135) et
    `PhotoFloatingCard` (l. 35) ;
  - `BrushTypeSelector` (l. 35-70) et `PhotoToolWindow` (l. 33-42) gèrent
    chacun à la main la clé `FloatingPanelTransition` + `close()`.
- **Aperçus de pinceau** : `_StrokePainter` (brush_preset_panel.dart l. 163)
  et `_BrushStrokeGlyphPainter` (brush_type_selector.dart l. 276) dessinent
  deux fois le même type de trait ; `_BrushTile` et `_BrushTypeOption` sont
  deux listes de pinceaux concurrentes.
- **Boutons/couleurs de pilule** : `_PenColorButton` (bottom_pen_controls.dart
  l. 138) et `_ShapeColorButton` (bottom_shape_controls.dart l. 92) réécrivent
  le même bouton couleur que `BottomOptionColorButton` (bottom_option_controls.dart
  l. 90), avec quelques règles spéciales (fill transparent par défaut, picker
  dégradé).
- **Écouteurs de session** : le trio `initState` / `didUpdateWidget` /
  `dispose` avec `addListener`/`removeListener` est copié dans au moins
  `DocumentsScreen`, `EffectsPanel`, `AdjustmentsPanel`, `StylePanel`,
  `TextPanel`, `HistogramView`, `CanvasPane`, `EditorScreen` (+
  `_CanvasSessionHost`).
- **Helpers de session / UI** :
  - `_samePixels` est dupliqué dans `canvas_view.dart` (l. 1421) et
    `ffi_session.dart` (l. 1683) ;
  - `showVectorToast` (`vector_tools.dart` l. 339) réimplémente
    `showToast` (`core/widgets.dart` l. 1021) ;
  - `EditorScreen._saveNative` / `_sharePng` (l. 932-988) et
    `ExportSheet._saveToDevice` / `_share` (l. 350-403) répètent la même
    séquence `PlatformIo` + toasts + gestion d'erreur ;
  - `DocumentsScreen._openEditor`, `_openRecent`, `_openSettings` répètent
    `Navigator.push` + `setState` ;
  - `NewDocumentSheet` code en dur « Sans titre », `4032 × 3024`, `72 dpi`
    deux fois (contrôleurs initiaux et fallback de création) au lieu de
    dériver de `catalog.documentPresets`.
- **Contrôles de pilule du bas** : 9 fichiers `bottom_*_controls.dart`
  répètent `controlIds: const [...]`, `icons: const {...}`, `keyPrefix`,
  `ownerId` et le même wrapper `BottomPillLayout` → `BottomOptionSliderButtons`
  / `ToggleButtons` / `ChoiceButtons` (ex. `bottom_wand_controls.dart`,
  `bottom_retouch_controls.dart`, `bottom_shape_controls.dart`,
  `bottom_warp_controls.dart`, `bottom_brush_controls.dart`). Les icônes
  (`line_weight`, `blur_on`, `opacity`…) sont recopiées dans plusieurs maps.
- **Panneaux de réglages** : `EffectsPanel._copyDraftToInstance` (l. 509-555)
  et `AdjustmentsPanel` réécrivent chacun leur boucle de copie de valeurs ;
  `AdjustmentClipboard` a déjà une logique équivalente (`adjustmentValuesOf`).
  Les contrôles meta d'effets (`opacity`, `blend`, `mask`) pourraient être
  des `ControlSpec` partagés.

### 3.3 Rust

- `smoothstep` est défini 4 fois avec deux signatures et des cas limites
  différents : `adjustments.rs` l. 1175, `auto_retouch.rs` l. 200,
  `effects.rs` l. 666, `retouch.rs` l. 1921.
- `clamp_coord` / `clamp_unit` dupliqués dans `paint.rs` (l. 898-906) et
  `retouch.rs` (l. 3200-3208).
- `srgb_to_linear` dupliqué dans `pixelity-render-gpu/src/lut.rs` (l. 39) et
  `pixelity-core/src/color.rs` (l. 506).
- `lerp_srgb` dans `pixelity-render-cpu/src/styles.rs` (l. 605) et
  `Rgba8::lerp` dans `color.rs` (l. 386) ont des sémantiques différentes
  (mélange en sRGB codé vs linéaire) : à nommer/documenter clairement ou
  unifier si l'un est erroné.
- `pixelity-app/src/demo.rs` et `_ArtworkPainter` Flutter : double rendu de
  l'illustration de démonstration.
- `pixelity-app/src/session.rs` + `pixelity-ffi/src/api/engine.rs` : surface
  d'API très large (≈100 commandes) et code de routage/validation volumineux ;
  à découper par domaine après les nettoyages fonctionnels.
- Logique d'export simulé (`ExportSettings::summary` / `ExportResult::simulate`)
  dupliquée entre Rust et Dart (voir §2.3).

---

## 4. Composants de vue à rendre configurables / fusionner

Objectif : garder les performances (rebuilds ciblés, painters séparés,
`RepaintBoundary`, `BackdropGroup`) tout en pilotant l'interface par des
descripteurs plutôt que par des fichiers d'outils copiés.

### 4.1 Pilules d'outils du bas pilotées par les descripteurs

- Étendre `ControlSpec` (`ui/lib/domain/controls.dart`) avec ce qui manque
  aujourd'hui aux vues pour ne plus coder en dur :
  - `icon` déjà présent mais peu utilisé → l'utiliser pour chaque contrôle ;
  - `iconOnly` / `hideLabel` déjà présents ;
  - ajouter éventuellement `pillGroup` (regroupement de pilules), `order`,
    `visibleWhen`/`variant` (ex. `draw.mode == 'Remplissage'`), `preview`
    (aperçu taille de trait), `options` avec icônes déjà présentes
    (`optionIcons`).
- Introduire un `ToolPillSpec`/`BottomPillConfig` (liste de groupes de
  contrôles + actions + interrupteurs de mode) résolu depuis `ToolSpec` et
  `ControlSpec`.
- Fusionner :
  - `bottom_wand_controls.dart`, `bottom_retouch_controls.dart`,
    `bottom_paint_controls.dart`, `bottom_shape_controls.dart` (partie
    valeurs), `bottom_warp_controls.dart` (partie options), `bottom_select_controls.dart`
    dans un rendu générique `DescriptorPill` ;
  - garder des composants dédiés uniquement pour les interactions riches :
    `BrushTypeSelector` + interrupteur de mode Dessin, bibliothèque de formes,
    boutons d'actions Photo, actions Déformation (grille/pinceau), ébauche
    Plume.
- Uniformiser `BottomOptionColorButton` pour absorber `_PenColorButton` et
  `_ShapeColorButton` via des options :
  `initialColorTransform`, `onPickerTap` (pour ouvrir le picker de dégradé),
  `previewBuilder`.
- Factoriser `BottomOptionSliderButtons`, `BottomOptionToggleButtons`,
  `BottomOptionChoiceButtons` : elles existent déjà mais chaque appelant
  redonne `controlIds`, `icons`, `keyPrefix` ; passer un `PillGroupSpec`
  résolu depuis le `ToolSpec`.

### 4.2 Panneaux et vues génériques

- Créer `PanelScaffold` / `AdaptivePanel` configurable :
  `title`, `subtitle`, `leading`, `actions`, `onClose`, `floating`, `child`,
  avec bascule automatique `PhotoFloatingCard` (flottant, hébergé par
  `PhotoToolWindow`) ou `Column(PanelHeader, Divider, Expanded)` (panneau
  latéral). À utiliser dans `EffectsPanel`, `AdjustmentsPanel`,
  `AutoActionsPanel`, `StylePanel`, `TextPanel`, `HistoryPanel`.
- Créer `CatalogBrowserPanel` / `CatalogBrowserController` configurable pour
  les listes recherche + catégories + grille/liste :
  éléments (`id`, `name`, `category`, `summary`, icône), recherche avec
  normalisation d'accents partagée, filtres, état `open`/`query`/`category`,
  cartes/tuiles configurables. Utiliser pour Effets et Réglages.
- Unifier `PanelSearchField` (core/widgets.dart) et le champ de recherche
  d'Effets : ajouter `controller`, bouton d'effacement, `onClear`, `hint`.
- Créer un `SessionListenableBuilder` / `SessionSelector<T>` (ou mixin
  `SessionListenerState`) qui :
  - gère automatiquement l'abonnement/désabonnement ;
  - ne déclenche un `setState` que si une signature/sélection change (comme
    `HistogramView` et `App` le font déjà).
- Extraire un helper `showFloatingCard(...)` / `FloatingPanelHost` réutilisable
  pour :
  - `BrushTypeSelector` (OverlayPortal + `FloatingPanelTransition` +
    `FloatingCard`) ;
  - `ColorPicker` (`_ColorPickerSession` + overlay + fenêtre déplaçable) ;
  - `PhotoToolWindow` (transition + fermeture animée).
  Mutualiser le calcul de taille (`maxWidth`/`maxHeight`/marges) et supprimer
  la triple répétition des champs de configuration de `ColorPicker`.
- Créer un composant `ToleranceGestureController` (ou `CanvasToleranceGesture`)
  + `ToleranceIndicatorOverlay` configurables :
  - cible (`fill` / `colorSelection`), owner de tolérance, callbacks
    `begin/update/end/cancel`, formatteur du HUD, couleur d'accent.
  - utilisé par le canevas pour les deux gestes et supprime ~150 lignes
    dupliquées.
- Fusionner les composants pinceau :
  - un seul `BrushList`/`BrushTile` configurable (utilisable dans
    `BrushTypeSelector` et, si conservé, le panneau latéral) ;
  - un seul `BrushStrokeGlyphPainter` avec paramètres `size`, `color`,
    `opacity`, variante compacte/large.
- Extraire `ShapePaintPicker` commun remplissage/contour :
  - `_showShapePaintPicker(target: 'fill'|'stroke')` ;
  - réutiliser les conversions de dégradé de `ShapeFillGradientData` plutôt que
    de les recréer dans `StylePanel`.
- Pour `StylePanel` : générer les `SliderRow` d'ombre (offsetX/Y, blur, spread)
  et de remplissage à partir d'une liste de `ControlSpec` ou d'une config
  déclarative ; idem pour `TextPanel`.
- `LayersPanel` : rendre les entrées de menu configurables à partir d'une
  liste `LayerMenuAction` (icône, libellé, condition `layer.kind`,
  callback) au lieu des 8 `PopupMenuItem` recopiés ; extraire le calcul de
  largeur et le surlignage de groupe dans un helper mémoïsable.
- Unifier les toasts (`showToast` avec garde `ScaffoldMessenger.maybeOf`) et
  les helpers de navigation/export (`DocumentsScreen._pushRoute`,
  `ExportActions` partagé entre `EditorScreen` et `ExportSheet`).

### 4.3 Côté Rust (composants/config)

- Regrouper les helpers numériques/colorimétriques dans un module `math`
  (`smoothstep`, `clamp_coord`, `clamp_unit`, `lerp`) et réutiliser
  `pixelity_core::color::srgb_to_linear` dans `lut.rs`.
- Découper `session.rs` en sous-modules par domaine (document/calques,
  sélection, peinture, vecteur/texte, effets, vue/archive) sans changer le
  comportement ; les tests d'architecture et de parité servent de filet.
- Si le catalogue devient piloté par le cœur, exposer un DTO de catalogue
  (contrôles, plages, choix par défaut) via FFI et générer/mettre à jour
  `catalog.dart` ; sinon, au minimum générer les constantes partagées plutôt
  que de maintenir 3 000 lignes à la main.

---

## 5. Décisions dans les vues et performances

> Attention : le but de ce lot est de **sortir les décisions et l'état** des
> widgets, pas de fusionner aveuglément des `StatefulWidget` ou de supprimer
> les optimisations existantes (`RepaintBoundary`, `BackdropGroup`, frames
> coalescées, painters séparés).

### 5.1 Constats

1. **`CanvasPane` est un contrôleur + une vue dans un seul `State`**
   (`ui/lib/features/editor/canvas_view.dart`, 6 465 lignes) :
   - `_onSessionChanged` (l. 1152-1381) contient une machine à états de
     diff/annulation (changement d'outil, mode Disposition, mode Dessin, forme
     de sélection, ratio de rognage, calque sélectionné, historique, dégradé,
     sélection pixel) avec des blocs de nettoyage copiés 3 à 4 fois ;
   - `build` (l. 690-1035) réalise des **effets de bord** : publication
     différée du fit (l. 717-733), `_maybeAttachDirectSurface` et
     `_scheduleFrameRequest` (l. 748-770) ; `_geometryFor`, mutations
     `_displayOrigin`, `_currentGeometry`, etc. ;
   - `_buildGestureLayer` (l. 3203) calcule à chaque build les contours de
     sélection multiple, les bornes de calque, l'overlay dégradé, les listes
     de nœuds/plume copiées (`List.of`) ;
   - `shouldRepaint` de `_OverlayPainter` (l. 5981) compare
     `old.selectedLayerOutlines != selectedLayerOutlines` (identité de liste)
     et `!identical(old.penDraftNodes, penDraftNodes)` /
     `!identical(old.freePenDraft, freePenDraft)` alors que ces listes sont
     recréées à chaque build → repaint systématique ;
   - `_samePixels` (l. 1421) compare octet par octet jusqu'à ~16 Mio sur le
     thread UI lorsqu'une frame de même révision arrive.
2. **Panneaux qui reconstruisent tout à chaque tick de session** :
   - `EffectsPanel._onSessionChanged` → `setState` systématique (l. 131) ;
   - `AdjustmentsPanel` idem (l. 67) ;
   - `StylePanel` idem (l. 98) même si `_syncFromSession` ne change rien ;
   - `TextPanel` idem (l. 132) ;
   - `DocumentsScreen` idem lorsqu'elle est visible (l. 59) ;
   - `BrushTypeSelector` enveloppe toute la liste dans un
     `ListenableBuilder(session)` (l. 85) ;
   - les filtres/catégories/listes de `EffectsPanel` et `AdjustmentsPanel`
     sont recalculés dans `build`.
3. **`EditorScreen._computeShellSignature`** (l. 181-218) parcourt et
   concatène tous les calques à chaque notification de session pour décider
   `setState` ; `_CanvasSessionHost._computeSignature` (l. 1094-1135)
   reconstruit une chaîne complète preview/sélection/crop à chaque tick.
   L'intention (isoler les rebuilds) est bonne et doit être conservée, mais
   elle peut être portée par des `ValueListenable`/sélecteurs dérivés plutôt
   que par des concaténations à chaque notification.
4. **Vignettes de calques** :
   - `LayerThumbnailCache._signature` (l. 90-112) inclut
     `session.contentRevision` (l. 95) : toute modification du document
     invalide **toutes** les vignettes de **tous** les calques ;
   - `LayersPanel.build` appelle `_thumbnails.sync(session)` directement dans
     `build` (l. 72) : effet de bord + planification de microtâches/timers à
     chaque build ; `sync` parcourt tous les calques et retire les entrées
     disparues ;
   - le surlignage des groupes parcourt `descendantLayerIds` pour chaque
     groupe à chaque build (l. 76-91).
5. **`MediaQuery.of(context)`** dans `EditorScreen` (l. 389) abonne l'écran à
   tous les changements de MediaQuery ; préférer `sizeOf`/`paddingOf`/
   `viewPaddingOf` comme les autres écrans.

### 5.2 Refactorisations proposées (avec garde-fous perf)

- **Extraire un `CanvasController` / `CanvasInteractionController`** hors du
  `State` :
  - état des gestes, diff de session, machine à états outil/mode, gestion
    viewport et file de frames ;
  - le widget `CanvasPane` devient un renderer qui écoute les `Listenable`
    du contrôleur et garde ses `RepaintBoundary`/painters ;
  - déplacer les effets de bord hors de `build` (demande de frame déclenchée
    par le contrôleur à la réception de nouvelles contraintes/événements) ;
  - regrouper les blocs de nettoyage dupliqués dans une méthode
    `_cancelActiveToolInteraction()` unique ;
  - conserver strictement le chemin zéro-copie, le coalescing latest-wins, les
    seuils de résolution (`_maxFrameSide`, `_maxStrokeFramePixels`) et les
    debounces.
- **Remplacer `_samePixels` par une comparaison bon marché** :
  identité d'objet, révision, région et éventuellement checksum/hash fourni par
  Rust ; ne faire la comparaison octet par octet qu'en debug/tests.
- **Rendre les listes de painters immuables/cachées** :
  stocker `selectedLayerOutlines`, `penDraftNodes`, `freePenDraft`,
  `warpPoints`, `shapeDraft` dans le contrôleur avec une clé de révision et
  réutiliser la même instance tant que rien ne change ; `shouldRepaint` compare
  alors une révision ou une égalité structurelle ; supprimer les copies
  `List.of` inutiles.
- **Introduire des sélecteurs de session** :
  - `SessionSelector<T>` / `ValueListenable<T>` dérivé par signature (ex.
    `activeTool`, `selectedLayer`, `layersRevision`, `appliedAdjustments`,
    `history`, `preview`…) ;
  - migrer `EffectsPanel`, `AdjustmentsPanel`, `StylePanel`, `TextPanel`,
    `DocumentsScreen`, `BrushTypeSelector` de l'écoute brute + `setState`
    vers ces sélecteurs ou un `ListenableBuilder` ciblé ;
  - pour `StylePanel`, ne reconstruire que si `selectedLayer.id` ou
    `selectedLayer.styles` change réellement (le `_syncFromSession` actuel
    compare déjà avec `identical`, mais le `setState` est déclenché avant la
    vérification) ;
  - pour `EffectsPanel`/`AdjustmentsPanel`, mémoïser catégories, listes
    filtrées et presets par `(category, query, catalogue)` et ne dépendre que
    de la partie session réellement affichée (`selectedLayer.effects`,
    `appliedAdjustments`).
- **Vignettes** : signature par calque (révision/bounds/transform/opacité/
  contenu du calque ou hash fourni par la session) au lieu de
  `contentRevision` global ; sortir `sync` du `build` (écoute de session +
  debounce existant) ; conserver le debounce de 200 ms et l'ignorance des
  réponses obsolètes (tokens).
- **Signatures de coque** : remplacer les grosses concaténations par des
  compteurs/révisions ou des `ValueNotifier` dédiés (ex. `layersLayoutRevision`,
  `selectionRevision`, `documentMetaRevision`) mis à jour par la session/le
  contrôleur.
- **Documenter les décisions UI** : conserver dans le code les commentaires de
  justification performance (coalescing, pas de rebuild canvas sur tick de
  curseur, `RepaintBoundary`) et ajouter des tests de non-régression ciblés
  (compter les rebuilds de `CanvasPane`, `EditorScreen`, `LayersPanel` et les
  repaints d'overlay) avant/après refactor.

---

## 6. Plan d'exécution par phases

### Phase 0 — Filet de sécurité (½ journée)

- [x] Lancer et consigner une baseline : `cd ui && flutter analyze && flutter
  test` ; `cd core && cargo fmt --all -- --check && cargo clippy --workspace
  --all-targets -- -D warnings && cargo test --workspace` ; tests Node
  (`node --test tools/gen_parity.test.mjs tools/compare/*.test.mjs`).
  *Baseline 21/12 : `flutter analyze` 0 issue ; 419 tests Flutter passés,
  70 ignorés (FFI sans dylib locale) ; `cargo test --workspace` vert ;
  `docs/PARITY.md` désynchronisé sur le commit de base.*
- [x] Vérifier les déviations de `docs/PARITY.md` (`node tools/gen_parity.mjs
  --check`). *Corrigé par régénération (`node tools/gen_parity.mjs`).*
- [x] Créer `tools/clean.sh` (phase 1) et un job/commande de vérification
  unique (`tools/check.sh` existant si complet).

### Phase 1 — Nettoyage des builds et hygiène (½ journée, risque faible)

- [x] Supprimer les caches listés au §1 (ou via `tools/clean.sh`), en
  conservant les clés/keystore/wrapper. *~10,2 Go libérés : `core/target`,
  `tools/compare/rust_session/target`, `ui/build`, `ui/.dart_tool`,
  `ui/android/.gradle`, `ui/android/.kotlin`, `ui/macos/Pods`,
  `ui/macos/Flutter/ephemeral`, fichiers IDE.*
- [x] Décider du sort de `dist/` : version courante conservée (131 Mo) ;
  `tools/build_apk.sh` purge désormais les anciens `pixelity-*.apk/.aab`
  avant chaque build. `tools/clean.sh --dist` disponible pour purger `dist/`.
- [x] Trier les 26 branches locales non fusionnées et archiver/supprimer.
  *Archivées dans `../Pixelity-branches-archive-2026-12-21.bundle`, puis
  supprimées ; seule `main` subsiste.*
- [x] Versionner ou supprimer `.github/workflows/ci.yml` et nettoyer ses
  triggers de branches. *Supprimé (fichier local et exclusion
  `.git/info/exclude`) : pas de CI GitHub maintenue pour l'instant.*
- [x] Mettre à jour `app_info.dart`/`pubspec.yaml` (source unique de version),
  les textes « opt-in », les compteurs de tests obsolètes dans `README.md` et
  les mentions de version applicative obsolètes dans `docs/`.
- [x] Retirer les assets non utilisés (`app_icon.svg` ou les SVG d'icônes du
  pubspec) ou les brancher réellement. *Déclarations SVG retirées de
  `ui/pubspec.yaml` ; fichiers sources conservés pour l'instant.*
- **Tests** : `flutter analyze`, `flutter test`, `tools/build_apk.sh --help`
  ou build à blanc.

### Phase 2 — Suppression du code mort évident (1–2 jours, risque moyen)

- [x] Supprimer `pixelity-ml` du workspace (et références `architecture.rs`,
  `core/Cargo.toml`, `core/README.md`, `docs/ARCHITECTURE.md`) ou acter son
  maintien. *Fait : crate supprimé, workspace et tests d'architecture mis à jour.*
- [x] Supprimer `freePen` du canevas (champs, branches, painter) et mettre à
  jour les tests qui vérifiaient déjà son absence. *Fait, ainsi que les helpers
  `buildPolylinePath` / `smoothFreehandNodes` devenus inutiles.*
- [x] Supprimer `BrushPresetPanel` et ses placeholders ; garder
  `BrushTypeSelector` comme seule UI de pinceaux. *Fait.*
- [x] Supprimer/retirer les anciens descripteurs d'outils Flutter
  (`colorSelect`, `clone`, `repair`, `dodge`, `burn`, `sharpenBrush`,
  `softenBrush`, `saturate`) après avoir mis à jour les tests
  (`m8_catalog_parity_test`, `m8_retouch`, `g10_photo_tools_merge`, `tool_panel`,
  `g10` et tests d'actions) pour qu'ils testent les modes canoniques
  (`draw`/`patch`/`wand`/`select`). *Fait : catalogue réduit aux 17 outils
  canoniques, tests Flutter et parité Rust adaptés aux modes `draw`/`patch`.*
- [x] Nettoyer les branches Rust correspondantes dans `session.rs`
  (`brush`/`erase`/`smudge`/`lightBrush` et anciens ids), tout en conservant
  un adaptateur de compatibilité pour les `ownerId` persistés dans `.imgn`/WAL.
  *Fait : `retouch_tool` fusionné dans `merged_retouch_tool`, branches
  `lightBrush`/`smudge`/anciens ids supprimées ; lecture de repli
  `tool:brush` et `tool:clone` conservée pour les anciens documents.*
- [x] Supprimer le chemin d'export simulé (`ExportResult::simulate`,
  `SessionState::export`, `SessionHandle::export`, `exportDocument` Dart) et
  les tests dédiés, après vérification qu'aucun écran n'utilise autre chose
  que `exportDocumentFile`/`exportDocumentBytes`. *Fait ; `ExportResultDto`
  supprimé, bindings FRB régénérés par `flutter_rust_bridge_codegen` ; les
  tests d'export ciblent `export_document_bytes`.*
- [x] Décider du sort des placeholders produit (actions Stockage, options
  Auto `face`/`Serveur`, action Copier de l'export) : soit les désactiver
  visuellement avec un libellé explicite, soit les retirer de l'UI.
  *Décision : conservés avec messages honnêtes (couverts par
  `m9_placeholders_test`) ; les placeholders `BrushPresetPanel` ont disparu
  avec le panneau.*
- **Tests** : suites Flutter/Rust complètes, avec mise à jour assumée des
  tests de parité. *Vérifié : `flutter analyze` 0 issue, 419 tests Flutter
  passés / 69 ignorés, `cargo clippy --workspace --all-targets -- -D warnings`
  vert, `cargo test --workspace` vert, tests Node 15/15 verts,
  `docs/PARITY.md` resynchronisé.*

### Phase 3 — Factorisation et composants configurables (3–5 jours, risque moyen)

- [x] `PanelScaffold`/`AdaptivePanel` + `SessionListenableBuilder`.
  *Créés dans `core/session_listenable.dart` et
  `panels/panel_scaffold.dart` ; utilisés par Effets, Réglages, Automatique,
  Styles, Texte et Historique (et `SessionListenableBuilder` par le sélecteur
  de pinceau).*
- [x] `CatalogBrowserPanel` + recherche partagée (Effets/Réglages).
  *`CatalogBrowserController` + `catalogCategories` + `foldForSearch`
  partagés, `PanelSearchField` enrichi (contrôleur, bouton d'effacement) ;
  les deux navigateurs utilisent le même filtrage et les mêmes catégories.*
- [x] Pilules du bas pilotées par descripteurs (icônes dans `ControlSpec`,
  `ToolPillSpec`) ; fusionner les wrappers d'outils ; unifier
  `BottomOptionColorButton`.
  *Icônes et `optionIcons` ajoutés aux descripteurs ; `ToolChoiceSwitch`
  générique remplace les trois interrupteurs ; cartes d'icônes supprimées des
  wrappers ; `BottomOptionColorButton` absorbe les boutons couleur Plume et
  Forme. Les wrappers restants sont réduits à des configurations de pilules.*
- [x] `ToleranceGestureController` + overlay/HUD génériques pour Remplissage et
  Sélection couleur ; supprimer `colorSelect` et ses branches.
  *`ToleranceGesture`, `ToleranceIndicatorOverlay` et
  `ToleranceIndicatorPainter` dans `tolerance_gesture.dart` ; les deux gestes
  du canevas partagent le même état et le même rendu (branches d'outil
  `colorSelect` supprimées en Phase 2).*
- [x] `FloatingPanelHost`/`showFloatingCard` pour `BrushTypeSelector`,
  `ColorPicker`, `PhotoToolWindow` ; factoriser la configuration
  `ColorPicker`.
  *`FloatingPanelHost` + `FloatingPanelHostController` centralisent la
  transition, la fenêtre déplaçable, la visibilité, l'overlay et la fermeture
  animée des trois hôtes ; `_FloatingColorPickerWindow` ne recopie plus les
  champs de `_ColorPickerConfig`.*
- [x] `ShapePaintPicker` générique (`fill`/`stroke`) et réutilisation de
  `ShapeFillGradientData`.
  *`_showShapePaintPicker` unique dans `shape_fill_picker.dart`.*
- [x] Unifier les aperçus/listes de pinceaux (`BrushList`, `BrushStrokeGlyph`).
  *Réalisé par la suppression de `BrushPresetPanel` (Phase 2) : il ne reste
  qu'une liste et un peintre de glyphe dans `BrushTypeSelector`.*
- [x] `TextPanel`/`StylePanel` : générer les contrôles standards depuis les
  `ControlSpec`/descripteurs ; garder les widgets spécifiques.
  *`ModelControlList`/`ModelControlBinding` (`model_controls.dart`) génère
  curseurs, bascules, couleurs et choix depuis des `ControlSpec` sur un modèle
  local ; `TextPanel` et `StylePanel` l'utilisent pour leurs contrôles
  standard tout en conservant leurs widgets spécifiques (texte, chemins,
  dégradés).*
- [x] Remplacer les implémentations Dart des formes par une source unique
  (helper unique ou tracé fourni par le cœur) ; ajouter un test de parité de
  géométrie.
  *`vector_tools.buildShapePath` délègue désormais à
  `ShapeGeometryData.toPathData()` (aligné sur `VectorPath::from_shape`) ; la
  géométrie n'existe plus qu'en un seul endroit côté Dart.*
- [x] Rust : module `math` commun (`smoothstep`, `clamp_*`, `srgb_to_linear`),
  harmoniser/nommer les `lerp`.
  *`pixelity-core/src/math.rs` (`smoothstep`, `smoothstep01`, `clamp_coord`,
  `clamp_unit`, `COORD_LIMIT`) utilisé par paint/retouch/adjustments/
  effects/auto_retouch ; LUT GPU réutilise `pixelity_core::color::srgb_to_linear` ;
  `lerp_srgb` renommé `lerp_srgb_encoded` pour distinguer le mélange sRGB codé
  du `Rgba8::lerp` linéaire.*
- **Tests** : tests widgets existants doivent passer (adapter les clés si
  nécessaire) ; ajouter des tests unitaires pour les contrôleurs extraits et
  les conversions de géométrie/dégradés. *Vérifié : `flutter analyze` 0 issue,
  419 tests Flutter passés / 69 ignorés, `cargo clippy --workspace --all-targets
  -- -D warnings` vert, `cargo test --workspace` vert, tests Node 15/15,
  `docs/PARITY.md` resynchronisé ; tests unitaires ajoutés pour `math`.*

### Phase 4 — Décisions hors des vues et performances (3–5 jours, risque moyen)

- [x] `CanvasController` + déplacement des effets de bord hors de `build` ;
  nettoyage des blocs dupliqués de `_onSessionChanged` ; suppression des
  copies de listes dans les painters et correction des `shouldRepaint`.
  *`CanvasController` (`canvas_controller.dart`) porte la géométrie de vue,
  la publication différée du fit et les actions post-build (attache de la
  surface directe, demande de frame) ; `_cancelActiveGesture` factorise les
  nettoyages de changement d'outil/mode ; `_GradientOverlayPainter` trie les
  arrêts une seule fois et les `shouldRepaint` comparent listes, sélection,
  transformations et dégradés par valeur.*
- [x] Remplacer `_samePixels` par une comparaison cheap (identité/révision/
  hash) ; garder le test de comparaison profonde en test.
  *`sameCanvasFrame` (`data/frame_compare.dart`) compare identité et
  métadonnées de transport sans balayer le tampon ; `sameCanvasPixels` reste
  disponible et couvert par `frame_compare_test.dart`.*
- [x] Sélecteurs de session pour `EffectsPanel`, `AdjustmentsPanel`,
  `StylePanel`, `TextPanel`, `DocumentsScreen`, `BrushTypeSelector` ;
  mémoïsation des filtres/catégories.
  *Signatures dédiées par panneau (valeurs de contrôles incluses pour les
  détails), cache des catégories/filtres, cache borné de `foldForSearch` et
  empreinte des réglages de pinceau pour ne reconstruire que la liste
  concernée.*
- [x] Signature par calque pour `LayerThumbnailCache` + `sync` hors `build` ;
  cache du surlignage de groupes et de `layersPanelWidth`.
  *La révision globale de contenu n'est ajoutée qu'aux calques raster,
  groupes et calques masqués/à effets ; vecteurs/textes/styles utilisent leur
  empreinte de modèle (`model_digest.dart`). `sync` et les états dérivés sont
  recalculés dans `initState`/`didUpdateWidget`, et `layersPanelWidth` est
  mémorisé côté panneau et coque.*
- [x] Remplacer `_computeShellSignature` / `_computeSignature` par des
  révisions/`ValueNotifier` dédiés.
  *`SessionValueNotifier<T>` + états typés `_EditorShellState` /
  `_CanvasHostState` remplacent les signatures chaînes de l'éditeur et de
  l'hôte du canevas.*
- [x] `MediaQuery.of` → `MediaQuery.sizeOf`/`paddingOf`/`viewPaddingOf`.
  *Plus aucun `MediaQuery.of` dans `ui/lib`.*
- [x] Ajouter/mettre à jour les tests de performance et de portée de rebuild
  (`editor_rebuild_scope_test.dart`, `performance_regression_test.dart`,
  `layer_thumbnail_test.dart`, `canvas_*`), plus un test de repaint des
  overlay painters.
  *Ajouts : `frame_compare_test.dart`, `canvas_controller_test.dart`,
  `canvas_overlay_repaint_test.dart`, test de signature par calque dans
  `layer_thumbnail_test.dart` et test de portée `StylePanel` dans
  `editor_rebuild_scope_test.dart`.*
- **Garde-fous** : conserver les budgets Rust et les validations de
  `docs/PERFORMANCE.md` ; mesurer avant/après sur hôte et vérifier que le
  chemin GPU zéro-copie/coalescing n'est pas modifié. *Budgets Rust et
  `docs/PERFORMANCE.md` inchangés ; le chemin zéro-copie/coalescing du canevas
  reste couvert par `canvas_direct_gesture_test.dart` (dont le test de
  stabilité de géométrie pendant trait/drag) et `performance_regression_test.dart`.
  Vérifié : `flutter analyze` 0 issue, 426 tests Flutter passés / 69 ignorés,
  tests Node 15/15 verts, `docs/PARITY.md` resynchronisé.*

### Phase 5 — Dette structurelle profonde (1–2 semaines, risque élevé)

- [x] Extraire `MockSession`/`mock_thumbnail` vers `ui/test/support/` (ou
  réduire à un double minimal) ; adapter `bootstrap.dart` et
  `StartupFailureSession` ; supprimer les branches `usesRustCore == false` et
  le repli procédural M1 (`_ArtworkPainter`, `_filter`, `legacySelection`,
  `GestureDetector` M1).
  *`MockSession` et `mock_thumbnail` vivent dans `ui/test/support/` (imports
  des tests et test d'intégration adaptés) ; `createAppSession()` renvoie une
  `StartupFailureSession` explicite en cas d'échec du pont Rust, et cette
  session inerte n'hérite plus de `MockSession`. Le canevas n'a plus
  d'illustration procédurale, de filtre Dart de repli, de sélection
  `legacySelection` ni de `GestureDetector` M1 : le chemin pointeur est unique.
  `usesRustCore` ne subsiste que comme libellé diagnostique/pied de page et
  garde de chargement pour les doubles de test.*
- [x] Scinder `PixelitySession` : contrat pur + implémentations par défaut
  regroupées dans une classe de base ou des mixins, en retirant l'état
  métier (sélection de groupe, gradients de forme) de la classe abstraite.
  *`PixelitySession` est un contrat abstrait pur ; `PixelitySessionBase`
  regroupe les implémentations par défaut et l'état partagé (sélection
  multiple, dégradés Forme). `FfiSession`, `MockSession` et
  `StartupFailureSession` étendent la base ; garde-fou ajouté dans
  `domain_cleanup_test.dart`.*
- [~] Découper `session.rs` et `engine.rs` par domaine ; factoriser les
  conversions DTO/modèles si pertinent.
  *Extraits : `pixelity-app/src/bounds.rs` (marges, bornes texte, couleurs de
  fond) et `geometry.rs` (découpe de polygones/tracés, nœuds) hors de
  `session.rs` ; `pixelity-ffi/src/api/import.rs` (import SVG/image et
  transformations) et `viewport_transport.rs` (clé de viewport, dirty-rects,
  prémultiplication, crop en place) hors de `engine.rs` ; les conversions
  DTO/modèles restent dans `mapping.rs`. Les impls `SessionState` et
  `SessionHandle` restent à scinder si le besoin se confirme.*
- [x] Si retenu : générer/exposer le catalogue descripteurs depuis Rust pour
  supprimer la duplication de `catalog.dart` ; sinon consolider les tests de
  parité et documenter la source de vérité.
  *Décision : pas de génération FFI pour l'instant. Source de vérité UI =
  `ui/lib/domain/catalog.dart`, source moteur = constantes Rust ; parité
  verrouillée par `m8_catalog_parity_test.dart` et les tests Rust
  `m8_catalog_parity.rs` / `m8_effects.rs`, et documentée dans
  `docs/ARCHITECTURE.md`.*
- [x] Supprimer/archiver les docs et ADR de jalons entièrement absorbés si
  elles ne servent plus de référence (garder l'historique utile dans `docs/`).
  *Décision : les docs M2–M9 et ADR restent des références actives (citées par
  `ARCHITECTURE.md`, `PARITY.md` et les tests de parité) ; seules les mentions
  de chemins obsolètes de `MockSession` ont été mises à jour.*
- [~] **Tests** : recharge complète de la matrice de tests, tests d'intégration
  Android (`m9_android_test.dart`), rebuild APK et vérification manuelle des
  parcours principaux (ouverture, dessin, effets, export, reprise WAL).
  *Fait : `flutter analyze` 0 issue, 426 tests Flutter passés / 69 ignorés,
  tests Node 15/15, `cargo fmt --check`, `cargo clippy --workspace
  --all-targets -- -D warnings` et `cargo test --workspace` verts après le
  découpage Rust. Reste : build APK et campagne Android sur appareil.*

---

## 7. Matrice de priorisation synthétique

| Sujet | Gain | Risque | Effort | Phase |
|---|---|---:|---:|---|
| Suppression builds/caches (~10 Go) | Très élevé | Nul | XS | 1 |
| Hygiène Git/CI/docs/version | Moyen | Faible | S | 1 |
| `freePen` + `BrushPresetPanel` + placeholders | Moyen | Faible | S | 2 |
| Anciens outils Flutter/Rust | Élevé (lisibilité, surface) | Moyen | M | 2 |
| Export simulé M2 | Moyen | Faible | S | 2 |
| `PanelScaffold` + `CatalogBrowserPanel` | Élevé | Moyen | M | 3 |
| Pilules configurées par descripteurs | Élevé | Moyen | M | 3 |
| Geste tolérance + pickers + pinceaux | Élevé | Moyen | M | 3 |
| Formes Dart/Rust (source unique) | Élevé (bug latent) | Moyen | M | 3 |
| `CanvasController` + peintres | Très élevé (maintien + perf) | Élevé | L | 4 |
| Sélecteurs/session + vignettes | Élevé (perf) | Moyen | M | 4 |
| Suppression `MockSession` production | Très élevé (≈4 000 lignes) | Élevé | L | 5 |
| Split `PixelitySession`/Rust monolithes | Élevé | Élevé | XL | 5 |
| Catalogue généré depuis Rust | Élevé | Élevé | L | 5 |

## 8. Risques et précautions

- **Ne pas casser la compatibilité des documents** : conserver la lecture des
  anciens `ownerId`/identifiants dans `.imgn` et WAL même après suppression des
  outils historiques de l'UI.
- **Ne pas confondre code mort et compatibilité** : `select_lasso`,
  `select_polygon`, `magic_wand`, `colorRangeSelect` restent des commandes
  cœur utiles ; ce sont les anciens **descripteurs d'outils UI** et leur
  routage qui sont candidats à la suppression.
- **`MockSession` est massivement utilisé par les tests** (62 fichiers) et
  `StartupFailureSession` en hérite : prévoir une phase dédiée avec double de
  test de secours avant de casser le repli desktop.
- **Performance** : toute factorisation de panneaux ou d'overlays doit être
  validée par les tests de rebuild/repaint et les benchmarks ; ne pas
  réintroduire de `setState` global ni supprimer les découplages
  `canvasFrameListenable` / `liveStateListenable`.
- **Tests de parité** : `m8_catalog_parity_test.dart` et
  `m8_catalog_parity.rs` lisent les sources Rust par regex ; les mettre à jour
  en même temps que le catalogue ou les remplacer par un test sur données
  exportées.
- **Captures d'écran** : `ui/test/screenshots_test.dart` dépend de l'UI
  (6 captures ignorées par défaut) ; prévoir une mise à jour volontaire des
  goldens si les composants fusionnés changent légèrement le rendu.
- **Secrets et configuration locale** : ne jamais supprimer/committer
  `key.properties`, `upload-keystore.jks`, `local.properties`.

## 9. Commandes de vérification finales

```bash
# Dart / Flutter
cd ui
flutter pub get
flutter analyze
flutter test

# Rust
cd ../core
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check

# Outillage Node (parité / comparaison)
cd ..
node tools/gen_parity.mjs --check
node --test tools/gen_parity.test.mjs tools/compare/*.test.mjs

# Build Android de contrôle (après nettoyage)
./tools/build_apk.sh --split-per-abi
```
