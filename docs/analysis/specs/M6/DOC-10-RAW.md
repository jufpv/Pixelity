# DOC-10 — RAW (adaptateur optionnel, V2)

- Statut : livré pour le contrat de refus (M6 : `unsupported_format`, tests codec ; décodeur RAW optionnel V2 non activé)
- Domaine : documents
- Cible : V2
- Jalon : M6 (contrat de refus) / V2 (adaptateur optionnel)

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:raw — https://support.apple.com/guide/pixelmator-pro/raw/mac | 2026-12-14 | Guide v5.0 : ouverture et développement d'images RAW avec réglages de développement dédiés (reformulé). |
| SRC-02 | G:media-formats — https://support.apple.com/guide/pixelmator-pro/media-formats/mac | 2026-12-14 | Guide v5.0 : formats d'image pris en charge, dont les formats RAW d'appareils photo (reformulé). |
| SRC-03 | `docs/FEATURES.md` §1 (DOC-10) | 2026-12-14 | DOC-10 RAW (large couverture), source `G:raw`, cible Android, priorité V2, note « adaptateur optionnel, pas 750 formats ». |
| SRC-04 | `docs/PLAN.md` §1.2 (non-objectifs), §5 (M6/V2), §10 (risques) | 2026-12-14 | Non-objectif : catalogue de 750 RAW ; risque RAW multimodal : adaptateur `rawler`/LibRaw isolé derrière un port, hors chemin critique. |
| SRC-05 | `docs/ARCHITECTURE.md` §2, §4, §8.2 | 2026-12-14 | `pixelity-io` « codecs/RAW », import RAW optionnel via adaptateur `rawler`, hors chemin critique, codecs système si besoin. |
| SRC-06 | `core/pixelity-io/src/codec.rs`, `core/pixelity-io/src/lib.rs` | 2026-12-14 | Contrat M6 : `ImageFormat` ne contient pas de variante RAW ; `detect_format`/`decode_image` renvoient `unsupported_format` pour tout format non pris en charge ; `IoError` stable. |
| SRC-07 | `docs/FEATURES.md` §1 (DOC-02, DOC-12, DOC-14), `docs/PLAN.md` §5 (M6) | 2026-12-14 | M6 : décodage JPEG/PNG/WebP/TIFF/HEIC uniquement ; RAW optionnel hors M6, non activé dans le chemin critique. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Préparer l'ouverture future d'images RAW d'appareils photo sans mettre en péril le cœur de
l'application : l'adaptateur RAW doit rester **optionnel**, isolé derrière un port, hors du
chemin critique de build et d'exécution, et ne jamais être requis pour ouvrir les formats
standards. En M6, toute tentative d'import RAW échoue proprement avec une erreur typée
`unsupported_format`, sans panic ni fausse prise en charge.

## Comportement attendu

- Entrées : octets d'un fichier candidat RAW (DNG, CR2/CR3, NEF, ARW, ORF, RW2, RAF, PEF, SRW,
  etc.) et nom d'affichage ; en V2, options de développement de base (demi-taille, balance des
  blancs boîtier, exposition).
- Sorties M6 : erreur typée `IoError`/`SessionError` de code `unsupported_format` et message
  affichable (« Format RAW non pris en charge en M6 — prévu en V2 » ou équivalent localisé) ;
  aucun document, aucun calque, aucune entrée d'historique, aucune écriture disque.
- Sorties V2 (à venir) : `DecodedImage` RGBA8 non prémultiplié, orientation appliquée,
  métadonnées boîtier/objectif/ISO, profil colorimétrique de travail assigné, document et
  calque raster uniques via le même pipeline que DOC-02/03.
- Non destructif : oui — le RAW source n'est jamais modifié ; le développement produit un
  document éditable comme les autres formats ; M6 ne touche à rien.
- Interaction avec : import/export images (DOC-02/03), profils ICC (CLR-01/04), feuille
  d'export (DOC-15), format `.imgn` (DOC-03), interface Documents (DOC-01/02/19), budget
  mémoire/APK (PLAN §6).

## Paramètres

### M6 (refus)

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| Formats décodés | liste | JPEG, PNG, WebP, TIFF, HEIC | — | RAW absent de `ImageFormat` ; aucune dépendance RAW dans le build M6. |
| Erreur | code typé | `unsupported_format` | — | Retournée par `decode_image`/`detect_format` et remontée par la session sans panique. |
| Signature RAW reconnue | détection | TIFF/RAW ou boîte propriétaire | — | Refus explicite plutôt qu'un décodage TIFF erroné (ex. DNG/CR2/ORF/RW2/RAF). |

### V2 (contrat futur, non actif en M6)

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `demosaic` | choix | qualité / rapidité | qualité | — | — | Politique interne de l'adaptateur ; défaut à valider sur corpus V2. |
| `half_size` | booléen | vrai / faux | faux | — | — | Aperçu rapide demi-résolution optionnel ; le document final reste pleine résolution sauf choix utilisateur. |
| `as_shot_wb` | booléen | vrai / faux | vrai | — | — | Balance des blancs boîtier par défaut ; réglages ADJ-01 applicables ensuite. |
| `exposure_ev` | réel | −5..+5 | 0 | 0,1 | EV | Exposition de développement initiale (bornée). |
| `supported_extensions` | liste | sous-ensemble documenté | — | — | — | DNG + quelques boîtiers majeurs, pas 750 formats ; liste publiée et testée. |
| Taille max source | octets | ≤ 512 Mio | — | — | — | Cohérent avec la limite d'import SAF. |
| Budget APK | octets | module optionnel hors APK de base | — | — | — | Ne doit pas faire dépasser 45 Mo à l'APK arm64 de base (PLAN §6). |

## Algorithme / format de référence

Défini par nous ; s'appuie uniquement sur des spécifications publiques (TIFF/EP, DNG, formats
constructeurs documentés) et une bibliothèque Rust permissive (`rawler`) isolée.

1. **Détection (M6)** :
   - `detect_format(bytes)` reconnaît par signature les formats standards de DOC-02/03. Les
     conteneurs RAW à base TIFF/ISO BMFF ou propriétaires sont identifiés comme RAW par leurs
     marqueurs publics (par exemple DNG `DNGVersion` 50706, CR2 `CR` à l'offset 8, ORF `IIRO`/
     `IIRS`, RW2 `IIU\0`, RAF `FUJIFILMCCD-RAW`, signatures BMFF `crx ` pour CR3, etc.) ou à
     défaut refusés comme inconnus ;
   - dans tous les cas, `decode_image` ne tente jamais de décoder un RAW en M6 : il renvoie
     `IoError { code: "unsupported_format", message: … }` ; le décodeur TIFF standard ne doit
     pas être détourné pour ouvrir un DNG/CR2 comme un TIFF banalisé ;
   - aucune dépendance `rawler`/LibRaw n'est compilée dans le chemin par défaut M6 ; le test
     d'architecture vérifie l'absence de dépendance RAW dans `pixelity-io`/`pixelity-core` et
     l'absence de `unsafe` dans le cœur.
2. **Architecture V2 (port isolé)** :
   - un trait de port `RawDecoder` (ou extension dédiée d'`ImageCodec` dans `pixelity-app`)
     expose `probe(bytes) -> RawMetadata` et `decode(bytes, options) -> DecodedImage` ;
   - l'adaptateur concret vit dans un crate/module **optionnel** (`pixelity-raw` ou feature
     Cargo désactivée par défaut), seul autorisé à dépendre de `rawler` ; il implémente le port
     et convertit le résultat vers `DecodedImage` (RGBA8) + `ImageMetadata` (orientation,
     appareil, objectif, ISO, date, profil ICC éventuel) ;
   - la session charge l'adaptateur par injection de dépendance : absent ⇒ `unsupported_format` ;
     présent ⇒ décodage sur le thread d'E/S avec annulation et progression, sans bloquer le
     thread UI ; le cœur `pixelity-core` et `pixelity-render-cpu` n'en dépendent jamais ;
   - si `rawler` ne couvre pas un boîtier ou échoue, l'erreur est typée (`unsupported_format`
     pour boîtier/modèle non couvert, `invalid_image` pour fichier corrompu/tronqué) ; aucun
     repli silencieux vers une image erronée.
3. **Pipeline de développement V2 (référence future)** :
   - lecture des métadonnées du boîtier et des données brutes (CFA/Bayer ou linéaire) ;
   - dématriçage de qualité configurable, application de la balance des blancs boîtier
     (`as_shot_wb`), correction d'exposition `exposure_ev`, conversion par matrice couleur du
     boîtier vers le linéaire sRGB D65 de travail (mêmes invariants M5 : linéaire `f32`
     prémultiplié pour les calculs, stockage RGBA8 dans le profil du document) ;
   - application de l'orientation EXIF, extraction des métadonnées et création d'un document
     et d'un calque raster uniques, comme pour les images standards (DOC-02) ;
   - préservation d'une éventuelle vignette embarquée uniquement pour l'affichage rapide de
     liste, jamais comme substitut silencieux de l'image pleine résolution ;
   - aucune écriture dans le fichier source ; le résultat est un document éditable normal
     (`.imgn` enregistrable).
4. **Hors chemin critique et critères de coût** :
   - l'adaptateur RAW est optionnel au sens build et produit : son absence ne change ni les
     formats standards, ni le temps de démarrage, ni la taille de l'APK de base ;
   - il peut être activé par feature de compilation ou module téléchargé séparément (décision
     à arbitrer en V2) ; dans tous les cas, la licence de `rawler` et de ses dépendances est
     vérifiée par `cargo deny` et compatible avec la distribution de l'application ;
   - aucun RAW n'est requis pour les 12 parcours canoniques M6/V1 ; les budgets §6 de M6 ne
     dépendent pas de l'adaptateur RAW.

## Cas limites

- DNG ou divers RAW à base TIFF : jamais décodés comme TIFF standard en M6 ; refus
  `unsupported_format` cohérent même si l'extension est `.tif` ou `.dng`.
- Fichier dont l'extension est `.raw`/`.dng`/`.cr2`/`.nef`/`.arw` mais dont la signature est
  en réalité un JPEG/PNG valide : la signature prime ; l'image standard est importée
  normalement (la détection ne se fonde jamais sur l'extension).
- Fichier RAW tronqué, corrompu ou boîtier non couvert (V2) : erreur typée
  (`invalid_image`/`unsupported_format`), pas de document partiel, session précédente intacte.
- RAW géant (> 512 Mio ou > limite pixels) : refus `payload_too_large`/`invalid_image` avant
  allocation non bornée.
- RAW avec plusieurs images intégrées ou aperçu JPEG embarqué : ne jamais substituer l'aperçu
  à l'image développée en silence ; si l'aperçu est utilisé pour un affichage provisoire, il
  est clairement remplacé par le développement complet.
- RAW en niveaux de gris ou monochromes : décodage en luminance/RVB cohérent (conversion pure
  M5) ; orientation appliquée.
- RAW dans une archive `.imgn` : interdit — seul le document développé (tuiles RGBA8) est
  stocké ; aucune donnée RAW n'est sérialisée.
- Export vers un format RAW : inexistant, `unsupported_format`.
- Module RAW absent du build (cas M6 et cas V2 sans adaptateur) : `unsupported_format` avec
  message explicite ; aucune tentative de chargement dynamique non maîtrisée.
- Échec de chargement d'un module optionnel V2 : l'application démarre et fonctionne comme en
  M6 sans crash.

## Critères d'acceptation

### M6 (critères courants)

- [ ] Tout import RAW (DNG, CR2/CR3, NEF, ARW, ORF, RW2, RAF et tout fichier non reconnu comme
      format standard M6) renvoie une erreur typée `unsupported_format`, sans panique et sans
      modifier la session ni créer de fichier.
- [ ] Les formats standards JPEG, PNG, WebP, TIFF (non RAW) et HEIC restent importables
      normalement ; l'aller-retour sans perte `.imgn` (DOC-03) et l'export réel PNG/JPEG/WebP/
      TIFF (DOC-02/03) ne sont pas affectés.
- [ ] Aucune dépendance RAW (`rawler`/LibRaw) n'est compilée dans le build M6 par défaut ;
      aucun `unsafe` dans `pixelity-core` ; test d'architecture vert.
- [ ] Performance M6 inchangée : ouverture 12 MP standard < 1,5 s, export 12 MP < 800 ms ;
      l'APK arm64 de base reste ≤ 45 Mo et le cold start ≤ 1,2 s.
- [ ] Le message d'erreur RAW est localisé et lisible dans l'interface Documents ; aucun
      libellé de marque.
- [ ] Le WAL (DOC-04) et l'interface (DOC-01/02/19) ne créent aucune trace d'un import RAW
      refusé.

### V2 (critères futurs, non validés en M6)

- [ ] Port `RawDecoder` défini dans `pixelity-app`, adaptateur optionnel l'implementant dans un
      module/crate isolé, injecté à la session ; absence ⇒ `unsupported_format`.
- [ ] Au moins le format DNG et trois familles de boîtiers majeures (par exemple CR2/CR3,
      NEF, ARW) décodés sur un corpus public de RAW sous licence libre ; liste de boîtiers
      publiée dans la fiche/README.
- [ ] Fidélité de développement : sur le corpus RAW, comparaison au développement de référence
      public/aperçu constructeur avec SSIM ≥ 0,95 et ΔE00 moyen ≤ 3,0 / max ≤ 8,0 (seuils à
      affiner à l'implémentation V2), orientation EXIF 1..8 correcte, aucune image substituée
      silencieusement par une vignette.
- [ ] Aller-retour sans perte : RAW importé → édits → enregistrement `.imgn` → réouverture
      restitue exactement le document développé (tuiles RGBA8, calques, réglages).
- [ ] Erreurs typées (`unsupported_format` boîtier non couvert, `invalid_image` corrompu,
      `payload_too_large`, `io_error`) ; annulation du décodage sans fuite mémoire.
- [ ] Performance V2 : développement 12 MP sur l'appareil cible avec affichage dans un budget
      annoncé et mesuré (objectif indicatif ≤ 2 s pour l'aperçu/ouverture, ≤ 5 s pour le
      développement complet), sans jamais allonger le chemin critique des formats standards.
- [ ] Coût maîtrisé : module optionnel hors APK de base ou feature désactivée par défaut,
      licence permissive vérifiée par `cargo deny`, aucun impact sur les budgets §6 de base.

## Différences assumées

- La référence annonce une large couverture RAW ; nous ne visons **pas** 750 formats :
  adaptateur optionnel `rawler` derrière un port, sous-ensemble documenté de boîtiers en V2,
  hors chemin critique, conformément à `docs/PLAN.md` §1.2/§10 et à la note DOC-10.
- En M6, RAW n'est pas activé : le format est refusé avec l'erreur typée `unsupported_format`
  (choix de périmètre explicite, pas de prise en charge partielle ni de faux décodage via
  l'aperçu embarqué ou le décodeur TIFF).
- Aucune reprise du moteur RAW système Apple ni de son interface de développement ; le
  développement V2 utilisera uniquement des bibliothèques Rust permissives et des
  spécifications publiques, avec un pipeline couleur propre aligné sur M5.
- Le développement RAW V2 ne remplace pas les réglages non destructifs : il produit un
  document éditable standard (calque raster) auquel s'appliquent les outils M4/M5/M6.
- Le module RAW n'est pas associé aux formats expérimentaux PSD/PDF/SVG de l'export ; c'est
  un import optionnel distinct, documenté séparément.

## Adaptations Android

- En M6, le sélecteur SAF ne filtre pas les RAW comme importables : si un fichier RAW est
  choisi via un filtre large ou partagé, l'erreur `unsupported_format` est traduite en toast
  localisé (« Format RAW non pris en charge — prévu en V2 ») sans quitter l'écran courant.
- En V2, le décodage RAW s'exécute hors thread UI (thread d'E/S de la session) avec
  progression et annulation ; il est désactivé par défaut si le module/feature n'est pas
  embarqué ; aucune permission de stockage supplémentaire (SAF).
- Les réglages de développement RAW éventuels (V2) seront présentés comme des contrôles
  tactiles ≥ 48 dp dans le panneau flottant existant, sans modifier les budgets ni la
  disposition M1.
- Aucun libellé ni icône de marque ; thème sombre par défaut, FR/EN, accessibilité TalkBack.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M6 | Contrat de refus livré ; décodeur RAW V2 non activé | `core/pixelity-io/src/codec.rs` (`ImageFormat` sans variante RAW ; `detect_format`/`decode_image` renvoient `unsupported_format` pour toute signature non reconnue) ; `core/pixelity-io/tests/codec.rs` (`detection_signatures_et_format_inconnu`, `decode_image_corrompue_renvoie_invalid_image`) ; `core/pixelity-io/Cargo.toml` (aucune dépendance `rawler`/LibRaw) ; `docs/ARCHITECTURE.md` §8.2 (RAW refusé en M6, V2). Limites M6 : aucune détection dédiée des marqueurs RAW (DNG/CR2/ORF/RW2/RAF) avant le décodeur TIFF/`image` — un fichier RAW à en-tête TIFF peut être interprété comme TIFF standard ou échouer en `invalid_image`, pas de refus RAW spécifique ; test d'architecture d'absence de dépendance RAW non ajouté ; adaptateur V2 non spécifié/validé. |
