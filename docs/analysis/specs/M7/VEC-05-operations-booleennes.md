# VEC-05 — Opérations booléennes

- Statut : implémenté (jalon M7 en cours d'implémentation)
- Domaine : vecteur
- Cible : V2
- Jalon : M7

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:combine-shapes — https://support.apple.com/guide/pixelmator-pro/pixfd33bcf51/mac | 2026-12-14 | Guide v5.0 : combinaison de formes vectorielles par union, soustraction, intersection et exclusion ; le résultat remplace la forme de base et l'autre forme est retirée de la pile (reformulé). |
| SRC-02 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Aucun outil dédié dans le catalogue M4/M7 : les actions booléennes sont des actions de panneau/barre contextuelle (définies dans UI-VEC-outils-m7) ; libellés français attendus : Union, Soustraction, Intersection, Exclusion (alignés sur `BooleanOp::as_str`). |
| SRC-03 | `core/pixelity-core/src/vector.rs` | 2026-12-14 | Contrat `BooleanOp { Union, Subtract, Intersect, Exclude }` avec `as_str`/`parse` (« union », « subtract », « intersect », « exclude »), `VectorPath::flatten(tolerance)`, `VectorData { shape, path, fill, stroke, fill_rule }`, `FillRule { NonZero, EvenOdd }`. |
| SRC-04 | `core/pixelity-render-cpu/src/vector.rs`, `core/pixelity-render-cpu/Cargo.toml` | 2026-12-14 | Contrat `boolean_operation(base: &VectorPath, other: &VectorPath, op: BooleanOp) -> VectorPath` : « les Bézier sont aplatis avec une tolérance fixe raisonnable, l'opération est résolue sur les polygones puis reconvertie en tracé ». Dépendances `i_overlay = "9.3"`, `lyon = "1.0"`, `tiny-skia = "0.12"`. |
| SRC-05 | `ui/lib/domain/models.dart`, `ui/lib/domain/session.dart`, `ui/lib/data/mock_session.dart` | 2026-12-14 | Contrat Dart `booleanVectorLayers(baseId, otherId, operation)` : le calque `baseId` reçoit le résultat, `otherId` est retiré ; `MockSession` simule par concaténation de sous-tracés (comportement provisoire à remplacer par le moteur) ; historique `Union/Soustraction/Intersection/Exclusion — <nom>` (icône `join_full`). |
| SRC-06 | `docs/FEATURES.md` §9 (VEC-05), `docs/PLAN.md` §5 (M7), `docs/ARCHITECTURE.md` §3.1, §7.3 | 2026-12-14 | Opérations booléennes V2 ; algèbre de polygones par `i_overlay` ; `lyon` pour la tessellation ; non destructif par défaut (le résultat reste un calque vectoriel éditable). |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Combiner deux calques vectoriels pour obtenir une nouvelle géométrie (réunion, découpe,
intersection, différence symétrique) sans passer par le pixel, en mettant à jour le calque de
base et en retirant l'autre calque, avec un résultat éditable en nœuds et annulable.

## Comportement attendu

- Entrées : deux calques vectoriels distincts `baseId` et `otherId` (chacun avec `VectorData`
  non vide et `path` non vide), une opération `operation ∈ {union, subtract, intersect,
  exclude}`, leurs transformations de calque, règles de remplissage, remplissage/contour.
- Sorties : `base` conserve son identité, son nom, sa place dans la pile, son opacité, son
  mode de fusion, sa visibilité, son verrouillage (refus si verrouillé), son masque, sa
  profondeur, sa transformation et ses styles de calque ; son `VectorData` est remplacé par
  `VectorData { shape: None, path: résultat, fill: fill de base, stroke: stroke de base,
  fill_rule: NonZero }` ; `other` est retiré de la pile (ainsi que son contenu raster/masque
  associé dans `ContentMap`). La sélection reste sur `base` (ou passe sur `base` si `other`
  était sélectionné).
- Non destructif : oui — le résultat est un `VectorPath` éditable (VEC-04), les deux calques
  d'origine sont restaurables par undo ; aucune tuile raster n'est modifiée autrement que par
  invalidation/rastérisation à la demande.
- Interaction avec : historique (une seule entrée « Union — <nom de base> » ou
  « Soustraction — … », « Intersection — … », « Exclusion — … », icône `join_full` ; undo
  restaure les deux calques exactement, y compris leurs `ShapeGeometry` et ordre de pile ;
  redo réapplique), outil Édition de tracés, texte sur tracé (un texte attaché à `other`
  n'est pas supprimé silencieusement : voir cas limites), verrouillage (calque de base ou
  autre verrouillé ⇒ opération refusée sans mutation), masques (celui de `other` est retiré
  avec lui ; celui de `base` est conservé), styles (ceux de `base` sont conservés, ceux de
  `other` sont perdus avec lui — documenté).

## Paramètres

### Opérations (`BooleanOp`)

| Nom | Valeur stable | Sémantique géométrique | Résultat |
|---|---|---|---|
| Union | `union` | `A ∪ B` | Région couverte par A ou B (les recouvrements fusionnent, les trous communs restent des trous). |
| Soustraction | `subtract` | `A \ B` | Région de A non couverte par B (les trous de B recouvrent A, les trous de A restent). |
| Intersection | `intersect` | `A ∩ B` | Région couverte à la fois par A et par B. |
| Exclusion | `exclude` | `A Δ B` | Région couverte par A ou B mais pas les deux (XOR). |

### Paramètres internes (définis par nous)

| Nom | Type | Plage | Défaut | Unité | Remarque |
|---|---|---|---|---|---|
| Tolérance d'aplatissement | flottant | 0,05..1,0 | 0,25 | px document | Tolérance maximale de corde pour subdiviser les cubiques en polylignes ; adaptative (profondeur max 16). |
| Profondeur maximale de subdivision | entier | 1..20 | 16 | — | Borne la subdivision des courbes très tendues ou dégénérées. |
| Simplification de sortie | flottant | 0..0,5 | 0,01 | px | Suppression des points quasi colinéaires (distance à la corde < seuil et angle < 0,1°). |
| Règle d'entrée | choix | NonZero, EvenOdd | règle du calque de base | — | Appliquée à `base` et `other` ; la sortie est toujours réémise avec remplissage NonZero (orientations de contours fournies par `i_overlay`). |
| Taille maximale de polygone aplati | entier | 1..5 000 000 | 1 000 000 | sommets | Au-delà, opération refusée sans mutation (erreur typée côté cœur, message discret UI). |
| Budget indicative d'exécution | ms | — | ≤ 50 | ms | Pour deux tracés de ~500 ancres sur appareil cible (hors rastérisation). |

## Algorithme de référence

Défini par nous autour de la bibliothèque publique `i_overlay` (9.3) ; la référence
documente les quatre opérations et le remplacement de la forme de base, pas la chaîne
d'algorithmes.

1. **Validation** : refuser (retour sans mutation, aucune entrée d'historique) si `baseId ==
   otherId`, si l'un des calques est introuvable, n'est pas `LayerKind::Vector`, n'a pas de
   `vector` ou de `path` non vide, ou est verrouillé ; si `operation` n'est pas reconnue
   (`BooleanOp::parse` échoue). Si `other` est verrouillé, refus également (retirer un calque
   verrouillé est interdit). Le verrouillage est vérifié avant toute mutation.
2. **Mise en espace commun** : les tracés sont stockés dans le repère local de chaque calque
   (`layer.transform` appliqué au rendu). Pour combiner sans déplacer visuellement le résultat,
   exprimer le tracé de `other` dans le repère local de `base` :
   `T = base.transform⁻¹ ∘ other.transform` ; `path_other_local = other.path.transformed(T)`.
   Le tracé de `base` reste inchangé. Si l'une des transformations est non inversible
   (déterminant nul) ou non finie, opération refusée. (Alternative équivalente : tout calculer
   en coordonnées document puis appliquer `base.transform⁻¹` au résultat ; on retient la
   première formulation, strictement identique.) L'orientation éventuelle d'un miroir est
   conservée par l'aplatissement et traitée par les règles de remplissage.
3. **Aplatissement des Bézier** : pour chaque sous-tracé de `base.path` et
   `path_other_local`, convertir chaque segment cubique (ou ligne entre nœuds sans poignées)
   en polyligne par subdivision adaptative : au segment `P0, P1, P2, P3`, calculer la
   distance maximale des points de contrôle `P1, P2` à la corde `P0–P3` (ou la longueur
   polygonale des trois cordes vs corde directe) ; si elle dépasse la tolérance `τ = 0,25 px`
   et la profondeur < 16, subdiviser au point médian (`t = 0,5`, de Casteljau) et récurser ;
   sinon émettre la corde. Chaque sous-tracé devient une suite de sommets `Vec2`, fermée
   implicitement pour les opérations de remplissage (un sous-tracé ouvert est traité comme
   fermé par une corde de retour, cohérent avec le remplissage). Les sous-tracés de moins de
   3 sommets non colinéaires sont ignorés (aire nulle).
4. **Résolution polygonale (`i_overlay`)** : construire le `Shapes`/`FillRule` de chaque
   opérande à partir des polylignes aplaties (règle `NonZero` ou `EvenOdd` indiquée par
   `VectorData.fill_rule` de chaque calque) ; appliquer l'opérateur `i_overlay` correspondant :
   - `Union` → `OverlayRule::Union` (ou `Subject ∪ Clip`),
   - `Subtract` → `OverlayRule::Difference` (sujet = `base`, autre = `other`),
   - `Intersect` → `OverlayRule::Intersect`,
   - `Exclude` → `OverlayRule::Xor`.
   `i_overlay` produit une liste de polygones à contours multiples (extérieurs et trous) avec
   des orientations de remplissage cohérentes pour la règle `NonZero`. Les auto-intersections
   sont résolues par l'algorithme (les régions sont évaluées selon la règle de remplissage
   d'entrée) ; les opérandes vides donnent : `Union(A, ∅) = A`, `Subtract(A, ∅) = A`,
   `Intersect(A, ∅) = ∅`, `Exclude(A, ∅) = A` ; `Union(∅, B) = B`, `Subtract(∅, B) = ∅`,
   `Intersect(∅, B) = ∅`, `Exclude(∅, B) = B`.
5. **Conversion en tracé** : pour chaque polygone résultat, convertir chaque contour (extérieur
   et trous) en un `Subpath { nodes: Vec<PathNode::corner>, closed: true }` : chaque sommet
   devient un nœud angulaire sans poignées ; les sommets quasi colinéaires (distance à la
   corde < 0,01 px et changement d'angle < 0,1°) sont fusionnés ; les sommets dupliqués
   consécutifs et le point de fermeture redondant sont retirés. Aucune refonte en courbes de
   Bézier n'est tentée : le résultat est polygonal avec une précision d'aplatissement ≤ 0,25
   px (voir Différences assumées). Si le résultat est vide (aucun polygone), `path` devient
   `VectorPath { subpaths: vec![] }` (tracé vide conservé sur `base`, rendu vide mais calque
   toujours présent et sélectionnable) ; l'entrée d'historique est tout de même créée car
   `other` a été retiré.
6. **Mise à jour des calques et de la pile** :
   - `base.vector` : `shape = None` (une forme paramétrique combinée devient un tracé libre),
     `path = résultat`, `fill`, `stroke`, `fill_rule` inchangés (sauf `fill_rule` force
     `NonZero` car les contours sont orientés en conséquence) ;
   - `base` conserve nom, id, opacité, mode de fusion, visibilité, verrouillage, `depth`,
     `transform`, `styles`, `has_mask` et le contenu de masque associé ;
   - `other` est retiré de la liste des calques ; son entrée dans `ContentMap` (tuiles
     raster éventuelles, masque) est supprimée ; si un calque texte sur tracé référence
     `other.id`, il n'est pas supprimé mais son lien est invalidé (voir cas limites) ;
   - `selected_layer` devient `base.id` si `other` était sélectionné ou si `base` l'était
     déjà ; sinon la sélection en cours (autre calque) est conservée ;
   - sous-titre de `base` mis à jour (« Tracé · n sous-tracé(s) ») ; une seule entrée
     d'historique « <Opération> — <nom de base> » est poussée avec le snapshot COW complet.
7. **Rendu** : le résultat est rastérisé par `rasterize_vector_tile` comme tout calque
   vectoriel (remplissage selon `fill_rule`, contour selon `stroke`) ; les tuiles impactées
   par l'ancienne ou la nouvelle boîte englobante (transformée par `base.transform`, élargie
   du contour et des styles LYR-08) sont invalidées.
8. **Déterminisme** : pour les mêmes entrées (mêmes octets de tracés, même tolérance, même
   version d'`i_overlay`), le résultat est déterministe ; l'ordre des contours de sortie peut
   dépendre d'`i_overlay` mais l'ordre des sommets à l'intérieur d'un contour est stable.
   Aucune randomisation, aucun tri dépendant d'une table de hachage non ordonnée.

## Cas limites

- Même calque sélectionné deux fois (`baseId == otherId`) : refus silencieux, aucune entrée
  d'historique.
- Calque non vectoriel, calque sans `vector`, tracé vide, ou calque verrouillé (base ou
  autre) : refus sans mutation ; message discret si le calque est verrouillé.
- Formes ouvertes (`Line`, tracé ouvert de la plume) : traitées comme fermées par une corde
  de retour pour la surface (une ligne seule a une aire nulle, donc `Intersect`/`Subtract`
  peuvent donner un résultat vide ; `Union` de deux lignes de surface nulle est vide). Le
  contour (trait) n'est pas converti en surface pour les booléens (aucune dilatation
  d'épaisseur) : seules les régions de remplissage sont combinées.
- Auto-intersections dans un opérande : résolues selon la règle de remplissage (`NonZero`
  par défaut : les boucles orientées dans le même sens restent pleines, `EvenOdd` alterne).
  Un tracé en huit peut donc produire un ou deux trous selon la règle.
- Trous et îlots : correctement préservés (contours extérieurs + trous orientés) et
  réémis avec `fill_rule = NonZero` ; si `i_overlay` renvoie des orientations inverses selon la
  plateforme, une normalisation par signe d'aire est appliquée avant émission pour garantir
  que la règle `NonZero` reproduise exactement la région calculée.
- Résultat vide (intersection sans recouvrement, soustraction totale) : `base` reste avec un
  tracé vide, `other` est retiré ; undo restaure les deux. Un nouvel appel booléen sur un
  calque au tracé vide est un no-op (règle des opérandes vides hormis `Union`/`Exclude` avec
  ∅ : ici `base` vide et `other` non vide donnent `Union = other`, `Exclude = other`,
  `Subtract = ∅`, `Intersect = ∅`, puis `other` est retiré — cohérent avec les identités
  ci-dessus).
- Formes tangentes (contact sur un point ou une arête commune) : `i_overlay` peut produire
  des arêtes dégénérées de longueur nulle ; la simplification retire les doublons, aucune
  division par zéro dans le calcul d'aire ni dans le rendu.
- Tolérance et très grandes coordonnées (document 24 MP, tracé hors canevas) : `f32` finies,
  coordonnées hors document autorisées (le rendu tuile borne) ; coordonnées non finies dans
  un nœud : opération refusée sans mutation.
- Nombre de sommets aplatis > 1 000 000 (courbes extrêmement denses ou malformées) :
  opération refusée avec erreur typée `shape_too_complex` (ou équivalent) sans mutation, pas
  d'explosion mémoire ; profondeur de subdivision bornée à 16.
- Transformations de calque : rotation/miroir/échelle différente entre `base` et `other` :
  conversion par `base.transform⁻¹ ∘ other.transform` ; miroir d'échelle négative géré ;
  transform non inversible ⇒ refus.
- Styles et masques : le style LYR-08 et le masque de `base` s'appliquent au résultat ; ceux
  de `other` disparaissent avec lui (undo les restaure).
- Texte sur tracé référençant `other` : le calque texte n'est pas supprimé ; son
  `path_layer_id` est mis à `None` (ou il devient vide/hors tracé) et l'utilisateur en est
  informé discrètement ; undo restaure le lien. Un calque texte n'est jamais un opérande
  booléen direct (convertir en contour d'abord, TYP-06).
- Calques dans des groupes différents : l'opération combine quand même les deux calques
  (la géométrie ne dépend pas du groupe) ; `other` est retiré de son groupe ; si `base` est
  dans un groupe, le résultat reste à sa place et à sa profondeur.
- Undo/redo : exacts, y compris `ShapeGeometry` des deux formes d'origine, masque et styles
  de `base`, contenu et position de `other`, sélection.

## Critères d'acceptation

- [ ] Les 4 opérations sur deux rectangles qui se chevant produisent les régions attendues
      (aires exactes à `1e-3` près après aplatissement, nombre de sous-tracés et de trous
      attendus) : union = aire A + B − intersection ; soustraction = A − intersection ;
      intersection = intersection ; exclusion = A + B − 2·intersection.
- [ ] Golden géométrique sur formes courbes (deux cercles, étoile + rectangle, cœur +
      ellipse) : distance de Hausdorff entre la frontière du résultat et la frontière
      analytique (échantillonnée) ≤ 0,5 px ; aucun sommet NaN/infini ; contours fermés.
- [ ] Quadrillage de trous : `Intersect` et `Subtract` avec un anneau/trou (règle NonZero et
      EvenOdd) produisent des trous corrects, rendus identiques (golden pixel) avant et après
      normalisation d'orientation.
- [ ] Auto-intersections : un tracé en huit avec `NonZero` et `EvenOdd` donne des résultats
      conformes aux règles (régions évaluées correctement) ; aucune panique.
- [ ] Formes ouvertes, opérandes vides, contact tangent, résultat vide : comportements des cas
      limites respectés, aucune entrée d'historique pour les refus.
- [ ] `base` mis à jour (même id, nom, ordre, opacité, fusion, masque, styles, transform,
      `shape = None`, `fill`/`stroke` conservés) et `other` retiré de la pile et de
      `ContentMap` ; sélection conforme ; une seule entrée d'historique.
- [ ] Undo restaure exactement les deux calques (`PartialEq` des calques, y compris
      `ShapeGeometry`, ordre de pile, masque et contenus) et la sélection ; redo restitue
      l'état combiné à l'identique ; aucun effet sur un calque verrouillé ou une entrée
      invalide.
- [ ] Déterminisme : deux exécutions sur les mêmes entrées produisent des `VectorPath` égaux ;
      preview et rendu final identiques (même rastérisation) ; les tuiles impactées sont
      invalidées (pas de résidu de l'ancienne forme).
- [ ] Performance : opération booléenne sur deux tracés d'environ 500 ancres ≤ 50 ms sur
      appareil cible (hors rastérisation) ; garde-fou 1 000 000 de sommets respecté sans
      explosion mémoire.
- [ ] `flutter analyze` sans avertissement, tests widget des actions booléennes verts,
      messages clairs pour les cas refusés, aucun libellé de marque.

## Différences assumées

- Le résultat booléen est **polygonal** (nœuds angulaires issus de l'aplatissement à 0,25 px)
  et non refitté en courbes de Bézier : c'est un choix propre, cohérent avec le contrat
  `boolean_operation` et suffisant pour l'édition ultérieure et un rendu précis à 0,25 px.
  Une refonte ultérieure en courbes pourrait être étudiée sans changer l'API.
- L'algorithme s'appuie sur `i_overlay` (algèbre de polygones, licence permissive) plutôt
  qu'un moteur de découpe de Bézier exact : la tolérance d'aplatissement 0,25 px et la règle
  de normalisation d'orientation sont définies par nous.
- Le contour (trait) n'est pas intégré à la géométrie booléenne : seules les surfaces de
  remplissage sont combinées ; un trait large sur un des opérandes n'élargit pas le résultat.
  Les opérandes ouverts sont implicitement fermés pour le calcul d'aire.
- Le style de calque (LYR-08) et le masque de `other` sont perdus avec lui (récupérables par
  undo) tandis que ceux de `base` sont conservés ; la référence peut avoir une politique
  différente de fusion des styles, non documentée précisément.
- En cas de résultat vide, on conserve le calque de base avec un tracé vide au lieu de
  supprimer le calque, afin de garder un point d'ancrage pour undo et l'édition.
- Le mock Dart (`MockSession.booleanVectorLayers`) concatène provisoirement les sous-tracés
  pour tous les modes ; l'implémentation réelle passe par le cœur Rust et
  `boolean_operation` (le mock sera aligné ou marqué comme double de test).

## Adaptations Android

- Les actions booléennes sont accessibles depuis le panneau Calques ou la feuille d'actions
  contextuelle « Combiner les formes » lorsqu'au moins deux calques vectoriels sont
  sélectionnables (sélection multiple par cases dans le panneau Calques, ou choix explicite
  « Base » / « Autre » puis opération) ; chaque action a un libellé explicite et une cible
  ≥ 48 dp. Aucun glissement complexe n'est requis ; le retour visuel est immédiat (calque
  résultant sélectionné, toast « Union — Rectangle »).
- Les opérations sont exécutées sur le thread de travail Rust (pas sur le thread UI) ; un
  indicateur discret s'affiche si l'opération dépasse ~50 ms ; les opérations refusées
  affichent un message court (calque verrouillé, sélection invalide) sans modifier le
  document.
- Mode tablette : panneau et feuille d'actions redimensionnés ; TalkBack annonce les calques
  disponibles, l'opération et le résultat ; retour haptique léger à la validation. Undo
  disponible immédiatement dans l'en-tête.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M7 | Contrats posés — implémentation et validation en cours | `core/pixelity-core/src/vector.rs` (`BooleanOp`, `VectorPath::flatten`, `VectorData`) ; `core/pixelity-render-cpu/src/vector.rs` (`boolean_operation` à implémenter avec `i_overlay` 9.3) ; `ui/lib/domain/session.dart` (`booleanVectorLayers`), `ui/lib/data/mock_session.dart` (simulation provisoire par concaténation, libellés/historique). Restent à implémenter l'aplatissement, l'adaptateur `i_overlay`, la conversion en tracés, les actions UI de sélection multiple et les tests géométriques/goldens. |
