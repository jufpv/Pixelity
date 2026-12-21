# Journal de preuves clean-room — M6 « I/O et persistance »

- **Date** : 2026-12-14
- **Jalon** : M6
- **Périmètre** : codecs d'images (JPEG, PNG, WebP, TIFF, HEIC), EXIF,
  orientation, profils ICC à l'import, encodage réel PNG/JPEG/WebP/TIFF,
  format natif `.imgn`, autosave WAL et reprise après crash, stockage Android
  SAF et partage, échange d'octets Dart ↔ Kotlin ↔ Rust.
- **Protocole applicable** : [`PROTOCOL.md`](PROTOCOL.md) (clean-room
  documentaire, sources publiques uniquement, aucune extraction de binaire ni
  d'asset).

## 1. Méthode et limites

Ce jalon poursuit la clean-room documentaire du projet : l'analyse s'appuie
uniquement sur la documentation publique du guide utilisateur (version 5.0,
pages désignées par leur slug `G:<slug>`, consultées et datées du 2026-12-14),
sur l'inventaire fonctionnel interne (`docs/FEATURES.md`), sur la documentation
publique des standards de formats (PNG, JPEG, WebP, TIFF, HEIF, EXIF, ICC,
ZIP/ZIP64, CRC-32) et sur la documentation développeur Android publique (SAF
`ACTION_OPEN_DOCUMENT`/`ACTION_CREATE_DOCUMENT`, `ContentResolver`,
`FileProvider`, `ACTION_SEND`).

Aucune capture de l'application de référence n'a été ouverte ou ajoutée pour
M6, aucune observation directe `O` n'a été produite au-delà des besoins
fonctionnels déjà consignés dans `docs/FEATURES.md` (`DOC-04`, `PLT-01`), et
aucun fichier de `reference/` n'a été lu ou requis. Aucun format propriétaire
(notamment `.pxd`) n'a été inspecté, rétro-conçu ou imité. Les codecs et les
conteneurs utilisés sont des bibliothèques open source permissives
(`image 0.25.8`, `heif-oxide`, `kamadak-exif`, `zip`, `crc32fast`, `serde`,
`serde_json`) validées par `cargo deny` ; aucune dépendance AGPL ou native
lourde n'est embarquée.

Les pages et standards publics ont été consultés pour comprendre les
formats, les intentions et les contraintes de plateforme ; le format `.imgn`,
le format des trames WAL, les erreurs typées, le contrat Dart et le protocole
du canal Android sont **définis par nous** pour notre architecture et testés
sur nos propres contenus synthétiques ou libres.

## 2. Sources publiques consultées (reformulées)

| Réf | Slug / origine | Consulté le | Observation générale retenue | Fiches / ADR liés |
|---|---|---|---|---|
| SRC-M6-01 | G:open-document | 2026-12-14 | Ouverture d'une image ou d'un document depuis le stockage ou le partage, formats courants reconnus. | DOC-02, ADR-0025, ADR-0028 |
| SRC-M6-02 | G:save-close | 2026-12-14 | Enregistrement et enregistrement sous, conservation d'un format natif éditable, fermeture de document. | DOC-03, ADR-0026, ADR-0028 |
| SRC-M6-03 | G:media-formats | 2026-12-14 | Formats d'images pris en charge ; imports/exports avancés (PSD, SVG/PDF, RAW) distingués du cœur courant. | DOC-10, DOC-12 à DOC-14, ADR-0025 |
| SRC-M6-04 | G:export-web | 2026-12-14 | Export web : choix du format, de la qualité et de la taille de sortie. | DOC-15, ADR-0025, ADR-0028 |
| SRC-M6-05 | G:quick-export | 2026-12-14 | Partage/export rapide d'un document vers une autre application. | DOC-18, ADR-0028 |
| SRC-M6-06 | G:raw | 2026-12-14 | Prise en charge RAW étendue, dépendance lourde et optionnelle, différée. | DOC-10, ADR-0025 |
| SRC-M6-07 | G:sidecar | 2026-12-14 | Fichiers sidecar liés au modèle bureau, hors périmètre mobile. | DOC-09 |
| SRC-M6-08 | `docs/FEATURES.md` `DOC-02`/`DOC-03`/`DOC-04`, `DOC-18`, `PLT-01` (source O, besoin fonctionnel) | 2026-12-14 | Ouverture via SAF, enregistrement natif `.imgn`, autosave/reprise après crash, feuille de partage, stockage Android. Aucune capture propriétaire ouverte ni réutilisée pour M6. | DOC-02, DOC-03, DOC-04, DOC-18, PLT-01 |
| SRC-M6-09 | Standards publics PNG (ISO/IEC 15948), JPEG (ISO/IEC 10918), WebP, TIFF 6.0, HEIF (ISO/IEC 23008-12) | 2026-12-14 | Signatures de fichiers, décodage/encodage, transparence, qualité avec perte, sans perte. | ADR-0025 |
| SRC-M6-10 | Spécification publique EXIF 2.3 et ICC.1 | 2026-12-14 | Orientation 1 à 8, résolution, entrées EXIF texte ; profil ICC embarqué et description. | DOC-02, ADR-0025, ADR-0022 |
| SRC-M6-11 | Spécification publique ZIP / ZIP64 (PKWARE APPNOTE) et CRC-32 IEEE | 2026-12-14 | Conteneur d'archive, entrées compressées deflate, CRC de trame pour la détection de corruption. | ADR-0026, ADR-0027 |
| SRC-M6-12 | Documentation développeur Android : Storage Access Framework, `ContentResolver`, `FileProvider`, `ACTION_SEND` | 2026-12-14 | Sélection/création de document par URI sans permission de stockage, partage via URI `content://` temporaire. | DOC-02, DOC-03, DOC-18, PLT-01, ADR-0028 |
| SRC-M6-13 | `ui/lib/domain/session.dart`, `ui/lib/data/ffi_session.dart`, `ui/lib/data/mock_session.dart` (contrat interne M6) | 2026-12-14 | Signatures Dart `exportDocumentFile`, `saveNativeDocument`, `openDocumentBytes`, `configureStorage`, `recoverAutosave`, type `ExportArtifact`. | ADR-0028 |
| SRC-M6-14 | `core/pixelity-app/src/archive.rs`, `core/pixelity-app/src/ports.rs`, `core/pixelity-io/src/{codec,imgn,wal}.rs` (contrats internes M6) | 2026-12-14 | `SessionArchive`, port `DocumentJournal`, erreurs typées `IoError`, versions et constantes de format. | ADR-0025, ADR-0026, ADR-0027 |

Les URL du guide suivent la base et les identifiants de l'annexe de
`docs/FEATURES.md` ; aucune citation de texte de documentation n'est reproduite
au-delà d'une reformulation courte ; aucune capture d'écran, image de test
propriétaire ou autre asset n'est committé.

## 3. Ce qui est défini par nous

Les éléments suivants ne sont pas attribués à la documentation publique : ils
sont conçus pour notre architecture, nos contraintes de licence et de
performance Android, et sont testables sur nos propres mires et documents.

### Codecs, métadonnées et erreurs

- Dépendances Rust pures épinglées : `image = "=0.25.8"` (features `jpeg`,
  `png`, `webp`, `tiff` uniquement, MSRV 1.85), `heif-oxide = "0.2.0"` pour le
  décodage HEIC (MIT/Apache-2.0, jamais la crate `heic` AGPL),
  `kamadak-exif = "0.6"` (BSD-2-Clause). Aucune bibliothèque native de type
  ImageMagick/libheif, aucun `unsafe` dans `pixelity-io`.
- Détection par octets magiques ; erreurs typées stables `unsupported_format`
  (format inconnu ou non géré) et `invalid_image` (flux reconnu mais
  corrompu), validation des dimensions et des longueurs avant allocation,
  aucune panique sur entrée malformée.
- Décodage RGBA8 **non prémultiplié** ; EXIF extrait en couples `tag: valeur`
  triés, résolution optionnelle ; **orientation EXIF 1 à 8 appliquée au
  décodage** (rotation/miroir et échange largeur/hauteur pour 5 à 8), valeur
  d'origine conservée dans `ImageMetadata.orientation`.
- ICC : octets bruts conservés dans `icc_profile` ; libellé `color_space`
  reconnu uniquement s'il correspond à un des cinq profils M5 (`sRGB`,
  `Display P3`, `Adobe RGB`, `ProPhoto RGB`, `Niveaux de gris`), sinon `None`
  sans erreur. Aucune conversion colorimétrique dans le codec (rôle de
  `pixelity-color`/ADR-0022).
- Encodage réel PNG (RGBA8 sans perte), JPEG (qualité `[0,1]` → `1..=100`,
  fond blanc si `transparent = false`), WebP (sans perte via `image 0.25.8`,
  qualité sans effet en M6), TIFF (RGBA8 sans perte). `keep_metadata` est
  accepté mais sans effet en M6 : EXIF/ICC ne sont pas réinjectés.
- Formats non supportés en M6 : export **HEIC, PSD, PDF, SVG** et tout format
  hors énumération → erreur typée `unsupported_format` ; **RAW différé**
  (V2, `DOC-10`, `unsupported_format` en M6).

### Format `.imgn` (schéma `1.0`)

- Conteneur **ZIP** (crate `zip = 9.9`, DEFLATE sur toutes les entrées,
  horodatage fixe `1980-01-01 00:00:00`, ZIP64 si nécessaire, ordre déterministe)
  sans parenté aucune avec `.pxd` : `manifest.json` lisible (UTF-8, clés
  stables, `schema_version: "1.0"`), `layers/<id>/tiles.json` +
  `layers/<id>/<tx>_<ty>.imgnr`, `masks/<id>/tiles.json` + tuiles,
  `selection/tiles.json` + tuiles. Lecture avec
  `zip.validate_header_consistency()` (RUSTSEC-2026-0548).
- Tuile `.imgnr` **brute sans en-tête** de 262 144 octets (`256 × 256` RGBA8
  non prémultiplié, ordre ligne par ligne, bords hors document transparents,
  sans perte, compressée par le **deflate ZIP**). Index `tiles.json` trié
  listant les tuiles présentes (grille creuse) et leurs fichiers ; ordre
  d'écriture déterministe.
- `manifest.json` porte le document (`name`, `width`, `height`, `resolution`,
  `color_space`, `bit_depth`, `seed`), les calques et leur arbre, le calque
  sélectionné, les réglages appliqués, les contrôles, `source_width`/
  `source_height`, le recadrage (`CropSpec`), la couleur d'avant-plan et
  `preview_bypass` ; masques et sélection active sont restaurés à l'identique.
- **Écriture atomique** : fichier temporaire unique dans le même répertoire,
  `sync_all`, `rename` atomique, nettoyage du temporaire en cas d'échec, cible
  existante préservée.
- **Versionnement** : `MAJOR.MINOR` ; un `MAJOR` inconnu (≠ 1) est refusé par
  erreur typée `unsupported_schema`, sans panique ; un `MINOR` supérieur est
  toléré si les champs requis `1.0` sont présents ; toute évolution
  incompatible passe par une migration explicite. Erreurs typées : `empty_archive`,
  `corrupt_archive`, `invalid_tile`, `invalid_archive`, `unsupported_schema`,
  `io_error`.
- **Exclus** : historique undo/redo (`history.jsonl`), préférences d'interface,
  vignette `thumb.png`, polices, nœuds vecteur/texte (M7). À la réouverture,
  l'historique repart à neuf.

### Autosave WAL et reprise

- Port `DocumentJournal` dans `pixelity-app` (`record(generation, archive)`),
  implémenté par `WalJournal` dans `pixelity-io` ; `pixelity-app` reste sans I/O.
- Trame append-only : magie ASCII **`IMGWAL1\n`** (8 octets), génération `u64`
  LE, longueur `u32` LE, CRC-32 IEEE de la charge utile `u32` LE, soit un
  **en-tête de 24 octets**, puis charge utile = archive `.imgn` complète.
  Écriture en append avec `sync_data`. Fichier `<dir>/autosave.imgn.wal`
  (Android : `getStorageDir` retourne `filesDir/autosave`, donc
  `<filesDir>/autosave/autosave.imgn.wal`).
- Reprise : relecture séquentielle, validation magie/longueur/CRC/payload,
  arrêt à la première trame invalide ; **queue tronquée ou corrompue ignorée**,
  dernière trame valide retournée ; `recover_archive` décode l'archive `.imgn`
  (retourne `None` si journal vide/absent ou aucune trame décodable).
- `reset` tronque le journal après un enregistrement explicite réussi.
- Configuration par l'acteur via `SetJournal` ; **écriture asynchrone coalescée
  par un worker dédié (débounce 400 ms, flush explicite)** quand un document existe et qu'un
  journal est branché (best effort : un échec de journal n'annule pas
  l'édition) ; pas de seuil 60 s / 50 commandes ni cadence `autosaveSeconds`, un
  lot coalescé peut écrire une trame par commande appliquée.
- Branchement FFI : `set_storage_dir` (crée le répertoire, `WalJournal` sur
  `<directory>/autosave.imgn.wal`, envoie `SetJournal`), `recover_autosave`
  (restaure la dernière archive décodable via `recover_archive`, historique
  neuf, booléen) et `reset_autosave` (tronque/reattache le journal ; non appelé
  automatiquement par l'UI M6 après enregistrement).
- **Limites de coût assumées** : archive complète compressée et synchronisée
  dans un worker dédié après débounce (≈ 191 ms hôte avant disque
  sur 12 MP) ; optimisation par deltas de tuiles/contrôles, thread d'E/S dédié,
  regroupement périodique et compaction différés ; le seuil 60 s / 50 commandes
  et les préférences `autosave`/`autosaveSeconds` ne pilotent pas les écritures
  en M6.

### Stockage Android, partage et contrat Dart

- Canal natif unique **`fr.dynatech.pixelity/io`** dans `MainActivity.kt`, sans
  greffon tiers (`file_picker`, `share_plus`, `path_provider` non utilisés) :
  `pickDocument` (`ACTION_OPEN_DOCUMENT` + `ContentResolver.openInputStream`),
  `saveDocument` (`ACTION_CREATE_DOCUMENT` + `openOutputStream(uri, "w")`),
  `shareDocument` (cache `cacheDir/shared` + `FileProvider`
  `fr.dynatech.pixelity.fileprovider` + `ACTION_SEND` avec
  `FLAG_GRANT_READ_URI_PERMISSION`), `getStorageDir` =
  `filesDir/autosave`. SAF et `ShareSheet` ne sont pas testés sur appareil réel
  en M6 (APK debug compilé, tests Flutter avec canal mocké).
- **Aucune permission de stockage** déclarée ; accès limité aux URI SAF
  accordées et lecture temporaire par le `FileProvider`.
- Échange d'octets Dart ↔ Kotlin (`ByteArray`/`Uint8List`, nom, type MIME),
  relayé au cœur Rust par FFI pour l'export réel et l'ouverture.
- Contrat Dart M6 : `exportDocumentFile(settings)` (retourne `ExportArtifact`
  avec octets/nom/MIME/dimensions), `saveNativeDocument()` (octets `.imgn`),
  `openDocumentBytes(bytes, name)` (`.imgn` ou image), `configureStorage(dir)`
  (relaie `set_storage_dir`), `recoverAutosave()` (relaie
  `recover_autosave`). `MockSession` en mémoire, tests par mock de canal.
  L'import d'une image 12 MP reconstruit la grille via `TileGrid::from_fn`
  (192 tuiles) dans le pont FFI.
- **Repli tests/macOS/web** : absence du canal (`MissingPluginException`)
  interceptée, comportement neutre (`null`/`false`/aucun effet) ; l'UI, les
  tests Flutter et macOS restent fonctionnels sans plugin natif.

### Tests, benchmarks et limites

- Tests `pixelity-io` : détection par magie, erreurs `unsupported_format`/
  `invalid_image`, aller-retour pixel-exact RGBA8/alpha pour PNG, TIFF, WebP
  et `.imgnr`, JPEG qualité variable, orientations EXIF 1 à 8 (dimensions
  échangées), extraction EXIF/ICC et reconnaissance des 5 profils M5, refus
  typé des exports HEIC/PSD/PDF/SVG/RAW, entrées tronquées/corrompues sans
  panique.
- Tests `.imgn` : round-trip complet `SessionArchive` (calques, contenu,
  masques, sélection, réglages, contrôles, recadrage, profil, calque
  sélectionné), refus `MAJOR` inconnu, tolérance `MINOR`, archive corrompue,
  écriture atomique (cible précédente intacte en cas d'échec), ordre
  déterministe.
- Tests WAL : trame valide, plusieurs trames, queue tronquée, CRC erroné,
  queue d'octets parasites, reset, reprise après réouverture, journal absent,
  `recover_archive`, `DocumentJournal::record`, repli sur la trame précédente
  (4 tests `pixelity-io/tests/wal.rs`).
- Tests Dart/FFI/Android : contrat M6 (`ExportArtifact`, `saveNativeDocument`,
  `openDocumentBytes`, `configureStorage`, `recoverAutosave`), canal natif
  mocké (échanges d'octets, annulation SAF, partage), repli sans canal,
  `MockSession` aligné ; vérification instrumentation Android de SAF,
  `FileProvider` et `ACTION_SEND` sur appareil/émulateur.
- Performance : mesurer l'ouverture 12 MP (≤ 1,5 s) et l'export JPEG qualité
  90 12 MP (≤ 800 ms) du PLAN §6, ainsi que le coût de l'archive `.imgn` et
  du WAL complet par commande appliquée (dette documentée, aucune optimisation delta en M6).
  Aucun golden ni benchmark n'utilise d'image ou d'asset propriétaire : les
  images de test sont synthétiques ou sous licence libre attribuée.
- Limites assumées : WebP exporté sans perte uniquement (qualité ignorée),
  HEIC en lecture seule, PSD/PDF/SVG/RAW non exportés/importés (`unsupported_format`) ;
  EXIF/ICC non réinjectés à l'export et `keep_metadata` sans effet ; pas
  d'historique undo restauré depuis `.imgn` ou le WAL ; tuiles 8 bits
  uniquement ; WAL complet coûteux (une archive `.imgn` par commande
  appliquée, avant acquittement) et sans compaction ; préférences
  `autosave`/`autosaveSeconds` non pilotes ; pas de reset WAL automatique
  après enregistrement dans l'UI M6 ; SAF/`ShareSheet` non testés sur appareil
  réel ; pas de réécriture en place d'une URI SAF ; copie d'octets complète à
  travers le canal natif ; copie presse-papiers placeholder V1 ;
  `thumb.png`/`history.jsonl` non écrits ; `zip 9.9` +
  `validate_header_consistency()` (RUSTSEC-2026-0548) ; version applicative
  `pubspec` restée `0.5.0+12` malgré le contrat FFI `0.6.0`.

## 4. Ce qui n'a pas été fait (garanties clean-room)

- [x] Aucune décompilation, désassemblage, inspection de binaire ou dump
      mémoire.
- [x] Aucune extraction d'icône, illustration, police, son, template, preset,
      LUT ou autre ressource de l'application de référence.
- [x] Aucune rétro-ingénierie du format `.pxd` ou d'un format non documenté ;
      le format `.imgn` est défini par nos soins et n'a aucune parenté avec
      `.pxd`.
- [x] Aucune copie de code ou de nom d'API interne de l'application de
      référence.
- [x] Aucune reproduction de texte de documentation au-delà d'une
      reformulation courte.
- [x] Aucune capture d'écran de l'application de référence ni aucun asset
      extrait n'est ajouté au dépôt ; aucun fichier de `reference/` n'est
      requis par le code, les tests ou la documentation M6.
- [x] Aucun vocabulaire de marque dans les libellés ou le code ; les formats
      et les erreurs utilisent des noms génériques (`image`, `unsupported_format`,
      `corrupt_archive`…).
- [x] Dépendances tierces permissives uniquement (`image`, `heif-oxide`,
      `kamadak-exif`, `zip`, `crc32fast`, `serde`, `serde_json`, `androidx.core`),
      aucune crate ou bibliothèque AGPL, validées par `cargo deny`.
- [x] Livrables documentaires M6 limités aux nouveaux fichiers `docs/adr/0025`
      à `0028` et à ce journal, ainsi qu'à la mise à jour de l'index
      `docs/adr/README.md` ; `docs/PLAN.md`, `docs/ARCHITECTURE.md`,
      `docs/PARITY.md`, `README`s et fiches de specs M6 (lot distinct) ne sont
      pas modifiés par ce lot.
- [x] Aucun marqueur de tâche en attente ni écart implicite : les différences
      assumées sont explicitées dans chaque fiche et dans les ADR-0025 à
      ADR-0028.

## 5. Livrables documentaires M6

| Livrable | Chemin | Statut |
|---|---|---|
| ADR | [`0025`](../adr/0025-codecs-images-metadonnees-heic.md), [`0026`](../adr/0026-format-imgn-zip-versionne.md), [`0027`](../adr/0027-autosave-wal-et-reprise.md), [`0028`](../adr/0028-saf-partage-android-et-io-flutter.md) | accepté |
| Journal | ce document | rédigé le 2026-12-14 |
| Spécifications M6 | `docs/analysis/specs/M6/` (`DOC-01`/`02`/`03`/`04`/`10`/`15`/`19`, `DOC-18`, `PLT-01`) | livré |

## 6. Vérification documentaire

| Date | Contrôle | Résultat |
|---|---|---|
| 2026-12-14 | Sources datées et slugs `G:` cohérents avec `docs/FEATURES.md` | conforme |
| 2026-12-14 | Contrats internes M6 relus (`archive.rs`, `ports.rs`, `codec.rs`, `imgn.rs`, `wal.rs`, `session.dart`, `ffi_session.dart`, `mock_session.dart`) | conforme |
| 2026-12-14 | Décisions cohérentes avec le plan M6, l'architecture §8 et le protocole clean-room (aucune parenté `.pxd`, formats/standards publics, licences permissives) | conforme |
| 2026-12-14 | Liens relatifs entre ADR, journal et protocole vérifiés | conforme |
| 2026-12-14 | Absence de vocabulaire de marque, aucune capture/asset M6, aucun marqueur de tâche en attente | conforme |
| 2026-12-14 | Lot initial ADR/journal : aucun fichier de code modifié ; `docs/PLAN.md`, `docs/ARCHITECTURE.md`, `docs/PARITY.md` et READMEs intacts à ce lot ; seul `docs/adr/README.md` existant mis à jour | conforme |
