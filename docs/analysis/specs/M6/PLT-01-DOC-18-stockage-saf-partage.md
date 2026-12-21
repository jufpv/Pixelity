# PLT-01 / DOC-18 — Stockage Android (SAF) et partage

- Statut : livré (M6 ; canal Kotlin + `FileProvider` + APK debug compilé, tests Flutter avec canal mocké ; **SAF/`ShareSheet` à tester sur appareil réel**, limites ci-dessous)
- Domaine : plateforme
- Cible : MVP
- Jalon : M6

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:open-document — https://support.apple.com/guide/pixelmator-pro/open-document/mac | 2026-12-14 | Guide v5.0 : ouverture d'un document ou d'une image depuis le stockage de l'appareil ou une source partagée (reformulé). |
| SRC-02 | G:save-close — https://support.apple.com/guide/pixelmator-pro/save-close/mac | 2026-12-14 | Guide v5.0 : enregistrement du document vers un emplacement choisi par l'utilisateur (reformulé). |
| SRC-03 | G:quick-export — https://support.apple.com/guide/pixelmator-pro/quick-export/mac | 2026-12-14 | Guide v5.0 : export rapide et envoi vers une autre application ou un service de partage (reformulé). |
| SRC-04 | G:media-formats — https://support.apple.com/guide/pixelmator-pro/media-formats/mac | 2026-12-14 | Guide v5.0 : types de fichiers image et documents associés aux exports (reformulé). |
| SRC-05 | `docs/FEATURES.md` §1 (DOC-18) et §13 (PLT-01) | 2026-12-14 | DOC-18 partager (feuille de partage, MVP) ; PLT-01 stockage Android (SAF) et partage (source O, MVP). |
| SRC-06 | `docs/PLAN.md` §5 (M6), `docs/ARCHITECTURE.md` §5, §8.2 | 2026-12-14 | M6 : partage Android (SAF, `ShareSheet`), import/export via stockage système. |
| SRC-07 | Android Developers — Storage Access Framework et FileProvider (documentation publique) | 2026-12-14 | `ACTION_OPEN_DOCUMENT` / `ACTION_CREATE_DOCUMENT`, `ContentResolver.openInputStream` / `openOutputStream`, `OpenableColumns.DISPLAY_NAME`, `FileProvider.getUriForFile`, `ACTION_SEND` avec `FLAG_GRANT_READ_URI_PERMISSION`, aucune permission de stockage requise pour SAF. |
| SRC-08 | `ui/android/app/src/main/AndroidManifest.xml`, `ui/android/app/src/main/kotlin/fr/dynatech/pixelity/MainActivity.kt`, `ui/lib/domain/session.dart` | 2026-12-14 | Manifeste sans permission de stockage ; `MainActivity` expose désormais le canal `fr.dynatech.pixelity/io` (`getStorageDir`, `pickDocument`, `saveDocument`, `shareDocument`) et le `FileProvider` ; contrat Dart `configureStorage(String directory)`, `openDocumentBytes`, `saveNativeDocument`, `exportDocumentFile`. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Permettre sur Android d'ouvrir un fichier image ou `.imgn` depuis le sélecteur système, de
l'enregistrer à un emplacement choisi par l'utilisateur, et de l'envoyer à une autre
application via la feuille de partage, sans jamais demander de permission d'accès au stockage.
Le comportement hors Android reste proprement dégradé (erreur typée ou repli).

## Comportement attendu

- Entrées : appels Flutter sur le canal `MethodChannel('fr.dynatech.pixelity/io')` :
  `getStorageDir`, `pickDocument`, `saveDocument`, `shareDocument` ; octets, nom de fichier,
  type MIME ; intentions système Android.
- Sorties : répertoire de stockage interne (`filesDir/autosave`), document sélectionné
  (`{ name, bytes }`), nom du fichier enregistré (`String`), succès de partage (`bool`) ;
  annulation = `null` (ou `false` pour le partage), erreurs `PlatformException`/`IoError`
  (`io_error`, `busy`).
- Non destructif : oui — les octets lus ne sont jamais modifiés ; l'écriture copie les octets
  fournis par la session dans le document créé via SAF ; le partage passe par une copie en
  cache, le fichier d'origine et le cache interne ne sont pas altérés.
- Interaction avec : écran Documents et Éditeur (DOC-01/02/19), feuille d'export et partage
  (DOC-15), format `.imgn` (DOC-03), import/export images (DOC-02/03), WAL et stockage interne
  (DOC-04), presse-papiers (DOC-19, V1).

## Paramètres

### Canal `fr.dynatech.pixelity/io`

| Méthode | Arguments | Résultat | Annulation | Erreurs typées |
|---|---|---|---|---|
| `getStorageDir` | aucun | `String` chemin `filesDir/autosave` (créé si besoin) | — | `io_error` (`PlatformException`) ; hors Android, `PlatformIo` renvoie `null`. |
| `pickDocument` | aucun | `Map` `{ name: String, bytes: ByteArray }` ou `null` si annulé | `null` (retour arrière ou « Annuler ») | `io_error`, `busy` (un pick déjà en vol) ; hors Android/test, `PlatformIo` renvoie `null`. |
| `saveDocument` | `{ name: String, bytes: ByteArray, mimeType: String }` | `String` nom fourni ou `null` si annulé | `null` (dialogue SAF fermé sans créer) | `io_error`, `busy` ; hors Android/test, `PlatformIo` renvoie `null`. |
| `shareDocument` | `{ name: String, bytes: ByteArray, mimeType: String }` | `bool` `true` si le chooser est lancé | — | `io_error` ; hors Android/test, `PlatformIo` renvoie `false`. |

### Types MIME et extensions

| Type de fichier | Extension | MIME | Usage SAF |
|---|---|---|---|
| Document natif | `.imgn` | `application/x-imgn` | `ACTION_CREATE_DOCUMENT` / `ACTION_OPEN_DOCUMENT` ; vérification par signature côté Rust. |
| Image PNG | `.png` | `image/png` | Import/export. |
| Image JPEG | `.jpg` | `image/jpeg` | Import/export. |
| Image WebP | `.webp` | `image/webp` | Import/export. |
| Image TIFF | `.tif` | `image/tiff` | Import/export. |
| Image HEIC | `.heic` | `image/heic` | Import seulement M6. |
| Formats expérimentaux | `.psd`, `.pdf`, `.svg` | MIME dédiés | Non exportés en M6 (`unsupported_format`) ; le picker peut les proposer en lecture seule si filtre large, le décodeur Rust les refuse. |

- Filtre d'ouverture : `mimeTypes` par défaut =
  `["image/png", "image/jpeg", "image/webp", "image/tiff", "image/heic", "application/x-imgn"]`
  (ou `*/*` avec `EXTRA_MIME_TYPES` si le fournisseur ne respecte pas le filtre ; le format
  final est toujours détecté par signature dans `pixelity-io`).
- Nom d'affichage : `OpenableColumns.DISPLAY_NAME` du `ContentResolver`, ou à défaut
  `uri.lastPathSegment` nettoyé, ou `Document` ; côté écriture, `EXTRA_TITLE` reçoit le
  `fileName` fourni, nettoyé des caractères `/`, `\`, `\0` et caractères de contrôle, longueur
  bornée à 255 caractères, extension ajoutée si absente et cohérente avec le MIME.
- Limite de lecture : **non appliquée en M6** (`MainActivity` lit le flux avec `readBytes()`,
  sans plafond 512 Mio ni code `payload_too_large`).
- Cache de partage : `context.cacheDir/shared/<nom nettoyé>` (écrasement du même nom) ;
  **pas de purge ni de plafond global en M6**.
- `FileProvider` : autorité `${applicationId}.fileprovider` (ici `fr.dynatech.pixelity.fileprovider`),
  `android:exported="false"`, `android:grantUriPermissions="true"`, `meta-data` pointant vers
  `res/xml/file_paths.xml` déclarant `<cache-path name="shared" path="shared/"/>` et `<files-path name="files" path="."/>`.
- Requêtes de permission : **aucune** (`READ_EXTERNAL_STORAGE`, `WRITE_EXTERNAL_STORAGE`,
  `MANAGE_EXTERNAL_STORAGE`, `READ_MEDIA_IMAGES` ne sont pas demandées ni déclarées).

### Implémentation Android livrée

- `MainActivity.kt` configure le canal `fr.dynatech.pixelity/io` dans `configureFlutterEngine`
  (`MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "fr.dynatech.pixelity/io")`) et
  gère `onActivityResult` pour `ACTION_OPEN_DOCUMENT`/`ACTION_CREATE_DOCUMENT` ; les lectures,
  écritures et copies cache s'exécutent sur un `Executors.newSingleThreadExecutor()` dédié,
  les réponses sont renvoyées sur le thread UI.
- `AndroidManifest.xml` déclare le `FileProvider`
  (`${applicationId}.fileprovider`, `exported=false`, `grantUriPermissions=true`) et aucune
  permission de stockage ; `res/xml/file_paths.xml` déclare `cache-path shared/` et
  `files-path .`.
- Côté Dart, `PlatformIo` (`lib/data/platform_io.dart`) encapsule le canal et capture
  `MissingPluginException`/`PlatformException` en repli neutre (`null`/`false`) ; il ne fait
  aucune analyse de format (rôle de Rust).

## Algorithme / format de référence

Défini par nous autour des API publiques Android (SAF, ContentResolver, FileProvider,
ACTION_SEND) ; aucune bibliothèque ni composant propriétaire.

1. **Initialisation (`getStorageDir` + `configureStorage`)** :
   - au démarrage de la session, Flutter appelle `getStorageDir()` ; Android renvoie
     `context.filesDir.absolutePath` (répertoire privé de l'application, accessible sans
     permission), après création si nécessaire ;
   - Flutter transmet ce chemin (`filesDir/autosave`) à `configureStorage(directory)`
     (DOC-04) qui y branche `<directory>/autosave.imgn.wal` ; aucun accès SAF n'est requis
     pour l'autosave ;
   - si la méthode n'est pas disponible (hors Android), le repli de l'étape 6 s'applique.
2. **Sélection d'un document (`pickDocument`)** :
   - Android construit `Intent(Intent.ACTION_OPEN_DOCUMENT)` avec
     `CATEGORY_OPENABLE`, type `*/*` et `EXTRA_MIME_TYPES` = types demandés, et lance
     l'activité via l'API de résultats (résultat asynchrone, code de requête stable) ;
   - retour annulé (`RESULT_CANCELED`, URI nul) : la méthode complète avec `null`, sans lever
     d'erreur ; l'interface ne montre pas de toast d'erreur ;
   - retour OK : sur un thread d'E/S, interroger `ContentResolver` pour `DISPLAY_NAME`
     (`OpenableColumns`, repli `uri.lastPathSegment`), ouvrir `openInputStream(uri)`, lire le
     flux (`readBytes()`, sans plafond de taille en M6), fermer le flux ;
   - renvoyer `{ name, bytes }` ; Flutter transmet les octets à
     `session.openDocumentBytes(bytes, name: name)` qui détecte `.imgn` ou image par
     signature ; tout échec de lecture devient `io_error` (`PlatformException`) ;
   - un seul appel pick/save/share en vol à la fois : un second appel concurrent renvoie
     `busy`.
3. **Enregistrement (`saveDocument`)** :
   - Android construit `Intent(Intent.ACTION_CREATE_DOCUMENT)` avec `CATEGORY_OPENABLE`,
     `type = mimeType` (défaut `application/octet-stream`), `EXTRA_TITLE = fileName`
     nettoyé ; lance l'activité de résultat ;
   - annulation : `null` sans erreur ; aucun fichier n'est créé ;
   - retour OK : sur un thread d'E/S, ouvrir `contentResolver.openOutputStream(uri, "w")`,
     écrire les octets, fermer ; toute exception ou flux nul renvoie `io_error` ;
   - renvoyer le nom fourni (`String`) ; Flutter affiche « Document enregistré » et ferme
     l'écran ; en M6 l'UI n'appelle pas `reset_autosave` automatiquement (limite) ;
   - SAF ne fournit pas de `rename` atomique sur le document créé : les octets sont déjà
     entièrement sérialisés et validés en mémoire avant l'ouverture du flux ; une coupure
     pendant la copie peut laisser un document partiel côté fournisseur, signalée par
     l'erreur d'écriture (limite de plateforme documentée).
4. **Partage (`shareDocument`)** :
   - sur un thread d'E/S, créer `cacheDir/shared` si besoin, y écrire `fileName` nettoyé
     (sans purge ni plafond en M6) ;
   - obtenir l'URI de contenu via
     `FileProvider.getUriForFile(context, "${packageName}.fileprovider", fichier)` ;
   - construire `Intent(Intent.ACTION_SEND)` avec `type = mimeType`,
     `EXTRA_STREAM = uri`, `FLAG_GRANT_READ_URI_PERMISSION` (et `ClipData` portant l'URI et
     le flag pour les versions Android qui l'exigent), puis
     `Intent.createChooser(intent, titre localisé)` ;
   - lancer le chooser (la feuille de partage système Android, `ShareSheet`) ; renvoyer
     `true` ; une exception de lancement renvoie `io_error` ;
   - le destinataire lit le fichier via l'URI `content://` avec la permission temporaire ;
     aucun chemin `file://` n'est jamais exposé (interdit par `FileUriExposedException` sur
     Android 7+).
5. **Nommage et MIME** :
   - nom d'affichage : fournir `fileName` tel quel s'il est propre (sans séparateur), sinon
     le nettoyer ; conserver le nom d'affichage retourné par le fournisseur à l'ouverture ;
   - MIME : `ImageFormat::mime()` pour les images, `application/x-imgn` pour `.imgn` ; le
     type transmis à SAF est cohérent avec l'extension ; le décodeur Rust reste l'autorité
     finale sur le format par signature.
6. **Repli hors Android (macOS, web, tests)** :
   - si le canal `fr.dynatech.pixelity/io` n'est pas enregistré (`MissingPluginException`) ou en
     cas de `PlatformException`, `PlatformIo` capture l'erreur et renvoie une valeur neutre :
     `getStorageDir` → `null`, `pickDocument` → `null`, `saveDocument` → `null`,
     `shareDocument` → `false` ; l'interface affiche « Enregistrement annulé »/« Partage
     annulé » sans planter ;
   - les tests Flutter remplacent `PlatformIo.instance` par un double en mémoire (octets,
     nom, annulation, erreurs) ; macOS recevra son implémentation native en M10 (PLT-06).
   - aucun chemin de repli n'écrit dans le stockage externe sans autorisation de
     l'utilisateur.
7. **Erreurs et annulation (réel M6)** :
   - toute annulation utilisateur (retour, fermeture du dialogue SAF) renvoie `null` (ou
     `false` pour partage), jamais une exception ; l'interface restaure son état ;
   - les erreurs Kotlin réellement levées sont `io_error` et `busy` (pick/save déjà en vol) ;
     les codes `payload_too_large`, `activity_unavailable`, `no_share_target`,
     `invalid_argument` ne sont pas implémentés en M6 ;
   - `PlatformIo` convertit toute `PlatformException` en valeur neutre ; les résultats
     d'activité sont suivis par `pendingPick`/`pendingSave` (pas de registre persistant après
     destruction d'activité : limite M6).

## Cas limites

- Annulation du sélecteur d'ouverture ou du dialogue d'enregistrement : `null`, aucun fichier
  créé, session inchangée, WAL non réinitialisé.
- Fichier vide ou de 0 octet : `pickDocument` renvoie `bytes` vide ; le décodeur Rust renvoie
  `invalid_image`/`unsupported_format` ; l'interface affiche l'erreur sans quitter l'écran.
- Fichier > 512 Mio : **non plafonné en M6** (`readBytes()` sans limite) ; comportement
  cible `payload_too_large` non implémenté.
- Nom de fichier absent, vide, composé uniquement d'espaces ou de caractères de contrôle :
  remplacé par `Document` (ou `Document.imgn` pour un document natif) ; Unicode et accents
  conservés tels quels (NFC non modifié), longueur bornée à 255 caractères.
- Type MIME fournisseur incorrect ou générique (`application/octet-stream`) : ignoré pour la
  décision de format ; la signature Rust détermine `.imgn` vs image ou l'erreur typée.
- Fournisseur SAF : ouverture directe en mode `"w"` (pas de tentative `"wt"` en M6) ; une
  erreur d'écriture est remontée en `io_error`.
- Feuille de partage : le lancement du chooser renvoie `true` ; pas de code `no_share_target`
  ni nettoyage du cache en M6.
- Cache indisponible ou plein : `io_error` ; aucune tentative d'écriture dans `filesDir` ou sur
  stockage externe.
- Rotation de l'écran ou recréation de l'activité pendant le sélecteur SAF ou le partage : le
  résultat est délivré à l'appel en attente (registre statique/launcher) ; les appels
  concurrents renvoient `busy`.
- URI de fournisseur révoquée ou flux nul : `io_error` propre, sans crash.
- Plusieurs partages successifs : chaque partage crée un sous-dossier de cache isolé, les
  anciens sont purgés ; l'URI partagée reste lisible le temps de l'Intent grâce au flag de
  permission, sans exposer le chemin réel du cache.
- Appels sur plateforme non Android : `unsupported_platform` ; les tests utilisent le double
  en mémoire ; aucune écriture silencieuse hors répertoire configuré.
- SAF sur Android avec stockage scoped (API 29+) et sans permission : fonctionne par
  conception via les URI accordées par le sélecteur système.

## Critères d'acceptation

- [x] Le manifeste Android ne déclare aucune permission de stockage (`READ_EXTERNAL_STORAGE`,
      `WRITE_EXTERNAL_STORAGE`, `MANAGE_EXTERNAL_STORAGE`, `READ_MEDIA_IMAGES` absentes) et
      aucun dialogue de permission n'apparaît à l'import, l'enregistrement ou le partage.
- [x] Le canal `MethodChannel('fr.dynatech.pixelity/io')` expose exactement `getStorageDir`,
      `pickDocument`, `saveDocument`, `shareDocument` (canal Kotlin + tests Flutter mockés) ;
      signatures réelles : `{name, bytes}` pour pick, nom pour save, booléen pour share.
- [ ] `pickDocument` ouvre `ACTION_OPEN_DOCUMENT`, lit le flux via `ContentResolver`, renvoie
      les octets exacts, le nom d'affichage et le type MIME ; l'annulation renvoie `null`.
- [ ] `saveDocument` ouvre `ACTION_CREATE_DOCUMENT`, écrit les octets exacts via
      `ContentResolver.openOutputStream`, renvoie l'URI et le nom ; annuler ne crée aucun
      fichier ; les octets relus par le décodeur Rust redonnent un document/une image identique.
- [x] `shareDocument` écrit le cache (`cacheDir/shared`), obtient une URI `FileProvider`
      (`fr.dynatech.pixelity.fileprovider`, `cache-path shared/`), lance `ACTION_SEND` avec
      `FLAG_GRANT_READ_URI_PERMISSION` et le MIME demandé ; aucune URI `file://` exposée ;
      cache non purgé/plafonné en M6 (limite).
- [x] Aller-retour logique sans perte au niveau octets/session (export réel, `.imgn` FFI, canal
      mocké) ; le parcours SAF réel sur appareil (enregistrer puis rouvrir) reste à tester.
- [ ] Noms d'affichage et extensions corrects pour `.imgn` (`application/x-imgn`), PNG, JPEG,
      WebP, TIFF, HEIC ; noms dangereux nettoyés ; MIME cohérent ; détection finale par
      signature dans Rust.
- [x] Annulation et erreurs réellement implémentées (`io_error`, `busy`, `storage_error` côté FFI)
      couvertes par tests Flutter avec canal mocké, sans panique ; `payload_too_large`,
      `activity_unavailable`, `no_share_target`, `unsupported_platform`, `invalid_argument`
      non implémentés dans le canal M6.
- [x] Repli hors Android : `PlatformIo` renvoie `null`/`false` (pas d'erreur `unsupported_platform`) ;
      l'interface affiche « annulé » ; tests Flutter sur double de canal.
- [ ] Performance SAF réelle sur appareil non mesurée (moteur hôte : ouverture 29,12 ms,
      export JPEG 12 MP 186,08 ms ; copie SAF et `fsync` non instrumentés).
- [x] Aucune dépendance propriétaire, aucun libellé de marque, aucune copie de l'interface
      de la référence.

## Différences assumées

- La référence macOS utilise son propre modèle de documents/partage ; nous adoptons
  exclusivement les mécanismes Android standards (SAF et `ShareSheet` système) et un canal
  MethodChannel propre (`fr.dynatech.pixelity/io`), sans équivalent Apple.
- Aucune permission de stockage large n'est demandée : l'application ne liste jamais le
  stockage de l'appareil ; seul le sélecteur système accorde l'accès aux fichiers choisis.
  Le répertoire de travail et l'autosave restent dans le stockage privé de l'application.
- Le partage passe par une copie dans `cacheDir/shared` et un `FileProvider` (obligatoire
  sur Android 7+) ; le destinataire reçoit une permission de lecture temporaire sur l'URI.
  Le cache **n'est pas purgé/plafonné automatiquement en M6**.
- M6 n'enregistre pas de permission persistante sur les URI SAF (`takePersistableUriPermission`) :
  chaque ouverture/enregistrement repasse par le sélecteur ; les « récents » SAF ne sont pas
  rejoués automatiquement. La persistance des URI et le multi-documents sont hors M6.
- Écrire un `.imgn` vers SAF n'est pas atomique au sens POSIX (pas de `rename` fournisseur) :
  l'atomicité temporaire + `fsync` + `rename` est garantie pour le stockage interne et le WAL ;
  sur SAF, les octets complets sont sérialisés avant écriture et une erreur d'écriture est
  signalée.
- **Limites réelles M6** : SAF et `ShareSheet` ne sont pas testés sur appareil réel (APK debug
  compilé, tests Flutter avec canal mocké) ; pas de plafond 512 Mio à la lecture ; pas de
  purge/plafond du cache partagé ; codes d'erreur `payload_too_large`/`no_share_target`/
  `activity_unavailable`/`invalid_argument` non implémentés ; `PlatformIo` renvoie des
  valeurs neutres plutôt que `unsupported_platform` ; reset WAL non automatique après
  enregistrement ; copie presse-papiers placeholder V1 ; `getStorageDir` retourne
  `filesDir/autosave` (le WAL est `<filesDir>/autosave/autosave.imgn.wal`).
- Hors Android, l'import/export/partage via SAF n'existe pas en M6 et renvoie
  `unsupported_platform` ; les implémentations macOS (panneaux, drag & drop, partage natif)
  sont prévues en M10 (PLT-06).
- Le MIME `application/x-imgn` est notre choix propre pour le format natif ; aucun type
  propriétaire de la référence n'est utilisé.

## Adaptations Android

- Toutes les actions passent par les interfaces système Android : sélecteur de documents SAF
  et feuille de partage, dans le thème sombre/clair de l'application ; aucun écran de
  navigation de fichiers interne.
- Les opérations de lecture, d'écriture et de copie cache s'exécutent sur un thread d'E/S ;
  un indicateur occupé non bloquant est affiché pendant l'import/export ; les boutons sont
  désactivés pendant l'opération (`busy`).
- Les annulations sont silencieuses (retour au document sans toast d'erreur) ; les erreurs
  affichent un toast/snackbar court et localisé ; cibles tactiles ≥ 48 dp.
- Gestion de la rotation et de la recréation d'activité pendant les intentions ; mode tablette
  et multi-fenêtre supportés ; le sélecteur système reste utilisable en split-screen.
- Aucune permission runtime à demander ; aucun écran d'explication de permission nécessaire.
- Thème sombre par défaut, accessibilité TalkBack (libellés des actions, descriptions des
  erreurs), retour haptique léger optionnel, aucun libellé ni ressource de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M6 | Livré et vérifié localement (hôte + APK debug compilé ; **appareil réel à tester**) | `ui/android/app/src/main/kotlin/fr/dynatech/pixelity/MainActivity.kt` (canal `fr.dynatech.pixelity/io` : `getStorageDir` = `filesDir/autosave`, `pickDocument` `ACTION_OPEN_DOCUMENT`, `saveDocument` `ACTION_CREATE_DOCUMENT`, `shareDocument` `FileProvider` + `ACTION_SEND`, executor dédié) ; `ui/android/app/src/main/AndroidManifest.xml` (`FileProvider`, aucune permission de stockage) ; `res/xml/file_paths.xml` (`cache-path shared/`) ; `ui/lib/data/platform_io.dart` ; `ui/test/m6_io_test.dart` (15 tests avec `PlatformIo` mocké). Limites : test sur appareil/émulateur SAF et `ShareSheet` non fait, cache non purgé, pas de plafond 512 Mio, codes d'erreur secondaires non implémentés, copie presse-papiers V1. |
