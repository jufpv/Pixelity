# ADR-0030 — Texte : `cosmic-text` + `swash`, polices OFL embarquées et rasterisation par tuile

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur, moteur de rendu CPU, typographie
- **Jalon** : M7

## Contexte

`docs/PLAN.md` §5 (M7) demande le façonnage (`cosmic-text`/`swash`), les
styles, l'alignement, les ligatures et la conversion en contour, avec un DoD
« rendu texte à ±1 px sur 20 polices libres ». `docs/ARCHITECTURE.md` §7.3
fixe déjà l'intention (`cosmic-text` pour le façonnage/BiDi, `swash` pour la
rasterisation des glyphes, polices OFL embarquées + polices système via un
port à définir) et l'ADR de cadrage 0006 (« Texte : `cosmic-text` + `swash` »,
ligne d'index non encore rédigée en tant que fiche autonome) retient la même
pile. `docs/FEATURES.md` porte `TYP-01` (texte basique et édition), `TYP-02`
(formatage : police, taille, crénage, interligne, ligatures, glyphes),
`TYP-03` (alignement et espacement), `TYP-04` (couleur), `TYP-05` (presets,
V2), `TYP-06` (texte → contour/forme/pixels) et `VEC-06` (texte sur tracé).

Les contrats M7 existent :

- `pixelity-core::text` est pur : `TextAlign::{Left, Center, Right, Justify}`
  (`as_str`/`parse`, alias français acceptés au parse), `TextData` avec
  `content`, `font_family` (défaut `Inter`), `font_size` (48 px par défaut),
  `font_weight` (`300` Light … `900` Black, 400 par défaut), `color: Rgba8`,
  `align`, `tracking` (em), `line_height` (em, 1,2 par défaut), `ligatures`
  (activées par défaut), `position: Vec2`, `max_width: Option<f32>`,
  `path_layer_id: Option<String>`, `path_offset` (`[0, 1]`, 0 par défaut),
  `path_flip`, `path_spacing` (em) ;
- `pixelity-core::layer` et `pixelity-core::tree` portent `LayerKind::Text`,
  `NodeKind::Text`, `Layer.text` et `LayerNode.text` ;
- `pixelity-render-cpu::text` expose `TextError { code, message }`,
  `FontRegistry` (`bundled()` en `OnceLock`, `from_dir(dir)`,
  `family_names()`), `rasterize_text_tile(text, path, tile, doc_width,
  doc_height, fonts) -> Option<Tile>`, `text_to_path(text, path, fonts) ->
  Result<VectorPath, TextError>`, `text_bounds(...) -> Rect` et
  `bundled_font_count() -> usize` ;
- `pixelity-render-cpu` déclare déjà `cosmic-text = "0.19"`, `swash = "0.2"`,
  `tiny-skia = "0.12"` et `png = "0.17"` en dépendance de test pour les
  goldens/planches-contact.

Contraintes :

- **pureté** : `pixelity-core` ne dépend d'aucune crate de texte/police ; le
  modèle `TextData` est le seul contrat partagé avec l'UI et le format natif ;
- **licences** : les polices embarquées doivent être sous **SIL Open Font
  License (OFL-1.1)** avec leur texte de licence, jamais extraites de
  l'application de référence (protocole clean-room, `PROTOCOL.md` §5) ;
  aucune police système n'est requise pour un rendu reproductible (tests,
  Android, macOS, CI) ;
- **déterminisme et parité** : le façonnage et la rasterisation CPU sont la
  vérité ; un même document doit produire les mêmes glyphes sur toutes les
  plateformes, indépendamment des polices système installées ;
- **tuiles** : le rendu s'intègre au compositeur par assets rastérisés par
  révision et coordonnées locales (ADR-0029) ; `rasterize_text_tile` produit
  une tuile 256² isolée et retourne `None` si elle est vide ;
- **performance** : le façonnage est plus coûteux que la peinture d'un
  glyphe ; il ne doit pas être refait pour chaque tuile d'un même calque ni à
  chaque frame de viewport sans changement de révision ;
- **budget binaire** : rester sous 45 Mo d'APK arm64 ; les 20 polices
  embarquent des fichiers statiques raisonnables, sans moteur de mise en page
  externe ni HarfBuzz natif ;
- **clean-room** : le corpus de 20 polices est constitué de polices libres
  téléchargées depuis leurs dépôts officiels avec licence conservée ; aucune
  police ou capture propriétaire.

Options : rendre le texte nativement par plateforme (rendu non déterministe,
polices système différentes, impossible en CI/export identique), embarquer un
moteur de layout complet (`raqote`/Pango/HarfBuzz natif : poids et
complexité Android), ou composer `cosmic-text` (façonnage, BiDi, lignes,
alignement, ligatures) + `swash` (métriques, contours, glyphes) + `tiny-skia`
(peinture des glyphes) dans l'adaptateur CPU, avec polices OFL embarquées.

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Texte natif par plateforme (TextPaint Android, CoreText macOS) | netteté système, pas de polices à embarquer | rendu non déterministe, polices/façonnage différents, goldens impossibles, `text_to_path` et texte sur tracé dépendants de deux implémentations | non conforme |
| B — Moteur natif complet (Pango/HarfBuzz/FreeType) | typographie très complète | dépendances C/C++ lourdes, build NDK croisé, taille APK, `unsafe`, licences hétérogènes | élevé |
| C — `cosmic-text 0.19` + `swash 0.2` + `tiny-skia 0.12` dans `pixelity-render-cpu`, polices OFL embarquées dans `assets/fonts` | Rust pur, façonnage/BiDi/lignes/ligatures intégrés, contours et glyphes swash, rendu identique sur Android/macOS/CI, `text_to_path` naturel, licences permissives (MIT/Apache-2.0) hors polices OFL | catalogue limité à 20 familles (pas de polices système en M7 sauf `from_dir`), façonnage à cacher par calque/révision, justification/retours à la ligne à cadrer | faible à moyen |
| D — Façonnage minimal maison sans crate | zéro dépendance | réimplémenter OpenType/Unicode BiDi/lignes/ligatures est irréaliste et fragile | inacceptable |

## Décision

**Option C** : le texte est façonné et rastérisé dans l'adaptateur CPU avec
`cosmic-text = "0.19"`, `swash = "0.2"` et `tiny-skia = "0.12"` ; le modèle
pur `TextData` reste dans `pixelity-core`, et 20 polices OFL sont embarquées
dans `core/pixelity-render-cpu/assets/fonts` avec leurs licences.

### Pile et répartition des rôles

- **`cosmic-text 0.19`** : façonnage des glyphes (substitution, ligatures
  `liga`/`clig` selon `ligatures`), métriques de lignes, césure/retour à la
  ligne borné par `max_width`, résolution des scripts et de la direction
  BiDi (Unicode BiDi), alignement `Left`/`Center`/`Right`/`Justify` et
  positionnement le long d'une ligne. Les réglages `tracking` (en em,
  appliqué comme espace supplémentaire entre glyphes), `line_height` (en em,
  interligne), `font_weight` et `font_size` (corps en pixels, 1 px = 1 unité
  locale) sont traduits en attributs de style `cosmic-text`.
- **`swash 0.2`** : lecture des tables de police (`FontRef`), métriques
  (ascendante, descendante, hauteur de ligne, largeur/avance des glyphes),
  extraction des **contours vectoriels** des glyphes pour `text_to_path`,
  et rastérisation des glyphes à la taille et à la graisse demandées
  (couverture alpha 8 bits, éventuellement en sous-pixel). Les contours sont
  convertis en `VectorPath` (sous-tracés fermés, nœuds quadratiques/cubiques
  convertis en `PathNode` avec poignées relatives) pour TYP-06.
- **`tiny-skia 0.12`** : peinture des glyphes rastérisés dans le `Pixmap`
  256² de la tuile avec la couleur `TextData.color` (alpha inclus), sans
  réintroduire de façonnage ; les contours issus de `text_to_path` sont
  rendus par le chemin vectoriel M7 (ADR-0029).
- **`pixelity-core`** : aucune dépendance ; `TextData` reste la seule structure
  partagée avec la session, le pont FFI et l'UI. `TextError` (codes stables
  `font_not_found`, `shaping_failed`, `text_unavailable`…) est réservé aux
  erreurs typées de l'adaptateur (`text_to_path`, chargement de police).

### Polices OFL embarquées et `FontRegistry`

- **Répertoire** : `core/pixelity-render-cpu/assets/fonts/` embarque **20
  familles OFL** (fichiers statiques `.ttf`/`.otf`, graisses couvrant au
  minimum 400 et 700 des familles concernées, plus les graisses 300–900
  disponibles) organisées par famille, avec pour chacune le fichier de
  licence `OFL.txt` d'origine et un manifeste (`fonts.json` ou équivalent)
  donnant famille logique, fichier, graisse, style, version et licence. Les
  fichiers sont inclus dans le binaire via `include_bytes!` (ou chargés
  depuis un répertoire embarqué équivalent) pour être identiques sur Android,
  macOS, tests et CI ; aucune police système n'est nécessaire.
- **Conformité OFL-1.1** : les polices sont redistribuées non modifiées et
  accompagnées de leur texte OFL ; les noms réservés (Reserved Font Names)
  sont respectés ; aucune police propriétaire ni extraite de l'application de
  référence n'est embarquée. Le choix exact des 20 familles et leurs empreintes
  (SHA-256) sont figés par le manifeste du répertoire et vérifiés par un test
  de licence/présence ; le corpus est choisi pour couvrir familles sans
  empattement, avec empattement, scripts latins étendus, mono et display.
- **`FontRegistry`** : `FontRegistry::bundled()` charge le catalogue embarqué
  une seule fois (`OnceLock`) ; `family_names()` retourne les familles
  disponibles triées ; `bundled_font_count()` retourne le nombre de familles
  embarquées (≥ 20, invariant testé). `FontRegistry::from_dir(dir)` charge
  des polices utilisateur/de test dans le même format de manifeste pour les
  tests et le développement local, sans remplacer le catalogue embarqué.
- **Repli déterministe** : si `font_family` est inconnue ou vide, le registre
  retombe sur la famille embarquée par défaut (`Inter`) ; si la graisse
  demandée n'existe pas dans la famille, il choisit la graisse disponible la
  plus proche (à égalité, la plus régulière puis la plus proche de 400) ; si
  une police ne se charge pas, l'erreur typée `font_not_found` est retournée
  par les opérations qui en ont besoin (`text_to_path`) et la rasterisation
  de tuile retombe sur la police par défaut plutôt que de paniquer. Une
  famille inconnue n'empêche donc jamais l'affichage ; le diagnostic est
  exposé via `TextError` et le sous-titre du calque reste informatif.

### Modèle `TextData` et géométrie

- **Champs** : `content` (UTF-8, retours à la ligne `\n` explicites),
  `font_family`, `font_size` (px > 0), `font_weight` (300–900 borné),
  `color` (`Rgba8`), `align`, `tracking` (em), `line_height` (em),
  `ligatures`, `position` (`Vec2`, origine du bloc dans le repère local du
  calque, ancrage de la première ligne), `max_width` (`Option<f32>`, `None`
  = pas de retour automatique), `path_layer_id` (`Option<String>`),
  `path_offset` (`[0, 1]`), `path_flip` (sens de lecture inversé),
  `path_spacing` (em entre glyphes sur tracé). Valeurs par défaut :
  `"Texte"`, `Inter`, 48 px, 400, blanc, `Left`, 0, 1,2, ligatures activées,
  position `(0, 0)`, sans largeur max ni tracé.
- **Coordonnées locales** : le layout (lignes, glyphes, avances, métriques)
  est calculé dans le **repère local du calque** (pixels du document avant
  transformation), avec `position` comme ancre et les mêmes unités que les
  tracés vectoriels (ADR-0029). Comme pour un calque vectoriel, la
  transformation, le masque, l'opacité, le mode de fusion et les styles sont
  appliqués par le compositeur ou l'asset, jamais gravés dans les pixels
  source du texte.
- **Alignement et largeur** : `Left`/`Center`/`Right` alignent chaque ligne
  dans la boîte définie par `max_width` (ou la largeur naturelle du bloc) ;
  `Justify` étire les espaces inter-mots des lignes non terminales jusqu'à la
  largeur cible. Sans `max_width`, seuls les retours `\n` coupent les lignes.
- **Texte sur tracé** (`VEC-06`) : quand `path_layer_id` référence un calque
  vectoriel résolu (`path: Option<&VectorPath>`), le tracé cible est aplati
  (tolérance fixe) puis échantillonné par longueur d'arc via
  `VectorPath::sample_at` ; `path_offset` décale le départ sur la fraction du
  tracé, `path_flip` inverse le sens, `path_spacing` ajoute un espacement
  entre glyphes. Chaque glyphe est positionné sur le point et orienté par la
  tangente locale (rotation de la ligne de base), les espaces n'avancent que
  la distance d'arc. Si le tracé est absent, vide ou le calque introuvable, le
  texte retombe sur un layout droit à `position` (pas de panique, aucune
  erreur bloquante) ; `text_bounds` reflète la boîte englobante réelle du
  texte posé (sur tracé ou droit).

### Rasterisation par tuile 256² et cache

- **Découpage** : `rasterize_text_tile(text, path, tile, doc_width,
  doc_height, fonts)` calcule (ou récupère en cache) le layout façonné dans le
  repère local, puis peint uniquement les glyphes dont la boîte englobante
  intersecte la tuile `tile` (coordonnées locales alignées sur la grille de
  tuiles du document), avec un débordement (overdraw) borné pour les glyphes
  à cheval sur plusieurs tuiles. La tuile 256² retournée est RGBA8 **droite**
  (non prémultipliée, cohérente avec `Tile`), les pixels hors document sont
  transparents ; la fonction retourne `None` si aucun glyphe ne touche la
  tuile ou si la couverture est nulle.
- **Cache** : le layout façonné est associé à la révision du rendu et à
  l'empreinte de `TextData` + du tracé éventuel (famille, corps, graisse,
  contenu, alignement, largeur max, tracé). Les glyphes rastérisés sont
  mémorisés dans un cache de glyphes interne à l'adaptateur (clé police +
  corps + graisse + indice de glyphe + sous-pixel) et peints dans les tuiles
  demandées. Le cache d'assets (ADR-0029) invalide les grilles de tuiles du
  calque texte à chaque changement de révision/empreinte ; un calque texte
  sans modification ne refait donc ni façonnage ni rasterisation.
- **`text_to_path`** (TYP-06) : façonne le texte avec le même moteur de
  layout et le même positionnement (y compris sur tracé), récupère les
  contours des glyphes via `swash`, les convertit en `VectorPath` dans le
  repère local du calque, et retourne `Ok(VectorPath)` ; les glyphes sans
  contour (espace) sont omis. Le résultat est un tracé ordinaire éditable
  (nœuds/poignées) qui peut remplacer le calque texte ou alimenter un calque
  vectoriel, de façon déterministe et sans dépendance à `tiny-skia`. Une
  famille introuvable ou un échec de façonnage retourne `TextError` avec un
  code stable (`font_not_found`, `shaping_failed`).
- **`text_bounds`** : boîte englobante entière du bloc posé, calculée à partir
  des métriques de lignes/glyphes et du tracé éventuel, dans le repère local
  du document ; utilisée pour le cadrage, les dirty-rects et les tests.

### Validation et goldens

- **Validation ±1 px sur 20 polices** : pour chacune des 20 familles OFL
  embarquées, un test de référence synthétique (chaîne latine + accents +
  chiffres + ponctuation, plusieurs corps et graisses, alignements, ligatures
  activées/désactivées) vérifie que les bornes, les positions d'ancrage et
  les avances des glyphes correspondent aux métriques de la police à **±1 px**
  (arrondi entier des bornes/ancres), et qu'un rendu sur tuile ne déborde pas
  de la boîte majorée d'un pixel. Les tests couvrent aussi le repli de police
  et de graisse, `text_to_path` (contours non vides, bornes cohérentes),
  le texte sur tracé (`path_offset`, `path_flip`, `path_spacing`), le retour
  à la ligne par `max_width`, l'alignement et les retours `\n`.
- **Goldens et planche-contact** : une **planche-contact** synthétique
  (`contact sheet`, sortie de notre moteur, générée par un test/outil avec la
  crate de dev `png`) affiche les 20 familles avec un jeu de caractères
  contrôlé, plusieurs tailles/graisses et les modes d'alignement ; les
  goldens PNG correspondants sont committés dans `core/tests/golden/` (ou
  répertoire équivalent) et comparés pixel à pixel (classe géométrie/texte du
  PLAN §7.1) ou par seuil strict — uniquement des contenus que nous
  détenons (texte synthétique, polices OFL). Aucune image ou police
  propriétaire n'entre dans le corpus.

## Conséquences

- Positives :
  - rendu texte **reproductible** sur Android, macOS, tests et CI, avec des
    polices OFL embarquées et des licences tracées ;
  - façonnage complet (BiDi, lignes, ligatures, alignement) et conversion en
    contour outillés par la même pile Rust pure, sans bibliothèque C ni
    `unsafe` ;
  - le modèle `TextData` et le cœur restent purs ; le texte profite du même
    pipeline d'assets, de transformation, de masque, d'opacité, de fusion et
    de styles que le raster et le vecteur (ADR-0029/0031) ;
  - `FontRegistry` fournit un catalogue déterministe et un repli qui évite
    les écrans vides ou les paniques sur famille/graisse inconnue ;
  - 20 familles couvrent les usages courants (sans/avec empattement,
    display, mono) dans le budget APK, avec tests ±1 px et planche-contact
    reproductible.
- Négatives / dette assumée :
  - **justification approximative** : `Justify` répartit l'espace entre les
    mots (et non un crénage optique) ; la dernière ligne n'est pas justifiée,
    la césure avec trait d'union et les règles typographiques linguistiques
    fines sont différées ;
  - **shaping par tuile / performance** : le façonnage complet d'un bloc peut
    être coûteux sur de longs textes ; il est mis en cache par révision et
    empreinte, mais une édition par frappe ou un drag de texte invalide le
    layout et rastérise les tuiles de l'empreinte du bloc (pas de layout
    incrémental en M7) ; un très grand texte multi-tuiles peut dépasser le
    budget d'une frame interactive et sera mesuré (cache de glyphes, tuiles
    visibles seulement) ;
  - **pas de RichText par plage** : un calque texte porte un seul style
    (`font_family`, `font_size`, `font_weight`, `color`, etc.) pour tout le
    contenu ; gras/italique/couleur sur une sous-plage, styles de paragraphes
    multiples et presets de texte (V2, `TYP-05`) ne sont pas gérés ;
  - pas de port `FontProvider` pour les polices système en M7 (le catalogue
    embarqué et `from_dir` couvrent le rendu ; un port pourra être ajouté sans
    changer `TextData`) ; pas de polices variables à axes avancés ni de
    substitution OpenType fine au-delà de `liga`/`clig` ; pas de texte
    vertical/script complexe dédié au-delà de ce que fournit `cosmic-text` ;
  - le layout sur tracé repose sur un aplatissement à tolérance fixe ; les
    courbes très serrées peuvent décaler l'orientation locale d'un glyphe ;
  - la rasterisation sous-pixel et l'anticrénelage peuvent différer de
    ±1 niveau d'alpha entre arrondis de plateforme, sans dépasser la
    tolérance ±1 px ; les goldens texte sont sensibles à la version de
    `cosmic-text`/`swash` (versions épinglées à mettre à jour avec les
    goldens).
- Impacts : `pixelity-core` (`text.rs`, aucune dépendance ajoutée),
  `pixelity-render-cpu` (`text.rs`, `assets/fonts/` avec 20 polices OFL +
  licences + manifeste, cache de layout/glyphes, dépendances `cosmic-text`,
  `swash`, `tiny-skia` déjà déclarées), `pixelity-app`/`pixelity-ffi` (exposition
  de `TextData`, `text_to_path` pour TYP-06), tests unitaires, planche-contact
  et goldens, licence (crates MIT/Apache-2.0, polices OFL-1.1), budget APK
  et performance (layout/shaping mis en cache, tuiles visibles).

## Réversibilité

Coût **moyen**. Le modèle `TextData` et le contrat
`pixelity-render-cpu::text` (`rasterize_text_tile`, `text_to_path`,
`text_bounds`, `FontRegistry`) isolent la pile : on peut changer de moteur ou
de bibliothèque (par exemple `rustybuzz`/`fontdue` ou un moteur système en
M10) en réimplémentant `text.rs` derrière les mêmes signatures, sans toucher
au cœur, à la session ni au format natif. De même :

- remplacer/élargir le catalogue OFL (nouvelles familles, polices variables,
  polices utilisateur via `FontProvider`) en mettant à jour le manifeste et
  les licences ;
- changer la stratégie de cache (layout incrémental, cache de glyphes
  persistant, atlas GPU en M9) sans modifier `TextData` ;
- ajouter le RichText par plages ou les presets de texte en évolution
  additive du modèle (`MINOR` du format natif).

Conditions de révision : écart > ±1 px sur le corpus de 20 polices ou
goldens instables, budget 60 fps d'édition de texte dépassé, besoin de
RichText par plage, de polices système/embarquées par l'utilisateur ou de
scripts complexes non couverts, mise à jour majeure de `cosmic-text`/`swash`.
Le retour en arrière consiste à remplacer l'implémentation de
`pixelity-render-cpu::text` derrière le même contrat, en conservant les polices
et licences OFL tant qu'elles restent embarquées.

## Références

- `docs/PLAN.md` §5 (M7), §6 (budgets), §7.1 (seuils géométrie/texte), §10
- `docs/ARCHITECTURE.md` §3 (domaine pur), §7.1–§7.3 (rendu texte/vectoriel),
  §11
- `docs/FEATURES.md` `TYP-01` à `TYP-06`, `VEC-06`
- `core/pixelity-core/src/text.rs`, `core/pixelity-core/src/layer.rs`,
  `core/pixelity-core/src/vector.rs`
- `core/pixelity-render-cpu/src/text.rs`,
  `core/pixelity-render-cpu/src/vector.rs`, `core/pixelity-render-cpu/Cargo.toml`
- `ui/lib/domain/models.dart` (`TextData`)
- ADR-0006 (décision de cadrage « Texte : `cosmic-text` + `swash` »),
  ADR-0002 (rendu CPU/GPU), ADR-0007 (tuiles), ADR-0029 (modèle vectoriel et
  assets), ADR-0031 (styles de calque)
- `docs/clean-room/PROTOCOL.md` §5 (licences OFL des polices embarquées),
  `docs/clean-room/JOURNAL-M7.md`
