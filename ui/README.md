# ui/ — application Flutter

Interface de l'application (Android d'abord, macOS ensuite). **M1 : interface complète**,
alimentée par une session locale (`MockSession`) ; **M2 : pont FFI** vers le cœur Rust
(`FfiSession`), sans réécriture des écrans ; **M3 : canevas alimenté par les frames
composées par Rust** (`requestViewport` → `CanvasFrame` → `ui.Image`), avec repli
procédural identique pour le double de test. **M4** ajoute les gestes d'outils
sur le canevas (pinceau/gomme avec pression et inclinaison stylet, sélections,
recadrage, déplacement de calque) et les actions du panneau contextuel, avec le
pont FFI 0.4.1. **M5** ajoute le panneau Réglages complet (18 réglages,
histogramme, avant/après, presets, copier/coller, éditeur de courbe et « Courbe
en S »), le sélecteur de profil dans le panneau Couleur, l'anti-rebond 16 ms et
le retrait du filtre Dart sur les frames Rust, avec le pont FFI 0.5.0.
**M6** branche l'import/export réel (`exportDocumentFile`, `saveNativeDocument`,
`openDocumentBytes`), le stockage/reprise autosave (`configureStorage`,
`recoverAutosave`), le canal natif Android `fr.dynatech.pixelity/io` (`PlatformIo` :
`getStorageDir`, `pickDocument`, `saveDocument`, `shareDocument`), le choix
`.pixelity`/image par signature dans Rust, avec conversion factice `.imgn` → `.pixelity` et reprise autosave silencieuse, avec
le pont FFI 0.6.0. `MockSession` reste le double de test.

## État

- Écran Documents : récents, nouveau document, **Importer** (SAF via
  `PlatformIo.pickDocument` → `openDocumentBytes`, annulation silencieuse,
  erreurs typées), reprise autosave silencieuse au démarrage si le WAL a été
  repris (`initializeSessionStorage` dans `core/startup.dart`), modèles (V2),
  accès aux préférences.
- Éditeur : canevas plein cadre zoomable (frames Rust, anti-rebond 90 ms,
  ramené à 8 ms pendant un trait et à **16 ms** pour réglages/profil/avant-après,
  plafond 2 048 px ; aucun `ColorFilter` Dart sur une frame Rust, badge
  « Avant » pendant le contournement), repères, grille, poignées de
  transformation, outils interactifs M4 (un doigt = outil actif, deux doigts =
  pan/zoom, aperçus sélection/lasso/polygone/recadrage, curseur pinceau),
  en-tête bord à bord (barre d'état + document), panneau flottant unique à droite (outils, calques, réglages…),
  lanceurs de panneaux dans la sidebar d'outils (pas de dock),
  barre d'outils complète (30 outils), barre contextuelle générée par descripteurs.
- Panneaux : calques (modes de fusion, masques, groupes), **réglages** (18 réglages,
  histogramme RVB/luminance, comparaison avant/après, presets propres + presets
  personnalisés en mémoire, copier/coller de réglages, éditeur de courbe et
  curseur « Courbe en S », options de calque), effets (31 effets, 9 catégories),
  couleur (roue, harmonies, nuancier, **profil du document**), historique,
  bibliothèque (pinceaux, formes).
- Export réel M6 : PNG/JPEG/WebP (sans perte)/TIFF encodés par Rust, champs
  Largeur/Hauteur liés en pixels, profil de sortie converti, transparence ;
  HEIC/PSD/PDF/SVG affichés avec
  badge V2 et refusés (`unsupported_format`). Actions « Enregistrer sur
  l'appareil » (SAF `ACTION_CREATE_DOCUMENT`) et « Partager vers une autre
  application » (`FileProvider` + `ShareSheet`) via `PlatformIo` ; la copie
  dans le presse-papiers reste un placeholder V1. `keep_metadata` est transmis
  mais sans réinjection EXIF/ICC en M6 ; la qualité WebP est ignorée (encodeur
  sans perte uniquement).
- Éditeur : panneau Document avec « Renommer », « Enregistrer »
  (`saveNativeDocument` → écriture à l'emplacement existant ou
  `PlatformIo.saveDocument`, MIME `application/x-pixelity`),
  « Enregistrer sous » et « Exporter le document » (le partage est proposé
  dans la feuille d'export) ;
  export réel via `showExportSheet` ; les erreurs typées sont affichées en
  toasts/messages sans fermer la feuille.
- Préférences : général, édition, canevas, espace de travail, stockage, à propos
  (dont « Sauvegarde automatique » et « Dossier de travail » ; le WAL écrit à
  chaque commande appliquée, pas selon `autosaveSeconds`).

## Structure

```
lib/
  main.dart                point d'entrée
  app.dart                 MaterialApp, thème, comportement de défilement
  core/
    theme.dart             jetons de design (palette, rayons, thème)
    widgets.dart           composants partagés (panneaux, sliders, chips…)
  domain/
    models.dart            document, calques, outils, presets
    controls.dart          descripteurs de contrôles
    catalog.dart           catalogue (outils, réglages, effets, pinceaux, formes)
    session.dart           contrat PixelitySession (miroir du futur pont FFI)
  core/
    startup.dart           getStorageDir → configureStorage → recoverAutosave
  data/
    mock_session.dart      implémentation locale (double de test, M6 en mémoire)
    ffi_session.dart       adaptateur du pont Rust (contrat 0.6.0)
    platform_io.dart       canal natif Android fr.dynatech.pixelity/io
  src/rust/                bindings Dart générés par flutter_rust_bridge (ne pas éditer)
  features/
    documents/             écran d'accueil, nouveau document
    editor/                écran d'édition, canevas, barre contextuelle, panneaux flottants
      panels/              calques, réglages, effets, couleur, historique, bibliothèque
    settings/              préférences
rust_builder/              intégration Gradle (cargokit) de core/pixelity-ffi
```

## Pont FFI

- **`FfiSession`** implémente `PixelitySession` (`lib/domain/session.dart`) en appelant les
  fonctions générées par `flutter_rust_bridge` v2 : un `SessionHandle` opaque par document,
  commandes asynchrones typées, `Stream<SessionEventDto>` coalescé côté Rust, erreurs
  `PixelityError` converties en exceptions Dart.
- **Bootstrap** : l'application tente d'initialiser le pont (`RustLib.init()` + création du
  handle) ; en cas d'échec (test, plateforme sans natif), elle retombe sur `MockSession`.
  Les écrans ne connaissent que `PixelitySession` (contrat **0.6.0** : sélections,
  couleur d'avant-plan, stroke `begin/update/end`, recadrage, transformations,
  `applyAdjustmentWithControls`, `previewBypass`/`setPreviewBypass`,
  `setDocumentProfile`, `computeHistogram` → `requestHistogram`,
  `HistogramData`, et pour M6 `exportDocumentFile`, `saveNativeDocument`,
  `openDocumentBytes`, `configureStorage`, `recoverAutosave`). Le garde-fou
  `bootstrap.dart` exige `API_VERSION == '0.6.0'` des deux côtés.
- **Codegen** : les sources Rust de `core/pixelity-ffi/src/api/**` produisent `lib/src/rust/**`.
  Ne jamais éditer `lib/src/rust/**` à la main ; relancer la génération après toute évolution
  de la surface :

  ```bash
  flutter_rust_bridge_codegen generate
  ```

- **`rust_builder/`** (cargokit) est branché au projet Android : Gradle compile
  `core/pixelity-ffi` pour les ABI demandées (`arm64-v8a`, `x86_64`), sans script manuel.
  En cas d'échec, `../tools/build_rust_android.sh` isole le problème NDK/Rust.
- **Canal Android M6** : `MainActivity.kt` expose `MethodChannel('fr.dynatech.pixelity/io')`
  avec `getStorageDir` (`filesDir/autosave`), `pickDocument`
  (`ACTION_OPEN_DOCUMENT`, lecture `ContentResolver`), `saveDocument`
  (`ACTION_CREATE_DOCUMENT`), `shareDocument` (cache privé + `FileProvider`
  `fr.dynatech.pixelity.fileprovider` + `ACTION_SEND`). Aucune permission de
  stockage ; `AndroidManifest.xml` déclare le `FileProvider` et
  `res/xml/file_paths.xml` limite le partage. Hors Android/test, `PlatformIo`
  retombe proprement sur `null`/`false` (`MissingPluginException` capturée).
  Compilation APK debug OK ; SAF et `ShareSheet` restent à tester sur appareil
  réel.
- **Test FFI** : le test d'intégration (24 tests réussis, dont 6 M6 : export réel
  PNG, formats expérimentaux rejetés, `.pixelity` puis réouverture, import PNG,
  octets invalides, reprise WAL) charge la bibliothèque hôte construite par
  Cargo.

  ```bash
  cd ../core && cargo build -p pixelity-ffi && cd ../ui
  PIXELITY_FFI_LIB="$PWD/../core/target/debug/libpixelity_ffi.dylib" \
    flutter test test/ffi_session_test.dart   # .so sous Linux
  ```

  Sans `PIXELITY_FFI_LIB`, le test est ignoré ; `../tools/check.sh` détecte la bibliothèque
  automatiquement (`.dylib` sur macOS, `.so` sur Linux).

## Règles

- Aucun calcul d'image dans Dart : le canevas affiche des frames fournies par Rust
  (le filtre `CanvasPreview` et l'éditeur de courbe ne servent qu'au repli
  procédural / à l'aperçu de contrôle).
- Pas de logique métier dans les widgets : tout passe par `PixelitySession` ;
  les échanges de fichiers/octets natifs passent par `PlatformIo` (canal
  Android) et l'encodage/décodage reste dans Rust.
- Les panneaux sont générés depuis les descripteurs ; ajouter un réglage = ajouter un descripteur
  (côté Rust et catalogue Dart), et un preset/copier-coller ne crée qu'une
  commande `applyAdjustmentWithControls`.
- Thème et iconographie propres à Pixelity, aucun asset tiers.

## Commandes

```bash
cd ui
flutter pub get
flutter analyze
flutter test
flutter test test/ffi_session_test.dart   # avec PIXELITY_FFI_LIB (voir « Pont FFI »)
flutter run -d macos      # cœur Rust lié par cargokit ; -d <appareil Android>
```

La CI (`.github/workflows/ci.yml`) vérifie l'analyse, les tests et construit un APK debug
arm64 + x64 avec le NDK 28.2.13676358 ; l'APK est publié en artefact.
