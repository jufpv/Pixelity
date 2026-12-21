# ADR-0032 — Édition de nœuds côté Flutter, cibles 60 fps et opérations booléennes `i_overlay`

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur, UI Flutter, moteur de rendu CPU
- **Jalon** : M7

## Contexte

`docs/PLAN.md` §5 (M7) demande la plume, la plume libre, l'édition de nœuds
et les opérations booléennes ; le DoD impose une **édition de nœuds à 60 fps**
et un rendu déterministe. `docs/FEATURES.md` porte `VEC-02` (plume, points
angulaires et lisses), `VEC-03` (plume libre, V2), `VEC-04` (édition de
tracés : nœuds, poignées), `VEC-05` (opérations booléennes) et `VEC-06` (texte
sur tracé). `docs/ARCHITECTURE.md` §7.2 rappelle que le canevas Flutter ne
fait jamais de composition de calques ni de calcul d'image ; §3.3/§9
prévoient des overlays peints localement (poignées, guides) et
l'hit-testing délégué au cœur ou à l'overlay pour les poignées ; ADR-0016/0017
décrivent les lots coalescés et les gestes historiques.

Les contrats M7 existent côté Dart :

- `ui/lib/domain/models.dart` : `VectorPointData`, `PathNodeData` (point,
  `inHandle`, `outHandle`, `smooth`, `copyWith`), `SubpathData`,
  `VectorPathData`, `VectorData` (`copyWith` avec `clearShape`),
  `ShapeGeometryData` ;
- `ui/lib/domain/session.dart` : `updateVectorLayer(String id, VectorData
  data)`, `booleanVectorLayers(String baseId, String otherId, String
  operation)`, `updateTextLayer(String id, TextData data)` (M7) ;
- `ui/lib/data/mock_session.dart` implémente ces méthodes en mémoire pour les
  tests et la capture ; côté Rust, `pixelity-core::vector` fournit `move_node`,
  `insert_node`, `remove_node`, `toggle_smooth`, `flatten(tolerance)`,
  `bounds`, `hit_test_fill`, et `pixelity-render-cpu::vector::boolean_operation`
  est le point d'entrée des booléennes. `pixelity-render-cpu` dépend de
  `i_overlay = "9.3"`, `rayon = 1.12`, `lyon = 1.0`, `tiny-skia = 0.12`.

Contraintes :

- **réactivité tactile** : le drag d'une ancre ou d'une poignée doit rester
  fluide à 60 fps (≤ 16,6 ms par frame, budget input-to-photon du PLAN §6) ;
  les commandes Rust ne doivent pas être envoyées à chaque événement pointeur
  sans coalescence, ni déclencher la recomposition de tout le document ;
- **source de vérité unique** : l'état documentaire et l'historique vivent
  dans Rust ; l'overlay Flutter est un aperçu local léger, resynchronisé avec
  l'état confirmé sans diverger durablement ;
- **non destructif et réversible** : chaque geste d'édition de nœuds forme
  une entrée d'historique (undo/redo exact) ; les opérations booléennes
  produisent un nouveau tracé sans écraser le contenu du calque de base sans
  entrée d'historique ;
- **déterminisme et robustesse** : les booléennes doivent donner le même
  résultat sur toutes les plateformes, ne pas paniquer sur tracés
  auto-intersectants, dégénérés ou vides, et rester bornées en temps/mémoire ;
- **pureté du domaine** : `pixelity-core` n'importe pas `i_overlay` (test
  d'architecture) ; la géométrie pure reste dans le cœur, l'opération
  booléenne dans l'adaptateur ;
- **clean-room** : les opérations booléennes et l'édition de nœuds sont des
  concepts fonctionnels publics ; utilisation de bibliothèques open source
  permissives (`i_overlay` MIT) validées par `cargo deny`.

Options pour l'édition de nœuds : (A) tout faire côté Flutter/Canvas en
dupliquant la géométrie (risque de divergence, pas de source unique) ;
(B) envoyer chaque événement pointeur à Rust et recomposer tout le document à
chaque frame (trop coûteux et latence FFI) ; (C) overlay local Flutter pour
le drag/les poignées + envoi coalescé de `updateVectorLayer` à Rust, avec
invalidation ciblée des assets/tuiles. Options pour les booléennes :
résoudre dans le cœur avec une géométrie maison (risque de bugs et de cas
dégénérés), utiliser une crate robuste dans l'adaptateur (`i_overlay` sur
polylignes aplaties), ou utiliser un moteur SVG/Boolean externe (poids).

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Édition et géométrie entièrement en Dart/Canvas | aucune latence FFI pendant le drag | seconde source de vérité, géométrie dupliquée, pas d'historique Rust cohérent, tests Rust ignorent les gestes | élevé |
| B — Chaque pointeur → Rust → recomposition complète | vérité immédiate | latence FFI et recomposition plein document à chaque frame, 60 fps difficile sur 12 MP | élevé |
| C — Overlay local Flutter (poignées, drag) + `updateVectorLayer` coalescé + cache d'assets par révision et rastérisation des seules zones utiles | 60 fps tactile, source de vérité Rust confirmée à chaque lot de frame, historique par geste, réutilisation des assets ADR-0029 | réconciliation overlay/état Rust à gérer, effort de tests UI et perf | faible à moyen |
| D — Booléennes maison dans `pixelity-core` | aucune dépendance | robustesse des auto-intersections, trous et cas dégénérés très coûteuse à écrire et tester | élevé |
| E — Booléennes via `i_overlay` dans `pixelity-render-cpu` sur polylignes aplaties | robuste et éprouvé, Rust pur, licence MIT, API rapide | précision limitée par l'aplatissement, perte des courbes/forme paramétrique d'origine, allocation d'un résultat polygonal | faible à moyen |
| F — Moteur booléen SVG externe ou natif | support courbes exact | poids, dépendance, non aligné avec le modèle `VectorPath` | élevé |

## Décision

**Option C pour l'édition** (overlay local Flutter + `updateVectorLayer`
coalescé + cache d'assets par révision et rastérisation ciblée) et **Option
E pour les booléennes** (`i_overlay` dans `pixelity-render-cpu` sur polylignes
aplaties, exposé par `boolean_operation`).

### Édition de nœuds côté Flutter

- **Overlay local** : lorsque l'outil plume/édition de nœuds est actif, le
  canevas Flutter peint un overlay léger au-dessus de la frame Rust :
  ancres (carrés/cercles), poignées et lignes de rappel, segment en cours,
  surbrillance de sélection. L'overlay convertit les coordonnées pointeur
  (écran) en coordonnées du document via la transformation de vue existante
  (`viewport`/zoom/pan), et les ancres/poignées sont stockées dans le repère
  local du calque (`VectorData.path`). Le rendu de l'overlay est un
  `CustomPainter` léger (trait fin, poignées de taille écran constante) qui
  ne compose **jamais** l'image du document ; il ne dépend pas de la
  rastérisation pour le feedback visuel.
- **Gestes** :
  - **sélection** d'un calque vectoriel et d'un nœud (hit-test en coordonnées
    locales avec rayon de tolérance tactile ≥ 24–48 px écran converti en
    unités document, ou délégué à `hit_test_fill`/distance aux segments pour
    les tracés) ; poignées visibles pour le nœud sélectionné (et voisins
    pertinents) ;
  - **drag d'une ancre** : déplacement du point ; si le nœud est lisse, les
    poignées suivent le déplacement (translation avec l'ancre) ; si l'outil
    poignée est actif, drag de `inHandle`/`outHandle` relatifs avec
    contrainte de colinéarité si `smooth` ; en mode angulaire les poignées
    sont indépendantes ;
  - **double-tap/clic** sur un segment pour insérer un nœud
    (`insert_node`), action d'édition pour supprimer (`remove_node`) et
    basculer angulaire/lisse (`toggle_smooth`), avec valeurs par défaut
    cohérentes avec `VectorPath` (poignées par défaut de `toggle_smooth`) ;
  - **plume / plume libre** (`VEC-02`/`VEC-03`) : ajout d'ancres par tap,
    fin de tracé ouvert/fermé, et pour la plume libre (V2) ajout par geste
    libre converti en nœuds lisses à tolérance contrôlée.
- **Aperçu immédiat et commande coalescée** : pendant le drag, l'overlay
  met à jour sa copie de travail locale du `VectorPathData` (feedback à
  120 Hz tactile) et programme au plus une commande `updateVectorLayer(id,
  data)` par frame/lot (anti-rebond/coalescence calqué sur les lots de
  session ADR-0016 et les gestes ADR-0017 : `begin_gesture`/`update_gesture`
  côté acteur, une seule entrée d'historique « Édition de tracé » à la fin
  du geste). L'état Rust reste la source de vérité : à la fin du geste, la
  réponse/snapshot écrase la copie locale ; en cas de commande refusée,
  l'overlay est resynchronisé sur l'état Rust. `MockSession` implemente le
  même contrat en mémoire pour les tests UI.
- **Réconciliation** : aucun calcul d'image n'est fait en Dart ; l'overlay ne
  dessine que les guides/poignées. Si une frame Rust arrive avec un léger
  retard, l'overlay reste fluide et la frame se met à jour à la réception ;
  les poignées ne dépendent pas de la frame pour rester réactives.

### Cibles 60 fps et rastérisation ciblée

- **Cache d'assets par révision** (ADR-0029) : les assets rastérisés des
  calques `Vector`, `Text` et stylés sont préparés une fois par révision et
  empreinte de contenu, avec tuiles vides mémorisées. Une édition de nœud
  change le contenu du calque : seule son empreinte est invalidée, les autres
  calques réutilisent leurs assets.
- **Rastérisation des seules zones utiles / empreintes** : pour chaque
  frame de drag, le dirty-rect est l'union de l'ancienne et de la nouvelle
  boîte englobante du tracé (plus la marge de contour/ombre/traduction de
  poignée le cas échéant), arrondie aux tuiles 256². Seules les tuiles de
  cette empreinte sont rastérisées et recomposées ; le viewport ne
  rééchantillonne que les zones sales. Pour un petit tracé, l'empreinte tient
  dans quelques tuiles et la frame reste sous le budget de 16 ms côté Rust ;
  pour un tracé très étendu, la stratégie prévoit de rastériser par tuiles
  visibles uniquement et de borner le travail par frame (au besoin, l'overlay
  et une frame d'aperçu à cadence réduite assurent la fluidité, l'état final
  étant toujours exact).
- **Budget et mesures** : test/bench d'édition de nœuds (drag continu sur un
  document synthétique, 1 à N calques vectoriels) vérifiant 60 fps sur
  l'hôte et suivi sur appareil cible ; `RenderStats` existant (tuiles
  composées, cache, tuiles vides) étendu si besoin pour compter les assets
  rastérisés. Aucun golden ne dépend d'un ordre de calcul parallèle : la
  collecte reste déterministe par identifiant de tuile.
- **Opérations sur le tracé** : `insert_node` sur un segment courbe doit
  préserver autant que possible la forme (subdivision de Casteljau de la
  courbe ou insertion d'un nœud angulaire selon l'API cœur — `insert_node`
  actuel insère un nœud angulaire au point demandé, l'UI pourra fournir un
  point sur la courbe et des poignées) ; les opérations d'édition sont pures
  et testées dans `pixelity-core::vector`.

### Opérations booléennes (`i_overlay` sur polylignes aplaties)

- **Entrée et aplatissement** : `boolean_operation(base: &VectorPath, other:
  &VectorPath, op: BooleanOp) -> VectorPath` (contrat existant dans
  `pixelity-render-cpu::vector`) aplatit chaque sous-tracé des deux tracés via
  `VectorPath::flatten(tolerance)` avec une tolérance fixe raisonnable
  (ordre de grandeur 0,1–0,25 px, constante documentée dans l'adaptateur ;
  les sous-tracés fermés sont traités comme polygones, les ouverts sont
  implicitement fermés pour le remplissage). L'aplatissement est déterministe
  et réutilise la géométrie pure du cœur.
- **Résolution** : les polygones sont convertis en `i_overlay` (contours +
  trous, règle de remplissage non nulle / pair-impair selon le cas, `i_overlay
  9.3`) et l'opération demandée est appliquée :
  - `Union` : réunion des deux régions ;
  - `Subtract` : `base − other` (la base moins le second) ;
  - `Intersect` : intersection ;
  - `Exclude` : différence symétrique (XOR).
  La sortie est reconvertie en `VectorPath` : chaque anneau (extérieur ou
  trou) devient un `Subpath` fermé avec des `PathNode::corner` (polylignes),
  sans poignées de Bézier (les courbes sont aplaties). Le résultat est
  nettoyé des segments dégénérés/points dupliqués ; un résultat vide retourne
  un `VectorPath` vide sans panique.
- **Effets sur le modèle** : après une booléenne, le calque de base reçoit le
  nouveau `path` (et `fill_rule` cohérent), `shape` est effacé
  (`clearShape`/`None`) car la forme paramétrique d'origine ne décrit plus le
  résultat, et le calque `other` est supprimé (ou conservé/masqué selon la
  commande de session retenue) en une seule transaction annulable. Un snapshot
  d'historique avant l'opération permet l'undo exact (les deux tracés
  d'origine sont restaurés, y compris leurs poignées et leur `ShapeGeometry`).
- **Précision et robustesse** : les booléennes sont résolues sur les
  polylignes, pas sur les courbes exactes. Le compromis est assumé : une
  tolérance d'aplatissement faible (≈ 0,1–0,25 px) garde un écart visuel
  sous-pixel aux échelles usuelles tout en donnant à `i_overlay` des
  polygones simples, ce qui évite les cas numériquement instables des
  booléennes de Bézier ; les auto-intersections et contours multiples sont
  gérés par la bibliothèque (nettoyage/normalisation). Le résultat est un
  tracé éditable mais composé de nombreux nœuds droits : un lissage
  ultérieur ou une simplification (Ramer-Douglas-Peucker) pourra être ajouté
  en option, sans changer le contrat.
- **Exposition** : le pont FFI et Dart passent par
  `booleanVectorLayers(baseId, otherId, operation)` (libellé stable
  `union`/`subtract`/`intersect`/`exclude`) ; le cœur ne dépend pas
  d'`i_overlay`, l'opération est appelée dans l'adaptateur comme
  `rasterize_vector_tile`. Les erreurs (calques absents, opération inconnue)
  sont refusées sans modifier l'état.

## Conséquences

- Positives :
  - **60 fps tactile** : le drag est peint localement par l'overlay Flutter
    sans attendre la rasterisation ; les commandes Rust sont coalescées (un
    lot par frame/geste) et l'historique reste propre (une entrée par geste) ;
  - **travail ciblé** : cache d'assets par révision et invalidation par
    empreinte, rastérisation/recomposition limitées aux tuiles de l'ancienne
    et nouvelle empreinte ; les autres calques ne sont pas recalculés ;
  - **booléennes robustes** : `i_overlay` gère les auto-intersections, trous
    et cas dégénérés mieux qu'une implémentation maison ; résultat
    déterministe, Rust pur, licence MIT, confiné à l'adaptateur ;
  - **réversibilité forte** : édition de nœuds et booléennes passent par des
    snapshots COW/historique (ADR-0017) ; l'undo restaure exactement l'état
    précédent (poignées, forme paramétrique, calque `other`) ;
  - le domaine reste pur et testable (édition, bornes, aplatissement,
    `hit_test_fill`), l'UI et le rendu restent découplés.
- Négatives / dette assumée :
  - **compromis précision/robustesse** : les booléennes aplatissent les
    Bézier ; le résultat est polygonal (nœuds angulaires, pas de courbes
    reconstruites) et la forme paramétrique d'origine est perdue jusqu'à
    l'undo ; un zoom très fort peut révéler les facettes si la tolérance
    n'est pas suffisamment fine (coût CPU/nombre de nœuds en hausse) ;
  - **réconciliation overlay/Rust** : un léger décalage visuel est possible
    entre la copie locale en cours de drag et la frame Rust pendant le
    geste ; il est résorbé à la fin du geste et en cas d'erreur/annulation,
    mais la logique de synchronisation doit être testée (double `MockSession`
    et tests d'intégration) ;
  - **plume libre** (`VEC-03`) est V2 : l'infrastructure d'édition est
    partagée mais la conversion avancée geste→courbe reste différée ;
  - les booléennes ne sont pas évaluées en continu (pas de « live booleans »
    paramétriques dans l'arbre : le résultat remplace le tracé à la
    validation) ; les opérations entre calques de types différents (texte
    non converti, raster) ne sont pas prises en charge sans conversion
    préalable ;
  - le drag de tracés très étendus ou le flou/contour épais peut dépasser
    une frame sur appareil bas de gamme : borne de travail par frame et
    aperçu dégradé sont prévues, mais le budget doit être mesuré sur cible ;
  - cas limites de très grands nombres de nœuds ou de coordonnées extrêmes :
    l'aplatissement et `i_overlay` peuvent être coûteux ; bornes et tests de
    robustesse (entrées vides, dégénérées, NaN/infinis rejetés) sont requis.
- Impacts : `ui/lib/domain/models.dart`, `ui/lib/domain/session.dart`
  (`updateVectorLayer`, `booleanVectorLayers`),
  `ui/lib/data/mock_session.dart`, `core/pixelity-core/src/vector.rs`
  (opérations pures d'édition/aplatissement), `core/pixelity-render-cpu/src/
  vector.rs` (`boolean_operation`), `core/pixelity-app` (commandes de session
  et geste d'édition coalescé), `core/pixelity-ffi` (exposition FFI des
  méthodes Dart), tests Dart/UI (overlay, drag, mock), tests des booléennes
  (union/soustraction/intersection/exclusion, trous, auto-intersections,
  tracés vides/dégénérés), benchmarks d'édition 60 fps et de composition,
  licence (`i_overlay` MIT).

## Réversibilité

Coût **faible à moyen**. Les opérations d'édition sont dans
`pixelity-core::vector` (pures) et `boolean_operation` est isolé dans
`pixelity-render-cpu::vector` derrière une signature stable ; le
`VectorData` sérialisé ne dépend ni d'`i_overlay` ni de l'overlay Flutter.
On peut :

- remplacer `i_overlay` par un autre moteur booléen (ou une implémentation
  exacte sur courbes) en réécrivant `boolean_operation`, sans changer les
  commandes, le modèle ni le format natif ;
- ajouter une simplification/retour aux courbes (approximation de polylignes
  par des Bézier) ou conserver la forme paramétrique d'origine dans un champ
  optionnel additif ;
- déplacer tout ou partie de l'aperçu de drag vers une frame Rust plus
  fréquente ou vers un chemin GPU en M9, sans changer le contrat de session ;
- ajuster la tolérance d'aplatissement, la cadence de coalescence ou la
  stratégie de dirty-rect par configuration/test.

Conditions de révision : impossibilité d'atteindre 60 fps sur appareil cible,
écart visuel des booléennes jugé excessif sur le corpus/goldens, besoin de
booléennes paramétriques en direct ou de courbes exactes (V2), ou changement
de modèle d'édition de nœuds (RichText/plume libre). Le retour en arrière
consiste à remplacer l'implémentation de `boolean_operation` et/ou la boucle
de drag Flutter ; l'historique COW garantit qu'aucune donnée utilisateur
n'est perdue.

## Références

- `docs/PLAN.md` §5 (M7), §6 (budgets 60 fps), §7.1–§7.4
- `docs/ARCHITECTURE.md` §3.1 (COW/non destructif), §3.3 (outils et
  overlays), §7.2 (canevas Flutter), §9 (Flutter)
- `docs/FEATURES.md` `VEC-02` à `VEC-06`
- `ui/lib/domain/models.dart`, `ui/lib/domain/session.dart`,
  `ui/lib/data/mock_session.dart`
- `core/pixelity-core/src/vector.rs` (`flatten`, `move_node`, `insert_node`,
  `remove_node`, `toggle_smooth`, `hit_test_fill`),
  `core/pixelity-render-cpu/src/vector.rs` (`boolean_operation`),
  `core/pixelity-render-cpu/Cargo.toml` (`i_overlay = "9.3"`)
- ADR-0001 (pont Rust ↔ Flutter), ADR-0002 (rendu), ADR-0016 (acteur et lots
  coalescés), ADR-0017 (historique COW et gestes), ADR-0029 (modèle
  vectoriel, assets et rastérisation ciblée), ADR-0030 (texte),
  ADR-0031 (styles)
- `docs/clean-room/JOURNAL-M7.md`
