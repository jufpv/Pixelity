# ADR-0029 — Modèle vectoriel pur et rastérisation CPU par assets

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur, moteur de rendu CPU
- **Jalon** : M7

## Contexte

`docs/PLAN.md` §5 (M7) demande les formes, la plume, la plume libre, l'édition
de nœuds, les opérations booléennes et le texte sur tracé ; le DoD impose un
rendu déterministe et une édition de nœuds à 60 fps. `docs/FEATURES.md` porte
`VEC-01` (formes prêtes à l'emploi, bibliothèque propre), `VEC-02` (plume),
`VEC-03` (plume libre, V2), `VEC-04` (édition de nœuds), `VEC-05` (opérations
booléennes) et `VEC-06` (texte sur tracé). `docs/ARCHITECTURE.md` §3.1 rappelle
que le domaine `pixelity-core` est pur et ne dépend d'aucune crate externe,
§3.1/§7.2 bis répartit la composition entre le compositeur pur
`pixelity_core::render` et l'adaptateur `pixelity-render-cpu` (`tiny-skia`,
`rayon`), et §7.3 annonce `lyon` pour la tessellation.

Les contrats M7 existent déjà dans `pixelity-core::vector` : `Vec2`, `PathNode`
(ancre, poignées relative `in_handle`/`out_handle`, drapeau `smooth`),
`Subpath` (nœuds + `closed`), `VectorPath` (sous-tracés), `ShapeKind` (10
formes) et `ShapeGeometry` (`rect`, `corner_radius`, `sides`, `inner_ratio`),
`FillRule`, `GradientStop`, `Fill` (`Solid`, `LinearGradient`,
`RadialGradient`), `LineCap` (`Butt`, `Round`, `Square`), `LineJoin` (`Miter`,
`Round`, `Bevel`), `PathStroke` (couleur, épaisseur, cap, join, tirets),
`BooleanOp` (`Union`, `Subtract`, `Intersect`, `Exclude`) et `VectorData`
(forme paramétrique optionnelle, tracé résolu, remplissage, contour, règle de
remplissage). Côté adaptateur, `pixelity-render-cpu::vector` expose
`rasterize_vector_tile` et `boolean_operation` ; `pixelity-render-cpu` dépend de
`tiny-skia = 0.12`, `lyon = 1.0`, `i_overlay = 9.3` et `rayon = 1.12`.

Contraintes :

- **pureté du domaine** : `pixelity-core` reste sans dépendance (test
  `le_domaine_ne_depend_de_rien`) ; il doit porter le modèle, les opérations
  géométriques pures (bornes, aplatissement, échantillonnage, édition de
  nœuds, tests d'appartenance) et la composition, mais jamais les crates de
  rastérisation ;
- **multi-représentations du calque** : un calque vectoriel n'a pas de
  `LayerContent::Raster` ; le compositeur doit pourtant appliquer à son rendu
  la transformation libre, le masque bitmap, l'opacité, le mode de fusion et
  la portée des groupes exactement comme pour un calque raster (ADR-0018,
  ADR-0021) ;
- **déterminisme** : le rendu CPU est la vérité des goldens et de l'export
  (`docs/ARCHITECTURE.md` §7.1) ; le parallélisme par tuile ne doit jamais
  changer les valeurs, et une même révision doit produire les mêmes pixels ;
- **performance** : édition de nœuds à 60 fps et composition 8 calques 12 MP
  ≤ 120 ms (`docs/PLAN.md` §6) ; rastériser un tracé à chaque lecture de tuile
  serait trop coûteux ;
- **budget binaire Android** : pas de moteur SVG complet ni de dépendance
  native ; `tiny-skia` (Rust pur) + `lyon` + `i_overlay` sont permissifs et
  validés par `cargo deny` ;
- **clean-room** : les formes, la structure de tracé et les formats sont
  définis par nos soins à partir de standards publics (Bézier, SVG/Canvas pour
  les concepts de remplissage/contour) ; aucune extraction d'asset ou de code
  propriétaire.

Options : rastériser dans `pixelity-core` (dépendances interdites), faire de
`pixelity-render-cpu` un renderer autonome qui compose aussi les calques
(vectoriel, texte, styles) hors du compositeur pur (dupliquerait masques,
opacité, fusion, transformations et goldens), ou conserver le compositeur pur
et lui fournir des **assets rastérisés par révision** préparés par
l'adaptateur.

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Rastériser directement dans `pixelity-core` | un seul chemin, pas d'asset | viole l'architecture hexagonale et le test de dépendance du domaine ; tire `tiny-skia`/`lyon` dans le cœur | inacceptable |
| B — Renderer autonome qui compose aussi vecteur/texte/styles | aucun changement du compositeur | seconde implémentation des masques, transformations, 27 modes de fusion, groupes et opacités ; risque de divergence avec les goldens M3–M5 | élevé |
| C — Compositeur pur + assets rastérisés fournis par l'adaptateur (`compose_tile_with_assets`) | une seule vérité pour masque/transformation/opacité/fusion ; domaine pur ; cache par révision ; parallélisme par tuile conservé | contrat supplémentaire entre `pixelity-core` et `pixelity-render-cpu` ; gestion mémoire et invalidation des assets ; coordonnées locales à définir précisément | moyen |
| D — Moteur SVG externe (ex. `resvg`) | import/export SVG immédiat | couvre mal l'édition de nœuds et les styles de calque, poids binaire et surface d'API ; V2 seulement (`DOC-13`) | élevé |

## Décision

**Option C** : `pixelity-core::vector` porte un modèle vectoriel pur et
`pixelity-core::render` compose les calques dotés d'assets via
`compose_tile_with_assets(doc, tile, assets)` ; `pixelity-render-cpu` prépare,
par révision, les grilles de tuiles rastérisées des calques `Vector` (et, par
les mêmes mécanismes, `Text` et stylés — ADR-0030/0031) à l'aide de `tiny-skia`
et `lyon`.

### Modèle pur `pixelity-core::vector`

- **Géométrie** : `Vec2` (coordonnées `f32` en pixels du document, origine
  haut-gauche), `PathNode` avec ancre `point` et poignées **relatives à
  l'ancre** (`in_handle` pour le segment entrant, `out_handle` pour le segment
  sortant, `None` = segment droit), `smooth` indiquant des poignées colinéaires.
  `Subpath` regroupe les nœuds dans l'ordre du tracé et un drapeau `closed` ;
  `VectorPath` agrège les sous-tracés. Les transformations affines
  (`transformed`) s'appliquent aux ancres et aux poignées ; les bornes sont
  entières et englobantes (`bounds`).
- **Opérations pures** : `VectorPath::from_shape` convertit les formes de la
  bibliothèque en tracés de Bézier ; `flatten(tolerance)` aplatit chaque
  sous-tracé en polyligne ; `sample_at(t)` retourne un point et une tangente
  à la fraction `t` du tracé total (utilisé par le texte sur tracé,
  ADR-0030) ; `move_node`, `insert_node`, `remove_node`, `toggle_smooth`
  éditent la structure ; `hit_test_fill(point, rule)` teste l'appartenance au
  remplissage avec `FillRule::NonZero` ou `EvenOdd`. Aucune de ces fonctions
  n'alloue de contexte graphique ni ne dépend d'une crate de rendu.
- **Bibliothèque de 10 formes** (`ShapeKind::ALL`) : `Rectangle`,
  `RoundedRectangle`, `Ellipse`, `Line`, `Triangle`, `Diamond`, `Pentagon`,
  `Star`, `Arrow`, `Heart`, paramétrées par `ShapeGeometry` (`rect`,
  `corner_radius`, `sides`, `inner_ratio`). Les libellés stables
  (`rectangle`, `roundedRectangle`, …) servent à l'interface et au format
  natif ; la géométrie de référence de chaque forme (ancres, poignées, sens
  d'enroulement, orientation de la flèche et du cœur) est **définie dans
  `from_shape`** et couverte par des tests/goldens produits par notre moteur.
- **Remplissage** : `Fill::Solid(Rgba8)`, `Fill::LinearGradient { start, end,
  stops }`, `Fill::RadialGradient { center, radius, stops }` ; `GradientStop`
  associe un offset `[0, 1]` à une `Rgba8` (alpha inclus), les arrêts sont
  bornés et triés par offset croissant avant rastérisation (dégradé constant
  au-delà du premier/dernier arrêt). Un remplissage `None` laisse le tracé non
  rempli.
- **Contour** : `PathStroke { color, width, cap, join, dash }` avec
  `LineCap::{Butt, Round, Square}`, `LineJoin::{Miter, Round, Bevel}` et motif
  de tirets en pixels (vide = continu, motif impair répété deux fois, valeurs
  négatives/nulles ignorées). Un contour `None` laisse le tracé non contouré.
- **Règle et opérations booléennes** : `FillRule::{NonZero, EvenOdd}` et
  `BooleanOp::{Union, Subtract, Intersect, Exclude}` (sémantique `Subtract` =
  base − autre) ; `as_str`/`parse` fournissent un aller-retour stable pour le
  format natif. L'implémentation des booléennes est détaillée en ADR-0032.
- **`VectorData`** : `shape: Option<ShapeGeometry>` (forme paramétrique
  éditable d'origine, effacée dès que le tracé n'en dérive plus),
  `path: VectorPath` (tracé résolu toujours présent), `fill: Option<Fill>`,
  `stroke: Option<PathStroke>`, `fill_rule: FillRule`. La vue aplatie
  `Layer.vector` et le nœud de rendu `LayerNode.vector` portent la même
  valeur, sérialisée par le format natif.

### Rastérisation dans l'adaptateur `pixelity-render-cpu`

- **Tessellation et remplissage** : `lyon` fournit l'aplatissement et la
  tessellation des tracés (remplissage, contours élargis avec cap/join/dash) ;
  `tiny-skia` peint les polygones anti-aliasés dans un `Pixmap` 256², applique
  la règle `NonZero`/`EvenOdd` et évalue les dégradés linéaires/radiaux en
  coordonnées locales. `rasterize_vector_tile(data, tile, doc_width,
  doc_height)` retourne `Some(Tile)` si la tuile contient des pixels non
  transparents, `None` sinon (tuile vide mémorisée par le cache). Les bords
  hors document sont transparents ; aucune couleur n'est inventée hors du
  `Rect` du document.
- **Coordonnées locales** : les tracés, formes, arrêts de dégradé et contours
  sont exprimés dans le **repère local du calque** (pixels du document avant
  application de `LayerNode.transform`). L'adaptateur rastérise une grille de
  tuiles 256² alignée sur la grille du document dans ce repère local ; le
  compositeur pur applique ensuite la transformation du calque (chemin exact
  pour identité/translation entière, échantillonnage bilinéaire dans l'espace
  linéaire prémultiplié sinon, ADR-0021), le masque, l'opacité et le mode de
  fusion. Un calque vectoriel n'écrit donc jamais ses pixels transformés dans
  le contenu source : transformer, masquer ou changer l'opacité ne demande
  aucune nouvelle rastérisation.
- **Préparation d'assets par révision** : `DocModel.revision` identifie
  l'état de rendu (ADR-0018). Pour chaque calque `Vector` (et `Text`/stylé),
  l'adaptateur maintient un cache d'assets indexé par `(revision, node_id)`
  (ou par empreinte du contenu du calque et de ses dépendances, la révision
  invalidant globalement le cache comme pour les tuiles composées). La
  préparation est parallélisée (`rayon`) et déterministe : les tuiles sont
  rastérisées indépendamment puis rangées dans l'ordre des identifiants.
  Les tuiles vides ne sont pas allouées (identifiant mémorisé), comme pour le
  cache `TileCache` existant. Un changement de révision dû à une commande
  sans rapport (ex. calque raster supérieur) peut réutiliser l'asset si
  l'empreinte du calque et de ses dépendances est inchangée ; la révision
  reste le déclencheur de revalidation.
- **Composition via `compose_tile_with_assets`** : le compositeur pur reçoit
  `doc` et un index d'assets en lecture seule (grilles rastérisées par
  identifiant de calque, plus les dépendances éventuelles comme le tracé d'un
  texte sur tracé). Pour un nœud `Vector`, `Text` ou doté d'un style, il lit
  la grille fournie en lieu et place de `LayerContent::Raster`, puis déroule
  exactement le même chemin que pour un calque raster : boucle des nœuds,
  groupes isolés ou traversants, transformation, masque, opacité, mode de
  fusion, réglages M5, conversion linéaire/sRGB. `compose_tile(doc, tile)`
  reste disponible pour les documents sans calque vectoriel/texte/stylé et
  équivaut à un index d'assets vide ; `compose_document` et `CpuRenderer`
  utilisent la même variante avec assets. Le crate `pixelity-core` ne connaît
  ni `tiny-skia`, ni `lyon`, ni `i_overlay`, ni la notion de police.
- **Assets et styles** : les styles de calque (contour, ombres, remplissage,
  ADR-0031) sont appliqués par l'adaptateur sur la silhouette du calque pour
  produire l'asset final ; le compositeur ne voit qu'une grille RGBA8 droite
  à transformer/masquer/mélanger. Un style modifié ne change donc que
  l'asset, pas le chemin de composition.
- **Opérations booléennes** : `boolean_operation(base, other, op)` dans
  `pixelity-render-cpu::vector` aplatit les deux tracés, applique `i_overlay`
  puis reconstruit un `VectorPath` (ADR-0032). Le cœur ne dépend pas
  d'`i_overlay` ; la session et le pont FFI appellent l'adaptateur via le
  contrat existant.

## Conséquences

- Positives :
  - `pixelity-core` reste 100 % pur (aucune dépendance, test d'architecture
    inchangé) tout en portant le modèle vectoriel, l'édition de nœuds et la
    géométrie testable sans rendu ;
  - une seule implémentation de la composition (transformations bilinéaires,
    masques, opacités, 27 modes de fusion, groupes, réglages et profil) pour
    le raster, le vecteur, le texte et les styles : pas de divergence de
    goldens ;
  - les assets sont préparés une fois par révision et par calque, pas à
    chaque tuile ni à chaque frame de viewport ; le cache par révision et les
    tuiles vides suivent les mêmes règles que les tuiles composées ;
  - le rendu est déterministe et parallélisable par tuile, et les calques
    vectoriels restent éditables/non destructifs (transformation, masque,
    opacité et fusion sans re-rastérisation) ;
  - aucune dépendance native, licence permissive (`tiny-skia` MIT, `lyon`
    MIT/Apache-2.0, `i_overlay` MIT, `rayon` MIT/Apache-2.0), compatible
    Android et `cargo deny`.
- Négatives / dette assumée :
  - **pas de GPU en M7** : le rendu vectoriel/texte interactif reste sur le
    chemin CPU ; le chemin GPU de M9 devra réutiliser les mêmes assets ou
    reproduire la tessellation (`docs/ARCHITECTURE.md` §7.1) ;
  - **bords de tuiles** : un contour, un dégradé ou un tracé qui déborde
    d'une tuile est calculé par tuile avec un recouvrement suffisant pour ne
    pas créer de couture ; une primitive dont l'extension dépasse le halo
    prévu (contour très épais, flou d'ombre, ADR-0031) est rastérisée sur une
    boîte englobante élargie ou sur la zone d'empreinte complète, au prix
    d'un surcoût CPU borné ; les opérations qui dépendent du voisinage
    (styles) sont documentées séparément ;
  - **aplatissement** : les booléennes et certaines opérations de contour
    travaillent sur des polylignes issues d'un aplatissement à tolérance fixe
    (ADR-0032) ; la précision des courbes est donc bornée par cette
    tolérance et les courbes ne sont pas reconstruites exactement ;
  - **résolution locale fixe** : l'asset est rastérisé à l'échelle 1:1 du
    repère local ; un agrandissement fort d'un calque ou un zoom viewport
    élevé échantillonne l'asset (flou d'agrandissement), la re-rastérisation
    à l'échelle du zoom étant différée ;
  - **mémoire** : le cache d'assets s'ajoute au cache de tuiles composées ;
    il est borné par révision/empreinte et par le budget global, mais un
    document de nombreux calques vectoriels étendus peut augmenter
    sensiblement l'empreinte ; une borne dédiée pourra être ajoutée ;
  - **pas d'import/export SVG/PDF ni de masque vectoriel** (V2, `DOC-13`,
    `LYR-05`) ; les tirets ne sont pas animés ni modifiés par un profil de
    pression ; `EvenOdd` et les booléennes ne garantissent pas la
    reconstruction d'une forme paramétrique d'origine.
- Impacts : `pixelity-core` (`vector.rs`, et signature de composition dans
  `render.rs`), `pixelity-render-cpu` (`vector.rs`, `renderer.rs`, cache
  d'assets, dépendances déjà déclarées), `pixelity-app`/`pixelity-ffi` (contrat
  `VectorData` et futures commandes d'édition/booléennes, ADR-0032), tests
  unitaires du modèle pur (formes, bornes, aplatissement, `sample_at`,
  édition de nœuds, `hit_test_fill`), tests de rastérisation (forms, remplissage,
  dégradés, caps/joins/dash, règle de remplissage, tuiles multi-tuiles,
  transparence des bords), goldens produits par notre moteur, budget 60 fps
  et composition (ADR-0032), licence (`tiny-skia`, `lyon`, `i_overlay`).

## Réversibilité

Coût **faible à moyen**. Le modèle vectoriel est isolé dans
`pixelity-core::vector` et la rastérisation dans `pixelity-render-cpu::vector`,
derrière le contrat `rasterize_vector_tile` et la fonction de composition à
assets. On peut :

- remplacer `tiny-skia`/`lyon` par un autre rastériseur CPU (ou un moteur GPU
  en M9) en réimplémentant `vector.rs` et la préparation d'assets, sans
  changer `VectorData`, la session ni le format natif ;
- changer la stratégie de cache (par empreinte de contenu, budget dédié,
  re-rastérisation au zoom) derrière `compose_tile_with_assets` ;
- ajouter des formes, des types de remplissage (motifs, dégradés coniques)
  ou des attributs de contour (`miter_limit`, profils) de façon additive
  dans `VectorData` avec évolution `MINOR` du format natif ;
- revenir à un rendu direct sans assets si le coût mémoire l'impose, en
  conservant le contrat de composition (l'adaptateur fournirait une grille
  calculée à la demande).

Conditions de révision : budget 60 fps ou composition 8 calques 12 MP
dépassé, divergence entre goldens raster/vecteur, besoin de rendu vectoriel
GPU ou de re-rastérisation au zoom, import/export SVG/PDF (V2) ou évolution
majeure des styles de calque. Le retour en arrière consiste à remplacer
l'implémentation de `pixelity-render-cpu::vector` et éventuellement la signature
interne de composition, sans migration de données.

## Références

- `docs/PLAN.md` §5 (M7), §6 (budgets), §7.1 (seuils géométrie), §10
- `docs/ARCHITECTURE.md` §3 (domaine pur), §7.1–§7.3 (rendu CPU/GPU, texte,
  vecteurs), §11
- `docs/FEATURES.md` `VEC-01` à `VEC-06`, `LYR-08`
- `core/pixelity-core/src/vector.rs`, `core/pixelity-core/src/layer.rs`,
  `core/pixelity-core/src/tree.rs`, `core/pixelity-core/src/render.rs`
- `core/pixelity-render-cpu/src/vector.rs`,
  `core/pixelity-render-cpu/src/renderer.rs`,
  `core/pixelity-render-cpu/Cargo.toml`
- `ui/lib/domain/models.dart` (`VectorPointData`, `PathNodeData`,
  `SubpathData`, `VectorPathData`, `ShapeGeometryData`, `FillData`,
  `PathStrokeData`, `VectorData`)
- ADR-0002 (rendu CPU/GPU), ADR-0007 (tuiles et cache), ADR-0018 (modèle de
  rendu dérivé), ADR-0021 (transformations), ADR-0030 (texte), ADR-0031
  (styles de calque), ADR-0032 (édition de nœuds et booléennes)
- `docs/clean-room/JOURNAL-M7.md`
