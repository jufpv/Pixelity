# ADR-0028 — SAF, partage Android et échange d'octets Flutter via canal natif

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur, plateforme Android, UI Flutter
- **Jalon** : M6

## Contexte

`docs/PLAN.md` §5 (M6) demande l'ouverture et l'enregistrement des documents
sur Android via **SAF** et le **`ShareSheet`**, ainsi que la persistance du
répertoire d'autosave. `docs/FEATURES.md` porte `DOC-02` (ouvrir une image ou
un document via SAF/contenu partagé), `DOC-03` (enregistrer au format natif
`.imgn`), `DOC-04` (reprise WAL), `DOC-18` (partager, feuille de partage) et
`PLT-01` (stockage Android SAF et partage).

Le contrat Dart M6 (`PixelitySession`) est déjà figé par les signatures
suivantes :

```dart
Future<ExportArtifact?> exportDocumentFile(ExportSettings settings);
Future<Uint8List?> saveNativeDocument();
Future<bool> openDocumentBytes(Uint8List bytes, {String name = 'document'});
Future<void> configureStorage(String directory);
Future<bool> recoverAutosave();
```

`ExportArtifact` porte les octets encodés, le nom de fichier, le type MIME,
le message, la largeur et la hauteur. Côté Rust, le pont FFI expose l'export
réel, la sérialisation `.imgn`, l'ouverture d'octets, `set_storage_dir` et
`recover_autosave` (ADR-0025 à ADR-0027). Il manque le transport plateforme
Android : choisir un document (SAF), écrire un document vers une URI, partager
un fichier encodé, et connaître le répertoire privé d'autosave.

Contraintes :

- **aucune permission de stockage** `READ_EXTERNAL_STORAGE` /
  `WRITE_EXTERNAL_STORAGE` : sur Android 10+ et API 31+ cible, SAF donne un
  accès par URI accordé par l'utilisateur, sans accès global au stockage ;
- le code Dart ne traite pas les fichiers par chemins système sur Android
  (scoped storage) : il échange des **octets** (ou des URI gérées par la
  couche native) avec Kotlin ;
- l'APK doit rester sous le budget de 45 Mo et limiter les dépendances tierces
  Flutter non maîtrisées ; la licence de tout greffon doit être compatible ;
- les tests Flutter (`flutter test`), la session `MockSession` et le
  développement macOS sans build Android doivent continuer à fonctionner sans
  canal natif présent ;
- le flux de partage ne doit pas exposer de chemin `file://` : utiliser un
  `FileProvider` avec URI `content://` et autorisation temporaire de lecture.

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Greffons tiers `file_picker`, `share_plus`, `path_provider` | intégration rapide, code Kotlin/Dart prêt | chaîne de dépendances et versions à suivre, poids APK et collisions de Kotlin/AndroidX, API qui n'exposent pas toujours finement SAF (`ACTION_OPEN_DOCUMENT`/`ACTION_CREATE_DOCUMENT`), comportement de partage/cache dépendant des versions des greffons, tests unitaires Dart à simuler | moyen (dépendances et comportement) |
| B — Canal `MethodChannel` natif `fr.dynatech.pixelity/io` dans `MainActivity.kt` | zéro greffon tiers, contrôle exact de SAF, du cache, du `FileProvider` et de l'`ACTION_SEND`, échange direct `ByteArray`↔`Uint8List`, code court et testable par mock de canal ou instrumentation | code Kotlin et ressources Android (`FileProvider`, `file_paths.xml`) à maintenir par l'équipe, pas de réutilisation hors Android | faible |
| C — Accès direct au stockage par chemins et permissions globales | implémentation historique simple | refusé par Android moderne/scoped storage, permissions intrusives, non conforme aux attentes | inacceptable |

## Décision

**Option B** : un canal natif unique `fr.dynatech.pixelity/io` dans
`MainActivity.kt` (avec le code Kotlin associé dans le module Android de
l'application) implémente les opérations de plateforme ; Dart orchestre les
octets et appelle le cœur Rust via FFI.

### Canal natif `fr.dynatech.pixelity/io`

Le canal `MethodChannel(flutterEngine.dartExecutor.binaryMessenger,
"fr.dynatech.pixelity/io")` utilise le `StandardMessageCodec` (types simples,
`ByteArray`/`Uint8List`, `String`, `Boolean`) et expose des méthodes
d'échange d'octets :

| Méthode Kotlin | Comportement Android | Réponse |
|---|---|---|
| `pickDocument` | lance `Intent.ACTION_OPEN_DOCUMENT` (`CATEGORY_OPENABLE`, type `*/*` + `EXTRA_MIME_TYPES` image/zip/`application/x-imgn`/`application/imgn`), attend le résultat via `startActivityForResult`, lit le flux sur un executor dédié | `{ name, bytes }` ou `null` si annulé |
| `saveDocument` | lance `Intent.ACTION_CREATE_DOCUMENT` avec type MIME et `EXTRA_TITLE`, écrit les octets dans l'URI via `ContentResolver.openOutputStream(uri, "w")` sur l'executor | nom fourni (`String`) ou `null` si annulé |
| `shareDocument` | écrit les octets dans `cacheDir/shared/<nom nettoyé>`, obtient une URI `content://` via `FileProvider` `fr.dynatech.pixelity.fileprovider`, lance `Intent.ACTION_SEND` + `FLAG_GRANT_READ_URI_PERMISSION` + `ClipData` dans `createChooser` | `true` si le chooser est lancé, sinon erreur `io_error` |
| `getStorageDir` | retourne `File(filesDir, "autosave")` créé si besoin, chemin privé de l'application | chaîne de chemin |

- **SAF** : l'ouverture passe par `ACTION_OPEN_DOCUMENT` et la sauvegarde par
  `ACTION_CREATE_DOCUMENT`. La lecture et l'écriture se font exclusivement via
  `ContentResolver.openInputStream` / `openOutputStream` sur l'URI accordée ;
  aucun chemin réel du stockage externe n'est supposé. Le nom affiché est lu
  via `OpenableColumns.DISPLAY_NAME` (repli sur le dernier segment de l'URI).
- **Partage** : les octets de l'export ou du document sont écrits dans
  `cacheDir` (sous-répertoire dédié), exposés par un `FileProvider`
  (`androidx.core.content.FileProvider`, autorité
  `fr.dynatech.pixelity.fileprovider`, déclaré dans `AndroidManifest.xml` avec
  `res/xml/file_paths.xml` limité à ce sous-répertoire), puis envoyés par
  `Intent.ACTION_SEND` dans un `chooser`. Le cache de partage n'est **pas
  purgé automatiquement** en M6 (limite assumée).
- **Répertoire d'autosave** : `getStorageDir` retourne
  `filesDir/autosave` (stockage privé de l'application, non accessible aux
  autres apps), transmis à Dart puis au cœur via `configureStorage` /
  `set_storage_dir` (ADR-0027). Le journal WAL vit dans
  `<filesDir>/autosave/autosave.imgn.wal`.
- **Permissions** : aucune permission de stockage n'est déclarée dans le
  manifeste ; SAF accorde l'accès par URI et `FileProvider` accorde une lecture
  temporaire ciblée au receveur du partage.

### Contrat Dart M6 et échange d'octets

- `exportDocumentFile(settings)` demande au cœur Rust l'encodage réel
  (`exportDocument` enrichi vers `ExportArtifact` : PNG/JPEG/WebP/TIFF, ADR-
  0025), retourne un `ExportArtifact` avec les octets et le type MIME ; l'UI
  appelle ensuite le canal natif (`saveDocument` ou `shareDocument`) ou, hors
  Android, utilise un repli.
- `saveNativeDocument()` sérialise l'état documentaire courant en `.imgn`
  (ADR-0026) et retourne les octets ; l'UI les écrit via `saveDocument` (SAF)
  ou `shareDocument` (feuille de partage). La primitive `reset_autosave`
  existe côté FFI (ADR-0027) mais l'UI M6 ne l'appelle pas automatiquement
  après un enregistrement réussi : le reset automatique du WAL reste à
  brancher.
- `openDocumentBytes(bytes, name)` transmet les octets bruts lus par le canal
  (`pickDocument`) au cœur Rust : celui-ci détecte le conteneur `.imgn` ou une
  image (JPEG/PNG/WebP/TIFF/HEIC), applique l'orientation/EXIF/ICC et
  reconstruit le document ; retourne `true` si l'ouverture réussit, `false`
  sinon (erreur typée remontée par le cœur).
- `configureStorage(directory)` transmet le répertoire reçu de
  `getStorageDir` (ou configuré autrement) au cœur via `set_storage_dir`.
- `recoverAutosave()` appelle `recover_autosave` sur le cœur ; retourne `true`
  si une archive WAL valide a été restaurée, `false` sinon.
- `resetAutosave()` appelle `reset_autosave` (primitive présente côté FFI,
  non câblée dans l'UI M6).
- `MockSession` et les doubles de test implémentent ces méthodes en mémoire
  (octets factices, stockage local simulé, pas de canal natif) ; les tests
  d'intégration Dart remplacent le canal par un mock (`setMockMethodCallHandler`)
  pour vérifier les échanges `ByteArray`/`Uint8List` et les noms de méthodes.
- **Repli hors Android (tests, macOS, web)** : si le canal
  `fr.dynatech.pixelity/io` est absent (`MissingPluginException`), Dart capture
  l'erreur et retombe sur un comportement neutre (`null`/`false`/aucun effet) ;
  l'interface et `MockSession` restent utilisables, les tests unitaires ne
  dépendent d'aucun plugin. Sur macOS (M10), le même contrat Dart pourra être
  implémenté par une autre couche plateforme (panneaux de fichiers natifs)
  sans modifier le contrat de session.

## Conséquences

- Positives :
  - aucune dépendance Flutter tierce pour les fichiers, le partage ou le
    stockage : moins de poids APK, moins de versions à suivre et pas de
    conflits Kotlin/AndroidX ;
  - contrôle exact des intents SAF et du partage, comportement homogène sur
    API 24+ ;
  - aucune permission de stockage intrusif ; accès limité aux URI choisies par
    l'utilisateur et lecture temporaire du fichier partagé ;
  - échange Dart↔Kotlin réduit à des octets et métadonnées simples, testable
    par mocks sans appareil ;
  - repli propre pour les tests, `MockSession` et macOS, sans casser l'UI M1–M5.
- Négatives / dette assumée :
  - copie complète des octets à travers le canal (image 12 MP ≈ 48 Mo en
    RGBA/PNG/JPEG, archive `.imgn` potentiellement volumineuse) : coût mémoire
    et copie temporaire à surveiller, le passage par URI/fichiers sur disque
    pourra être optimisé plus tard ;
  - le code Kotlin, le `FileProvider` et `file_paths.xml` sont spécifiques
    Android et à maintenir/tester (instrumentation non couverte par `flutter
    test` seul) ; **SAF et `ShareSheet` ne sont pas testés sur appareil réel**
    en M6 (compilation APK debug OK, tests Flutter avec canal mocké) ;
  - SAF ne donne aucun chemin stable : l'enregistrement « en place » d'une URI
    existante n'est pas géré en M6 (toujours `ACTION_CREATE_DOCUMENT`, donc
    équivalent « Enregistrer sous ») et il n'est pas atomique côté fournisseur ;
  - le cache de partage n'est pas purgé/plafonné automatiquement ; aucune
    limite de taille de lecture (512 Mio) n'est appliquée dans `MainActivity` ;
  - la copie dans le presse-papiers reste un placeholder V1 (DOC-19/PLT-05) ;
  - pas de glisser-déposer, d'`ACTION_EDIT` ni de multi-documents en M6
    (`DOC-06`, `DOC-07`, `DOC-20`, V1/V2).
- Impacts : `ui/android/app/src/main/kotlin/fr/dynatech/pixelity/MainActivity.kt`,
  `AndroidManifest.xml` (`FileProvider`), `res/xml/file_paths.xml`,
  `ui/lib/data/ffi_session.dart`, `ui/lib/data/mock_session.dart`,
  `ui/lib/domain/session.dart`, `pixelity-ffi` (`set_storage_dir`,
  `recover_autosave`, export réel), tests Dart avec canal mocké et tests
  Android d'intégration SAF/partage ; licence `androidx.core` (Apache-2.0)
  déjà présente via Flutter, compatible `cargo deny`/distribution.

## Réversibilité

Coût **faible**. Le contrat Dart (`PixelitySession`) est indépendant de
l'implémentation de plateforme : on peut :

- remplacer le canal natif par un greffon tiers (`file_picker`, `share_plus`,
  `path_provider`) ou une autre implémentation (macOS M10, web) derrière une
  couche `PlatformIo` Dart, sans changer les méthodes de session ni le cœur
  Rust ;
- ajouter des méthodes au canal (URI persistantes, `ACTION_EDIT`, partage
  multiple) en versionnant le protocole Kotlin/Dart ;
- optimiser l'échange d'octets (fichier temporaire/URI au lieu de `ByteArray`)
  si la mémoire ou la latence l'exigent.

Conditions de révision : besoin d'enregistrement en place sur une URI
existante, de glisser-déposer/`ACTION_EDIT`, de très gros documents où la copie
d'octets devient prohibitive, ou apparition d'un besoin multiplateforme
justifiant un greffon. Le retour en arrière consiste à remplacer les appels au
canal `fr.dynatech.pixelity/io` par une autre implémentation Dart, le reste du
contrat restant inchangé.

## Références

- `docs/PLAN.md` §5 (M6), §6 (budget APK et mémoire)
- `docs/ARCHITECTURE.md` §5, §6, §8.2, §9
- `docs/ANDROID.md` (application `fr.dynatech.pixelity`, `minSdk 24`)
- `docs/FEATURES.md` `DOC-02`, `DOC-03`, `DOC-04`, `DOC-18`, `PLT-01`
- `ui/lib/domain/session.dart`, `ui/lib/data/ffi_session.dart`,
  `ui/lib/data/mock_session.dart`
- ADR-0001 (pont Rust ↔ Flutter), ADR-0025 (codecs et export réel), ADR-0026
  (`.imgn`), ADR-0027 (WAL et reprise)
- `docs/clean-room/JOURNAL-M6.md`
