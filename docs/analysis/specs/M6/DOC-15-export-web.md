# DOC-15 — Export web optimisé

- Statut : livré (M6 ; export réel vérifié localement hôte + tests Flutter/FFI ; limites ci-dessous)
- Domaine : documents
- Cible : V1
- Jalon : M6

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:export-web — https://support.apple.com/guide/pixelmator-pro/export-web/mac | 2026-12-14 | Guide v5.0 : export optimisé pour le web avec choix du format, de la qualité, du dimensionnement et des métadonnées (reformulé). |
| SRC-02 | G:quick-export — https://support.apple.com/guide/pixelmator-pro/quick-export/mac | 2026-12-14 | Guide v5.0 : export rapide vers un fichier ou partage vers une autre application (reformulé). |
| SRC-03 | G:save-close — https://support.apple.com/guide/pixelmator-pro/save-close/mac | 2026-12-14 | Guide v5.0 : distinction entre enregistrement natif et export vers un format d'image (reformulé). |
| SRC-04 | G:color-management — https://support.apple.com/guide/pixelmator-pro/color-management/mac | 2026-12-14 | Guide v5.0 : profil de sortie et conservation des couleurs à l'export (reformulé). |
| SRC-05 | `ui/lib/features/editor/export_sheet.dart`, `ui/lib/domain/catalog.dart`, `ui/lib/domain/session.dart` | 2026-12-14 | Feuille d'export M1 : formats `exportFormats` (png, jpeg, webp, tiff réels ; heic, psd, pdf, svg expérimentaux), presets `exportPresets` (Original, Web 2× 3840, Web 1× 1920, Vignette 640, Carré 1080), curseurs qualité/échelle, profil, métadonnées, transparence, estimations, actions destination ; contrat `ExportSettings`, `ExportArtifact`, `exportDocumentFile`. |
| SRC-06 | `core/pixelity-core/src/export.rs`, `docs/FEATURES.md` §1 (DOC-15, DOC-18), `docs/PLAN.md` §5 (M6) et §6 | 2026-12-14 | `ExportSettings` (format, quality 0..1, scale 0,01..4, profile, keep_metadata, transparent), `ExportResult::simulate` (arrondi des dimensions), budget export JPEG qualité 90 12 MP ≤ 800 ms. |
| SRC-07 | `ui/lib/features/documents/documents_screen.dart`, `docs/ARCHITECTURE.md` §9 | 2026-12-14 | Feuille modale basse (86 % de hauteur), composants `ChoicePill`, `SliderRow`, `ChoiceRow`, `ToggleRow`, `ActionRow`, `PrimaryButton` ; cibles tactiles Material 3. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Produire rapidement un fichier prêt pour le web (taille maîtrisée, qualité réglable, format
moderne, profil colorimétrique choisi) ou le partager vers une autre application, depuis une
feuille d'export unique qui indique les dimensions et une estimation de poids. L'utilisateur
voit clairement quels formats produisent un fichier réel en M6 et quels formats sont réservés à
une version ultérieure.

## Comportement attendu

- Entrées : `ExportSettings` sélectionnés dans la feuille d'export (format, qualité, échelle,
  profil, métadonnées, transparence) ; document courant (dimensions, nom, composition) ;
  action de destination (Enregistrer sur l'appareil, Partager, Copier dans le presse-papiers).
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
| `scale` | réel | 0,1..2 dans la feuille (cœur : 0,01..4) | 1,0 | 0,01 | facteur | Affiche « taille d'origine » à 100 %, sinon « N % » ; dimensions minimales 1×1. |
| `profile` | choix | `sRGB`, `Display P3`, `Adobe RGB`, `ProPhoto RGB`, `Niveaux de gris` | `sRGB` | — | — | Profil de sortie ; conversion de sortie sans modifier le document. |
| `keep_metadata` | booléen | vrai / faux | vrai | — | — | Libellé « Conserver les métadonnées » conservé de M1 ; **accepté mais sans effet en M6** (aucun EXIF/ICC réinjecté). |
| `transparent` | booléen | vrai / faux | vrai | — | — | Affiché seulement pour PNG, WebP, TIFF ; masqué pour JPEG (composition blanche obligatoire). |
| `preset` | choix | Original, Web 2×, Web 1×, Vignette, Carré | Original | — | — | Règle l'échelle : `width cible / largeur document`, bornée `[0,05, 2]` (1 pour Original). |
| Largeur/hauteur affichées | entiers | ≥ 1 | — | — | px | `round(largeur × scale)`, `round(hauteur × scale)` (même formule que l'export réel). |
| Estimation | chaîne | — | — | — | Ko / Mo | Formule indicative ci-dessous, recalculée à chaque changement. |

### Presets web (`exportPresets`)

| Preset | Largeur cible | Effet sur `scale` | Remarque |
|---|---|---|---|
| Original | 0 (inchangé) | 1,0 | Taille d'origine du document. |
| Web 2× | 3 840 px | `clamp(3840 / largeur, 0,05, 2)` | Grande image web / écran haute densité. |
| Web 1× | 1 920 px | `clamp(1920 / largeur, 0,05, 2)` | Taille web courante. |
| Vignette | 640 px | `clamp(640 / largeur, 0,05, 2)` | Vignette / miniature. |
| Carré | 1 080 px | `clamp(1080 / largeur, 0,05, 2)` | Règle l'échelle pour une largeur cible de 1080 px (sans recadrage carré automatique en M6). |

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

1. **Ouverture de la feuille** : `showExportSheet(context, session)` ouvre un
   `showModalBottomSheet` à 86 % de la hauteur, en-tête « Exporter » avec sous-titre
   `<format> · <largeur> × <hauteur> px · <estimation>` ; tous les contrôles sont en état
   local de la feuille (`_format`, `_quality`, `_scale`, `_profile`, `_metadata`,
   `_transparent`, `_preset`). Le bouton principal affiche
   « Exporter · <estimation> » et est désactivé pendant l'opération (`_busy`).
2. **Validation des entrées** :
   - `format` inconnu ou expérimental (HEIC, PSD, PDF, SVG) : l'encodage réel renvoie
     `unsupported_format` ; l'interface affiche un message localisé et aucune destination
     n'est appelée ;
   - `profile` hors des 5 libellés : `invalid_profile` ;
   - `scale` borné à `[0,1, 2]` par le curseur (le cœur applique `[0,01, 4]`) ; `quality`
     borné à `[0,1]` (affiché `[0,1..1]` pour les formats lossy) ;
   - dimensions de sortie : `max(1, round(width × scale))` et `max(1, round(height × scale))`,
     identiques à `ExportResult::simulate` (arrondi au plus loin de zéro).
3. **Presets et estimation** :
   - sélectionner un preset met à jour `_scale` :
     `p.width == 0 ? 1 : clamp(p.width / document.width, 0.05, 2)` (formule de la feuille
     existante) ; l'utilisateur peut ensuite ajuster finement l'échelle ;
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
5. **Actions de destination** :
   - **Enregistrer sur l'appareil** (bouton principal ou ligne d'action) : encode puis appelle
     `saveDocument(bytes, fileName, mimeType)` via le canal PLT-01 (`ACTION_CREATE_DOCUMENT`) ;
     si l'utilisateur annule le dialogue SAF, la feuille reste ouverte ou se ferme sans toast
     d'erreur ; si l'enregistrement réussit, toast « Export enregistré — <fileName> » et
     fermeture avec le message ; en cas d'erreur typée, toast localisé et bouton réactivé ;
   - **Partager vers une autre application** : encode puis appelle `shareDocument(bytes,
     fileName, mimeType)` (cache + `FileProvider` + `ACTION_SEND` / feuille de partage
     Android, DOC-18) ; toast « Export prêt à partager » ou message d'erreur ; l'annulation
     éventuelle n'altère pas le document ;
   - **Copier dans le presse-papiers** : action présente dans la feuille mais **placeholder
     V1** en M6 — affiche un toast « Presse-papiers — V1 » sans écrire d'image dans le
     presse-papiers système (DOC-19 et PLT-05 sont V1) ;
   - **Annuler / fermer** : ferme la feuille sans encodage supplémentaire ni modification du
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
   sur l'appareil cible (PLAN §6) ; WebP 12 MP dans le même budget cible ; les formats sans
   perte PNG/TIFF visent le même ordre de grandeur et sont mesurés et consignés. La feuille
   n'effectue aucun calcul de pixels côté Dart.

## Cas limites

- Document 1×1 ou très petit : dimensions d'export bornées à 1×1, estimation calculée sans
  division par zéro, encodage valide.
- Échelle minimale 0,1 (feuille) ou 0,01 (cœur) : `round` puis `max(1)` ; aucune dimension
  nulle ; très grande échelle 2× sur un document déjà volumineux : erreur mémoire éventuelle
  `invalid_image`/`encode_failed` signalée sans crash.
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
- Preset « Carré » : règle l'échelle sur 1080 px de large sans recadrage automatique ; le
  rapport d'origine est conservé (documenté, pas de rognage surprise).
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
- [ ] Le curseur d'échelle (0,1..2, pas 0,01, défaut 1), les preset web (Original, Web 2×
      3840, Web 1× 1920, Vignette 640, Carré 1080) et les dimensions affichées correspondent
      aux dimensions réelles de l'export.
- [ ] Le choix du profil (5 libellés, défaut sRGB) convertit réellement la sortie sans
      modifier le document ; ΔE00 moyen ≤ 1,0 / max ≤ 3,0 sur le corpus M5 ; profil inconnu ⇒
      `invalid_profile`.
- [ ] Métadonnées : case présente, défaut cochée, transmise dans `ExportSettings` mais
      **sans effet en M6** (EXIF/ICC non réinjectés) ; transparence : case présente uniquement
      pour PNG/WebP/TIFF, composition sur blanc pour JPEG.
- [ ] Nom de fichier, extension et type MIME conformes au tableau ; le message d'export
      indique dimensions et résumé cohérents ; l'estimation est recalculée en direct et
      formatée en Ko/Mo comme spécifié.
- [ ] Actions Enregistrer/Partager branchées sur SAF et `ShareSheet` (PLT-01) : enregistrer
      un PNG/JPEG/WebP/TIFF/`.imgn` produit un fichier relisible ; partager émet une URI
      `FileProvider` lisible par l'application cible ; l'annulation est silencieuse.
- [ ] Placeholder presse-papiers : l'action affiche un toast « Presse-papiers — V1 » et
      n'écrit rien dans le presse-papiers système en M6.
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

- Les presets web (`Web 2×`, `Web 1×`, `Vignette`, `Carré`) sont des préréglages propres à
  Pixelity, définis par des largeurs cibles simples ; « Carré » règle uniquement l'échelle
  (largeur 1080 px) et ne recadre pas automatiquement en M6.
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
- Aucune reprise de l'interface ou des libellés de boîte d'export de la référence ; la
  présentation reprend les composants Material 3 existants de Pixelity.

## Adaptations Android

- Feuille modale basse à 86 % de hauteur, défilable, adaptée aux téléphones et tablettes ;
  les pastilles de format, curseurs et actions respectent des cibles ≥ 48 dp ; libellés
  FR/EN, thème sombre par défaut.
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
