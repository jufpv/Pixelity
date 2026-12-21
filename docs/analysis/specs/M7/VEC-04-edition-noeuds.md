# VEC-04 — Édition de tracés (nœuds et poignées)

- Statut : implémenté (jalon M7 en cours d'implémentation)
- Domaine : vecteur
- Cible : V1
- Jalon : M7

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:edit-paths — https://support.apple.com/guide/pixelmator-pro/pix96f612bcc/mac | 2026-12-14 | Guide v5.0 : sélection de nœuds, déplacement des points d'ancrage et des poignées, conversion entre points angulaires et lisses, ajout et suppression de nœuds, affichage des poignées (reformulé). |
| SRC-02 | G:pen — https://support.apple.com/guide/pixelmator-pro/pix772c60322/mac | 2026-12-14 | Guide v5.0 : les tracés de la plume sont constitués de nœuds éditables avec poignées entrantes et sortantes (reformulé). |
| SRC-03 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Outil `nodes` (« Édition de tracés », groupe Vecteur, raccourci A) : `showHandles` « Afficher les poignées » (interrupteur, défaut 1), `rubberBand` « Sélection élastique » (interrupteur, défaut 0). |
| SRC-04 | `core/pixelity-core/src/vector.rs` | 2026-12-14 | Contrat `VectorPath::move_node(subpath, index, delta)`, `insert_node`, `remove_node`, `toggle_smooth`, `hit_test_fill(point, rule)`, `sample_at(t)`, `PathNode { point, in_handle, out_handle, smooth }`, `PathNode::smooth`. Poignées relative à l'ancre. |
| SRC-05 | `ui/lib/domain/models.dart`, `ui/lib/domain/session.dart`, `ui/lib/data/mock_session.dart` | 2026-12-14 | Miroir Dart `PathNodeData`, `SubpathData`, `VectorPathData` ; contrat `updateVectorLayer(id, VectorData)` ; historique « Modifier le tracé — <nom> » (icône `timeline`). |
| SRC-06 | `docs/ARCHITECTURE.md` §3.2, §3.3, §7.2, §9 ; `docs/PLAN.md` §5 (M7), §6 | 2026-12-14 | Historique par instantanés COW avec gestes coalescés (`begin_gesture`/`update_gesture`), hit-testing des poignées délégué au cœur, overlays locaux Flutter, canevas 60 fps, cibles ≥ 48 dp. |
| SRC-07 | `docs/FEATURES.md` §9 (VEC-04) | 2026-12-14 | Édition de tracés (nœuds, poignées), cible V1, DoD M7 : édition de nœuds à 60 fps. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Modifier finement un tracé vectoriel existant (issu d'une forme convertie, de la Plume, de la
Plume libre, d'un texte vectorisé ou d'un booléen) sans le redessiner : sélectionner des
nœuds, déplacer ancres et poignées, basculer lissage/angularité, insérer ou supprimer des
nœuds, le tout de façon fluide à 60 fps et réversible par l'historique.

## Comportement attendu

- Entrées : outil `nodes` actif ; calque `Vector` sélectionné (ou calque sous le doigt) ;
  événements pointeur en coordonnées document ; valeurs `showHandles`, `rubberBand` ; état de
  sélection de nœuds (indices `(subpath, node)`), poignée active éventuelle ; échelle de vue
  pour convertir les rayons de hit-test écran → document.
- Sorties : `VectorData` modifié — `path` édité (ancres, poignées, nœuds ajoutés/retirés,
  indicateur `smooth`), `shape` effacé dès la première édition effective (une forme
  paramétrique éditée devient un tracé libre), `fill`, `stroke`, `fill_rule` conservés ;
  overlays (tracé, ancres, poignées) mis à jour localement et/ou depuis le snapshot.
- Non destructif : oui — les nœuds et poignées sont la donnée de référence ; aucune tuile
  n'est écrite directement, la rastérisation est recalculée à la demande ; undo/redo
  restaurent exactement l'état antérieur du calque (y compris `shape` si elle existait avant
  l'édition).
- Interaction avec : historique (un geste de glissement = une entrée coalescée « Modifier le
  tracé — <nom> »), styles de calque (LYR-08), calques verrouillés (édition refusée),
  visibilité (un calque masqué n'affiche pas ses overlays), outil Texte sur tracé (le tracé
  cible peut être réédité et le texte sur tracé se réagence), opérations booléennes (résultat
  immédiatement éditable en nœuds), transformations de calque (les coordonnées de nœuds sont
  locales au calque ; l'overlay et le hit-test appliquent `layer.transform`).

## Paramètres

### Contrôles de l'outil (`nodes` dans `catalog.dart`)

| Nom | Type | Plage | Défaut | Unité | Remarque |
|---|---|---|---|---|---|
| `showHandles` | interrupteur | 0 / 1 | 1 | — | Affiche les poignées entrantes/sortantes des nœuds sélectionnés (ou de tous les nœuds lisses si aucun n'est sélectionné). |
| `rubberBand` | interrupteur | 0 / 1 | 0 | — | Active la sélection élastique multi-nœuds par glissement dans le vide. |

### Paramètres d'interaction (définis par nous)

| Nom | Type | Plage | Défaut | Unité | Remarque |
|---|---|---|---|---|---|
| Rayon de hit-test d'un nœud | dp écran | 12..24 | 16 | dp | Converti en px document via `rayon_doc = rayon_dp / échelle_vue` ; garantit une cible tactile confortable (zone tactile ≥ 48 dp avec tolérance). |
| Rayon de hit-test d'une poignée | dp écran | 12..24 | 16 | dp | Priorité à la poignée sélectionnée, puis aux poignées du nœud sélectionné, puis aux ancres. |
| Rayon de hit-test du tracé (insertion) | dp écran | 10..20 | 12 | dp | Double-tap à moins de ce rayon d'un segment pour insérer un nœud. |
| Seuil de glissement | dp écran | ≥ 2 | 2 | dp | En dessous, un appui simple sélectionne/désélectionne sans modifier la géométrie. |
| Longueur de poignée initiale (lissage) | px document | 4..64 | 12 | px | Longueur par défaut lors de la conversion angulaire → lisse sans poignées existantes (aligné sur `toggle_smooth`). |
| Cadence de mise à jour | Hz | ≤ 60 | 60 | Hz | Au plus une mise à jour de géométrie par trame ; les événements pointeur intermédiaires sont coalescés côté UI. |
| Nombre maximal de nœuds sélectionnables | entier | 1..10 000 | 10 000 | — | Borne de sécurité ; toutes les opérations restent O(n). |

## Algorithme de référence

Défini par nous à partir des capacités documentées ; les formules de hit-test, de
splitting de Bézier et de contrainte des poignées sont notre conception.

1. **Résolution du calque cible** : au démarrage de l'outil, le calque vectoriel sélectionné
   est la cible. Si aucun calque vectoriel n'est sélectionné, un appui sur le tracé visible
   d'un calque vectoriel (hit-test de remplissage ou de contour) le sélectionne et devient
   cible. Un calque verrouillé, masqué, groupe, texte, raster ou vide n'est pas éditable : le
   geste est ignoré sans entrée d'historique (message discret pour un calque verrouillé). Si
   le calque porte `shape: Some(geometry)`, l'édition effective commence par effacer `shape`
   (le `path` existant, déjà résolu, sert de base) ; l'effacement n'est enregistré qu'avec la
   première modification réussie, afin qu'un simple clic de sélection ne convertisse pas la
   forme.
2. **Espace de travail** : les nœuds sont stockés dans le repère local du calque. Pour le
   hit-test et l'overlay, on transforme les points par `layer.transform` (affine, y compris
   rotation/échelle/miroir) vers le document puis vers l'écran par la vue. Un hit-test
   s'effectue en comparant les distances **écran** au rayon dp converti, ou de façon
   équivalente en convertissant le rayon en unités locales ; les échelles non uniformes
   utilisent la distance écran (pas de biais). Les poignées manipulées restent stockées
   relatives à leur ancre dans le repère local ; inverser l'affine linéaire pour convertir un
   déplacement écran en déplacement local (échec sans effet si transform non inversible).
3. **Hit-test et sélection** :
   - les candidats sont, dans l'ordre : poignée active/sélectionnée, poignées du nœud
     sélectionné, ancres de tous les sous-tracés (du dernier au premier en cas d'égalité),
     puis segment de tracé le plus proche ;
   - un appui simple sur une ancre : remplace la sélection par ce seul nœud (ou ajoute/retire
     de la sélection en mode multi-sélection accessible, voir Android) ; un appui sur le vide
     efface la sélection (sauf si `rubberBand` démarre un cadre) ;
   - un appui simple sur une poignée la rend active pour le glissement suivant ; si le nœud
     n'est pas sélectionné, il le devient ;
   - `showHandles = 0` masque le dessin des poignées et désactive leur hit-test (elles
     restent dans les données et réapparaissent à l'activation) ; les ancres restent visibles.
4. **Déplacement d'une ancre** : un glissement sur une ancre sélectionnée déplace tous les
   nœuds sélectionnés par le même delta (dans le repère local après conversion) ; leurs
   poignées suivent implicitement puisqu'elles sont relatives et ne changent pas. Le tissu
   de segments adjacents se déforme de manière standard (les deux cubiques voisines partagent
   le point). Pendant le glissement :
   - l'overlay local Flutter déplace visuellement ancres/poignées/tracé à chaque événement
     (60 fps sans attendre le cœur) ;
   - les mises à jour de géométrie sont envoyées au cœur au plus une fois par trame (ou par
     `updateVectorLayer` coalescé) ; l'état courant est enregistré dans un geste d'historique
     coalescé (`begin_gesture` au premier déplacement effectif, `update_gesture` à chaque
     appliqué, validation au relâchement) : une seule entrée « Modifier le tracé — <nom> ».
   - Un déplacement inférieur au seuil écran est un appui simple, sans mutation.
5. **Déplacement d'une poignée** : le glissement d'une poignée met à jour `out_handle` ou
   `in_handle` (relatif à l'ancre, sans modifier l'ancre elle-même) :
   - si le nœud est **lisse** (`smooth = true`), la poignée opposée reste colinéaire et de
     même longueur (symétrie par défaut) : si `h` est la poignée déplacée, l'opposée devient
     `−h` (même longueur) — sauf si l'utilisateur a déverrouillé la longueur (action
     « poignées indépendantes » définie par nous, qui conserve la colinéarité mais laisse les
     longueurs distinctes : opposée = `−normalize(h) × longueur_opposée_précédente`) ;
   - si le nœud est **angulaire** (`smooth = false`), seule la poignée déplacée est modifiée ;
     la poignée opposée éventuelle reste inchangée (une poignée nulle peut être créée par le
     glissement) ;
   - une poignée ramenée à une longueur nulle est remise à `None` (poignée supprimée).
   La géométrie des segments adjacents est recalculée en direct ; même mécanique d'overlay
   local + mise à jour coalescée + une entrée d'historique.
6. **Bascule lisse / angulaire** : action sur le ou les nœuds sélectionnés (double-tap sur
   une ancre ou bouton de la barre contextuelle, défini par nous) :
   - **angulaire → lisse** : `smooth = true` ; si le nœud n'a aucune poignée, on calcule la
     tangente à partir des voisins (direction `normalize(P_suivant − P_précédent)`, ou
     `(1, 0)` si nœud isolé) et on crée des poignées symétriques de longueur 12 px bornée au
     tiers des segments adjacents (ou 12 px par défaut, aligné sur `toggle_smooth`) ;
     si des poignées existent déjà, elles sont conservées et alignées colinéaires ; si le nœud
     est une extrémité ouverte, la tangente pointe vers le voisin et la poignée entrante ou
     sortante absente est laissée selon le cas (une seule poignée utile à une extrémité) ;
   - **lisse → angulaire** : `smooth = false` et les poignées entrante/sortante sont
     supprimées (`None`) : le nœud devient un coin net, les segments adjacents deviennent
     des lignes droites vers les nœuds voisins. (Une variante conservant les poignées
     existantes en les rendant indépendantes est possible via l'action « casser la tangente »
     définie par nous : elle met `smooth = false` sans supprimer les poignées.)
   Chaque bascule est une commande unique avec entrée d'historique (pas de geste continu).
7. **Insertion de nœud** : un double-tap sur un segment (ou action « Insérer un nœud » après
   sélection d'un segment) à la distance curviligne/paramétrique la plus proche calcule la
   position `(subpath, segment k, t ∈ [0,1])` par recherche de proximité sur le segment
   cubique (échantillonnage grossier + raffinement par dichotomie de la distance au point,
   tolérance 0,25 px). Le segment cubique est **scindé exactement** par l'algorithme de
   de Casteljau au paramètre `t` : nouveau nœud `N` au point de la courbe ; les poignées des
   deux nœuds encadrants sont ajustées (`out_handle` de A ← `A + (P1 − A)·t`,
   `in_handle` de B ← `B + (P2 − B)·(1−t)`, poignées du nouveau nœud `in = −(P1 − N)·...`
   selon les formules standard de subdivision) de sorte que la courbe résultante reste
   **géométriquement identique** avant insertion. Le nouveau nœud est lisse (`smooth = true`
   sauf si le segment était droit : nœud angulaire sans poignées). Le contrat
   `VectorPath::insert_node(subpath, index, point)` doit être complété par cette variante
   avec paramètre `t` (ou appelée après calcul) ; un index hors bornes est refusé sans
   mutation (`false`). L'insertion est une entrée d'historique.
8. **Suppression de nœud** : action « Supprimer » sur les nœuds sélectionnés (ou touche
   Suppr au clavier) :
   - retirer un nœud d'un sous-tracé laisse les segments voisins se rejoindre directement
     (les poignées restantes du prédécesseur/successeur sont conservées telles quelles) ;
   - retirer un nœud d'un sous-tracé de 2 nœuds supprime le sous-tracé ; d'un sous-tracé
     fermé de 3 nœuds, il reste un sous-tracé ouvert ou fermé à 2 nœuds selon le sens (un
     sous-tracé fermé à 2 nœuds est dégénéré : le sous-tracé est supprimé si < 3 nœuds
     fermés) ;
   - si plus aucun sous-tracé ne subsiste, le calque vectoriel est supprimé de la pile (une
     seule entrée d'historique « Supprimer le tracé — <nom> »), la sélection passe au calque
     voisin ;
   - un index invalide est sans effet (`false`), sans panique.
9. **Sélection élastique (`rubberBand = 1`)** : un glissement commencé dans le vide décrit un
   rectangle écran ; à la fin, tous les nœuds dont le point écran est dans le rectangle (ou
   dont l'ancre est incluse à la tolérance près) sont sélectionnés. Un glissement sur une
   ancre existante déplace la sélection courante ; pour déplacer un seul nœud après une
   sélection multiple, un appui simple sur ce nœud le sélectionne seul. La sélection
   multiple ne montre les poignées que du nœud principal (premier sélectionné) ou de tous si
   `showHandles = 1` (défini : poignées des nœuds sélectionnés affichées, poignées des autres
   nœuds lisses affichées en retrait si aucun sélectionné). La suppression multiple supprime
   tous les nœuds sélectionnés en une seule entrée d'historique.
10. **Overlays** : le calque cible affiche :
    - le tracé (contour fin coloré, éventuellement superposé au rendu réel) ;
    - chaque ancre sous forme de marqueur de taille écran constante (carré pour angulaire,
      losange/cercle pour lisse), avec état sélectionné en surbrillance ;
    - si `showHandles = 1`, pour les nœuds concernés : segments de poignées (lignes reliant
      l'ancre à `point + in_handle` / `point + out_handle`) et poignées rondes ; poignée
      active en surbrillance ;
    - le cadre de sélection élastique pendant le glissement ;
    - les ancres et poignées sont dessinées côté Flutter (taille minimale visuelle 12 dp,
      zone tactile ≥ 48 dp effective via le rayon de hit-test) à partir des données du
      snapshot ; pendant un glissement, l'overlay est mis à jour localement sans attendre une
      trame Rust, puis resynchronisé sur le snapshot à la validation.
11. **Performance** : les opérations de hit-test et de mutation sont O(n) en nombre de nœuds ;
    le rendu de la tuile impactée est invalidé par le delta de boîte englobante ; pendant un
    glissement, seules les tuiles intersectant l'ancienne et la nouvelle boîte du calque
    sont recalculées (ou différées jusqu'au relâchement pour les gros tracés, avec overlay
    local) ; cible 60 fps sur un tracé de 500 nœuds sur viewport tablette. Aucun parcours
    complet des tuiles du document n'est déclenché par trame.

## Cas limites

- Calque sans `vector` (raster, texte, groupe, réglage) ou `path` vide : aucun nœud, aucun
  overlay, geste ignoré ; pas d'entrée d'historique.
- Calque verrouillé : tous les gestes d'édition sont refusés (message discret), aucune
  modification ni entrée d'historique ; l'outil peut sélectionner un autre calque.
- Calque masqué ou opacité 0 : overlays masqués (ou affichés seulement si option de
  visibilité des tracés activée, définie par nous : masqués par défaut) ; pas d'édition à
  l'aveugle.
- Appui sur le vide : désélectionne les nœuds ; aucun changement de calque, pas d'historique.
- Forme paramétrique : un simple clic de sélection ne l'efface pas ; le premier déplacement
  effectif ou la première bascule/insertion/suppression efface `shape` et conserve `path`.
  Undo restaure `shape`.
- Nœud isolé dans un sous-tracé de 1 nœud : déplaçable ; basculer lisse crée des poignées
  `(±12, 0)` ; le supprimer retire le sous-tracé (et le calque s'il n'en reste aucun).
- Poignée déplacée jusqu'à l'ancre : longueur nulle ⇒ poignée supprimée (`None`) ; glisser à
  nouveau depuis une ancre sans poignée ne crée pas de poignée (seule la bascule lisse ou une
  action dédiée en crée) ; le nœud reste angulaire.
- Nœud lisse dont la poignée opposée est nulle (données importées incohérentes) : le
  déplacement d'une poignée la recrée symétriquement.
- Transform de calque avec miroir ou échelle négative : le déplacement écran est converti par
  l'inverse de l'affine linéaire ; les poignées restent correctes visuellement ; une
  transformation non inversible (déterminant nul) rend le hit-test et le déplacement sans
  effet, sans panique.
- Double-tap sur un segment au voisinage d'une ancre : priorité à l'ancre (pas d'insertion) ;
  segment dégénéré (longueur nulle) : insertion ignorée.
- Insertion à `t = 0` ou `t = 1` (sur une ancre) : refusée (pas de doublon de nœud à la même
  position) ; on sélectionne l'ancre existante.
- Suppression de tous les nœuds : calque retiré, sélection voisine ; undo restaure calque,
  nœuds et sélection exactement.
- Tracé à 10 000 nœuds : borné, toutes les opérations restent fluides ou affichent un
  indicateur si le recalcul dépasse le budget ; jamais de blocage indéfini.
- Second doigt pendant un glissement : le geste en cours est annulé et restauré à l'état
  d'avant le geste (aucune entrée d'historique ou entrée annulée), puis pan/zoom ; aucun état
  intermédiaire ne fuit dans le document.
- Perte de focus/interruption pendant un glissement : valide la dernière position connue ou
  annule proprement le geste (défini : valide l'état courant comme un relâchement, une seule
  entrée) ; pas de geste resté ouvert.
- Rotation d'écran : le rayon dp est reconverti avec la nouvelle échelle ; la sélection et
  les overlays sont recalculés sans déformer le tracé.
- Document 1×1 : nœuds aux coordonnées fractionnaires ou bornées au document, pas de division
  par zéro.

## Critères d'acceptation

- [ ] **Édition à 60 fps** : glissement d'ancre et de poignée sur un tracé de 500 nœuds dans
      un viewport tablette à ≥ 60 fps (overlay local, mises à jour cœur ≤ 1 par trame) ;
      aucune trame > 32 ms sur le scénario de référence ; latence input-to-overlay ≤ 50 ms.
- [ ] Hit-test : un appui dans le rayon de 16 dp sélectionne le bon nœud/poignée (priorité
      poignées puis ancres), un appui hors rayon désélectionne ; le rayon reste constant à
      l'écran quel que soit le zoom (32 dp/16 dp testés à échelles 0,25×, 1×, 4×).
- [ ] Déplacement d'ancre : les poignées relatives ne changent pas, le nœud sélectionné suit
      exactement le delta (golden à `1e-4` px près) ; multi-sélection par cadre élastique
      déplace tous les nœuds sélectionnés du même delta.
- [ ] Poignées : nœud lisse ⇒ poignée opposée colinéaire et symétrique (`h_opp = −h`) ; nœud
      angulaire ⇒ seule la poignée tirée change ; longueur nulle ⇒ poignée supprimée.
- [ ] Bascule lisse/angulaire : angulaire → lisse crée des poignées symétriques tangentes aux
      voisins (ou `±12, 0` pour un nœud isolé) ; lisse → angulaire supprime les poignées et
      rend les segments voisins droits ; golden géométrique sur un tracé mixte.
- [ ] Insertion : insertion sur un segment cubique au paramètre `t` produit deux segments dont
      l'échantillonnage coïncide avec la courbe d'origine à ≤ 0,05 px près (subdivision
      exacte) ; refus aux extrémités et sur index invalide ; `insert_node` hors bornes
      renvoie `false`.
- [ ] Suppression : suppression d'un nœud, d'un sous-tracé de 2 nœuds, de tous les nœuds
      (calque retiré) ; index invalide sans effet ; undo restaure exactement nœuds, poignées,
      `shape` éventuelle, calque et sélection.
- [ ] Undo/redo : chaque geste de glissement produit **une seule** entrée coalescée
      « Modifier le tracé — <nom> » ; undo ramène l'état exact antérieur (géométrie bit-à-bit
      au snapshot près, `shape` restaurée le cas échéant) ; redo restitue l'état final ;
      annulation par second doigt sans entrée ni mutation résiduelle.
- [ ] Overlays : tracé, ancres, poignées et cadre élastique affichés conformément à
      `showHandles`/`rubberBand`, rafraîchis localement pendant le glissement et resynchronisés
      sur le snapshot ; aucun pixel de calque calculé en Dart.
- [ ] Calques verrouillés/masqués/non vectoriels : aucun effet, aucune entrée d'historique ;
      forme paramétrique convertie en tracé uniquement à la première mutation effective.
- [ ] Preview et rendu final identiques après édition (même rastérisation) ; `flutter analyze`
      et tests widget verts ; cibles ≥ 48 dp ; TalkBack annonce nœud/poignée sélectionnés.

## Différences assumées

- Les rayons de hit-test généreux (16 dp écran, zone tactile ≥ 48 dp), le double-tap
  d'insertion et la bascule lisse/angulaire par double-tap/bouton sont des adaptations
  tactiles définies par nous ; la référence repose sur des clics souris et raccourcis clavier
  plus fins.
- Le nœud lisse impose par défaut des poignées symétriques (`h_opp = −h`) ; une action
  « poignées indépendantes » permet de conserver la colinéarité avec des longueurs
  distinctes, et « casser la tangente » convertit en angulaire sans effacer les poignées.
  Ces variantes sont propres à notre outil.
- La conversion lisse → angulaire supprime les poignées (coin net) ; la référence peut
  conserver les courbes dans certains cas, mais le comportement retenu est plus prévisible et
  testable.
- L'insertion de nœud scinde exactement la courbe (de Casteljau) au lieu d'ajouter un simple
  point angulaire, afin de ne pas modifier la silhouette existante.
- L'édition est déléguée au cœur Rust (géométrie, historique, rastérisation) ; Flutter ne
  fournit que l'overlay et la capture des gestes, avec resynchronisation sur snapshot à la
  validation. Le rendu GPU n'est pas requis pour M7 (CPU de référence).
- Les tracés édités ne conservent pas de lien paramétrique avec une forme de bibliothèque :
  `shape` est effacée à la première mutation, le tracé devient libre.

## Adaptations Android

- Outil Édition de tracés dans le rail (groupe Vecteur) ; panneau contextuel généré depuis
  `nodes` : interrupteurs « Afficher les poignées » et « Sélection élastique », actions
  « Insérer un nœud », « Supprimer », « Lisse / Angulaire », « Poignées indépendantes » ;
  cibles ≥ 48 dp.
- Sans touche Modifier : la sélection multiple s'obtient par le mode « Sélection élastique »
  (glissement dans le vide) ou par un appui long sur une ancre/poignée pour ajouter/retirer
  de la sélection (défini par nous) ; un appui simple sélectionne un seul élément. Double-tap
  sur une ancre = bascule lisse/angulaire ; double-tap sur un segment = insertion ; double-tap
  sur le vide = désélection. Glissement d'une ancre/poignée = déplacement (si l'appui simple
  n'a pas dépassé le seuil).
- Poignées et ancres dessinées à taille écran constante avec halo de sélection et zones
  tactiles élargies ; retour haptique léger à la saisie d'un nœud, à la bascule et à
  l'insertion. Un second doigt annule le glissement en cours (restauration exacte) et passe
  en pan/zoom.
- Mode tablette : overlays et panneau contextuel redimensionnés, mêmes cibles ; TalkBack
  annonce le nœud sélectionné (« Nœud 3 sur 12, lisse, sélectionné »), les actions et le
  résultat des bascules. Gestion propre de la rotation et des interruptions système.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M7 | Contrats posés — implémentation et validation en cours | `core/pixelity-core/src/vector.rs` (`PathNode`, `VectorPath::move_node`, `insert_node`, `remove_node`, `toggle_smooth`, `hit_test_fill`, `sample_at`) ; `ui/lib/domain/catalog.dart` (outil `nodes`) ; `ui/lib/domain/session.dart` (`updateVectorLayer`), `ui/lib/data/mock_session.dart` (historique « Modifier le tracé — <nom> ») ; `docs/ARCHITECTURE.md` §3.2/§3.3/§7.2/§9. Restent à implémenter le hit-test écran, le déplacement ancres/poignées, la subdivision de Casteljau, les overlays interactifs, la coalescence d'historique et le test de performance 60 fps. |
