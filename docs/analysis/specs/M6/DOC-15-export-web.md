# DOC-15 — Export web optimisé

- Statut : livré (M6 ; export réel vérifié localement hôte + tests Flutter/FFI ; limites ci-dessous)
- Domaine : documents
- Cible : V1
- Jalon : M6

## Intention

Produire rapidement un fichier prêt pour le web (taille maîtrisée, qualité réglable, format
moderne, profil colorimétrique choisi) ou le partager vers une autre application, depuis une
feuille d'export unique qui indique les dimensions et une estimation de poids. L'utilisateur
voit clairement quels formats produisent un fichier réel en M6 et quels formats sont réservés à
une version ultérieure.

## Comportement attendu

- Entrées : `ExportSettings` sélectionnés dans la fenêtre d'export (format, qualité, champs
  largeur/hauteur en pixels liés pour conserver les proportions, profil, métadonnées,
  transparence) ; document courant (dimensions, nom, composition) ; sélecteur de destination
  « Appareil / Partage / Presse-papier » au-dessus du bouton d'export, qui pilote l'action
  du bouton.
- Sorties : `ExportArtifact { bytes, fileName, mimeType, message, width, height }` via
  `PixelitySession.exportDocumentFile(settings)` ; fichier créé par SAF (`saveDocument`) ou URI
  de partage via `shareDocument` ; toasts de succès/erreur/annulation ; dimensions et
  estimation mises à jour en direct dans l'en-tête de la feuille.
- Non destructif : oui — l'export compose une copie de sortie, applique échelle et conversion
  de profil sur cette copie uniquement ; le document, son profil, ses tuiles, sa sélection et
  son historique ne changent jamais.
- Interaction avec : import/export d'images (DOC-02/03), SAF et partage (PLT-01 / DOC-18),
  profil du document (CLR-02), écran Éditeur et Documents (DOC-01/02/19), presse-papiers
  (DOC-19/PLT-05, V1), WAL (l'export n'est pas un enregistrement explicite du document et ne
  réinitialise pas le journal).

## Paramètres

### Feuille d'export

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `format` | choix | `png`, `jpeg`, `webp`, `tiff`, `heic` (V2), `psd` (V2), `pdf` (V2), `svg` (V2) | `png` | — | — | Les 4 derniers affichent un badge « V2 » et échouent en `unsupported_format`. |
| `quality` | réel | 0,1..1 (lossy uniquement : JPEG, WebP, HEIC) | 0,9 | 0,01 | — | Masqué pour PNG/TIFF ; en M6, effectif pour JPEG seulement — WebP est exporté sans perte (qualité ignorée) et HEIC est refusé. |
| `width` | entier | 1 %..400 % de la largeur document (≥ 1) | largeur document | 1 | px | Champ « Largeur » ; modifier la largeur met à jour la hauteur proportionnellement (`round(hauteur doc × scale)`). |
| `height` | entier | 1 %..400 % de la hauteur document (≥ 1) | hauteur document | 1 | px | Champ « Hauteur » sur la même ligne ; modifier la hauteur met à jour la largeur proportionnellement. `scale` interne = `width / largeur doc` (ou `height / hauteur doc`), borné `[0,01, 4]`. |
| `profile` | choix | `sRGB`, `Display P3`, `Adobe RGB`, `ProPhoto RGB`, `Niveaux de gris` | `sRGB` | — | — | Profil de sortie ; conversion de sortie sans modifier le document. |
| `keep_metadata` | booléen | vrai / faux | vrai | — | — | Libellé « Conserver les métadonnées » conservé de M1 ; **accepté mais sans effet en M6** (aucun EXIF/ICC réinjecté). |
| `transparent` | booléen | vrai / faux | vrai | — | — | Affiché seulement pour PNG, WebP, TIFF ; masqué pour JPEG (composition blanche obligatoire). |
| `destination` | choix | Appareil, Partage, Presse-papier | Appareil | — | — | Sélecteur segmenté au-dessus du bouton principal ; le bouton « Exporter » exécute l'action correspondante. |
| Dimensions affichées | entiers | ≥ 1 | — | — | px | Reprennent exactement les champs Largeur/Hauteur, qui sont les dimensions réelles de l'export. |
| Estimation | chaîne | — | — | — | Ko / Mo | Formule indicative ci-dessous, recalculée à chaque changement. |

Format et profil colorimétrique sont présentés comme des **menus de sélection (select-options)**
avec libellé au-dessus ; la largeur et la hauteur sont deux **champs numériques** sur la même
ligne. Les pilules, le préréglage de taille et le curseur d'échelle ne sont plus affichés.

### Presets web historiques (`exportPresets`)

Les constantes `exportPresets` et la fonction `exportScaleForWidthPreset` restent définies
dans le domaine pour compatibilité/tests, mais ne sont plus utilisées par la fenêtre d'export :
les champs Largeur/Hauteur les remplacent.

### Estimation de taille (indicative)

| Format | Formule (`p` = nombre de pixels de sortie) | Remarque |
|---|---|---|
| PNG | `p × 0,95` octets | Majoration indicative sans perte. |
| JPEG | `p × 0,22 × (0,4 + quality)` octets | Croît avec la qualité. |
| WebP | `p × 0,16 × (0,4 + quality)` octets | Croît avec la qualité. |
| TIFF | `p × 3,0` octets | Sans perte. |
| PSD (V2) | `p × 0,7` octets | Affiché à titre indicatif, non exportable M6. |
| Autres (HEIC, PDF, SVG) | `p × 0,5` octets | Affiché à titre indicatif, non exportable M6. |

Formatage : au-delà de 1 048 576 octets, `≈ X,Y Mo` (1 décimale) ; sinon `≈ N Ko` arrondi.

### Noms de fichier et types MIME

| Format | Extension | MIME | Nom par défaut |
|---|---|---|---|
| PNG | `.png` | `image/png` | `<nom document>.png` |
| JPEG | `.jpg` | `image/jpeg` | `<nom document>.jpg` |
| WebP | `.webp` | `image/webp` | `<nom document>.webp` |
| TIFF | `.tif` | `image/tiff` | `<nom document>.tif` |
| HEIC (V2) | `.heic` | `image/heic` | `<nom document>.heic` |
| PSD (V2) | `.psd` | `image/vnd.adobe.photoshop` | `<nom document>.psd` |
| PDF (V2) | `.pdf` | `application/pdf` | `<nom document>.pdf` |
| SVG (V2) | `.svg` | `image/svg+xml` | `<nom document>.svg` |

## Algorithme / format de référence

Défini par nous ; l'encodage réel s'appuie sur le pipeline DOC-02/03 et les standards publics
PNG/JPEG/WebP/TIFF/ICC.

1. **Ouverture de la fenêtre flottante** : `showExportSheet(context, session)` ouvre
   une fenêtre flottante dédiée (`FloatingPanelHost` + `FloatingCard`, sans fond assombri)
   au lieu d'une feuille basse ; en-tête « Exporter » avec sous-titre
   `<format> · <largeur> × <hauteur> px · <estimation>` ; tous les contrôles sont en état
   local de la fenêtre (`_format`, `_quality`, `_widthController`,
   `_heightController`, `_scale`, `_profile`, `_metadata`, `_transparent`,
   `_destination`). Le bouton principal affiche « Exporter · <estimation> » et est
   désactivé pendant l'opération (`_busy`) ou si les dimensions sont invalides.
2. **Validation des entrées** :
   - `format` inconnu ou expérimental (HEIC, PSD, PDF, SVG) : l'encodage réel renvoie
     `unsupported_format` ; l'interface affiche un message localisé et aucune destination
     n'est appelée ;
   - `profile` hors des 5 libellés : `invalid_profile` ;
   - `scale` borné à `[0,01, 4]` (le cœur applique la même borne) ; un champ largeur/hauteur
     hors plage ou vide désactive le bouton Exporter ; `quality` borné à `[0,1]`
     (affiché `[0,1..1]` pour les formats lossy) ;
   - dimensions de sortie : les champs `width × height` sont liés par le ratio du document ;
     modifier la largeur calcule `scale = width / largeur_document` puis
     `height = max(1, round(hauteur_document × scale))`, et inversement pour la hauteur ;
     l'encodage utilise `round(largeur_document × scale)` et `round(hauteur_document × scale)`,
     identiques aux valeurs affichées.
3. **Dimensions liées et estimation** :
   - les préréglages de taille et le curseur d'échelle sont remplacés par les deux champs
     « Largeur » et « Hauteur » sur une même ligne ; ils restent synchronisés dans les deux
     sens pour conserver les proportions du document ;
   - `_pixels = largeur_sortie × hauteur_sortie` ; l'estimation applique la formule du tableau
     ci-dessus à chaque reconstruction de la feuille ; elle est purement indicative et ne
     pilote jamais l'encodage ; après l'export réel, le message utilise la taille réelle des
     octets produits (ou le message de `ExportArtifact`).
4. **Encodage réel** :
   - `session.exportDocumentFile(settings)` compose le document à résolution native
     (`render_document`), rééchantillonne si `scale != 1` par plus proche voisin
     (`resample_nearest` en M6), compose sur blanc si `transparent = false` ou JPEG,
     convertit la frame sRGB vers le profil de sortie via `pixelity-color`/`lcms2` si
     nécessaire, encode dans le format demandé (PNG/JPEG/TIFF sans perte ou avec perte
     selon le format ; WebP sans perte uniquement) et retourne `ExportArtifact` avec
     `bytes`, `fileName`, `mimeType`, `message`, `width`, `height` ;
   - le nom de fichier est `<nom du document nettoyé>.<extension>` ; le message reprend le
     format `Export — <nom>.<ext> (<largeur> px de large, <résumé>)` (ou le libellé M1
     compatible) et les dimensions effectives ;
   - l'encodage s'exécute hors thread UI ; si la feuille est démontée pendant l'attente,
     aucune navigation/toast n'est tenté.
5. **Destination et bouton principal** :
   - un sélecteur segmenté fixe « Appareil / Partage / Presse-papier » est placé
     au-dessus du bouton « Exporter » ; seul le libellé est affiché, sans section
     Destination dans la liste des réglages ;
   - le bouton « Exporter » exécute l'action correspondant au choix :
   - **Appareil** : encode puis appelle `saveDocument(bytes, fileName, mimeType)` via le canal
     PLT-01 (`ACTION_CREATE_DOCUMENT`) ;
     si l'utilisateur annule le dialogue SAF, la feuille reste ouverte ou se ferme sans toast
     d'erreur ; si l'enregistrement réussit, toast « Export enregistré — <fileName> » et
     fermeture avec le message ; en cas d'erreur typée, toast localisé et bouton réactivé ;
   - **Partage** : encode puis appelle `shareDocument(bytes, fileName, mimeType)` (cache +
     `FileProvider` + `ACTION_SEND` / feuille de partage Android, DOC-18) ; toast « Export
     prêt à partager » ou message d'erreur ; l'annulation éventuelle n'altère pas le
     document ;
   - **Presse-papier** : choix présent dans le sélecteur mais **placeholder V1** en M6 —
     affiche un toast d'indisponibilité sans écrire d'image dans le presse-papiers système
     (DOC-19 et PLT-05 sont V1) ;
   - **Annuler / fermer** : ferme la fenêtre sans encodage supplémentaire ni modification du
     document ou du WAL ; aucun enregistrement n'est considéré comme explicite (le WAL n'est
     pas réinitialisé par un export).
6. **Erreurs typées et messages** :
   - `no_document` : aucun document ouvert ⇒ message « Aucun document ouvert. » ;
   - `unsupported_format` : format expérimental ⇒ « Format réservé à une version ultérieure. » ;
   - `invalid_profile` : « Profil colorimétrique inconnu. » ;
   - `encode_failed` / `invalid_image` : « Export impossible. » ;
   - `io_error` : erreur SAF/disque ⇒ « Enregistrement impossible. » ;
   - `unsupported_platform` : partage/enregistrement indisponible hors Android ⇒ message
     explicite ;
   - toute exception est capturée, le bouton est réactivé, jamais de panique ni d'état
     `_busy` bloqué.
7. **Performance** : l'export réel doit tenir le budget M6 : composition + rééchantillonnage +
   conversion éventuelle + encodage d'un document 12 MP en JPEG qualité 90 en **≤ 800 ms**
   sur l'appareil cible (budgets de performance) ; WebP 12 MP dans le même budget cible ; les formats sans
   perte PNG/TIFF visent le même ordre de grandeur et sont mesurés et consignés. La feuille
   n'effectue aucun calcul de pixels côté Dart.

## Cas limites

- Document 1×1 ou très petit : dimensions d'export bornées à 1×1, estimation calculée sans
  division par zéro, encodage valide.
- Échelle bornée 0,01..4 (1 %..400 % du document) dans les champs Largeur/Hauteur : `round`
  puis `max(1)` ; aucune dimension nulle ; très grande échelle 4× sur un document déjà
  volumineux : erreur mémoire éventuelle `invalid_image`/`encode_failed` signalée sans crash.
- Qualité bornée `0,1..1` dans la feuille (0 et 1 côté cœur) ; qualité ignorée pour PNG/TIFF
  (curseur masqué, valeur conservée dans l'état sans effet sur l'encodage).
- Format expérimental sélectionné : badge V2 visible, estimation affichée à titre indicatif,
  clic sur Exporter/Enregistrer/Partager ⇒ erreur `unsupported_format`, aucun fichier ni
  partage.
- Transparence : case masquée pour JPEG (toujours opaque sur blanc) ; décochée pour
  PNG/WebP/TIFF ⇒ composition sur blanc opaque ; cochée ⇒ alpha conservé.
- Nom de document vide, accents, emojis ou caractères interdits : nettoyage des séparateurs de
  chemin et caractères de contrôle, fallback `Document`; l'extension/MIME restent cohérents.
- Profil `Niveaux de gris` choisi pour une image couleur : conversion en luminance, fichier
  gris/RVB selon codec, message cohérent.
- Champ Largeur ou Hauteur modifié : l'autre champ est recalculé pour conserver le ratio
  du document, sans recadrage automatique ; une valeur vide ou hors plage 1 %..400 %
  désactive le bouton Exporter.
- Annulation du dialogue SAF d'enregistrement ou d'ouverture de la feuille de partage :
  aucune erreur affichée, feuille fermée ou état restauré, document inchangé, WAL intact.
- Double appui sur Exporter : bouton désactivé dès `_busy = true`, un seul encodage en vol.
- Fermeture de la feuille pendant l'encodage : résultat ignoré proprement, aucune exception
  `setState` après démontage (`mounted` vérifié).
- Export sans document (`document == null`) : bouton/action sans effet ou message « Aucun
  document ouvert ».
- Copie dans le presse-papiers : toast placeholder V1, aucun effet sur le presse-papiers
  système en M6.
- Erreur disque/SAF après encodage : message d'erreur, les octets restent en mémoire et
  l'utilisateur peut réessayer sans perdre ses réglages de feuille (tant qu'elle reste
  ouverte).

## Critères d'acceptation

- [ ] La feuille expose les formats réels PNG/JPEG/WebP/TIFF et les formats expérimentaux
      HEIC/PSD/PDF/SVG avec badge V2 ; toute sélection d'un format expérimental renvoie
      l'erreur typée `unsupported_format` sans créer de fichier.
- [x] Le curseur de qualité (0,1..1, pas 0,01, défaut 0,9) n'est affiché que pour les formats
      lossy et influence le JPEG ; PNG/TIFF sont sans perte ; WebP est sans perte en M6
      (qualité ignorée, limite).
- [ ] Les champs Largeur/Hauteur liés (sur une même ligne, défaut dimensions du document,
      synchronisation proportionnelle dans les deux sens, plage 1 %..400 %) correspondent aux
      dimensions réelles de l'export ; aucun préréglage ni curseur d'échelle n'est affiché.
- [ ] Le choix du profil (5 libellés, défaut sRGB) convertit réellement la sortie sans
      modifier le document ; ΔE00 moyen ≤ 1,0 / max ≤ 3,0 sur le corpus M5 ; profil inconnu ⇒
      `invalid_profile`.
- [ ] Métadonnées : case présente, défaut cochée, transmise dans `ExportSettings` mais
      **sans effet en M6** (EXIF/ICC non réinjectés) ; transparence : case présente uniquement
      pour PNG/WebP/TIFF, composition sur blanc pour JPEG.
- [ ] Nom de fichier, extension et type MIME conformes au tableau ; le message d'export
      indique dimensions et résumé cohérents ; l'estimation est recalculée en direct et
      formatée en Ko/Mo comme spécifié.
- [ ] Sélecteur de destination « Appareil / Partage / Presse-papier » au-dessus du bouton :
      le bouton Exporter appelle SAF, la feuille de partage ou le message presse-papiers selon
      le choix ; enregistrer un PNG/JPEG/WebP/TIFF/`.imgn` produit un fichier relisible,
      partager émet une URI `FileProvider` lisible par l'application cible et l'annulation
      est silencieuse.
- [ ] Placeholder presse-papiers : le choix Presse-papier suivi du bouton Exporter affiche
      le message d'indisponibilité et n'écrit rien dans le presse-papiers système en M6.
- [ ] Aller-retour sans perte : un export PNG ou TIFF à l'échelle 1 avec le profil du
      document, réimporté, restitue exactement les pixels RGBA8 composés ; le document
      d'origine reste inchangé octet pour octet.
- [ ] Performance : export 12 MP JPEG qualité 90 ≤ 800 ms sur l'appareil cible ; WebP 12 MP
      dans le budget cible ; encodage exécuté hors thread UI, bouton occupé pendant
      l'attente, aucune frame UI bloquée.
- [ ] Erreurs typées (`no_document`, `unsupported_format`, `invalid_profile`, `encode_failed`,
      `invalid_image`, `io_error`, `unsupported_platform`) gérées avec message localisé et
      bouton réactivé ; aucun `setState` après démontage.
- [ ] Export non considéré comme un enregistrement explicite : le WAL n'est pas réinitialisé
      (reset réservé à l'enregistrement `.imgn` réussi, DOC-04).
- [ ] Aucun libellé de marque ; cibles tactiles ≥ 48 dp ; thème sombre par défaut.

## Différences assumées

- Les anciens presets web (`Web 2×`, `Web 1×`, `Vignette`, `Carré`) ne sont plus exposés
  dans la fenêtre d'export ; les champs Largeur/Hauteur liés permettent de saisir directement
  des dimensions en pixels sans recadrage automatique.
- L'estimation de taille est une heuristique linéaire indicative (formules du tableau) et non
  un encodage d'essai ; elle ne garantit pas la taille finale, qui dépend du contenu, du
  profil et de la qualité.
- Les formats HEIC, PSD, PDF et SVG restent visibles dans la liste avec un badge V2 (héritage
  UI M1) mais ne sont pas exportables en M6 : ils renvoient `unsupported_format`, aucune
  sortie partielle n'est produite.
- La copie dans le presse-papiers est un placeholder V1 en M6 : copier une image ou des
  calques (DOC-19, PLT-05) nécessite une gestion du presse-papiers système et sera livré en
  V1 ; aucun faux succès n'est affiché.
- Le libellé « Conserver les métadonnées (EXIF, XMP, position GPS) » hérité de M1 décrit la
  cible ; en M6, `keep_metadata` est accepté mais **sans effet** : aucun EXIF, XMP, GPS ni
  ICC n'est réinjecté à l'export (limite fonctionnelle, voir DOC-02/03).
- Limites M6 : WebP sans perte uniquement (qualité ignorée), HEIC/PSD/PDF/SVG refusés
  (`unsupported_format`), échelle par plus proche voisin, copie presse-papiers placeholder
  V1, SAF/`ShareSheet` non testés sur appareil réel (APK debug compilé), mesure 12 MP hôte
  uniquement (186,08 ms pour JPEG q0,9).
- L'export d'image n'est pas un enregistrement du document `.imgn` : il ne modifie ni le
  document, ni son nom, ni le WAL.
- Aucune reprise de l'interface ou des libellés de boîte d'export du comportement spécifié ; la
  présentation reprend les composants Material 3 existants de Pixelity.

## Adaptations Android

- Feuille modale basse à 86 % de hauteur, défilable, adaptée aux téléphones et tablettes ;
  les pastilles de format, curseurs et actions respectent des cibles ≥ 48 dp ; libellés
  FR/EN/ES, thème sombre par défaut.
- Les actions de destination ouvrent les interfaces système Android : SAF pour « Enregistrer
  sur l'appareil », feuille de partage (`ShareSheet`) pour « Partager vers une autre
  application » ; aucune permission de stockage supplémentaire.
- Pendant l'encodage, le bouton principal affiche « Export en cours… » et est désactivé ; un
  indicateur de progression occupe l'état occupé sans bloquer l'interface ; les réglages de la
  feuille restent modifiables/annulables avant lancement.
- Les toasts/snackbars localisés affichent les erreurs typées et les succès ; l'annulation SAF
  ou de la feuille de partage est silencieuse ; rotation et recréation d'activité gèrent le
  résultat en attente.
- Le placeholder presse-papiers affiche un toast court sans dialogue ; TalkBack annonce les
  libellés, valeurs des curseurs et badges V2 ; retour haptique léger optionnel à la
  validation ; aucun libellé de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M6 | Livré et vérifié localement (hôte + tests Flutter/FFI ; APK debug compilé ; SAF/partage à tester sur appareil) | `ui/lib/features/editor/export_sheet.dart` (formats réels PNG/JPEG/WebP/TIFF, formats V2 refusés avant appel, presets, échelle, profil, estimation, actions Enregistrer/Partager, placeholder presse-papiers V1, erreurs sans fermer la feuille) ; `ui/lib/data/ffi_session.dart` (`exportDocumentFile` → `ExportArtifact`) ; `core/pixelity-ffi/src/api/engine.rs` (`export_document_bytes`, `resample_nearest`, `convert_rgba8`, `encode_image`) ; `ui/test/m6_io_test.dart` (tests export réel, formats expérimentaux, artefacts nuls) ; `ui/test/ffi_session_test.dart` (export PNG, formats expérimentaux) ; `docs/benchmarks/M6-io.md` (JPEG 12 MP 186,08 ms hôte, PNG 28,21 / TIFF 2,99 / WebP lossless 20,20 ms). Limites : `keep_metadata` sans effet, WebP lossless qualité ignorée, échelle plus proche voisin, SAF/partage non testés appareil, copie V1. |
