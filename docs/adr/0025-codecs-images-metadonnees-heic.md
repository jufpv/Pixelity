# ADR-0025 — Codecs images, métadonnées, orientation et HEIC

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur, entrées/sorties
- **Jalon** : M6

## Contexte

`docs/PLAN.md` §5 (M6) demande le « décodage JPEG/PNG/WebP/TIFF/HEIC, EXIF,
orientation, ICC ; RAW optionnel » et un export réel (budget : ouverture 12 MP
≤ 1,5 s, export JPEG qualité 90 12 MP ≤ 800 ms, §6). `docs/FEATURES.md` porte
`DOC-02` (ouverture d'image ou de document), `DOC-03` (enregistrement), `DOC-10`
(RAW, cible V2, adaptateur optionnel) et `DOC-12` à `DOC-14` (PSD, SVG/PDF, V2).

Le contrat `pixelity-io::codec` est déjà figé : `ImageFormat` (`Png`, `Jpeg`,
`WebP`, `Tiff`, `Heic`), `ImageMetadata` (format, dimensions après orientation,
orientation EXIF d'origine, résolution, libellé de profil reconnu, octets ICC
bruts, entrées EXIF triées), `DecodedImage` (RGBA8 non prémultiplié, orientation
appliquée), `EncodeOptions` et l'erreur typée `IoError { code, message }`.
`detect_format`, `decode_image`, `metadata` et `encode_image` sont des contrats
publics, implémentés en M6.

Contraintes :

- `pixelity-io` reste un adaptateur sans `unsafe` (`#![forbid(unsafe_code)]`) et
  ne dépend que de `pixelity-app`, `pixelity-core` et de bibliothèques permissives
  validées par `cargo deny` (licences copyleft fortes refusées) ;
- le build Android (NDK, arm64/x86_64) et la taille de l'APK (≤ 45 Mo) excluent
  d'embarquer une pile native lourde de type ImageMagick ou libheif si une
  alternative Rust pure existe ;
- `pixelity-core` et le chemin de rendu ne doivent pas dépendre des codecs ;
  `pixelity-io` produit des pixels RGBA8 **non prémultipliés** et des métadonnées,
  la conversion colorimétrique restant à la charge de `ColorEngine` (ADR-0022) ;
- aucune donnée ne doit provoquer de panique ou de débordement mémoire : toute
  entrée invalide ou format non géré retourne une erreur typée stable.

Trois familles d'options s'opposent : déléguer à des bibliothèques natives
(libheif, ImageMagick), s'appuyer sur une pile Rust tout-en-un (`zune-image`),
ou composer des crates Rust ciblées et épinglées (`image`, `heif-oxide`,
`kamadak-exif`). Les crates HEIC sous AGPL sont par ailleurs incompatibles avec
la politique de licence du projet.

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Bibliothèques natives (ImageMagick, libheif, libjpeg-turbo, libtiff) | couverture maximale, performances éprouvées, métadonnées riches | compilation croisée NDK et dépendances C/C++, taille APK, `unsafe`/FFI, licences et versions système hétérogènes, build macOS/CI plus fragile | élevé (build, taille, licences) |
| B — Pile Rust tout-en-un `zune-image` | API unique, codecs variés, Rust pur | couverture HEIC/EXIF incertaine ou incomplète, doublons avec `image`, maturité plus faible, contrôle limité de l'orientation/ICC/EXIF | moyen (couverture et maintenance) |
| C — Crates Rust ciblées : `image = 0.25.8` épinglé pour PNG/JPEG/WebP/TIFF, `heif-oxide` pur Rust pour HEIC, `kamadak-exif` pour l'EXIF | Rust pur, pas de dépendance C, licences permissives (MIT/Apache-2.0, BSD-2-Clause), MSRV 1.85 alignée sur le workspace, surface de dépendances maîtrisée, comportement contrôlable et testable | deux décodeurs à orchestrer (détection par magie, métadonnées, orientation), couverture HEIC limitée aux fonctionnalités de `heif-oxide`, pas de RAW ni d'écriture HEIC/PSD/PDF/SVG | faible |
| D — Crates HEIC sous AGPL (`heic` et assimilées) | décodage HEIC prêt à l'emploi | licence AGPL incompatible avec `cargo deny` et la distribution | inacceptable |

## Décision

**Option C** : `pixelity-io` compose des bibliothèques Rust pures et permissives,
épinglées dans `Cargo.toml`, et expose l'ensemble derrière le contrat
`codec` existant.

### Dépendances et versions

- `image = "=0.25.8"` (épinglé exactement, MSRV 1.85), avec
  `default-features = false` et seulement les features `jpeg`, `png`, `webp`,
  `tiff` : aucune feature de format inutile (AVIF, BMP, GIF, HDR, ICO, PNM,
  TGA, QOI…) n'est activée, ce qui limite la surface d'attaque, le temps de
  compilation et la taille du binaire.
- `heif-oxide = "0.2.0"` pour le **décodage HEIC/HEIF uniquement**, bibliothèque
  Rust pure sous licence MIT/Apache-2.0 ; la crate `heic` sous AGPL n'est ni
  utilisée ni tolérée par `cargo deny`.
- `kamadak-exif = "0.6"` (BSD-2-Clause) pour la lecture EXIF.
- Pas de bibliothèque C, pas de `unsafe`, MSRV du workspace `1.85` respectée ;
  `cargo deny check` reste la porte de sortie pour les licences.

### Décodage, détection et métadonnées

- `detect_format` inspecte les octets magiques (signature PNG, SOI JPEG,
  `RIFF…WEBP`, en-tête TIFF `II*\0`/`MM\0*`, boîte `ftyp` HEIF avec les marques
  compatibles) ; un format inconnu retourne `unsupported_format`, un flux
  reconnu mais malformé retourne `invalid_image`.
- JPEG, PNG, WebP et TIFF sont décodés par `image` vers RGBA8 **non
  prémultiplié** ; HEIC est décodé par `heif-oxide`. Les dimensions sont
  vérifiées avant allocation (`largeur × hauteur × 4` sans débordement) et une
  image vide ou aux dimensions nulles est refusée (`invalid_image`).
- Les métadonnées EXIF sont extraites par `kamadak-exif` lorsqu'elles sont
  présentes dans le conteneur ; elles sont exposées sous forme de couples
  `tag: valeur` triés, avec la résolution en ppp si déclarée. Une absence ou un
  bloc EXIF corrompu ne fait pas échouer le décodage : les champs optionnels
  sont `None`/vides.
- **Orientation** : la valeur EXIF `1..=8` est conservée dans
  `ImageMetadata.orientation`, puis **appliquée au décodage** (rotation 90/180/
  270 et miroirs, avec échange largeur/hauteur pour les orientations 5 à 8) ;
  `width`, `height` et `pixels` sont toujours exprimés dans l'orientation
  d'affichage finale. Une orientation absente ou hors plage vaut `1` (aucune
  transformation).
- **ICC** : les octets bruts du profil embarqué sont conservés dans
  `ImageMetadata.icc_profile` sans réécriture. Le libellé `color_space` est
  reconnu par comparaison avec les cinq profils du catalogue M5 (`sRGB`,
  `Display P3`, `Adobe RGB`, `ProPhoto RGB`, `Niveaux de gris`, ADR-0022)
  lorsqu'une correspondance fiable existe (description/primaires/octets
  générés) ; un profil inconnu conserve ses octets bruts et laisse
  `color_space` à `None`. Le codec n'effectue aucune conversion colorimétrique :
  le passage vers l'espace de travail linéaire reste confié à `pixelity-color`
  et au profil du document.

### Encodage réel et formats non supportés

- `encode_image` écrit réellement :
  - **PNG** : RGBA8 sans perte (transparence conservée) ;
  - **JPEG** : qualité `[0, 1]` bornée puis convertie en échelle `1..=100`
    (défaut 0,9 → 90) ; si `transparent = false`, composition sur blanc avant
    encodage, sinon l'alpha est ignoré selon le codec ;
  - **WebP** : encodage sans perte via l'encodeur WebP de `image 0.25.8` ; la
    qualité est acceptée dans le contrat mais sans effet sur le WebP lossless
    en M6 ;
  - **TIFF** : RGBA8 sans perte, transparence conservée.
- `keep_metadata` est accepté dans `EncodeOptions`/`ExportSettings` mais **sans
  effet en M6** : les EXIF et le profil ICC ne sont pas réinjectés à l'encodage
  (limite fonctionnelle documentée). Les dimensions et la longueur du tampon
  sont validées avant encodage (`invalid_image`).
- **Formats non supportés en M6** : l'export HEIC, PSD, PDF et SVG — comme tout
  format hors de l'énumération `ImageFormat` — retourne une erreur typée
  `unsupported_format` sans panique ni sortie partielle. Ces formats restent
  dans le périmètre cible du plan (`DOC-12` à `DOC-14`, V2) mais ne sont pas
  implémentés en M6 ; l'interface peut les proposer, l'échec est explicite et
  affichable.
- **RAW** est différé à M8/V2 (`DOC-10`) : aucun adaptateur RAW n'est embarqué
  en M6 ; une entrée RAW est traitée comme un format non supporté
  (`unsupported_format`), sans 750 formats ni dépendance LibRaw.

## Conséquences

- Positives :
  - pile 100 % Rust, sans bibliothèque C ni `unsafe`, compatible build Android
    et `cargo deny` ;
  - une seule façade typée (`decode_image`, `metadata`, `encode_image`) pour
    les codecs et les erreurs stables ;
  - orientation et EXIF gérés au décodage, métadonnées et ICC bruts exposés
    sans les altérer ;
  - formats inutiles désactivés dans `image`, surface et APK maîtrisées ;
  - quatre formats d'export réels (PNG, JPEG, WebP, TIFF) et un format de
    lecture supplémentaire (HEIC) couvrent le cœur du jalon.
- Négatives / dette assumée :
  - WebP exporté sans perte uniquement en M6 (la qualité n'a pas d'effet) ;
  - HEIC en lecture seule, sans écriture ; PSD, PDF, SVG et RAW différés ;
  - les EXIF/ICC ne sont pas réinjectés à l'encodage et `keep_metadata` reste
    sans effet en M6 ;
  - la reconnaissance ICC se limite aux cinq profils du catalogue M5 ; les
    profils personnalisés restent des octets bruts à interpréter plus tard ;
  - l'import d'une image 12 MP reconstruit 192 tuiles via `TileGrid::from_fn`
    (séquentiel) ; SAF et `ShareSheet` ne sont pas testés sur appareil réel
    (APK debug compilé seulement) ; la copie presse-papiers reste un
    placeholder V1 ;
  - `heif-oxide` est une implémentation Rust pure plus jeune que libheif :
    sa couverture (profondeur, tuiles, métadonnées HEIF exotiques) peut être
    partielle et est bornée par des tests et des erreurs typées ;
  - la qualité JPEG/WebP et la conservation EXIF/ICC dépendent des capacités
    des encodeurs de `image 0.25.8` ;
  - un décodage 12 MP peut dépasser le budget d'ouverture si le décodage HEIC
    logiciel est lent sur appareil bas de gamme : mesure et suivi en M6/M9.
- Impacts : `pixelity-io` (`codec.rs`, dépendances épinglées, tests unitaires et
  d'intégration), `pixelity-ffi` (exposition des erreurs et des métadonnées lors
  de l'ouverture), `pixelity-app` (ouverture d'image vers document, export réel),
  budget §6 (ouverture 12 MP ≤ 1,5 s, export JPEG 12 MP ≤ 800 ms), licence
  (`image` MIT/Apache-2.0, `heif-oxide` MIT/Apache-2.0, `kamadak-exif`
  BSD-2-Clause, compatibles `deny.toml`).
- Tests : détection par magie et erreurs `unsupported_format`/`invalid_image`,
  aller-retour sans perte RGBA8 (PNG, TIFF, WebP), JPEG qualité variable,
  orientations EXIF 1 à 8 avec échange de dimensions, extraction EXIF/ICC et
  reconnaissance des profils M5, entrées tronquées/corrompues sans panique,
  refus typé des exports HEIC/PSD/PDF/SVG/RAW, images exclusivement
  synthétiques ou sous licence libre (aucun asset propriétaire).

## Réversibilité

Coût **faible à moyen**. Les codecs sont confinés dans `pixelity-io::codec`
derrière des fonctions et le port `ImageCodec` ; aucun autre crate ne connaît
`image`, `heif-oxide` ou `kamadak-exif`. On peut :

- remplacer `heif-oxide` par libheif natif ou une autre crate permissive si la
  couverture HEIC ou les performances l'exigent, sans changer le contrat
  `DecodedImage`/`ImageMetadata` ;
- remplacer `image` par `zune-image` ou des encodeurs dédiés (WebP lossy,
  JPEG progressif) si un besoin de qualité ou de format se précise ;
- ajouter des formats (PSD, SVG/PDF, RAW) comme de nouveaux adaptateurs
  optionnels sans modifier les formats déjà gérés ;
- lever l'épinglage exact de `image` après validation des tests de format,
  d'orientation et de licences.

Conditions de révision : dépassement durable des budgets d'ouverture/export,
lacune HEIC bloquante sur un corpus réel, besoin d'export HEIC/WebP lossy ou
16 bits, import RAW ou PSD/PDF/SVG (V2), ou adoption d'une bibliothèque
native imposée par une plateforme. Le retour en arrière consiste à remplacer
l'implémentation de `codec.rs` derrière les mêmes signatures et codes
d'erreur, sans migration de données.

## Références

- `docs/PLAN.md` §5 (M6), §6 (budgets), §10 (risques RAW)
- `docs/ARCHITECTURE.md` §2, §4, §8.2
- `docs/FEATURES.md` `DOC-02`, `DOC-03`, `DOC-10`, `DOC-12` à `DOC-15`,
  `DOC-18`
- `core/pixelity-io/src/codec.rs`, `core/pixelity-io/Cargo.toml`
- ADR-0004 (format natif), ADR-0022 (profils ICC M5), ADR-0026 (format
  `.imgn`), ADR-0027 (WAL), ADR-0028 (SAF et partage Android)
- `docs/clean-room/JOURNAL-M6.md`
