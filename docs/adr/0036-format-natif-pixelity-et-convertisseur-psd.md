# ADR-0036 — Format natif `.pixelity` et convertisseur PSD

- **Statut** : accepté — Phase 1.5 **close** et jalon « Go convertisseur » **validé** ; **Phase 2 avancée (2026-12-26)** : P2.1–P2.3 livrés (RLE, calques raster, masques, groupes, `luni`, ICC/DPI, composite RGB/RGBA avec transparence), P2.5 livré (proxies texte/vecteur/remplissage/raster stylé, calques de réglage aplatis avec les calques inférieurs du groupe, rapport d'avertissements FFI/UI), branchés FFI/UI/Android ; validation PhotoCraft/GIMP et styles/effets de groupe restent à faire
- **Date** : 2026-12-25
- **Décideurs** : architecture cœur, entrées/sorties, UI, plateforme Android
- **Jalon** : Phase 1.5 (prérequis) puis Phase 2 (format natif et convertisseur d'export)

## Contexte

`main` @ `99d17ed` utilisait `.imgn` comme extension du format natif
(`docs/adr/0026-format-imgn-zip-versionne.md` et `docs/adr/0027-autosave-wal-et-reprise.md`).
L'analyse de compatibilité PSD (`psd_compatibility.md`) a retenu deux
décisions structurantes :

1. `.pixelity` devient l'extension canonique du **format natif sans perte**
   de Pixelity, directement héritée du conteneur `.imgn` (ZIP64 versionné,
   `manifest.json`, tuiles brutes `.imgnr` 256² RGBA8 non prémultipliées,
   DEFLATE déterministe, écriture atomique, schéma `1.0`).
2. Le support Adobe n'est **pas** un conteneur natif : c'est un
   **convertisseur d'export/import** autour de `.pixelity`. Un PSD exporté est
   une **copie de compatibilité** potentiellement avec perte ; le `.pixelity`
   d'origine reste le maître.

Contraintes :

- **rétrocompatibilité** : tout `.imgn` existant doit rester lisible
  indéfiniment ; les anciens fichiers et les anciens noms internes
  (`autosave.imgn.wal`, `recent-N.imgn`) ne doivent pas casser la reprise ni
  les récents ;
- **évolutions additives** : les nouveaux champs du manifeste (ICC brut,
  sémantique de calque PSD, calques de remplissage, masques vectoriels) sont
  sérialisés de façon rétrocompatible (`serde(default)`, champs inconnus
  ignorés, `MAJOR` inchangé tant que la compatibilité `1.0` est préservée) ;
- **format maître** : `.pixelity` conserve sans perte ce que PSD ne peut pas
  représenter (effets M8, contrôles M5, recadrage non destructif, sélection,
  transformations libres, transformations de calque, styles, texte/vecteur) ;
- **gate** : aucun développement du convertisseur PSD (export ou import) ne
  démarre avant le jalon explicite « Go convertisseur » de sortie de la
  Phase 1.5 (`psd_compatibility.md` §3.6.5 et §3.6.6).

État de la Phase 1.5 à la date de cet ADR (détails et preuves dans
`psd_compatibility.md` §3.6.5/§3.6.6) :

- **PP.1 — ICC/couleur** : terminé — ICC brut conservé dans `Document`,
  `SessionArchive` et le manifeste `.pixelity`, helper `lcms2`
  `convert_icc_rgba8`, conversion à l'import d'un ICC arbitraire non catalogué
  vers sRGB (ICC brut conservé, ICC invalide toléré), injection ICC côté
  `pixelity-io` pour PNG (`iCCP`), JPEG (`APP2`), WebP (`ICCP`) et TIFF
  (`34675`) avec test d'aller-retour ; export vers un ICC cible brut arbitraire
  (`export_document_bytes_with_icc`, `convert_to_icc_rgba8`/
  `convert_icc_to_icc_rgba8`) et corpus ΔE00 élargi (2600 pixels, 25 paires de
  profils, ICC arbitraires) ;
- **PP.2 — réglages compatibles PSD** : terminé — contrôles structurés
  `psd.curves.*`, `psd.levels.*`, `psd.hsl.*`, `psd.mixer.*`,
  `psd.colorBalance.*`, `psd.bw.*` résolus dans `AdjustmentOp` et rendus
  CPU/LUT GPU avec tests unitaires, parité GPU headless et éditeurs UI PSD
  structurés (`psd_adjustment_editors.dart`, testés par
  `psd_adjustment_ui_test.dart` : courbes à points, niveaux, HSL, mélangeur,
  balance couleur, noir et blanc) ; goldens dédiés `pp2_psd_*` (7 PNG +
  assertions analytiques) et presse-papiers des réglages `psd.*` ;
- **PP.3 — sémantique de calque PSD** : terminé — `fill_opacity`,
  `clipping`, paramètres de masque (`mask_density`, `mask_feather`,
  `mask_inverted`, `mask_linked`, `mask_disabled`) et verrouillages multiples
  (`lock_transparency`, `lock_position`) dans le modèle, le manifeste, le DTO
  FFI et Dart ; clipping rendu CPU et GPU (parité headless), opacité de
  remplissage et paramètres de masque rendus CPU/GPU, `fill_opacity` séparée
  des styles/effets ; commandes session/FFI et UI pour opacité de
  remplissage, écrêtage et réglages du masque bitmap ;
- **PP.4 — calques de remplissage et masques vectoriels** : terminé —
  `LayerKind::Fill`, `Layer.fill` (uni/linéaire/radial) et
  `Layer.vector_mask` dans le modèle, l'arbre, le manifeste, le DTO FFI et
  Dart ; rendu CPU et GPU, export SVG, commandes session/FFI/Dart et éditeur
  UI `FillLayerEditor` (masque rectangle/ellipse/aucun) ; masque vectoriel
  générique appliqué aux calques non-`Fill` (densité/plume/inversion/
  désactivation, parité headless) et export SVG des masques ; restent le
  positionnement libre/édition des nœuds, les dégradés > 2 arrêts et le motif
  raster ;
- **PP.5 — styles, texte riche et vecteurs enrichis** : terminé — `LayerStyle`
  étendu (`strokes`, `inner_shadows`, `outer_glow`, `inner_glow`, `bevel`,
  `satin`, legacy conservé), rendu CPU/GPU hérité (`parite_styles_etendus`),
  panneau Styles ; `RichTextControls` (`characterRuns`/`paragraphRuns` par
  plage UTF-16, `updateTextLayer`) ; `VectorData.fills`/`strokes` multiples et
  `PathStroke.opacity` (rendu CPU, GPU `parite_vecteurs_enrichis`, SVG
  multi-`<path>`) ; tests `pp5_extended_styles` (8), `extended_styles_test`
  (2), `rich_text_ui_test` (6), `pp5_enriched_vectors` (4), `enriched_vectors`,
  `imgn`, `svg_masks` ; limites : motifs/pattern hors modèle, SVG sans styles,
  satin/biseau approximatifs, styles de groupe non appliqués, texte riche sans
  sélection canvas, UI multi-fills/strokes incomplète ;
- **PP.6 — tests de sortie, ADR et matrice** : terminé — ADR-0036/0037
  rédigées, docs et matrice synchronisées (`FEATURES.md` §15, `PARITY.md`
  généré depuis `tools/parity_status.json`), revue de sortie de Phase 1.5
  réalisée et **jalon « Go convertisseur » validé (prérequis terminés)**.

Le socle d'export PSD existe depuis le 2026-12-26 (`pixelity-io::psd` :
`write_psd`, RLE PackBits, en-tête RGB 8 bits, calques raster multiples,
masques `-2`, groupes `lsct`, noms `luni`, ICC 1039, résolution 1005, image
fusionnée RLE). L'export est branché sur `export_document_bytes` (`format: psd`),
la feuille d'export et Android SAF, et validé structurellement avec
`psd-tools`. Les proxys raster des calques texte/vecteur/remplissage, des calques raster
portant styles/effets/transformation et des calques de réglage (réglage aplati
avec les calques inférieurs du même groupe, remplacés par un proxy `[Converti]`)
sont livrés avec un rapport `ExportFileDto.warnings` remonté au Dart et affiché
dans la feuille d'export ; les styles/effets portés par un groupe sont signalés
et PhotoCraft/GIMP restent à valider.

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Garder `.imgn` comme extension native et ajouter `.pixelity` en alias | aucune migration | nom natif générique, ambiguïté avec les références/docs PSD, migration reportée | moyen |
| B — `.pixelity` devient l'extension native (même conteneur/schéma `.imgn` `1.0`) ; `.imgn` lu via un convertisseur de compatibilité factice | nom explicite, migration mécanique sans transformation pixel, schéma 1.0 stable, rétrocompatibilité totale | deux extensions à gérer dans SAF/UI/documentation ; un composant de compatibilité à maintenir | faible |
| C — Nouveau format natif incompatible `.pixelity` (nouveau conteneur/schéma 2.0) | occasion de nettoyer le format | rupture de compatibilité, double format à maintenir, perte de l'historique `.imgn`, risque de régression élevé | élevé |
| D — Faire de `.psd` le format natif ou un conteneur de stockage avec bloc privé | interopérabilité apparente | perte des fonctions Pixelity sans bloc privé, pollution des PSD, `.psd` n'est pas un stockage sans perte adapté | inacceptable |

## Décision

**Option B** : le format natif de Pixelity est `.pixelity`, et le support PSD
est un convertisseur explicite autour de ce format.

### 1. Format natif `.pixelity`

- **Extension canonique** : `.pixelity` ; MIME `application/x-pixelity` ;
  l'ancien MIME `application/x-imgn` reste accepté en lecture. Constantes
  exposées par `pixelity-io::pixelity` (`PIXELITY_EXTENSION`,
  `PIXELITY_MIME_TYPE`, `PIXELITY_SCHEMA_VERSION`).
- **Conteneur et schéma** : identiques au `.imgn` `1.0` décrit par
  l'ADR-0026 — archive ZIP64 déterministe (DEFLATE, horodatage fixe, ordre
  déterministe), `manifest.json` lisible, tuiles brutes `.imgnr` 256² RGBA8
  non prémultipliées, écriture atomique (temporaire + `sync_all` + `rename`),
  validation ZIP (`validate_header_consistency`). L'API native est
  `write_pixelity`, `read_pixelity`, `write_pixelity_file`,
  `read_pixelity_file` (`core/pixelity-io/src/pixelity.rs`).
- **Évolutions additives** : les nouveaux champs du manifeste sont ajoutés
  sans changer `MAJOR` ni casser la lecture des archives existantes :
  - ICC brut du document (`Document.icc_profile`) et profondeur déclarée ;
  - sémantique de calque PSD : `fill_opacity`, `clipping`,
    `mask_density`, `mask_feather`, `mask_inverted`, `mask_linked`,
    `mask_disabled`, `lock_transparency`, `lock_position` ;
  - contenu de calque : `LayerKind::Fill`, `Layer.fill` (uni, linéaire,
    radial) et `Layer.vector_mask` ;
  - réglages PSD structurés transportés génériquement par `ControlStore`
    (`psd.curves.*`, `psd.levels.*`, `psd.hsl.*`, `psd.mixer.*`,
    `psd.colorBalance.*`, `psd.bw.*`) ;
  - tout champ futur suit la même règle : lecture permissive des champs
    inconnus, `serde(default)` pour les absents, `MAJOR` réservé aux ruptures.
- Le format `.pixelity` reste **le maître sans perte** ; aucune conversion
  de pixels ou de profil n'est effectuée à l'enregistrement.

### 2. `.imgn` legacy et convertisseur factice

- L'extension `.imgn` reste **lue** pour compatibilité ; elle n'est plus
  l'extension par défaut de sauvegarde.
- Un **convertisseur factice** `.imgn` → `.pixelity`
  (`LegacyImgnToPixelityConverter::convert` /
  `convert_legacy_imgn_to_pixelity`, `core/pixelity-io/src/legacy_imgn.rs`)
  valide l'archive legacy avec le lecteur du conteneur puis la ré-émet sous
  forme d'archive `.pixelity` canonique. Il **ne transforme aucun pixel ni
  calque** : les deux formats partagent exactement le schéma `1.0`. Il
  pourra être remplacé par une vraie migration si le schéma `.pixelity` évolue.
- Les erreurs restent typées (`corrupt_archive`, `empty_archive`,
  `unsupported_schema`, `invalid_tile`, `invalid_archive`…), sans panique.

### 3. Migration des usages internes

- **WAL/autosave** : le journal s'écrit sur `<stockage>/autosave.pixelity.wal`
  (trames `IMGWAL1\n` inchangées, charge utile archive `.pixelity`) ; en
  l'absence du nouveau fichier, la reprise lit l'ancien
  `autosave.imgn.wal` (détection legacy dans `engine.rs`). La réinitialisation
  traite les deux fichiers.
- **Récents** : les archives sont écrites en `recent-N.pixelity` avec
  `index.json` dans `<stockage>/recents/` ; la lecture accepte les entrées et
  fichiers `recent-N.imgn` existants.
- **UI/FFI** : « Enregistrer (.pixelity) » par défaut, MIME
  `application/x-pixelity`, libellé de propriétés « `.pixelity` (conteneur
  ZIP versionné) », nom de fichier `${nom}.pixelity` ; `saveNativeDocument()`
  passe par `write_pixelity`. Les tests FFI/Dart/Flutter couvrent
  l'enregistrement `.pixelity` et la réouverture legacy `.imgn`.
- **Android SAF** : `pickDocument` accepte `application/x-pixelity` et
  `application/x-imgn` (ainsi que les types images/SVG/ZIP existants) ;
  `saveDocument` conserve l'extension `.pixelity`. Les types PSD
  (`image/vnd.adobe.photoshop`, `image/x-psd`, `application/psd`) ne seront
  ajoutés qu'avec le convertisseur, après le gate « Go convertisseur » (validé
  à la clôture de la Phase 1.5 ; convertisseur non implémenté).

### 4. PSD : convertisseur d'export, pas conteneur natif

- **Export `.pixelity` → `.psd`** : un socle solide est **livré** (P2.1–P2.3 :
  calques raster, masques, groupes, ICC/DPI, RLE, composite RGB/RGBA ; P2.5 partiel :
  proxys texte/vecteur/remplissage/raster stylé + rapport d'avertissements).
  Le convertisseur produit une **copie de compatibilité Adobe**
  (en-tête, ressources, calques natifs, proxies raster pour ce que PSD ne
  représente pas directement, image fusionnée de compatibilité) ;
  l'utilisateur recevra un **rapport d'avertissements** listant les calques
  aplatis/proxies et les pertes. Le `.pixelity` d'origine n'est jamais
  modifié et reste la source de vérité sans perte.
- **Bloc privé PSD** : non écrit par défaut ; un éventuel bloc optionnel de
  round-trip PSD pourra être étudié plus tard sans être requis.
- **Import `.psd` → `.pixelity`** : couvert par l'ADR-0037 ; un parseur PSD v1
  RGB 8 bits et un mapping raster/groupe/masque partiel sont livrés (P3.1/P3.3
  partiels, détection `8BPS`/`.psd` active). PSB, 16/32 bits, CMJN/Lab, les
  calques texte/vecteur/réglages natifs, le rapport d'import et la politique
  destructive restent à faire.
- **Outils tiers** : `pixelity-io` ne dépend d'aucune bibliothèque PSD tant
  que le convertisseur n'est pas lancé ; le choix d'un parseur propre ou
  d'une portion vendorisée (sans source Git, cf. `core/deny.toml`) relève de
  la Phase 1/2, pas de cet ADR.

### 5. Documentation et statut

- La Phase 1.5 est **close** (P0-1..P0-4 et PP.1–PP.6 terminés, jalon « Go
  convertisseur » validé). Le convertisseur PSD est **partiellement livré**
  (P2.1–P2.3 partiels, P2.6/P2.7 partiels, P3.1/P3.3 partiels) : la
  documentation doit préciser ces limites (pas de proxies texte/vecteur/
  réglages/effets/styles, pas de PSB/16-32 bits/CMJN, pas de rapport d'import
  ni de politique destructive).
- La documentation dérivée (`README.md`, `docs/FEATURES.md`,
  `docs/ARCHITECTURE.md`, `docs/PARITY.md`, `docs/M6.md`) reflète l'extension
  `.pixelity`, les champs additifs persistés et le statut « convertisseur non
  livré ». La matrice de capacités de référence reste
  `psd_compatibility.md`.

## Conséquences

- **Positives** :
  - un seul format natif lisible, `.pixelity`, sans perte et sans conversion
    de pixels, avec un schéma `1.0` déjà éprouvé par `.imgn` ;
  - compatibilité permanente des `.imgn`, anciens WAL et anciens récents sans
    migration destructive ;
  - séparation nette entre format natif (`.pixelity`), compatibilité interne
    (convertisseur factice `.imgn`) et formats d'échange (PSD à venir) ;
  - les champs PSD de la Phase 1.5 sont persistés dans `.pixelity` avant que
    le convertisseur n'existe, sans attendre celui-ci.
- **Négatives / limites assumées** :
  - deux extensions et un composant de compatibilité à documenter et tester ;
  - le convertisseur `.imgn` → `.pixelity` est factice (pas de migration de
    schéma tant que `1.0` est commun) ;
  - le convertisseur PSD d'export n'existe pas : aucune fonction
    « Exporter en PSD » réelle, la feuille d'export garde PSD expérimental et
    refusé ; l'import PSD n'existe pas non plus (ADR-0037) ;
  - la Phase 1.5 est close avec des restes documentés et assumés (motifs/pattern
    non modélisés, SVG sans styles, satin/biseau procéduraux approximatifs,
    styles de groupe non appliqués, texte riche sans sélection canvas réelle,
    UI multi-fills/strokes incomplète, positionnement/édition des masques
    vectoriels, dégradés > 2 arrêts) ; le jalon « Go convertisseur » est validé
    mais aucun lot P2.x/P3.x n'a démarré et le convertisseur PSD n'existe pas.
- **Impacts** : `core/pixelity-io/src/{pixelity,legacy_imgn,imgn,wal,recents,svg,svg_export}.rs`,
  `core/pixelity-core/src/{document,layer,tree,render,adjustments}.rs`,
  `core/pixelity-render-{cpu,gpu}/**`, `core/pixelity-app/src/{archive,command,session}.rs`,
  `core/pixelity-ffi/src/api/{engine,import,dto,mapping}.rs`,
  `ui/lib/domain/{session,models,catalog}.dart`, `ui/lib/features/editor/**`,
  `ui/android/app/src/main/kotlin/fr/dynatech/pixelity/MainActivity.kt`, tests
  et documentation.

## Réversibilité

Coût **faible à moyen**. Le conteneur et le schéma `1.0` sont inchangés et
isolés dans `pixelity-io::imgn`/`pixelity` ; le modèle intermédiaire
`SessionArchive` reste indépendant du conteneur. On peut :

- faire évoluer les champs additifs en `MINOR` (ou `MAJOR` avec migration
  explicite) sans casser la lecture des `.pixelity`/`.imgn` `1.0` ;
- remplacer le convertisseur factice `.imgn` → `.pixelity` par une migration
  réelle si le schéma diverge ;
- ajuster les noms internes WAL/récents tout en conservant la lecture des
  anciens noms ;
- implémenter, différer ou réviser le convertisseur PSD sans changer le
  format natif `.pixelity`.

Conditions de révision : besoin de fonctionnalités non représentables en
`1.0`, démarrage des lots P2.x après le jalon « Go convertisseur » (validé), ou
décision de modifier la stratégie d'export/import PSD (ADR-0037). Le retour en arrière consiste à
réutiliser `.imgn` comme extension par défaut tout en conservant la lecture
des `.pixelity` écrits, sans perte de données.

## Références

- `psd_compatibility.md` — §1, §2, §3.6 (Phase 1.5, lots PP.1–PP.6), §4, §6, §8
- `docs/adr/0026-format-imgn-zip-versionne.md` — conteneur ZIP/schéma `1.0`
- `docs/adr/0027-autosave-wal-et-reprise.md` — WAL et reprise
- `docs/adr/0037-convertisseur-import-psd-et-politique-conversion.md` — import PSD et politique destructive
- `core/pixelity-io/src/{pixelity,legacy_imgn,imgn,wal,recents}.rs`,
  `core/pixelity-io/tests/pixelity.rs`
- `core/pixelity-ffi/src/api/engine.rs`, `core/pixelity-ffi/src/api/import.rs`
- `docs/ARCHITECTURE.md`, `docs/FEATURES.md`, `docs/PARITY.md`, `docs/M6.md`
- `ui/lib/features/editor/editor_screen.dart`, `ui/lib/features/editor/export_sheet.dart`,
  `ui/lib/domain/catalog.dart`, `ui/android/app/src/main/kotlin/fr/dynatech/pixelity/MainActivity.kt`
