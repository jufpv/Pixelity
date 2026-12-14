# PLT-01 / DOC-18 — Stockage Android (SAF) et partage

- Statut : implémenté (jalon M6 en cours d'implémentation)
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
| SRC-08 | `ui/android/app/src/main/AndroidManifest.xml`, `ui/android/app/src/main/kotlin/com/jufpv/imagin/MainActivity.kt`, `ui/lib/domain/session.dart` | 2026-12-14 | Manifeste sans permission de stockage ; `MainActivity : FlutterActivity()` sans canal M6 à ce stade ; contrat Dart `configureStorage(String directory)`, `openDocumentBytes`, `saveNativeDocument`, `exportDocumentFile`. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Permettre sur Android d'ouvrir un fichier image ou `.imgn` depuis le sélecteur système, de
l'enregistrer à un emplacement choisi par l'utilisateur, et de l'envoyer à une autre
application via la feuille de partage, sans jamais demander de permission d'accès au stockage.
Le comportement hors Android reste proprement dégradé (erreur typée ou repli).

## Comportement attendu

- Entrées : appels Flutter sur le canal `MethodChannel('com.jufpv.imagin/io')` :
  `getStorageDir`, `pickDocument`, `saveDocument`, `shareDocument` ; octets, nom de fichier,
  type MIME ; intentions système Android.
- Sorties : répertoire de stockage interne, document sélectionné (`bytes`, `name`,
  `mimeType`, éventuellement `uri`), résultat d'enregistrement (`uri`, `name`), résultat de
  partage ; annulation = `null`, erreurs typées `PlatformException`/`IoError`.
- Non destructif : oui — les octets lus ne sont jamais modifiés ; l'écriture copie les octets
  fournis par la session dans le document créé via SAF ; le partage passe par une copie en
  cache, le fichier d'origine et le cache interne ne sont pas altérés.
- Interaction avec : écran Documents et Éditeur (DOC-01/02/19), feuille d'export et partage
  (DOC-15), format `.imgn` (DOC-03), import/export images (DOC-02/03), WAL et stockage interne
  (DOC-04), presse-papiers (DOC-19, V1).

## Paramètres

### Canal `com.jufpv.imagin/io`

| Méthode | Arguments | Résultat | Annulation | Erreurs typées |
|---|---|---|---|---|
| `getStorageDir` | aucun | `String` chemin absolu du répertoire privé de l'application (`context.filesDir`), créé si besoin (sous-dossier `ImagIN` accepté) | — | `io_error` (`PlatformException`), `unsupported_platform` hors Android. |
| `pickDocument` | `{ mimeTypes: List<String>?, initialDir: String? }` (optionnel) | `Map` `{ bytes: Uint8List, name: String, mimeType: String, uri: String }` ou `null` si annulé | `null` (retour arrière ou « Annuler ») | `cancelled` non levée (null) ; `io_error`, `payload_too_large`, `activity_unavailable`, `busy`, `unsupported_platform`. |
| `saveDocument` | `{ bytes: Uint8List, fileName: String, mimeType: String }` | `Map` `{ uri: String, name: String }` ou `null` si annulé | `null` (dialogue SAF fermé sans créer) | `io_error`, `unsupported_platform`, `activity_unavailable`, `busy`, `invalid_argument`. |
| `shareDocument` | `{ bytes: Uint8List, fileName: String, mimeType: String }` | `Map` `{ uri: String, name: String }` (URI `content://` FileProvider) ou `null` si échec lancement | `null` si la feuille de partage ne peut être ouverte | `io_error`, `no_share_target` (si aucun chooser), `unsupported_platform`, `activity_unavailable`, `busy`. |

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
  final est toujours détecté par signature dans `imagin-io`).
- Nom d'affichage : `OpenableColumns.DISPLAY_NAME` du `ContentResolver`, ou à défaut
  `uri.lastPathSegment` nettoyé, ou `Document` ; côté écriture, `EXTRA_TITLE` reçoit le
  `fileName` fourni, nettoyé des caractères `/`, `\`, `\0` et caractères de contrôle, longueur
  bornée à 255 caractères, extension ajoutée si absente et cohérente avec le MIME.
- Limite de lecture : 512 Mio par fichier ; au-delà `payload_too_large` avant allocation.
- Cache de partage : `context.cacheDir/exports/<sous-dossier unique>/<fileName>` ; purge des
  exports antérieurs à chaque nouveau partage et plafond global de 100 Mio (les fichiers les
  plus anciens sont supprimés en premier).
- `FileProvider` : autorité `${applicationId}.fileprovider` (ici `com.jufpv.imagin.fileprovider`),
  `android:exported="false"`, `android:grantUriPermissions="true"`, `meta-data` pointant vers
  `res/xml/file_paths.xml` déclarant `<cache-path name="exports" path="exports/"/>`.
- Requêtes de permission : **aucune** (`READ_EXTERNAL_STORAGE`, `WRITE_EXTERNAL_STORAGE`,
  `MANAGE_EXTERNAL_STORAGE`, `READ_MEDIA_IMAGES` ne sont pas demandées ni déclarées).

### Aperçu de l'implémentation Android attendue

- `MainActivity.kt` configure le canal `com.jufpv.imagin/io` dans `configureFlutterEngine`
  (`MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "com.jufpv.imagin/io")`) et
  gère les résultats d'activité des intentions SAF ; les opérations d'E/S lourdes (lecture,
  écriture, copie cache) s'exécutent hors thread UI (executor/`Dispatchers.IO`).
- `AndroidManifest.xml` ajoute le `<provider>` FileProvider et aucune permission de stockage ;
  `res/xml/file_paths.xml` limite le partage au sous-dossier `exports/` du cache.
- Côté Dart, un adaptateur `PlatformIo` encapsule le canal, traduit `MissingPluginException`
  en `unsupported_platform` et ne fait aucune analyse de format (rôle de Rust).

## Algorithme / format de référence

Défini par nous autour des API publiques Android (SAF, ContentResolver, FileProvider,
ACTION_SEND) ; aucune bibliothèque ni composant propriétaire.

1. **Initialisation (`getStorageDir` + `configureStorage`)** :
   - au démarrage de la session, Flutter appelle `getStorageDir()` ; Android renvoie
     `context.filesDir.absolutePath` (répertoire privé de l'application, accessible sans
     permission), après création si nécessaire ;
   - Flutter transmet ce chemin à `configureStorage(directory)` (DOC-04) qui crée
     `autosave/` et configure le WAL ; aucun accès SAF n'est requis pour l'autosave ;
   - si la méthode n'est pas disponible (hors Android), le repli de l'étape 6 s'applique.
2. **Sélection d'un document (`pickDocument`)** :
   - Android construit `Intent(Intent.ACTION_OPEN_DOCUMENT)` avec
     `CATEGORY_OPENABLE`, type `*/*` et `EXTRA_MIME_TYPES` = types demandés, et lance
     l'activité via l'API de résultats (résultat asynchrone, code de requête stable) ;
   - retour annulé (`RESULT_CANCELED`, URI nul) : la méthode complète avec `null`, sans lever
     d'erreur ; l'interface ne montre pas de toast d'erreur ;
   - retour OK : sur un thread d'E/S, interroger `ContentResolver` pour `DISPLAY_NAME`
     (`OpenableColumns`), ouvrir `openInputStream(uri)`, lire par blocs jusqu'à EOF en
     vérifiant la limite 512 Mio (erreur `payload_too_large` si dépassée), fermer le flux,
     déduire le MIME déclaré par le fournisseur (`contentResolver.getType(uri)` ou normalisé
     depuis l'extension, sans faire foi) ;
   - renvoyer `{ bytes, name, mimeType, uri: uri.toString() }` ; Flutter transmet les octets à
     `session.openDocumentBytes(bytes, name: name)` qui détecte `.imgn` ou image par
     signature ; tout échec de lecture devient `io_error` (`PlatformException`) ;
   - un seul appel pick/save/share en vol à la fois : un second appel concurrent renvoie
     `busy`.
3. **Enregistrement (`saveDocument`)** :
   - Android construit `Intent(Intent.ACTION_CREATE_DOCUMENT)` avec `CATEGORY_OPENABLE`,
     `type = mimeType` (défaut `application/octet-stream`), `EXTRA_TITLE = fileName`
     nettoyé ; lance l'activité de résultat ;
   - annulation : `null` sans erreur ; aucun fichier n'est créé ;
   - retour OK : sur un thread d'E/S, ouvrir `contentResolver.openOutputStream(uri, "wt")`
     (mode tronquant, repli `"w"` si `"wt"` non supporté), écrire les octets par blocs,
     `flush()` puis `close()` ; toute exception ou flux nul renvoie `io_error` ;
   - renvoyer `{ uri: uri.toString(), name: displayNameFourni }` ; Flutter affiche un toast
     de succès et peut appeler le reset du WAL (enregistrement explicite `.imgn` réussi) ;
     en cas d'échec, le WAL n'est pas vidé ;
   - SAF ne fournit pas de `rename` atomique sur le document créé : les octets sont déjà
     entièrement sérialisés et validés en mémoire avant l'ouverture du flux ; une coupure
     pendant la copie peut laisser un document partiel côté fournisseur, signalée par
     l'erreur d'écriture (limite de plateforme documentée).
4. **Partage (`shareDocument`)** :
   - sur un thread d'E/S, nettoyer le sous-dossier de cache précédent (ou purger selon le
     plafond de 100 Mio), créer `cacheDir/exports/<uuid>/`, y écrire `fileName` nettoyé avec
     les octets fournis, `flush`/`close` ;
   - obtenir l'URI de contenu via
     `FileProvider.getUriForFile(context, "${applicationId}.fileprovider", fichier)` ;
   - construire `Intent(Intent.ACTION_SEND)` avec `type = mimeType`,
     `EXTRA_STREAM = uri`, `FLAG_GRANT_READ_URI_PERMISSION` (et `ClipData` portant l'URI et
     le flag pour les versions Android qui l'exigent), puis
     `Intent.createChooser(intent, titre localisé)` ;
   - lancer le chooser (la feuille de partage système Android, `ShareSheet`) ; renvoyer
     `{ uri, name }` ; si aucune activité ne peut résoudre l'intention, renvoyer
     `no_share_target` ; nettoyer les exports plus anciens que le dernier partage selon le
     plafond ;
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
   - si le canal `com.jufpv.imagin/io` n'est pas enregistré (`MissingPluginException`) ou si
     la plateforme n'est pas Android :
     - `getStorageDir` : renvoie un répertoire local fourni par l'hôte (répertoire temporaire
       ou répertoire de données de l'application en développement) ou `null` si aucun
       n'est disponible ; `configureStorage` est appelé avec ce chemin s'il existe ;
     - `pickDocument`, `saveDocument`, `shareDocument` : renvoient l'erreur typée
       `unsupported_platform` (jamais une panique) ; l'interface affiche un message explicite
       (« Sélecteur de fichiers disponible sur Android » / « Partage indisponible sur cette
       plateforme ») ;
     - les tests Flutter utilisent un double en mémoire du canal (octets, nom, annulation,
       erreurs) ; macOS recevra son implémentation native en M10 (PLT-06).
   - aucun chemin de repli n'écrit dans le stockage externe sans autorisation de
     l'utilisateur.
7. **Erreurs et annulation** :
   - toute annulation utilisateur (retour, fermeture du dialogue SAF, fermeture de la feuille
     de partage sans cible) renvoie `null`, jamais une exception ; l'interface restaure son
     état sans toast d'erreur ;
   - toute `PlatformException` Android est traduite en `SessionError`/`IoError` avec un code
     stable (`io_error`, `payload_too_large`, `activity_unavailable`, `no_share_target`,
     `busy`, `unsupported_platform`, `invalid_argument`) et un message affichable localisé ;
   - les résultats d'activité sont ignorés s'ils ne correspondent pas au code de requête en
     attente (activité recréée, rotation) ; le résultat en attente est restitué au canal
     après recréation.

## Cas limites

- Annulation du sélecteur d'ouverture ou du dialogue d'enregistrement : `null`, aucun fichier
  créé, session inchangée, WAL non réinitialisé.
- Fichier vide ou de 0 octet : `pickDocument` renvoie `bytes` vide ; le décodeur Rust renvoie
  `invalid_image`/`unsupported_format` ; l'interface affiche l'erreur sans quitter l'écran.
- Fichier > 512 Mio : `payload_too_large` avant lecture complète en mémoire ; interface
  informe l'utilisateur.
- Nom de fichier absent, vide, composé uniquement d'espaces ou de caractères de contrôle :
  remplacé par `Document` (ou `Document.imgn` pour un document natif) ; Unicode et accents
  conservés tels quels (NFC non modifié), longueur bornée à 255 caractères.
- Type MIME fournisseur incorrect ou générique (`application/octet-stream`) : ignoré pour la
  décision de format ; la signature Rust détermine `.imgn` vs image ou l'erreur typée.
- Fournisseur SAF sans fonctionnalité de troncature : ouverture en mode `"w"` après tentative
  `"wt"` ; si le fournisseur ne remplace pas correctement, une erreur d'écriture est remontée
  plutôt qu'un fichier silencieusement mixte.
- Feuille de partage sans application cible : `no_share_target` ; cache nettoyé.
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

- [ ] Le manifeste Android ne déclare aucune permission de stockage (`READ_EXTERNAL_STORAGE`,
      `WRITE_EXTERNAL_STORAGE`, `MANAGE_EXTERNAL_STORAGE`, `READ_MEDIA_IMAGES` absentes) et
      aucun dialogue de permission n'apparaît à l'import, l'enregistrement ou le partage.
- [ ] Le canal `MethodChannel('com.jufpv.imagin/io')` expose exactement `getStorageDir`,
      `pickDocument`, `saveDocument`, `shareDocument` avec les arguments et retours typés
      décrits ci-dessus.
- [ ] `pickDocument` ouvre `ACTION_OPEN_DOCUMENT`, lit le flux via `ContentResolver`, renvoie
      les octets exacts, le nom d'affichage et le type MIME ; l'annulation renvoie `null`.
- [ ] `saveDocument` ouvre `ACTION_CREATE_DOCUMENT`, écrit les octets exacts via
      `ContentResolver.openOutputStream`, renvoie l'URI et le nom ; annuler ne crée aucun
      fichier ; les octets relus par le décodeur Rust redonnent un document/une image identique.
- [ ] `shareDocument` écrit le cache, obtient une URI `FileProvider`
      (`com.jufpv.imagin.fileprovider`, `cache-path exports/`), lance `ACTION_SEND` avec
      `FLAG_GRANT_READ_URI_PERMISSION` et le MIME demandé ; aucune URI `file://` exposée ;
      le cache est purgé/plafonné.
- [ ] Aller-retour SAF sans perte : un `.imgn` enregistré via `saveDocument` puis rouvert via
      `pickDocument` restitue exactement l'archive (pixels, calques, réglages, contrôles,
      recadrage, sélection) ; un export PNG/TIFF relu est pixel-exact.
- [ ] Noms d'affichage et extensions corrects pour `.imgn` (`application/x-imgn`), PNG, JPEG,
      WebP, TIFF, HEIC ; noms dangereux nettoyés ; MIME cohérent ; détection finale par
      signature dans Rust.
- [ ] Annulation et erreurs typées (`io_error`, `payload_too_large`, `activity_unavailable`,
      `no_share_target`, `busy`, `unsupported_platform`, `invalid_argument`) couvertes par
      tests, sans panique ni fuite de flux.
- [ ] Repli hors Android : `getStorageDir` renvoie un répertoire local ou `null`,
      `pickDocument`/`saveDocument`/`shareDocument` renvoient `unsupported_platform` ;
      l'interface affiche un message clair ; tests Flutter sur double de canal.
- [ ] Performance : l'ouverture d'une image importée 12 MP via SAF reste dans le budget de
      l'ouverture ≤ 1,5 s (hors temps passé dans le sélecteur système) ; l'export 12 MP
      reste ≤ 800 ms (encodage) et la copie SAF d'un `.imgn` n'ajoute pas de traitement
      bloquant le thread UI.
- [ ] Aucune dépendance propriétaire, aucun libellé de marque, aucune copie de l'interface
      de la référence.

## Différences assumées

- La référence macOS utilise son propre modèle de documents/partage ; nous adoptons
  exclusivement les mécanismes Android standards (SAF et `ShareSheet` système) et un canal
  MethodChannel propre (`com.jufpv.imagin/io`), sans équivalent Apple.
- Aucune permission de stockage large n'est demandée : l'application ne liste jamais le
  stockage de l'appareil ; seul le sélecteur système accorde l'accès aux fichiers choisis.
  Le répertoire de travail et l'autosave restent dans le stockage privé de l'application.
- Le partage passe par une copie en cache et un `FileProvider` (obligatoire sur Android 7+) ;
  le destinataire reçoit une permission de lecture temporaire sur l'URI, pas un chemin
  fichier. Le cache est éphémère et purgé.
- M6 n'enregistre pas de permission persistante sur les URI SAF (`takePersistableUriPermission`) :
  chaque ouverture/enregistrement repasse par le sélecteur ; les « récents » SAF ne sont pas
  rejoués automatiquement. La persistance des URI et le multi-documents sont hors M6.
- Écrire un `.imgn` vers SAF n'est pas atomique au sens POSIX (pas de `rename` fournisseur) :
  l'atomicité temporaire + `fsync` + `rename` est garantie pour le stockage interne et le WAL ;
  sur SAF, les octets complets sont sérialisés avant écriture et une erreur d'écriture est
  signalée.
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
| 2026-12-14 | M6 | Contrats posés — implémentation et validation en cours | `ui/android/app/src/main/AndroidManifest.xml` (aucune permission stockage, FileProvider à ajouter) ; `ui/android/app/src/main/kotlin/com/jufpv/imagin/MainActivity.kt` (canal `com.jufpv.imagin/io` à brancher) ; `ui/lib/domain/session.dart` (`configureStorage`, `openDocumentBytes`, `saveNativeDocument`, `exportDocumentFile`) ; `docs/PLAN.md` §5 (M6) et `docs/ARCHITECTURE.md` §8.2 ; documentation publique Android SAF/FileProvider. Reste à implémenter le canal Kotlin, le `FileProvider`/`file_paths.xml`, le double Dart, les tests d'instrumentation (annulation, permissions, partage) et les mesures de latence. |
