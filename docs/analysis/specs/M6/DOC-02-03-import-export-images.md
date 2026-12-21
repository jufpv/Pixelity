# DOC-02 / DOC-03 — Import et export d'images

- Statut : livré (M6 ; import/export réels vérifiés localement par 17 tests codec, tests FFI/Dart et `io_bench` hôte ; limites ci-dessous)
- Domaine : documents
- Cible : MVP (DOC-02, DOC-03) / V1 (DOC-15) / V2 (formats expérimentaux, RAW)
- Jalon : M6

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:open-document — https://support.apple.com/guide/pixelmator-pro/open-document/mac | 2026-12-14 | Guide v5.0 : ouverture d'une image ou d'un document depuis le stockage ou une source partagée (reformulé). |
| SRC-02 | G:save-close — https://support.apple.com/guide/pixelmator-pro/save-close/mac | 2026-12-14 | Guide v5.0 : enregistrement au format natif et export vers des formats d'image courants (reformulé). |
| SRC-03 | G:media-formats — https://support.apple.com/guide/pixelmator-pro/media-formats/mac | 2026-12-14 | Guide v5.0 : formats d'image pris en charge à l'ouverture et à l'export, formats étendus réservés à des usages avancés (reformulé). |
| SRC-04 | G:color-management — https://support.apple.com/guide/pixelmator-pro/color-management/mac | 2026-12-14 | Guide v5.0 : profil colorimétrique attaché au document et conservation des couleurs à l'ouverture et à l'export (reformulé). |
| SRC-05 | `core/pixelity-io/src/codec.rs`, `core/pixelity-io/src/lib.rs` | 2026-12-14 | Contrat public : `ImageFormat` (PNG, JPEG, WebP, TIFF, HEIC), `ImageMetadata`, `DecodedImage`, `EncodeOptions`, `detect_format`, `decode_image`, `metadata`, `encode_image`, `IoError { code, message }`. |
| SRC-06 | `core/pixelity-color/src/lib.rs` | 2026-12-14 | Adaptateur `lcms2` : `icc_bytes` pour les 5 profils du catalogue, `transform_rgba8` / `convert_rgba8` (intention relative, alpha et pixels transparents préservés), profil Gray traité par conversion pure. |
| SRC-07 | `docs/ARCHITECTURE.md` §4 et §8.2, `docs/PLAN.md` §5 (M6) et §6, `docs/FEATURES.md` §1 (DOC-02, DOC-03, DOC-12, DOC-13, DOC-14) | 2026-12-14 | Périmètre M6 : import JPEG/PNG/WebP/TIFF/HEIC avec EXIF, orientation et ICC ; export réel ; ouverture 12 MP ≤ 1,5 s ; export 12 MP ≤ 800 ms ; PSD/PDF/SVG et RAW différés. |
| SRC-08 | `core/pixelity-core/src/export.rs`, `core/pixelity-core/src/document.rs`, `ui/lib/domain/session.dart` | 2026-12-14 | `ExportSettings { format, quality, scale, profile, keep_metadata, transparent }`, plages et échelle, `ExportArtifact { bytes, fileName, mimeType, message, width, height }`, `Document { name, width, height, resolution, color_space, bit_depth }`. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Ouvrir une photo ou une image courante (JPEG, PNG, WebP, TIFF, HEIC) dans un document
éditable en respectant son orientation et son profil colorimétrique, puis exporter le document
composé vers un fichier standard réel (PNG, JPEG, WebP, TIFF) sans jamais modifier le document
source. Tout format non pris en charge doit échouer proprement avec une erreur typée, sans
altérer la session en cours.

## Comportement attendu

- Entrées :
  - import : octets bruts d'une image et nom d'affichage facultatif ; détection du format par
    signature uniquement ; métadonnées EXIF, résolution et profil ICC éventuels ;
  - export : frame RGBA8 non prémultipliée issue de la composition complète du document
    (`compose_document` / `render_document`) et `ExportSettings`.
- Sorties :
  - import : `DecodedImage { width, height, pixels, metadata }` avec pixels RGBA8 non
    prémultipliés, ligne par ligne, orientation EXIF déjà appliquée ; `ImageMetadata { format,
    width, height, orientation, resolution_dpi, color_space, icc_profile, exif }` ; création
    d'un `Document` muni d'un unique calque raster `l-1` nommé `Image` et du profil reconnu ;
  - export : `ExportArtifact` (octets encodés, nom de fichier, type MIME, message, dimensions
    effectives) ; jamais de mutation du document, du profil, de la sélection ou de l'historique.
- Non destructif : oui — l'import crée un calque raster indépendant ; l'export lit la
  composition et convertit le profil uniquement sur une copie de sortie (CLR-02).
- Interaction avec : profils ICC (CLR-01/02/04, M5), recadrage et transformations (M4),
  calques de réglage (LYR-10), partage SAF (PLT-01 / DOC-18), feuille d'export web (DOC-15),
  journal WAL (DOC-04).

### Formats et disponibilité M6

| Format | Signature | Extension | MIME | Import | Export | Remarque |
|---|---|---|---|---|---|---|
| PNG | `89 50 4E 47 0D 0A 1A 0A` | `.png` | `image/png` | réel | réel | Sans perte, alpha conservé. |
| JPEG | `FF D8 FF` | `.jpg` | `image/jpeg` | réel | réel | Lossy, qualité 1..100, pas d'alpha (composition sur blanc). |
| WebP | `RIFF` + `WEBP` à l'offset 8 | `.webp` | `image/webp` | réel | réel | **Export sans perte uniquement** en M6 (qualité ignorée par `image` 0.25.8) ; alpha si `transparent`. |
| TIFF | `49 49 2A 00` ou `4D 4D 00 2A` | `.tif` | `image/tiff` | réel | réel | TIFF classique 8 bits, première page. |
| HEIC / HEIF | boîte ISO BMFF `ftyp` à l'offset 4, marque `heic`, `heix`, `hevc`, `hevx`, `mif1` ou `msf1` | `.heic` | `image/heic` | réel | erreur `unsupported_format` | Export HEIC expérimental réservé V2. |
| PSD | `38 42 50 53` | `.psd` | `image/vnd.adobe.photoshop` | erreur `unsupported_format` | erreur `unsupported_format` | DOC-12/13, V2. |
| PDF | `%PDF-` | `.pdf` | `application/pdf` | erreur `unsupported_format` | erreur `unsupported_format` | DOC-14, V2. |
| SVG | XML / balise `<svg` | `.svg` | `image/svg+xml` | erreur `unsupported_format` | erreur `unsupported_format` | DOC-14, V2. |
| RAW (DNG, CR2, NEF, ARW…) | marqueurs TIFF/RAW ou boîte propriétaire | — | — | erreur `unsupported_format` | — | DOC-10, adaptateur optionnel V2, hors M6. |

## Paramètres

### Import

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `bytes` | octets | non vide | — | — | — | Entrée du décodeur ; format déduit de la signature. |
| `display_name` | chaîne optionnelle | 1..255 caractères | `Document` | — | — | Nom du document sans extension (ou nom de fichier nettoyé). |
| `orientation` | entier EXIF | 1..8 | 1 | 1 | — | 1 si absent ou hors plage ; appliquée aux pixels. |
| `resolution_dpi` | réel optionnel | > 0 | 72 | — | ppp | Valeur déclarée dans EXIF/JFIF/pHYs/TIFF ; défaut document 72. |
| `color_space` | libellé du catalogue | `sRGB`, `Display P3`, `Adobe RGB`, `ProPhoto RGB`, `Niveaux de gris` | `sRGB` (repli) | — | — | Renseigné seulement si le profil ICC est reconnu. |
| `icc_profile` | octets optionnels | profil ICC valide | absent | — | — | Octets bruts extraits, conservés dans `ImageMetadata`. |
| `exif` | liste de paires | triée par clé | vide | — | — | `tag: valeur` lisibles, ordre lexicographique. |
| Limite dimensions | entier | 1..65 535 | — | — | px | Largeur et hauteur strictement positives. |
| Limite pixels | entier | ≤ 134 217 728 (128 MP) | — | — | px | Au-delà : `invalid_image` (protection mémoire). |

### Export (`ExportSettings` / `EncodeOptions`)

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `format` | choix | `png`, `jpeg`, `webp`, `tiff` (réels) ; `heic`, `psd`, `pdf`, `svg` (expérimentaux) | `png` | — | — | Les formats expérimentaux renvoient `unsupported_format`. |
| `quality` | réel | 0..1 (interface lossy : 0,1..1) | 0,9 | 0,01 | — | Arrondi `q = round(quality × 100)` pour JPEG ; ignoré par PNG/TIFF et sans effet sur WebP (encodeur sans perte M6). |
| `scale` | réel | 0,01..4 (interface : 0,1..2) | 1,0 | 0,01 | facteur | Borné à 0,01..4 côté cœur ; dimensions minimales 1×1. |
| `profile` | choix | 5 libellés de `colorProfiles` | `sRGB` | — | — | Profil de sortie ; conversion de sortie distincte du profil document. |
| `keep_metadata` | booléen | vrai / faux | vrai | — | — | **Accepté mais sans effet en M6** : aucun EXIF/ICC n'est réinjecté à l'encodage. |
| `transparent` | booléen | vrai / faux | vrai | — | — | Faux ou JPEG : composition sur blanc opaque. |
| Dimensions | entiers | ≥ 1 | — | — | px | `max(1, round(width × scale))`, arrondi au plus loin de zéro comme `ExportResult::simulate`. |

### Orientation EXIF appliquée aux pixels

| Valeur | Transformation sur la grille source | Dimensions après application |
|---|---|---|
| 1 | Identité | `(w, h)` |
| 2 | Miroir horizontal | `(w, h)` |
| 3 | Rotation 180° | `(w, h)` |
| 4 | Miroir vertical | `(w, h)` |
| 5 | Transposition (miroir horizontal puis rotation 270° horaire) | `(h, w)` |
| 6 | Rotation 90° horaire | `(h, w)` |
| 7 | Transverse (miroir horizontal puis rotation 90° horaire) | `(h, w)` |
| 8 | Rotation 270° horaire (90° antihoraire) | `(h, w)` |

## Algorithme de référence

Défini par nous à partir des standards publics (PNG, JPEG/JFIF, WebP, TIFF/EXIF, ISO BMFF/HEIF,
ICC) et du contrat `pixelity-io` ; aucune structure propriétaire n'est reprise.

1. **Détection par signature** : `detect_format(bytes)` inspecte les octets magiques listés
   ci-dessus. L'extension du nom et le type MIME fourni par le sélecteur ne servent jamais à
   choisir le décodeur (ils ne servent qu'au nom d'affichage et au dialogue SAF). Une signature
   inconnue, vide ou tronquée renvoie `unsupported_format`. Un TIFF porteur de marqueurs RAW
   (DNG `DNGVersion` 50706, signature `CR` à l'offset 8 pour CR2, ORF/RW2/RAF ou boîte RAW
   propriétaire) est refusé en `unsupported_format` et n'est jamais décodé comme TIFF standard
   en M6 (voir DOC-10).
2. **Décodage** : chaque décodeur produit une grille RGBA8 non prémultipliée, ligne par ligne.
   - PNG : lecture des canaux, palette et transparence `tRNS` converties en alpha ; niveaux de
     gris et 16 bits ramenés en RGBA8 par arrondi `round(v × 255)` pour les sources 16 bits ;
   - JPEG : décodage YCbCr vers RVB, alpha forcé à 255 ;
   - WebP : image fixe (première frame pour un WebP animé), alpha conservé ;
   - TIFF : première page, orientation TIFF/EXIF lue puis appliquée, alpha conservé ;
   - HEIC/HEIF : première image principale, alpha éventuel conservé.
   Toute erreur de structure, troncature, dimensions nulles, dépassement de limite ou tampon
   incohérent renvoie `invalid_image`.
3. **Orientation** : la valeur EXIF d'orientation est lue dans l'IFD principal (JPEG APP1, TIFF,
   PNG `eXIf`, WebP EXIF, HEIC `irot`/EXIF). Elle est normalisée en `1..=8` (valeur absente ou
   invalide ⇒ 1). Les pixels subissent la transformation du tableau ci-dessus ; largeur et
   hauteur de `DecodedImage` et de `ImageMetadata` sont celles **après** application.
   `metadata.orientation` conserve la valeur d'origine lue pour traçabilité, tandis que les
   pixels stockés et exportés sont droits (orientation d'export = 1).
4. **Métadonnées** :
   - résolution : lue dans EXIF `XResolution`/`YResolution` + `ResolutionUnit` (2 = pouces,
     3 = centimètres convertis en `× 2,54`), à défaut densités JFIF ou `pHYs` PNG (pixels par
     mètre `× 0,0254`), à défaut tags TIFF ; valeur positive retenue, sinon `None` et document
     à 72 ppp ;
   - EXIF : les tags lisibles usuels (marque, modèle, date, exposition, ouverture, ISO, focale,
     objectif, logiciel, orientation, résolution) sont extraits en chaînes `tag: valeur`
     formatées de façon stable, triées lexicalement ; un bloc EXIF absent ou mal formé est
     ignoré sans faire échouer le décodage ;
   - profil ICC : extraction des segments `APP2 ICC_PROFILE` JPEG (concaténation ordonnée des
     fragments, vérification du nombre annoncé), du chunk `iCCP` PNG (décompression zlib), du
     chunk `ICCP` WebP, du tag TIFF 34675, des boîtes `colr` (`prof`/`rICC`) HEIC. Un profil
     est valide si sa longueur déclarée correspond à sa taille réelle, s'il fait au moins
     132 octets et porte la signature `acsp` à l'offset 36. Un ICC invalide est ignoré
     (`icc_profile = None`, pas d'échec).
5. **Reconnaissance du profil** : les primaires, le blanc et la courbe de transfert du profil
   valide sont comparés aux définitions des 5 profils du catalogue (tolérance sur primaires,
   blanc et courbe). Les libellés reconnus sont exactement `sRGB`, `Display P3`, `Adobe RGB`,
   `ProPhoto RGB`, `Niveaux de gris`. Si reconnu, `color_space = Some(libellé)` et le document
   est créé avec ce profil sans conversion des pixels (assignation, comme `SetDocumentProfile`
   M5) : les octets décodés sont interprétés dans ce profil. Un ICC valide mais non reconnu
   conserve ses octets dans `metadata.icc_profile` et `color_space = None` ; le document est
   créé en `sRGB` (repli documenté, aucune conversion ICC arbitraire en M6).
6. **Création du document** : nom = nom d'affichage sans extension (sinon `Document`), largeur
   et hauteur après orientation, `resolution = resolution_dpi` ou 72, `color_space` du profil
   reconnu ou `sRGB`, `bit_depth = 8` (stockage tuiles RGBA8 M6), fond transparent, un calque
   raster `l-1` nommé `Image` contenant les pixels dans son `TileGrid` au format 256²,
   construit via `TileGrid::from_fn` (192 tuiles pour 12 MP, séquentiel). Le contenu
   de démonstration est désactivé ; la sélection active et le recadrage sont vides ; une
   entrée d'historique initiale « Ouvrir — <nom> » est créée. Les commandes en échec laissent
   la session précédente intacte.
7. **Export – composition et échelle** : la session compose le document entier à sa résolution
   native (mêmes opérateurs que la preview : calques, masques, modes de fusion, réglages,
   profil du document). Si `scale != 1`, les dimensions de sortie sont
   `max(1, round(w × scale))` et `max(1, round(h × scale))` ; en M6, l'image est
   rééchantillonnée par **plus proche voisin** (`pixelity_core::resample_nearest`), en
   conservant l'alpha droit en sortie. À `scale = 1`, aucun rééchantillonnage n'a lieu :
   la frame composée est utilisée telle quelle. Un noyau de meilleure qualité (Lanczos)
   reste à faire.
8. **Export – transparence** : si `transparent = false` ou si le format est JPEG, chaque pixel
   est composé sur blanc opaque `(255, 255, 255)` : en linéaire prémultiplié, blanc
   `(1,1,1)`, résultat droit `C = C_src × a + 1 × (1 − a)` puis encodé ; le pixel de sortie est
   opaque (`a = 255`). Si `transparent = true` et format compatible (PNG, WebP, TIFF), l'alpha
   est conservé et un pixel `a = 0` reste `(0,0,0,0)`.
9. **Export – conversion de profil** : si le profil de sortie diffère du profil du document,
   les pixels RGBA8 sont convertis par l'adaptateur `pixelity-color` (`lcms2`, intention
   colorimétrique relative, `Flags::COPY_ALPHA`, alpha et pixels transparents préservés) ; le
   profil `Niveaux de gris` passe par la conversion pure de `ColorProfile`. Si les profils
   sont identiques, aucune conversion n'est appliquée (identité exacte). Le profil de sortie
   ne modifie jamais `Document.color_space` ni les tuiles du document.
10. **Export – encodage et métadonnées (réel M6)** :
    - PNG : RGBA8 sans perte (canal alpha présent) ;
    - JPEG : RVB8 sans alpha, qualité `q = clamp(round(quality × 100), 1, 100)` (défaut 90) ;
    - WebP : encodage **sans perte** via `image 0.25.8`, qualité ignorée en M6 ;
    - TIFF : RGBA8 sans perte.
    **Les EXIF et le profil ICC ne sont pas réinjectés à l'encodage en M6** :
    `keep_metadata` est accepté dans `EncodeOptions` mais sans effet ; aucun bloc EXIF,
    XMP, GPS ni ICC n'est écrit. Le nom de fichier est
    `<document.name>.<extension canonique>` (`jpg`, `tif` compris) ; le MIME est celui de
    `ImageFormat::mime()`. Les formats HEIC (export), PSD, PDF, SVG et RAW renvoient
    `unsupported_format`.
11. **Erreurs typées** : toutes les opérations renvoient `IoResult` / `SessionError` avec un
    code stable et un message affichable, sans panique :
    - `unsupported_format` : signature inconnue, PSD/PDF/SVG, RAW, export HEIC expérimental ;
    - `invalid_image` : décodeur en erreur, troncature, dimensions nulles ou hors limites,
      tampon d'export incohérent ;
    - `invalid_profile` : libellé de profil d'export inconnu ;
    - `encode_failed` : échec de l'encodeur de sortie ;
    - `io_error` : erreur de lecture/écriture déléguée à la couche fichier ou SAF.

## Cas limites

- Image 1×1, bande 1×N ou N×1 : orientation, tuiles de bord complétées de transparent,
  rééchantillonnage et encodage définis sans accès hors bornes ; dimensions d'export bornées
  à 1 px minimum.
- Pixel totalement transparent : conservé `(0, 0, 0, 0)` à l'import et à l'export avec alpha ;
  composé sur blanc `(255, 255, 255, 255)` si `transparent = false` ou JPEG.
- Orientation 5 et 7 : les dimensions largeur/hauteur sont échangées après transposition ;
  une orientation absente, multiple ou hors `1..=8` vaut 1.
- EXIF absent, tronqué ou tag inconnu : ignoré, le décodage et l'import réussissent ;
  résolution absente ⇒ 72 ppp.
- Profil ICC corrompu (signature `acsp` absente, taille déclarée incohérente, fragments JPEG
  manquants) : ignoré, repli sRGB ; profil ICC valide mais inconnu : octets exposés, repli
  sRGB sans conversion silencieuse.
- Profil `Niveaux de gris` en import/export : toute couleur est ramenée à sa luminance par la
  conversion pure ; un export couleur vers gris perd la chrominance comme attendu.
- Conversion d'un profil large (Display P3, ProPhoto RGB) vers sRGB : écrêtage par canal dans
  `[0, 1]` après encodage, aucune valeur NaN ni négative ; blancs et noirs restent blancs et
  noirs.
- Qualité 0 ou 1, échelle minimale 0,01 : bornes appliquées sans erreur ; une très grande
  échelle (4×) peut dépasser le budget mémoire et renvoie `invalid_image` si l'allocation ou
  les dimensions intermédiaires débordent.
- Fichier tronqué, signature de 2 octets, conteneur HEIC sans image principale ou TIFF
  multi-pages : `invalid_image` (sauf TIFF standard où la première page est lue).
- WebP animé ou GIF-like : seule la première image fixe est importée en M6.
- Document sans image : l'import d'un `.imgn` passe par DOC-03 (archive) et non par le
  décodeur d'image ; l'export sans document renvoie l'erreur de session `no_document`.
- Export d'un format expérimental (HEIC, PSD, PDF, SVG) : erreur `unsupported_format` avant
  tout travail d'encodage, aucune entrée d'historique, aucun fichier créé sur SAF.
- Export répété ou annulé : la conversion de profil et l'encodage travaillent sur des copies,
  le document reste identique octet pour octet ; l'annulation SAF n'écrit pas de fichier.

## Critères d'acceptation

- [ ] Détection par signature : chaque format réel est reconnu par ses octets magiques même
      avec une extension mensongère ; tout format inconnu ou expérimental renvoie
      `unsupported_format`.
- [ ] Import réel JPEG, PNG, WebP, TIFF et HEIC produisant des pixels RGBA8 non prémultipliés
      cohérents avec la source (alpha et dimensions exacts).
- [ ] Orientation EXIF 1..8 : golden déterministe pour chaque valeur, dimensions échangées
      pour 5/6/7/8, métadonnée `orientation` d'origine conservée, export orientation 1.
- [ ] EXIF résolution/DPI et métadonnées extraits de façon triée ; EXIF mal formé non fatal.
- [ ] ICC : sRGB, Display P3, Adobe RGB, ProPhoto RGB et niveaux de gris reconnus et assignés
      au document ; ICC inconnu ou invalide géré par le repli documenté sans panique.
- [ ] Export réel PNG, JPEG, WebP, TIFF : fichier réouvrable par le décodeur, bon MIME et
      bonne extension, dimensions égales à `ExportResult::simulate` pour la même échelle.
- [ ] Aller-retour sans perte : un document composé exporté en PNG (ou TIFF) puis réimporté
      avec le même profil et sans échelle restitue les mêmes pixels RGBA8 ; les tuiles `.imgn`
      restent intactes (aucune mutation du document à l'export).
- [x] Qualité JPEG : influence réelle avec `quality` ; qualité 90 % par défaut ; bornes 0..1
      respectées. WebP : sans perte uniquement en M6, qualité ignorée (limite).
- [ ] Transparence : alpha conservé en PNG/WebP/TIFF si `transparent` ; composition blanche
      exacte `(255, 255, 255, 255)` sinon et pour JPEG.
- [ ] Conversion de profil de sortie : identité si profil source = profil cible ; conversion
      `lcms2` ΔE00 moyen ≤ 1,0 et max ≤ 3,0 sur le corpus M5 ; alpha et pixels transparents
      préservés ; profil du document inchangé.
- [ ] Métadonnées : en M6 `keep_metadata` est sans effet (aucun EXIF/ICC réinjecté) ; les
      métadonnées sont lues à l'import (EXIF/DPI/ICC), pas réécrites à l'export.
- [ ] Formats HEIC (export), PSD, PDF, SVG et RAW renvoient une erreur typée
      `unsupported_format` sans panique et sans altérer la session.
- [ ] Erreurs typées stables (`unsupported_format`, `invalid_image`, `invalid_profile`,
      `encode_failed`, `io_error`) et aucun `panic` traversant le pont FFI.
- [ ] Performance : ouverture 12 MP (JPEG/PNG) < 1,5 s ; export 12 MP JPEG qualité 90
      < 800 ms ; budgets mesurés sur l'appareil cible et consignés dans `docs/benchmarks/`.
- [ ] Preview et rendu d'export partagent la même composition ; Flutter ne calcule aucun
      pixel ni conversion colorimétrique.
- [ ] Aucun libellé de marque dans l'interface.

## Différences assumées

- Le stockage interne M6 reste **RGBA8 non prémultiplié** interprété dans le profil du
  document : les sources 16 bits sont ramenées en 8 bits et la profondeur 8/16 bits (CLR-03)
  reste V2 ; `Document.bit_depth` vaut 8.
- L'orientation EXIF est **appliquée aux pixels à l'import** (et non conservée comme
  métadonnée pour un affichage rotate) afin que le canevas, les sélections, les tuiles et
  l'export partagent un espace source droit ; l'export réécrit donc orientation 1.
- Un profil ICC valide mais absent des 5 profils du catalogue n'est pas converti en M6 :
  repli sRGB documenté et octets bruts exposés dans `ImageMetadata.icc_profile`. La
  conversion ICC arbitraire (profils personnalisés complets) reste hors M6.
- Les formats expérimentaux HEIC (export), PSD, PDF, SVG et RAW renvoient tous
  `unsupported_format` en M6 ; leurs fiches V2 précisent les critères futurs. L'import HEIC
  est en revanche réel en M6.
- L'export HEIC est refusé en M6 même si le format figure dans le catalogue UI avec un badge
  V2 : aucune implémentation partielle silencieuse.
- **Limites réelles M6** : EXIF, DPI et ICC sont lus à l'import mais **ne sont pas réinjectés
  à l'export** (`keep_metadata` sans effet) ; WebP est exporté **sans perte uniquement**
  (qualité ignorée) ; HEIC n'est pas exporté, PSD/PDF/SVG/RAW sont refusés
  (`unsupported_format`) ; l'échelle d'export utilise un rééchantillonnage plus proche
  voisin ; l'import 12 MP reconstruit 192 tuiles via `TileGrid::from_fn` ; SAF/partage ne
  sont pas testés sur appareil réel (APK debug compilé seulement) ; la copie presse-papiers
  reste un placeholder V1 ; `.imgn` ne conserve pas d'historique undo.
- Les estimations de taille, la mise en page et les libellés de la feuille d'export sont
  propres à Pixelity ; aucun format ou nom de preset n'est repris de la référence.
- TIFF est encodé sans perte en 8 bits ; le choix exact du codec de compression sans perte
  interne est un détail d'implémentation testé par aller-retour pixel-exact.

## Adaptations Android

- L'ouverture et l'enregistrement passent par les sélecteurs système SAF (PLT-01) : aucune
  permission de stockage n'est demandée ; le format est détecté côté Rust par signature.
- Le décodage et l'encodage s'exécutent hors du thread UI (thread d'E/S de la session,
  `rayon` pour les opérations par tuile) ; un indicateur de progression non bloquant est
  affiché pour les images volumineuses.
- Les erreurs typées sont traduites en messages courts et lisibles (« Format non pris en
  charge », « Image invalide », « Profil inconnu », « Export impossible ») dans un toast ou
  une `SnackBar`, sans jamais exposer de code technique brut ; cible tactile ≥ 48 dp.
- Le sélecteur ne propose les formats expérimentaux qu'avec un badge V2 ; les choisir puis
  lancer l'export affiche l'erreur typée sans créer de fichier.
- Thème sombre par défaut, mode tablette paysage supporté, textes FR/EN localisés, aucun
  libellé ni ressource de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M6 | Livré et vérifié localement (hôte ; APK debug compilé ; SAF/partage non testés appareil) | `core/pixelity-io/src/codec.rs` (`image = 0.25.8`, `heif-oxide 0.2.0`, `kamadak-exif 0.6`, 17 tests `pixelity-io/tests/codec.rs`) : PNG/JPEG/WebP/TIFF + HEIC fixture `sample.heic`, EXIF/orientation/DPI/ICC, PNG/TIFF/WebP sans perte + alpha, JPEG, fond blanc, erreurs typées ; `core/pixelity-ffi/src/api/engine.rs` (`export_document_bytes`, `open_document_bytes`, `archive_from_decoded`, `resample_nearest`, `convert_rgba8`) ; tests FFI/Dart M6 ; `ui/lib/features/editor/export_sheet.dart` + `ui/test/m6_io_test.dart` ; `docs/benchmarks/M6-io.md` (JPEG 12 MP 186,08 ms, ouverture 29,12 ms hôte). Limites : WebP lossless qualité ignorée, EXIF/ICC non réinjectés (`keep_metadata` sans effet), HEIC/PSD/PDF/SVG/RAW non exportés, échelle plus proche voisin, import via `TileGrid::from_fn`, SAF/partage à tester sur appareil. |
