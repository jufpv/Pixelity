# Journal de preuves clean-room — M7 « Vecteur et texte »

- **Date** : 2026-12-14
- **Jalon** : M7
- **Périmètre** : modèle vectoriel pur (tracés de Bézier, 10 formes,
  remplissages/dégradés, contours, opérations booléennes), rastérisation CPU
  par assets et composition, texte (`cosmic-text`/`swash`, 20 polices OFL
  embarquées, texte sur tracé, texte → contour), styles de calque non
  destructifs (contour, ombres portées, remplissage), édition de nœuds côté
  Flutter et performances associées.
- **Protocole applicable** : [`PROTOCOL.md`](PROTOCOL.md) (clean-room
  documentaire, sources publiques uniquement, aucune extraction de binaire ni
  d'asset).

## 1. Méthode et limites

Ce jalon poursuit la clean-room documentaire du projet : l'analyse s'appuie
uniquement sur la documentation publique du guide utilisateur (version 5.0,
pages désignées par leur slug `G:<slug>`, consultées et datées du
2026-12-14), sur l'inventaire fonctionnel interne (`docs/FEATURES.md`), sur
les standards publics de typographie et de géométrie vectorielle (courbes de
Bézier, formats de police OpenType/TrueType, Unicode BiDi et règles de
retour à la ligne, SIL Open Font License 1.1, conventions SVG/Canvas pour les
concepts de remplissage, contour et dégradé) et sur la documentation
publique des bibliothèques open source utilisées (`cosmic-text`, `swash`,
`tiny-skia`, `lyon`, `i_overlay`).

Aucune capture de l'application de référence n'a été ouverte ou ajoutée pour
M7, aucune observation directe `O` n'a été produite au-delà des besoins
fonctionnels déjà consignés dans `docs/FEATURES.md` (`VEC-01` à `VEC-06`,
`TYP-01` à `TYP-06`, `LYR-08`), et aucun fichier de `reference/` n'a été lu ou
requis. Aucune police, icône, illustration, forme ou ressource de
l'application de référence n'a été extraite ou réutilisée. Aucun format
propriétaire n'a été inspecté. Les bibliothèques utilisées sont open source
et permissives (`cosmic-text 0.19`, `swash 0.2`, `tiny-skia 0.12`,
`lyon 1.0`, `i_overlay 9.3`, `rayon 1.12`) validées par `cargo deny` ; aucune
dépendance native lourde de type HarfBuzz/Pango/FreeType n'est embarquée. Les
20 polices embarquées sont des polices libres sous **OFL-1.1**, redistribuées
avec leurs textes de licence.

Les pages et standards publics ont été consultés pour comprendre les
intentions, les paramètres et les contraintes de rendu ; le modèle de tracé,
les formes de la bibliothèque, les styles de calque, le catalogue de polices
OFL, les algorithmes booléens et le texte sur tracé sont **définis par nous**
pour notre architecture et testés sur nos propres contenus synthétiques ou
libres.

## 2. Sources publiques consultées (reformulées)

| Réf | Slug / origine | Consulté le | Observation générale retenue | Fiches / ADR liés |
|---|---|---|---|---|
| SRC-M7-01 | G:shapes-collections | 2026-12-14 | Bibliothèque de formes prêtes à l'emploi (rectangles, ellipse, polygones, étoiles, flèches, cœur…), insérées et modifiables comme calques vectoriels. | VEC-01, ADR-0029 |
| SRC-M7-02 | G:pen | 2026-12-14 | Plume à points angulaires et lisses, ajout de nœuds, fermeture d'un tracé, édition ultérieure des points. | VEC-02, VEC-04, ADR-0029, ADR-0032 |
| SRC-M7-03 | G:freeform-pen | 2026-12-14 | Plume libre par geste continu produisant un tracé éditable ; cible V2. | VEC-03, ADR-0032 |
| SRC-M7-04 | G:edit-paths | 2026-12-14 | Édition de tracés : sélection et déplacement de nœuds et de poignées, ajout/suppression de points, lissage/angularisation. | VEC-04, ADR-0029, ADR-0032 |
| SRC-M7-05 | G:combine-shapes | 2026-12-14 | Combinaison de formes par opérations booléennes (union, soustraction, intersection, exclusion) produisant une nouvelle forme. | VEC-05, ADR-0032 |
| SRC-M7-06 | G:text-on-path | 2026-12-14 | Texte placé le long d'un tracé, avec départ sur le tracé, sens de lecture et espacement entre glyphes. | VEC-06, ADR-0030 |
| SRC-M7-07 | G:text-basic | 2026-12-14 | Ajout et édition de texte dans un document, texte comme calque modifiable. | TYP-01, ADR-0030 |
| SRC-M7-08 | G:text-characters, G:fonts | 2026-12-14 | Formatage typographique : famille, corps, graisse, crénage/interlettrage, interligne, ligatures, sélection de glyphes. | TYP-02, ADR-0030 |
| SRC-M7-09 | G:text-align | 2026-12-14 | Alignement horizontal du texte (gauche, centré, droite, justifié) et espacement de lignes/lettres. | TYP-03, ADR-0030 |
| SRC-M7-10 | G:text-color | 2026-12-14 | Couleur du texte du calque. | TYP-04, ADR-0030 |
| SRC-M7-11 | G:text-presets | 2026-12-14 | Presets de style de texte ; cible V2, hors rendu M7. | TYP-05, ADR-0030 |
| SRC-M7-12 | G:text-outline, G:text-to-shape | 2026-12-14 | Conversion du texte en contour vectoriel ou en pixels selon l'intention choisie. | TYP-06, ADR-0030 |
| SRC-M7-13 | G:styles | 2026-12-14 | Styles de calque non destructifs : contour (extérieur/centré/intérieur), ombres portées multiples, remplissage couleur ou dégradé. | LYR-08, ADR-0031 |
| SRC-M7-14 | `docs/FEATURES.md` `VEC-01` à `VEC-06`, `TYP-01` à `TYP-06`, `LYR-08` (source O, besoin fonctionnel) | 2026-12-14 | Inventaire des capacités visées et des cibles MVP/V1/V2 ; aucune capture propriétaire ouverte ni réutilisée pour M7. | VEC-01 à VEC-06, TYP-01 à TYP-06, LYR-08 |
| SRC-M7-15 | Standards publics des courbes de Bézier, OpenType/TrueType, Unicode BiDi et retours à la ligne, SIL OFL-1.1 | 2026-12-14 | Concepts de tracé, de contours de glyphes, de façonnage/lignes/direction et de licence des polices. | ADR-0029, ADR-0030 |
| SRC-M7-16 | Documentation publique des crates `cosmic-text 0.19`, `swash 0.2`, `tiny-skia 0.12`, `lyon 1.0`, `i_overlay 9.3` (licences MIT/Apache-2.0) | 2026-12-14 | Rôles façonnage/rasterisation glyphes, tessellation/remplissage CPU, opérations booléennes sur polygones. | ADR-0029, ADR-0030, ADR-0031, ADR-0032 |
| SRC-M7-17 | `core/pixelity-core/src/{vector.rs,styles.rs,text.rs,layer.rs,tree.rs}`, `core/pixelity-render-cpu/src/{vector.rs,text.rs}`, `core/pixelity-render-cpu/Cargo.toml` (contrats internes M7) | 2026-12-14 | Types `Vec2`, `PathNode`, `Subpath`, `VectorPath`, `ShapeKind`, `ShapeGeometry`, `Fill`, `PathStroke`, `BooleanOp`, `VectorData`, `LayerStyle`, `StyleStroke`, `DropShadow`, `TextData`, `FontRegistry`, signatures `rasterize_vector_tile`, `boolean_operation`, `rasterize_text_tile`, `text_to_path`, `text_bounds`. | ADR-0029, ADR-0030, ADR-0031, ADR-0032 |
| SRC-M7-18 | `ui/lib/domain/models.dart`, `ui/lib/domain/session.dart`, `ui/lib/data/mock_session.dart` (contrat Dart M7) | 2026-12-14 | Modèles Dart reflétant le cœur (`VectorData`, `TextData`, `LayerStyleData`, etc.) et méthodes `updateVectorLayer`, `booleanVectorLayers`, `updateTextLayer`. | ADR-0029, ADR-0030, ADR-0031, ADR-0032 |

Les URL du guide suivent la base et les identifiants de l'annexe de
`docs/FEATURES.md` ; aucune citation de texte de documentation n'est reproduite
au-delà d'une reformulation courte ; aucune capture d'écran, police
propriétaire, image de test propriétaire ou autre asset n'est committé. Les
polices du catalogue sont des polices OFL téléchargées depuis leurs sources
publiques, accompagnées de leurs licences.

## 3. Ce qui est défini par nous

Les éléments suivants ne sont pas attribués à la documentation publique :
ils sont conçus pour notre architecture, nos contraintes de licence et de
performance Android, et sont testables sur nos propres mires et documents.

### Modèle vectoriel et rastérisation (ADR-0029)

- Modèle pur `pixelity-core::vector` sans aucune dépendance : `Vec2`, `PathNode`
  (ancre et poignées **relatives** `in_handle`/`out_handle`, drapeau
  `smooth`), `Subpath` ouvert/fermé, `VectorPath` multi-sous-tracés,
  `VectorData { shape, path, fill, stroke, fill_rule }`. Bornes entières
  englobantes, transformation affine des ancres/poignées, aplatissement à
  tolérance, échantillonnage `sample_at(t)` (point + tangente), édition
  (`move_node`, `insert_node`, `remove_node`, `toggle_smooth`) et
  `hit_test_fill` (`NonZero`/`EvenOdd`).
- Bibliothèque propre de **10 formes** (`ShapeKind::ALL`) : `Rectangle`,
  `RoundedRectangle`, `Ellipse`, `Line`, `Triangle`, `Diamond`, `Pentagon`,
  `Star`, `Arrow`, `Heart`, paramétrées par `ShapeGeometry { rect,
  corner_radius, sides, inner_ratio }` ; libellés stables
  (`rectangle`, `roundedRectangle`, …) définis par nos soins, géométrie de
  référence de chaque forme écrite dans `VectorPath::from_shape` et testée par
  nos goldens.
- Remplissages `Fill::{Solid, LinearGradient, RadialGradient}` avec arrêts
  `GradientStop { offset, color }` bornés/triés et alpha inclus ; contours
  `PathStroke { color, width, cap: Butt/Round/Square, join:
  Miter/Round/Bevel, dash }` ; règles `NonZero`/`EvenOdd` ; opérations
  `BooleanOp::{Union, Subtract, Intersect, Exclude}` (soustraction = base −
  autre).
- Rastérisation déléguée à l'adaptateur `pixelity-render-cpu` via `tiny-skia`
  (peinture anti-aliasée, dégradés, Pixmap 256²) et `lyon` (tessellation,
  élargissement des contours) ; préparation d'**assets par révision**
  (cache indexé par révision/empreinte, tuiles vides mémorisées,
  parallélisme déterministe par `rayon`) et composition pure via
  `compose_tile_with_assets` : le cœur reste sans dépendance et conserve
  toutes les règles de transformation, masque, opacité, fusion, groupes,
  réglages et profil ; l'adaptateur fournit les grilles rastérisées des
  calques `Vector`, `Text` et stylés.
- Coordonnées **locales** au calque pour les tracés, dégradés et contours :
  la transformation, le masque, l'opacité et le mode de fusion du calque sont
  appliqués par le compositeur, jamais gravés dans l'asset. Limites assumées
  documentées : pas de GPU en M7, bords de tuiles gérés par marge/halo et
  boîte d'empreinte élargie, précision bornée par l'aplatissement, résolution
  locale 1:1 sans re-rastérisation au zoom.

### Texte, polices OFL et contours (ADR-0030)

- Pile `cosmic-text 0.19` (façonnage, BiDi, lignes, alignement, ligatures) +
  `swash 0.2` (métriques, contours, rasterisation des glyphes) + `tiny-skia
  0.12` (peinture), confinée à `pixelity-render-cpu::text` ; le domaine ne
  porte que `TextAlign` et `TextData { content, font_family, font_size,
  font_weight, color, align, tracking, line_height, ligatures, position,
  max_width, path_layer_id, path_offset, path_flip, path_spacing }`.
- Catalogue de **20 polices OFL** embarquées dans
  `core/pixelity-render-cpu/assets/fonts/` avec pour chacune son texte de
  licence OFL-1.1 et un manifeste (famille, fichiers, graisses, version,
  licence, empreintes) ; polices redistribuées non modifiées, noms réservés
  respectés ; aucune police système requise pour le rendu déterministe ;
  `FontRegistry::bundled()` (`OnceLock`), `from_dir(dir)` pour les tests et
  polices utilisateur, `family_names()`, `bundled_font_count()` ; repli
  déterministe sur la famille par défaut (`Inter`) et la graisse la plus
  proche en cas de famille/graisse inconnue.
- Rasterisation `rasterize_text_tile` par **tuile 256²** en coordonnées
  locales, graphes de glyphes limités à la tuile avec débordement borné,
  cache de layout façonné et de glyphes par révision/empreinte, tuiles vides
  retournées `None` ; `text_bounds` pour la boîte englobante locale ;
  `text_to_path` pour TYP-06 (mêmes layout/positionnement que le rendu,
  contours `swash` convertis en `VectorPath` éditable) ; texte sur tracé par
  aplatissement + `sample_at` avec `path_offset`/`path_flip`/`path_spacing`
  et repli droit si tracé absent/introuvable.
- Validation **±1 px sur les 20 polices** OFL (bornes, ancrages, avances,
  repli famille/graisse, alignements, retours `\n`, `max_width`, ligatures,
  texte sur tracé, `text_to_path`) et **planche-contact** synthétique + goldens
  PNG produits par notre moteur (`png` en dépendance de test), sans aucun
  asset propriétaire.
- Limites assumées : justification approximative (espaces inter-mots, pas de
  césure), shaping par tuile/perf (pas de layout incrémental en M7), pas de
  RichText par plage (un style par calque), catalogue limité aux 20 familles
  OFL embarquées (port système différé), pas de polices variables avancées ni
  de scripts complexes au-delà de `cosmic-text`.

### Styles de calque non destructifs (ADR-0031)

- `LayerStyle { stroke: Option<StyleStroke>, shadows: Vec<DropShadow>,
  fill: Option<Fill> }` avec `StyleStroke { color, width, position:
  Outside/Center/Inside }` et `DropShadow { color, offset_x, offset_y, blur,
  spread }` (alpha inclus) ; `Fill` réutilise le remplissage vectoriel
  (uni, linéaire, radial).
- Application dans le rendu CPU sur la **silhouette du calque** (alpha du
  contenu raster/vectoriel/texte rastérisé), dans le repère local, **avant**
  transformation, opacité, masque, mode de fusion et groupes appliqués par le
  compositeur pur ; ordre : ombres derrière (empilées dans l'ordre) → contour
  extérieur/centré/intérieur → remplissage sur la silhouette → quantification
  RGBA8 droite. Même chemin pour les trois natures de calque ; style de
  groupe et biseau/brillance non couverts en M7.
- Cache d'assets invalidé par révision/empreinte ; seules les tuiles de
  l'empreinte du calque et les tuiles composites touchées sont recalculées.
- Formules définies par nous : dilatation/érosion par carte de distance
  (spread, contour), **flou gaussien séparable** sur l'alpha avec
  `σ = blur / 2`, noyau tronqué à `⌈3σ⌉`, normalisé, deux passes
  horizontale/verticale en `f32`, contribution d'ombre
  `alpha_ombre = a_s × B(p)`, `couleur_ombre_prémult = rgb_s × B(p)`
  (`B = (A_d * g_σ)` borné `[0,1]`, `C_s` prémultipliée) ; approximation par
  passes de boîte possible si la performance l'exige, goldens sur le noyau
  gaussien ; boîte d'empreinte élargie (contour, offsets, spread, `3σ`) pour
  éviter les coutures entre tuiles ; paramètres bornés/écrêtés sans panique.

### Édition de nœuds, performance et booléennes (ADR-0032)

- Édition de nœuds **côté Flutter** : overlay local léger (ancres, poignées,
  lignes de rappel, segment en cours) peint sans composer l'image du
  document ; drag des ancres/poignées en coordonnées locale via la vue
  existante, gestion angulaire/lisse (`smooth`, contrainte de colinéarité),
  insertion/suppression/lissage de nœuds ; commande `updateVectorLayer(id,
  data)` coalescée à un lot par frame/geste, une entrée d'historique par
  geste (mécanisme de geste ADR-0017), resynchronisation de l'overlay sur l'état
  Rust à la fin du geste ou en cas de refus ; `MockSession` aligné.
- Cibles **60 fps** : cache d'assets par révision (ADR-0029), invalidation
  par empreinte du calque, rastérisation/recomposition limitées aux tuiles
  de l'union ancienne/nouvelle empreinte (dirty-rect), parallélisme `rayon`
  déterministe, mesures et compteurs de rendu ; stratégie de borne de travail
  par frame pour les tracés très étendus.
- Opérations booléennes dans l'adaptateur `pixelity-render-cpu::vector` via
  `i_overlay 9.3` sur **polylignes aplaties** (`VectorPath::flatten` à
  tolérance fixe raisonnable ≈ 0,1–0,25 px) pour `Union`, `Subtract`
  (base − autre), `Intersect`, `Exclude` ; reconstruction en `VectorPath` de
  sous-tracés fermés à nœuds angulaires (polylignes), nettoyage des segments
  dégénérés, résultat vide sans panique ; `shape` paramétrique effacée après
  opération, calque `other` et état précédent restaurés par l'undo (snapshot
  COW) ; exposition Dart `booleanVectorLayers(baseId, otherId, operation)`
  avec libellés stables. Compromis précision/robustesse assumé : courbes
  perdues au profit de polygones robustes gérés par `i_overlay` ;
  réversibilité par undo et remplacement possible de l'implémentation
  derrière `boolean_operation`.

### Tests, benchmarks et limites

- Tests domaine `pixelity-core::vector` : conversion des 10 formes, bornes,
  transformation, aplatissement, `sample_at`, édition (déplacer/insérer/
  retirer/lisser), `hit_test_fill` `NonZero`/`EvenOdd`, `parse`/`as_str`
  stables.
- Tests adaptateur : rastérisation vectorielle (formes, remplissages,
  dégradés linéaires/radiaux, caps/joins/dash, règles de remplissage,
  multi-tuiles, bords transparents, tuiles vides `None`), assets par révision
  et invalidation, `compose_tile_with_assets` vs composition raster
  (transformations, masques, opacité, fusion, groupes), styles (contour
  extérieur/centré/intérieur, ombres multiples ordre/alpha/offset/spread/blur,
  remplissage dégradé, boîte d'empreinte et coutures), texte (20 polices
  ±1 px, façonnage, alignements, `max_width`, ligatures, repli, texte sur
  tracé, `text_to_path`, `text_bounds`, tuiles 256²), booléennes (4
  opérations, trous, auto-intersections, entrées vides/dégénérées),
  performance drag de nœuds (60 fps) et composition.
- Goldens et planche-contact : sorties de **notre** moteur uniquement, sur
  textes synthétiques, formes de notre bibliothèque et polices OFL ; aucun
  golden ni benchmark n'utilise de capture, police ou image propriétaire.
- Limites assumées : pas de GPU en M7 ; bords de tuiles traités par halo/boîte
  d'empreinte élargie ; aplatissement/curves exactes non conservés par les
  booléennes ; style de groupe et effets biseau/brillance/ombre interne hors
  M7 ; justification approximative, pas de RichText par plage, shaping par
  tuile sans layout incrémental ; résolution locale 1:1 ; réconciliation
  overlay/Rust à tester ; aucune création de police propriétaire, aucun
  asset extrait.

## 4. Ce qui n'a pas été fait (garanties clean-room)

- [x] Aucune décompilation, désassemblage, inspection de binaire ou dump
      mémoire.
- [x] Aucune extraction d'icône, illustration, police, son, template, preset,
      LUT ou autre ressource de l'application de référence ; les 20 polices
      sont des polices OFL publiques avec leurs licences.
- [x] Aucune rétro-ingénierie du format `.pxd` ou d'un format non documenté ;
      aucun format propriétaire n'est lu, écrit ou imité.
- [x] Aucune copie de code ou de nom d'API interne de l'application de
      référence.
- [x] Aucune reproduction de texte de documentation au-delà d'une
      reformulation courte.
- [x] Aucune capture d'écran de l'application de référence ni aucun asset
      extrait n'est ajouté au dépôt ; aucun fichier de `reference/` n'est
      requis par le code, les tests ou la documentation M7.
- [x] Aucun vocabulaire de marque dans les libellés ou le code ; formes,
      opérations, styles et erreurs utilisent des noms génériques.
- [x] Dépendances tierces permissives uniquement (`cosmic-text`, `swash`,
      `tiny-skia`, `lyon`, `i_overlay`, `rayon`, `png` en test), licences
      OFL-1.1 pour les polices, validées par `cargo deny`/revue d'assets.
- [x] Livrables documentaires M7 limités aux nouveaux fichiers
      `docs/adr/0029` à `0032`, à ce journal, et à la mise à jour de l'index
      `docs/adr/README.md` ; `docs/PLAN.md`, `docs/ARCHITECTURE.md`,
      `docs/PARITY.md`, `README`s, fiches de specs M7 et le code ne sont pas
      modifiés par ce lot.
- [x] Aucun marqueur de tâche en attente ni écart implicite : les différences
      assumées sont explicitées dans chaque fiche et dans les ADR-0029 à
      ADR-0032.

## 5. Livrables documentaires M7

| Livrable | Chemin | Statut |
|---|---|---|
| ADR | [`0029`](../adr/0029-modele-vectoriel-rasterisation-cpu.md), [`0030`](../adr/0030-texte-cosmic-swash-polices-ofl.md), [`0031`](../adr/0031-styles-calque-non-destructifs.md), [`0032`](../adr/0032-edition-noeuds-performance-booleennes.md) | accepté |
| Journal | ce document | rédigé le 2026-12-14 |
| Spécifications M7 | `docs/analysis/specs/M7/` (`VEC-01` à `VEC-06`, `TYP-01` à `TYP-06`, `LYR-08`, lot séparé) | lot distinct |

> Note de traçabilité : l'index `docs/adr/README.md` liste depuis le cadrage
> une entrée `0006 — Texte : cosmic-text + swash` sans fiche autonome rédigée
> à ce lot ; l'ADR-0030 formalise opérationnellement cette décision pour M7
> sans modifier l'entrée 0006.

## 6. Vérification documentaire

| Date | Contrôle | Résultat |
|---|---|---|
| 2026-12-14 | Sources datées et slugs `G:` cohérents avec `docs/FEATURES.md` | conforme |
| 2026-12-14 | Contrats internes M7 relus (`vector.rs`, `styles.rs`, `text.rs`, `layer.rs`, `tree.rs`, `render-cpu/src/{vector,text}.rs`, `Cargo.toml`, `models.dart`, `session.dart`, `mock_session.dart`) | conforme |
| 2026-12-14 | Décisions cohérentes avec le plan M7, l'architecture §3/§7/§9 et le protocole clean-room (modèle pur, assets, texte OFL, styles, booléennes) | conforme |
| 2026-12-14 | Liens relatifs entre ADR, journal et protocole vérifiés | conforme |
| 2026-12-14 | Absence de vocabulaire de marque, aucune capture/asset propriétaire M7, polices OFL avec licences, aucun marqueur de tâche en attente | conforme |
| 2026-12-14 | Lot initial ADR/journal : aucun fichier de code modifié ; `docs/PLAN.md`, `docs/ARCHITECTURE.md`, `docs/PARITY.md` et READMEs intacts à ce lot ; seul `docs/adr/README.md` existant mis à jour | conforme |
