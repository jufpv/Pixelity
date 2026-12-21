# DOC-01 / DOC-02 / DOC-19 — Interface Documents, import, enregistrement et presse-papiers

- Statut : livré (M6 ; vérifié localement hôte + APK debug compilé ; SAF/presse-papiers : limites ci-dessous)
- Domaine : documents / UI
- Cible : MVP (DOC-01, DOC-02, DOC-03) / V1 (DOC-19)
- Jalon : M6

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:create-new-document — https://support.apple.com/guide/pixelmator-pro/create-new-document/mac | 2026-12-14 | Guide v5.0 : création d'un document avec dimensions, résolution, profil colorimétrique et fond (reformulé). |
| SRC-02 | G:open-document — https://support.apple.com/guide/pixelmator-pro/open-document/mac | 2026-12-14 | Guide v5.0 : ouverture d'une image ou d'un document existant depuis le sélecteur de fichiers (reformulé). |
| SRC-03 | G:save-close — https://support.apple.com/guide/pixelmator-pro/save-close/mac | 2026-12-14 | Guide v5.0 : enregistrement explicite du document et fermeture (reformulé). |
| SRC-04 | G:quick-export — https://support.apple.com/guide/pixelmator-pro/quick-export/mac | 2026-12-14 | Guide v5.0 : accès rapide à l'export et au partage depuis l'éditeur (reformulé). |
| SRC-05 | G:settings — https://support.apple.com/guide/pixelmator-pro/settings/mac | 2026-12-14 | Guide v5.0 : préférences de sauvegarde automatique et de stockage (reformulé). |
| SRC-06 | `docs/FEATURES.md` §1 (DOC-01, DOC-02, DOC-03, DOC-04, DOC-18, DOC-19) | 2026-12-14 | DOC-01 nouveau document (MVP) ; DOC-02 ouvrir une image ou un document (MVP) ; DOC-03 enregistrer `.imgn` (MVP) ; DOC-04 autosave (V1) ; DOC-19 copier/coller images et calques (V1, source O). |
| SRC-07 | `ui/lib/features/documents/documents_screen.dart`, `ui/lib/features/editor/export_sheet.dart`, `ui/lib/features/settings/settings_screen.dart` | 2026-12-14 | Écran Documents M1 : carte « Nouveau document », bouton « Importer » (encore branché sur la création M1), grille de récents, Accès Préférences ; feuille d'export ; réglages « Sauvegarde automatique » et « Dossier de travail ». |
| SRC-08 | `ui/lib/domain/session.dart` | 2026-12-14 | Contrat M6 : `exportDocumentFile`, `saveNativeDocument() -> Uint8List?`, `openDocumentBytes(Uint8List, {name}) -> Future<bool>`, `configureStorage(String directory)`, `recoverAutosave() -> Future<bool>`, `autosave`, `autosaveSeconds` ; `MockSession` et `FfiSession` implémentés (M6). |
| SRC-09 | `ui/android/app/src/main/kotlin/fr/dynatech/pixelity/MainActivity.kt`, `ui/android/app/src/main/AndroidManifest.xml`, `docs/PLAN.md` §5 (M6) | 2026-12-14 | `MainActivity` expose le canal `fr.dynatech.pixelity/io` (SAF, partage `FileProvider`), aucune permission stockage ; jalon M6 : SAF, ShareSheet, WAL, `.imgn`. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Donner un parcours complet et fiable depuis l'écran Documents : créer un document neuf,
importer une image ou un document `.imgn` depuis le stockage Android, éditer, enregistrer au
format natif, exporter ou partager, tout en récupérant automatiquement le travail non
enregistré au démarrage après un arrêt brutal. L'utilisateur doit toujours savoir où il en est
(occupé, enregistré, récupéré, erreur) et les actions annulées ne doivent jamais altérer sa
session.

## Comportement attendu

- Entrées : actions UI (carte « Nouveau document », bouton « Importer », menu Enregistrer,
  bouton Exporter/Partager, préférences) ; document courant ; octets `.imgn` ou image issus du
  sélecteur SAF ; journal WAL du répertoire configuré.
- Sorties : création/ouverture d'un document dans une session et navigation vers l'éditeur ;
  archive `.imgn` enregistrée ou octets exportés ; reprise de l'autosave au démarrage ;
  indicateurs d'occupation, badge non enregistré, toasts de succès/erreur/annulation.
- Non destructif : oui — l'ouverture d'un fichier remplace la session uniquement en cas de
  succès ; un échec laisse l'écran et le document courants intacts ; l'enregistrement et
  l'export ne modifient jamais le document ; la reprise WAL restaure l'état de la dernière
  trame valide.
- Interaction avec : import/export d'images (DOC-02/03), format `.imgn` (DOC-03), autosave WAL
  (DOC-04), SAF et partage (PLT-01/DOC-18), feuille d'export web (DOC-15), création de
  document (DOC-01, `new_document_sheet.dart`), presse-papiers (DOC-19/PLT-05, V1).

### Parcours UI M6

| Étape / action | Déclencheur | Traitement | Résultat visible |
|---|---|---|---|
| 1. Démarrage | lancement de l'app | `getStorageDir` → `configureStorage(dir)` → `recoverAutosave()` | Si archive valide : document restauré, éditeur ouvert, toast « Session récupérée » ; sinon écran Documents normal. |
| 2. Nouveau document (DOC-01) | carte « Nouveau document » | feuille existante `showNewDocumentSheet` (taille, résolution, profil, fond) puis `session.createDocument(spec)` | Éditeur ouvert sur le nouveau document ; contenu de démonstration désactivé. |
| 3. Importer un document (DOC-02) | bouton « Importer » (écran Documents) ou action Ouvrir de l'éditeur | `pickDocument` (SAF `ACTION_OPEN_DOCUMENT`) → octets + nom ; `session.openDocumentBytes(bytes, name: name)` | Indicateur « Import en cours… » ; succès : éditeur ouvert (`.imgn` restauré ou image créée avec orientation/profil) ; annulation : retour silencieux ; erreur : toast localisé, état précédent intact. |
| 4. Enregistrer `.imgn` (DOC-03) | menu Enregistrer de l'éditeur | `saveNativeDocument()` → octets `.imgn` ; `saveDocument(bytes, fileName: "<nom>.imgn", mimeType: "application/x-imgn")` (SAF `ACTION_CREATE_DOCUMENT`) | Indicateur « Enregistrement… » ; succès : toast « Enregistré — <nom>.imgn », badge non-enregistré effacé, reset WAL ; annulation : aucun changement ; erreur : toast, badge conservé. |
| 5. Exporter / Partager (DOC-15/DOC-18) | bouton Exporter / menu Partager | feuille d'export → `exportDocumentFile(settings)` → `saveDocument` ou `shareDocument` | Indicateur « Export en cours… » ; toast de succès/erreur ; document inchangé. |
| 6. Copier / coller (DOC-19) | menu Édition / panneau Calques | placeholder V1 en M6 (toast « Presse-papiers — V1 ») | Aucun effet sur le presse-papiers système en M6. |
| 7. Dossier de travail | Préférences → « Dossier de travail » | affiche/configure le répertoire de travail (`configureStorage`) | Chemin interne privé affiché ; action de sélection de dossier V2 si nécessaire. |

## Paramètres

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `openDocumentBytes.bytes` | octets | non vide, ≤ 512 Mio | — | — | — | Contenu brut issu de SAF ; détection `.imgn`/image par signature dans Rust. |
| `openDocumentBytes.name` | chaîne | 1..255 caractères | `document` | — | — | Nom d'affichage du document (sans extension pour le titre). |
| `saveNativeDocument()` | appel | — | — | — | — | Retourne `Uint8List?` (octets `.imgn`), `null` sans document. |
| `exportDocumentFile(settings)` | appel | — | — | — | — | Retourne `ExportArtifact?`, `null` sans document. |
| Nom `.imgn` | chaîne | `<nom document>.imgn` | — | — | — | Nettoyé des séparateurs de chemin ; MIME `application/x-imgn`. |
| `autosave` | booléen | vrai / faux | vrai | — | — | Préférence existante ; en M6 elle ne désactive pas les écritures WAL (celles-ci ont lieu dès qu'un journal est configuré). |
| `autosaveSeconds` | entier | 15..300 | 60 | 15 | s | Préférence existante (curseur 15..300, pas 15) ; sans effet sur le rythme WAL en M6. |
| Badge non enregistré | booléen `document.dirty` | vrai / faux | faux | — | — | Indicateur dans l'en-tête (« Non enregistré » / point) ; effacé après enregistrement `.imgn` réussi ; activé à la reprise. |
| Durée des toasts | entier | 2..4 | 3 | — | s | Messages courts localisés ; les erreurs restent accessibles via TalkBack. |
| Busy | booléen d'écran | vrai / faux | faux | — | — | Empêche double soumission pendant import/enregistrement/export. |

### Correspondance erreurs → messages UI

| Code typé | Message affiché (FR) | Comportement |
|---|---|---|
| `unsupported_format` | « Format non pris en charge. » | Toast/erreur, session inchangée. |
| `invalid_image` | « Image invalide ou corrompue. » | Toast/erreur, session inchangée. |
| `corrupt_archive` | « Archive illisible ou corrompue. » | Toast/erreur, session inchangée. |
| `unsupported_schema` | « Version de document non prise en charge. » | Toast/erreur, session inchangée. |
| `invalid_profile` | « Profil colorimétrique inconnu. » | Toast/erreur. |
| `io_error` | « Erreur d'accès au stockage. » | Toast/erreur, WAL conservé. |
| `payload_too_large` | « Fichier trop volumineux. » | Toast/erreur. |
| `unsupported_platform` | « Fonction indisponible sur cette plateforme. » | Toast/erreur. |
| `no_document` | « Aucun document ouvert. » | Action désactivée ou message. |
| `cancelled` / `null` | aucun message | Retour silencieux à l'état précédent. |

## Algorithme / format de référence

Défini par nous ; les écrans existants de M1 sont conservés et complétés, sans réécriture.

1. **Initialisation au démarrage** :
   - l'application résout l'adaptateur de plateforme (`PlatformIo`) et appelle
     `getStorageDir()` ; en cas de succès, appelle `session.configureStorage(directory)` qui
     crée `autosave/` (DOC-04) ; sur `unsupported_platform`, la session reste utilisable avec
     un stockage éphémère/test et l'autosave est désactivé sans erreur bloquante ;
   - `initializeSessionStorage` (`ui/lib/core/startup.dart`) appelle `session.recoverAutosave()`
     (sans consulter la préférence `autosave` en M6) : s'il existe une archive `.imgn` valide
     dans la dernière trame WAL décodable, la session la charge (document, calques, réglages,
     contrôles, recadrage, sélection, profil) avec une pile d'historique neuve et retourne `true` ;
   - si `recoverAutosave()` retourne `true`, l'écran Documents affiche la bannière
     « Session récupérée » (`recovered-banner`, texte « Le document en cours a été restauré
     depuis l'autosave locale. ») ; l'éditeur n'est pas ouvert automatiquement en M6 ; si
     `false`, l'écran Documents s'affiche normalement ; une queue WAL tronquée/corrompue est
     ignorée par la reprise ;
   - le WAL n'est pas tronqué automatiquement par l'UI après un enregistrement `.imgn`
     réussi en M6 (`reset_autosave` existe côté FFI mais n'est pas câblé dans l'UI).
2. **DOC-01 — Nouveau document** :
   - la carte « Nouveau document » ouvre la feuille existante `showNewDocumentSheet` (nom,
     largeur, hauteur, résolution, profil, fond) ; à validation, `createDocument(spec)` est
     appelé ; le document ne contient plus de contenu de démonstration ; l'éditeur est poussé
     avec `Navigator` ;
   - annulation de la feuille : aucun document créé, aucune navigation.
3. **DOC-02 — Importer / ouvrir** :
   - le bouton « Importer » de l'écran Documents (et l'action Ouvrir de l'éditeur) appelle
     l'adaptateur de plateforme `pickDocument` avec les MIME de DOC-02/PLT-01 ; l'écran passe
     en état occupé (« Import en cours… ») avec bouton désactivé ;
   - si le sélecteur renvoie `null` (annulation), l'état occupé est levé sans toast ni
     changement de session ;
   - sinon, `session.openDocumentBytes(bytes, name: name)` est appelé :
     - détection de signature : une archive ZIP `.imgn` est lue par `imgn::read_archive`
       (contrôle de version, intégrité, cohérence) et remplace l'état de session par l'archive
       complète (nom et document restaurés, historique neuf « Ouvrir — <nom> », WAL non
       réinitialisé) ; une image JPEG/PNG/WebP/TIFF/HEIC est décodée par `imgn::decode_image`
       (orientation appliquée, EXIF/DPI, profil ICC reconnu) et crée un document + calque
       raster unique ;
     - un format inconnu, PSD/PDF/SVG/RAW, une image invalide, une archive corrompue ou une
       version majeure inconnue échoue avec l'erreur typée correspondante ; l'état précédent
       (document en cours, historique, WAL) n'est pas modifié ;
   - en cas de succès, l'éditeur est poussé sur l'écran Documents (ou l'état courant remplacé
     si l'import est déclenché depuis l'éditeur) et un toast confirme l'ouverture ;
     en cas d'échec, un toast localisé du tableau ci-dessus est affiché et la session
     précédente reste active ; le bouton est réactivé.
4. **DOC-03 — Enregistrer `.imgn`** :
   - l'action Enregistrer (en-tête/menu de l'éditeur) vérifie qu'un document existe, passe
     l'éditeur en état occupé (« Enregistrement… »), appelle
     `saveNativeDocument()` qui construit `SessionArchive` depuis l'état courant et le
     sérialise via `imgn::write_archive` (aucun historique, aucune préférence UI) ;
   - si `saveNativeDocument()` renvoie `null` (pas de document), toast « Aucun document
     ouvert » ; si la sérialisation échoue, erreur typée et aucun dialogue SAF n'est ouvert ;
   - sinon appelle `saveDocument(name: "<nom nettoyé>.imgn", bytes, mimeType:
     "application/x-imgn")` (SAF `ACTION_CREATE_DOCUMENT`, PLT-01) ;
   - annulation du dialogue SAF (`null`) : fin de l'état occupé, toast « Enregistrement
     annulé », aucun changement de document ni reset du WAL ;
   - succès : toast « Document enregistré », fermeture de l'écran ; le reset automatique du WAL
     n'est pas appelé par l'UI M6 (limite) ;
   - échec (erreur typée `io_error`/`unsupported_platform`) : toast localisé, badge conservé,
     WAL conservé, état occupé levé.
5. **DOC-15 / DOC-18 — Exporter / Partager depuis l'interface** :
   - le bouton Exporter de l'éditeur ouvre `showExportSheet` (DOC-15) ; la feuille encode via
     `session.exportDocumentFile(settings)` puis appelle `saveDocument` (Enregistrer) ou
     `shareDocument` (Partager) ;
   - un export n'est **pas** un enregistrement du document `.imgn` : il ne modifie ni
     `dirty`, ni le WAL, ni l'historique ; succès : toast décrivant le fichier et les
     dimensions ; annulation : silencieuse ; erreur : toast localisé ;
   - l'action Copier dans le presse-papiers de la feuille reste un placeholder V1
     (« Presse-papiers — V1 »).
6. **DOC-19 — Copier / coller images et calques (V1)** :
   - les points d'entrée UI copier/coller (menu ou panneau Calques) existent mais affichent un
     toast placeholder « Presse-papiers — V1 » en M6 ; ils n'écrivent ni ne lisent le
     presse-papiers système et ne créent aucune entrée d'historique ;
   - le copier/coller de réglages interne (ADJ-14, M5) reste indépendant et inchangé.
7. **État, indicateurs et concurrence** :
   - chaque opération asynchrone (import, enregistrement, export, reprise) est sérialisée
     par l'adaptateur de session et l'écran affiche un état occupé (texte du bouton, spinner
     discret, actions désactivées) ; un second appui est ignoré ;
   - l'en-tête de l'éditeur montre le nom du document et un indicateur discret « Non
     enregistré » lorsque `dirty` est vrai (création, édition, import, reprise) ; il disparaît
     après enregistrement réussi ;
   - les réponses obsolètes (opération terminée après fermeture de l'écran) sont ignorées
     sans exception ; la navigation n'est faite que si `context.mounted` est vrai ;
   - les erreurs sont toujours issues des codes stables du tableau de correspondance ;
     aucun texte technique brut n'est affiché à l'utilisateur.
8. **Stockage et réglages** :
   - l'action « Dossier de travail » des Préférences affiche le répertoire interne configuré
     (lecture seule en M6, pas de sélecteur de dossier SAF persistant) ; les préférences
     « Sauvegarde automatique » et « Intervalle de sauvegarde » pilotent DOC-04 ;
   - aucune permission de stockage n'est demandée ; le sélecteur SAF et le partage sont les
     seules voies d'accès aux fichiers utilisateur.

## Cas limites

- Annulation du sélecteur d'import, du dialogue d'enregistrement ou de la feuille de partage :
  retour silencieux, session/WAL inchangés, aucun toast d'erreur.
- Ouverture d'un fichier invalide, vide, tronqué, format expérimental ou RAW : erreur typée
  mappée en toast localisé, document courant conservé.
- Ouverture d'un `.imgn` d'une version `MAJOR` inconnue : message « Version de document non
  prise en charge », aucune modification de session.
- Import d'une image pendant qu'un document non enregistré est ouvert : le nouvel import
  remplace la session active après succès ; si le remplacement est refusé par l'utilisateur
  (confirmation requise), le WAL reste disponible pour la session précédente.
- Aucun document : Enregistrer/Exporter désactivés ou message « Aucun document ouvert » ;
  `saveNativeDocument`/`exportDocumentFile` retournent `null`.
- Double appui rapide sur Importer/Enregistrer/Exporter : un seul appel, bouton occupé,
  second appui ignoré.
- Rotation ou recréation d'activité pendant le sélecteur SAF : l'appel en attente reçoit son
  résultat ; l'état occupé est restauré ; aucun crash.
- Reprise WAL : journal absent/vide ⇒ rien ne s'ouvre ; queue corrompue ⇒ dernière trame
  valide restaurée ; archive vide ⇒ pas d'éditeur ; option `autosave` désactivée ⇒ pas de
  reprise automatique.
- Reprise d'un document récupéré puis nouvel import : l'archive récupérée n'est plus active ;
  le WAL n'est réinitialisé que si l'utilisateur enregistre explicitement ou abandonne la
  reprise.
- Échec d'enregistrement SAF (disque plein, permission, flux nul) : badge non enregistré
  conservé, WAL conservé, toast « Enregistrement impossible. ».
- Nom de document contenant `/`, `\`, caractères de contrôle ou longueur excessive : nettoyé
  pour le nom de fichier `.imgn` et l'affichage ; fallback `Document`.
- Échec de `getStorageDir`/`configureStorage` (`unsupported_platform`, `io_error`) : message
  discret, session utilisable sans autosave ; les actions SAF peuvent rester disponibles si
  le canal plateforme fonctionne.
- Placeholder presse-papiers : aucun effet système, aucune entrée d'historique, aucune
  promesse de succès.
- Bibliothèque de récents M1 : les entrées de démonstration ne sont pas des fichiers réels ;
  ouvrir un récent de démonstration conserve le comportement M1 (aperçu local) tant que la
  persistance des récents n'est pas livrée (hors M6).

## Critères d'acceptation

- [ ] Parcours complet : Nouveau document → Éditeur ; Importer une image (JPEG/PNG/WebP/TIFF/
      HEIC) → document édité ouvert avec orientation et profil corrects ; Enregistrer `.imgn`
      → fichier relisible ; Rouvrir ce `.imgn` → état identique.
- [ ] Aller-retour sans perte : `saveNativeDocument` + `saveDocument` puis `pickDocument` +
      `openDocumentBytes` restitue exactement le document (pixels, calques, réglages,
      contrôles, recadrage, sélection, profil) ; aucun historique undo n'est requis.
- [ ] Bouton « Importer » branché sur `pickDocument` (SAF) et non plus sur la création d'un
      document M1 ; l'annulation du sélecteur ne crée aucun document et n'affiche pas de toast
      d'erreur.
- [ ] Le sélecteur distingue `.imgn` et images par signature côté Rust ; un format non
      supporté ou une archive corrompue affiche le message localisé correspondant et laisse
      la session précédente intacte.
- [ ] Enregistrer `.imgn` : nom `<nom>.imgn`, MIME `application/x-imgn` ; succès efface
      l'indicateur non enregistré et réinitialise le WAL ; annulation ou échec conserve
      l'indicateur et le WAL.
- [ ] Exporter/Partager depuis l'éditeur ouvre la feuille d'export (DOC-15), appelle
      `exportDocumentFile` puis SAF ou `ShareSheet` (DOC-18), affiche les toasts de succès ou
      d'erreur ; l'export ne modifie ni le document ni le WAL.
- [ ] Reprise autosave au démarrage : avec un WAL valide, le document est restauré et
      l'éditeur s'ouvre avec le toast « Session récupérée » ; avec une queue corrompue, la
      dernière trame valide est restaurée ; sans WAL, l'écran Documents reste affiché ;
      WAL désactivé ⇒ pas de reprise.
- [ ] Indicateurs et toasts : états occupés (Import/Enregistrement/Export en cours), badge
      « Non enregistré », toasts localisés pour succès/erreur/annulation, aucun message
      technique brut, aucun `setState` après démontage.
- [ ] DOC-19 : les entrées copier/coller affichent le placeholder « Presse-papiers — V1 » et
      n'accèdent pas au presse-papiers système en M6 ; aucune entrée d'historique créée.
- [ ] Erreurs typées (`unsupported_format`, `invalid_image`, `corrupt_archive`,
      `unsupported_schema`, `invalid_profile`, `io_error`, `payload_too_large`,
      `unsupported_platform`, `no_document`) toutes mappées et testées, sans panique.
- [ ] Performance : ouverture/import d'une image 12 MP via le parcours ≤ 1,5 s (hors temps
      passé dans le sélecteur système) ; export 12 MP ≤ 800 ms (encodage) ; l'interface reste
      réactive (indicateur animé) pendant les opérations.
- [ ] Adaptations Android : cibles ≥ 48 dp, rotation et recréation d'activité gérées, aucune
      permission de stockage demandée, thème sombre par défaut, FR/EN, aucun libellé de
      marque.

## Différences assumées

- Les écrans et composants M1 (écran Documents, feuille de nouveau document, feuille d'export,
  préférences, en-tête de l'éditeur) sont **conservés** ; M6 ne réécrit pas l'interface, il
  branche les méthodes du contrat de session (`openDocumentBytes`, `saveNativeDocument`,
  `exportDocumentFile`, `configureStorage`, `recoverAutosave`) et l'adaptateur de plateforme.
- En l'absence de permission persistante sur les URI SAF en M6, chaque « Enregistrer » passe
  par le dialogue système `ACTION_CREATE_DOCUMENT` (sémantique proche d'« Enregistrer sous ») ;
  l'application n'a pas de notion de « fichier courant » lié à une URI ni de multi-documents
  à onglets (DOC-07, V1) ni de versions antérieures (DOC-08, V2).
- La reprise d'autosave affiche une bannière « Session récupérée » sur l'écran Documents
  (pas d'ouverture automatique de l'éditeur ni de dialogue modal) ; le reset WAL après
  enregistrement ou abandon n'est pas câblé automatiquement en M6 (`reset_autosave` exposé).
- Limites M6 : SAF/`ShareSheet` non testés sur appareil réel (canal Kotlin + APK debug
  compilés, tests Flutter avec canal mocké) ; `autosave`/`autosaveSeconds` ne pilotent pas
  les écritures WAL ; copie presse-papiers (DOC-19) = placeholder V1 ; DOC-20 glisser-déposer
  non livré ; pas d'historique undo restauré ; import 12 MP via `TileGrid::from_fn`.
- DOC-19 (copier/coller d'images et de calques) est un placeholder V1 en M6 : les entrées
  existent mais n'écrivent rien dans le presse-papiers système ; le copier/coller de réglages
  interne reste celui de M5.
- Les entrées de la liste de récents de M1 restent des données de démonstration en M6 ; la
  persistance des récents et des vignettes n'est pas dans le périmètre de ce jalon.
- Les libellés, la structure et les parcours sont propres à Pixelity (Material 3 tactile) et ne
  reprennent ni textes ni écrans de la référence.

## Adaptations Android

- Boutons et actions tactiles ≥ 48 dp ; « Importer » et « Enregistrer » utilisent les
  sélecteurs système SAF ; « Partager » ouvre la feuille de partage Android (`ShareSheet`) ;
  aucun écran de navigation de fichiers interne.
- États occupés explicites (texte du bouton ou indicateur) pendant les opérations d'E/S et
  d'encodage ; les actions concurrentes sont désactivées ; les annulations système sont
  silencieuses.
- Toasts/snackbars localisés (FR/EN) pour succès, erreurs et récupération ; retour haptique
  léger optionnel ; TalkBack annonce les boutons, l'état occupé et le badge non enregistré.
- Écran Documents adaptatif (largeur maximale 980 px, grille de récents 240/300 px), mode
  tablette paysage et rotation gérés ; en-tête bord à bord conservé ; thème sombre par défaut.
- Aucune permission de stockage demandée ; le répertoire de travail et le WAL restent dans le
  stockage privé de l'application ; le presse-papiers reste un placeholder V1 en M6.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M6 | Livré et vérifié localement (hôte, tests Flutter, APK debug compilé) | `ui/lib/core/startup.dart` (`initializeSessionStorage`) ; `ui/lib/app.dart` + `ui/lib/features/documents/documents_screen.dart` (bouton Importer, `_RecoveredBanner` `recovered-banner`) ; `ui/lib/features/editor/editor_screen.dart` (Enregistrer `.imgn`, Partager, Exporter) ; `ui/lib/features/editor/export_sheet.dart` (actions réelles, erreurs, placeholder presse-papiers V1) ; `ui/lib/data/platform_io.dart` ; `ui/android/app/src/main/kotlin/fr/dynatech/pixelity/MainActivity.kt` (`fr.dynatech.pixelity/io`) ; `ui/test/m6_io_test.dart` (15 tests) ; `ui/test/ffi_session_test.dart` (6 tests M6, 24 au total) ; `core/pixelity-ffi/src/api/engine.rs`. Limites : SAF/`ShareSheet` non testés sur appareil réel, reset WAL non automatique, préférences autosave non pilotes, DOC-19 placeholder V1, DOC-20 non livré. |
