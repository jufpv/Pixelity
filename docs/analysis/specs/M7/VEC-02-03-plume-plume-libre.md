# VEC-02 / VEC-03 — Plume et plume libre

- Statut : implémenté (jalon M7 en cours d'implémentation)
- Domaine : vecteur
- Cible : VEC-02 V1 ; VEC-03 V2
- Jalon : M7

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:pen — https://support.apple.com/guide/pixelmator-pro/pix772c60322/mac | 2026-12-14 | Guide v5.0 : outil Plume créant des points angulaires par clic et des points lisses par glissement avec poignées, fermeture du tracé sur le premier point ou terminaison ouverte, modes Forme/Tracé/Pixels, réglages de remplissage et de contour (reformulé). |
| SRC-02 | G:freeform-pen — https://support.apple.com/guide/pixelmator-pro/pix6d86d460f/mac | 2026-12-14 | Guide v5.0 : plume libre suivant le geste pour créer une forme ou un tracé lissé, curseur de lissage et modes de sortie (reformulé). |
| SRC-03 | G:edit-paths — https://support.apple.com/guide/pixelmator-pro/pix96f612bcc/mac | 2026-12-14 | Guide v5.0 : les tracés créés par la plume peuvent être édités ensuite au niveau des nœuds et poignées (reformulé). |
| SRC-04 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Outils `pen` (« Plume », raccourci P) et `freePen` (« Plume libre », raccourci P). Options `pen` : `mode` [Forme, Tracé, Pixels], `fill` couleur, `stroke` couleur, `strokeWidth` 0..100 px (défaut 0). Options `freePen` : `smoothing` « Lissage » 0..1 (défaut 0,5, pas 0,01), `mode` [Forme, Tracé, Pixels]. |
| SRC-05 | `core/pixelity-core/src/vector.rs` | 2026-12-14 | Types `Vec2`, `PathNode { point, in_handle, out_handle, smooth }`, `PathNode::corner`, `PathNode::smooth`, `Subpath { nodes, closed }`, `VectorPath`, `Fill`, `PathStroke`, `VectorData`. Poignées stockées **relatives** à l'ancre. |
| SRC-06 | `ui/lib/domain/models.dart`, `ui/lib/domain/session.dart`, `ui/lib/data/mock_session.dart` | 2026-12-14 | Miroir Dart `PathNodeData`, `SubpathData`, `VectorPathData`, `VectorData`, `addVectorLayer`, `updateVectorLayer` ; entrée d'historique « Modifier le tracé — <nom> » / « Forme — <nom> ». |
| SRC-07 | `core/pixelity-render-cpu/src/vector.rs`, `core/pixelity-core/src/paint.rs`, `docs/ARCHITECTURE.md` §3.3, §7.3, `docs/PLAN.md` §5 (M7), §6 | 2026-12-14 | Rastérisation vectorielle et mode Pixels (pipeline pinceau/tuiles M4) ; 60 fps pour les gestes, `cosmic-text`/`swash`/`lyon`/`tiny-skia` pour texte et vecteur. |
| SRC-08 | `docs/FEATURES.md` §9 (VEC-02, VEC-03) | 2026-12-14 | Plume (points angulaires et lisses) V1 ; plume libre V2 ; bibliothèque et comportements propres, aucune capture propriétaire. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Dessiner à main levée des tracés vectoriels propres : la Plume pose des nœuds angulaires ou
lisses au doigt et construit des segments de Bézier précis, la Plume libre échantillonne un
geste continu et le lisse en courbe éditable, avec au choix une sortie calque vectoriel
(Forme ou Tracé) ou une sortie peinte en pixels sur le calque raster actif.

## Comportement attendu

- Entrées : outil `pen` ou `freePen` actif ; événements pointeur (doigt/stylet) en coordonnées
  document (converties par la vue) ; contrôles du catalogue (`mode`, `smoothing`, `fill`,
  `stroke`, `strokeWidth`) ; couleur d'avant-plan ; calque sélectionné ; calque actif pour le
  mode Pixels ; état de la vue.
- Sorties :
  - **mode Forme** : calque `LayerKind::Vector` avec `VectorData { shape: None, path, fill,
    stroke, fill_rule: NonZero }` ; le tracé est fermé et rempli avec `fill` (couleur opaque
    ou alpha 0 ⇒ `fill = None`), contour éventuel avec `stroke`/`strokeWidth`.
  - **mode Tracé** : calque `LayerKind::Vector` avec `VectorData { shape: None, path, fill:
    None (ou fill si fourni explicitement), stroke, fill_rule: NonZero }` ; un tracé ouvert est
    autorisé (contour seul). Le tracé reste éditable nœud par nœud (VEC-04).
  - **mode Pixels** : trace rastérisée dans le calque raster actif (ou un nouveau calque raster
    si aucun calque raster n'est sélectionné), via le pipeline de trait M4 (tuiles 256²,
    couleur d'avant-plan, épaisseur/remplissage de l'outil) ; aucune géométrie vectorielle
    n'est créée.
- Non destructif : oui en modes Forme/Tracé — la géométrie est stockée en nœuds et poignées,
  aucune tuile n'est réécrite avant rastérisation à la demande ; le mode Pixels est destructif
  pour le calque raster cible, mais réversible par l'historique.
- Interaction avec : historique (une seule entrée par tracé validé ou par geste de plume
  libre en mode Pixels ; l'aperçu en cours n'est jamais dans l'historique), sélection (le
  nouveau calque vectoriel est inséré au-dessus du calque sélectionné et sélectionné),
  styles de calque (LYR-08), annulation de geste par second doigt (M4), outil Édition de
  tracés (VEC-04) qui relit les nœuds produits, masques et transformations une fois le calque
  créé.

## Paramètres

### Contrôles des outils (`catalog.dart`)

| Outil | Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|---|
| `pen` | `mode` | choix | Forme, Tracé, Pixels | Forme | — | — | Détermine le type de sortie du tracé. |
| `pen` | `fill` | couleur | RGBA8 | transparent `0x00000000` | — | — | Remplissage en mode Forme ; alpha 0 ⇒ pas de remplissage. |
| `pen` | `stroke` | couleur | RGBA8 | couleur de contour courante | — | — | Contour du tracé. |
| `pen` | `strokeWidth` | curseur | 0..100 | 0 | 1 | px | `0` ⇒ pas de contour ; en mode Tracé, une épaisseur de 0 est remplacée par 1 px à la création pour rester visible (défini par nous). |
| `freePen` | `smoothing` | curseur | 0..1 | 0,5 | 0,01 | — | 0 = polyligne angulaire fidèle aux points ; 1 = lissage maximal. |
| `freePen` | `mode` | choix | Forme, Tracé, Pixels | Forme | — | — | Même sémantique que `pen.mode`. |

La Plume libre n'expose pas de contrôles `fill`/`stroke`/`strokeWidth` dans le catalogue :
elle **réutilise les valeurs partagées de la Plume** (`pen.fill`, `pen.stroke`,
`pen.strokeWidth`, mémorisées dans le magasin d'options de l'outil) ; en mode Tracé sans
contour défini, elle utilise la couleur d'avant-plan et une épaisseur de 2 px (défini par
nous).

### Paramètres d'interaction (définis par nous)

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| Seuil de glissement clic→poignée | dp écran | ≥ 4 | 4 | Sur un clic de la Plume, un déplacement inférieur crée un nœud angulaire ; au-delà, un nœud lisse avec poignées. Conversion en px document via l'échelle de vue. |
| Rayon de capture de fermeture | dp écran | 12..24 | 16 | Un appui sur le premier nœud dans ce rayon (ou à moins de 16 dp du tracé) referme le tracé. Cible tactile ≥ 48 dp effective autour de la première ancre. |
| Distance minimale entre échantillons | px document | ≥ 0,5 | 1,0 | Filtrage des points trop proches en Plume libre (équivalent écran adapté : `max(0,5 ; 1 / échelle)`). |
| Tolérance de simplification | px document | 0,25..4 | `0,5 + 3,5 × smoothing` | Ramer-Douglas-Peucker appliqué aux échantillons lissés. |
| Nombre maximal de nœuds par tracé | entier | 1..10 000 | 10 000 | Au-delà, les segments supplémentaires sont fusionnés ou le geste est terminé ; borne de sécurité mémoire. |
| Nombre maximal d'échantillons bruts | entier | 1..200 000 | 100 000 | Au-delà, sous-échantillonnage régulier à la volée. |
| Durée maximale d'un tracé ouvert | secondes | 0..300 | 300 | Terminaison automatique en tracé ouvert au-delà (définie par nous). |

## Algorithme de référence

Défini par nous à partir des comportements documentés (clics/glissements, fermeture,
lissage) ; aucune formule publique n'est disponible.

### Plume (VEC-02)

1. **Machine à états** : l'outil gère un brouillon `Draft { nodes: Vec<PathNode>, closed:
   bool, pointer_down: bool, active_node: Option<usize> }`, côté cœur (ou état de session
   sérialisable), jamais dans Flutter pour la décision de géométrie. Un événement `down`
   sur le canevas :
   - si le brouillon est vide : crée le premier nœud à `P` (angulaire par défaut) et l'ajoute ;
   - si `P` est à l'intérieur du rayon de capture du **premier nœud** et que le brouillon
     contient ≥ 2 nœuds : referme le tracé (`closed = true`) et le valide ;
   - si `P` est à l'intérieur du rayon de capture d'un nœud existant de la fin du tracé (ou
     d'un nœud quelconque) : clique sur un nœud intermédiaire interdit en création simple
     (ignoré, pas de nouveau nœud) ;
   - sinon : ajoute un nouveau nœud angulaire à `P` en fin de sous-tracé.
2. **Glissement de création de poignées** : pendant l'appui sur un nouveau nœud, si le pointeur
   s'éloigne de plus du seuil écran, le nœud en cours devient **lisse** :
   `out_handle = pointeur − ancre`, `in_handle = −out_handle`, `smooth = true`. Au relâchement,
   la poignée est figée ; si le pointeur revient sous le seuil, le nœud reste angulaire sans
   poignées. Les poignées sont strictement symétriques à la création par la Plume (la
   dissymétrie est réservée à l'édition VEC-04).
3. **Segments** : entre deux nœuds consécutifs `A` et `B`, le segment est une cubique de Bézier
   dont les points de contrôle sont `A + A.out_handle` (si présent, sinon `A.point`) et
   `B + B.in_handle` (si présent, sinon `B.point`). Un segment entre deux nœuds angulaires est
   donc une droite. Le sous-tracé fermé ajoute un segment du dernier nœud au premier (avec les
   poignées entrante du premier et sortante du dernier).
4. **Aperçu** : à chaque déplacement du pointeur, un segment d'aperçu du dernier nœud au
   pointeur (cubique si poignée active, droite sinon) est dessiné par l'overlay Flutter ; les
   nœuds déjà posés sont affichés sous forme de petits carrés/ronds discrets. Aucun calque
   n'est créé tant que le tracé n'est pas validé.
5. **Terminaison** :
   - **fermeture** : clic dans le rayon de capture du premier nœud (≥ 2 nœuds) ⇒ `closed =
     true` et validation ;
   - **terminaison ouverte** : double-tap sur le canevas, validation depuis la barre contextuelle
     (« Terminer »), changement d'outil, perte de focus système ou appui sur la touche
     Entrée/clavier ⇒ `closed = false` et validation. Un tracé ouvert à 1 nœud est ignoré
     (aucun calque) ; un tracé à 2 nœuds ou plus est conservé comme ligne ou courbe ouverte
     (rempli uniquement en mode Forme si `fill` est défini et ≥ 3 nœuds, sinon contour seul) ;
   - **annulation** : action « Annuler le dernier nœud » (retire le dernier nœud du brouillon,
     ou revient au nœud précédent) ; action « Annuler le tracé » ou second doigt ⇒ brouillon
     jeté sans entrée d'historique. Si le brouillon était vide, « Annuler » est sans effet.
6. **Validation et modes** :
   - Mode **Forme** : si le tracé est ouvert et compte ≥ 3 nœuds, il est refermé
     implicitement (`closed = true`) pour produire une forme remplie ; s'il compte 1 ou 2
     nœuds, il est refusé en mode Forme (message discret « Un tracé fermé nécessite au moins
     3 points ») sauf si un contour seul est défini, auquel cas un calque Tracé est créé.
   - Mode **Tracé** : le tracé est conservé tel quel (ouvert ou fermé), avec contour ; si
     `strokeWidth == 0`, épaisseur forcée à 1 px pour la visibilité.
   - Mode **Pixels** : le tracé (fermé ou ouvert) est rastérisé/aplati en polyline puis peint
     par le moteur de pinceau M4 dans le calque raster cible avec la couleur de remplissage
     (fermé, remplissage de polygone) ou de contour (épaisseur `strokeWidth`, défaut 2 px) ;
     une seule entrée d'historique « Plume — Pixels » (ou une entrée par trait si le pipeline
     M4 le requiert, mais coalescée en une validation). Aucun nœud n'est conservé.
   - Création du calque : identifiant `l-<séquence>`, nom « Tracé » ou « Forme », inséré
     au-dessus du calque sélectionné au même `depth`, sélectionné. Entrée d'historique unique
     « Plume — Forme » / « Plume — Tracé » / « Plume — Pixels ».

### Plume libre (VEC-03)

1. **Échantillonnage** : au `down`, démarrer la liste `S = [P0]` en coordonnées document. À
   chaque événement de déplacement, ajouter `P` si `distance(P, dernier point retenu) ≥
   distance_minimale` (sinon ignorer ou moyenner avec le dernier point pour réduire le
   bruit) ; les événements sont traités dans l'ordre et coalescés côté UI à la fréquence des
   trames (≤ 120 Hz, sans perte du dernier point au relâchement). Les coordonnées sont bornées
   au canevas sans déformer le geste. Le stylet transmet sa pression mais l'épaisseur de la
   plume libre est constante (pas de modulation de pression en M7, définie par nous).
2. **Clôture** : si le dernier point est à moins du rayon de capture du premier point (12 dp
   écran) et que le geste compte ≥ 3 points, le geste est marqué fermé ; en mode Forme, un
   geste non refermé est implicitement fermé au relâchement (segment droit du dernier au
   premier point).
3. **Lissage et simplification** :
   - `smoothing` ∈ [0, 1] est utilisé à la fois pour la tolérance RDP et pour la tension des
     poignées. On applique d'abord un filtre de moyenne mobile centré d'une fenêtre `k` sur
     les points bruts (`k = 1 + 2·round(2·smoothing)` points, extrémités conservées), uniquement
     pour `smoothing > 0` ;
   - simplification Ramer-Douglas-Peucker de tolérance
     `ε = 0,5 + 3,5 × smoothing` pixels document (en dessous de 0,5 px pour `smoothing = 0`, la
     polyligne reste fidèle aux échantillons) ; les points retenus deviennent les nœuds du
     tracé. Si moins de 2 nœuds subsistent, le geste est ignoré (sauf mode Pixels où un point
     produit un point/tampon si le moteur le permet) ;
   - courbe : pour `smoothing = 0`, tous les nœuds sont angulaires sans poignées (polyligne
     exacte) ; pour `smoothing > 0`, chaque nœud intérieur `P_i` reçoit des poignées
     colinéaires de direction tangente `t_i = normalize(P_{i+1} − P_{i−1})` et de longueur
     `(smoothing × |P_{i+1} − P_{i−1}| / 6)` (bornée par la longueur des segments adjacents
     pour éviter les boucles : `min(longueur/3, ...)`). Les nœuds extérieurs d'un tracé ouvert
     ont une poignée orientée vers le nœud voisin de longueur `smoothing × |P_1 − P_0| / 3`
     (nulle si `smoothing = 0`) ; sur un tracé fermé, chaque nœud est intérieur avec voisins
     circulaires. Les nœuds lisses ont `smooth = true`, poignée entrante = `−t_i·L_i`,
     sortante = `+t_i·L_i` (relatives).
   - Les segments résultants sont des cubiques de Bézier utilisant ces poignées (équivalent à
     une spline de Catmull-Rom cubique bornée). La courbe passe exactement par tous les nœuds
     retenus et reste dans l'enveloppe convexe des poignées.
4. **Modes** : mêmes règles de sortie que la Plume :
   - **Forme** : calque vectoriel fermé et rempli (fermeture implicite si besoin) ;
   - **Tracé** : calque vectoriel ouvert ou fermé avec contour (éditable VEC-04) ;
   - **Pixels** : aplatissement de la courbe (tolérance 0,25 px), remplissage/contour dans le
     calque raster cible via le moteur de peinture, sans calque vectoriel. En mode Pixels, le
     lissage s'applique avant rastérisation pour obtenir un bord propre ; une seule entrée
     d'historique « Plume libre — Pixels ».
5. **Aperçu** : pendant le geste, l'overlay Flutter trace la polyligne brute ou lissée locale
   (selon un échantillonnage identique côté cœur pour la validation) sans attendre la
   rasterisation, à 60 fps ; le résultat validé vient du cœur. En mode Pixels, le trait peut
   être envoyé progressivement au pipeline M4 (`begin_stroke`/`update_stroke`/`end_stroke`)
   comme un trait de pinceau, avec les mêmes garanties d'annulation.
6. **Historique** : une seule entrée par geste validé (Plume libre ou Plume), jamais par
   échantillon ; le brouillon en cours n'apparaît pas dans la pile. Undo retire le calque créé
   (ou restaure les pixels du calque raster en mode Pixels) ; redo restitue exactement le même
   calque/tracé. L'état de sélection est restauré avec le calque.

## Cas limites

- Clic simple répété au même point : le premier clic crée un nœud ; un second clic à moins du
  seuil de glissement sur le même point est ignoré (pas de nœud dupliqué superflu) ou remplace
  le nœud en cours sans créer de segment nul.
- Fermeture sur le premier nœud avec exactement 2 nœuds : un segment aller-retour dégénéré est
  refusé (minimum 3 nœuds pour une forme fermée) ; le tracé reste ouvert ou est annulé selon
  l'action.
- Glissement de poignée nul ou colinéaire aux voisins : nœud conservé tel quel, poignées
  nulles acceptées, pas de division par zéro dans les tangentes (longueur nulle ⇒ poignée
  nulle).
- Plume libre avec un seul point (tap) : en mode Pixels, un point/tampon est produit si
  l'outil pinceau le permet ; en modes Forme/Tracé, geste ignoré sans entrée d'historique ni
  message bloquant.
- Geste très court (< 2 nœuds après simplification) : ignoré en modes Forme/Tracé.
- Geste très long : seuil de 10 000 nœuds et 100 000 échantillons ; au-delà, sous-
  échantillonnage ou terminaison automatique ; pas de dépassement mémoire ni de blocage UI.
- Second doigt pendant la pose ou la plume libre : le brouillon en cours est annulé sans
  entrée d'historique (ou le trait Pixels est annulé par le mécanisme M4) et la vue passe en
  pan/zoom.
- Perte de focus, rotation d'écran ou interruption système : termine le tracé ouvert de façon
  déterministe (validation comme terminaison ouverte) ou l'annule si le geste n'a pas encore
  produit de nœud ; jamais d'état zombie.
- Mode Forme avec `fill` transparent et `strokeWidth = 0` : calque créé mais invisible ; un
  avertissement discret est permissible ; pas de suppression automatique.
- Mode Pixels sans calque raster : un nouveau calque raster transparent est créé au-dessus du
  calque sélectionné et sélectionné avant peinture ; l'historique reste une seule entrée.
- Calque cible verrouillé en mode Pixels : création d'un nouveau calque raster au-dessus plutôt
  que d'écrire dans le calque verrouillé.
- Plume libre sur document 1×1 ou bord du canevas : coordonnées bornées, un point unique peut
  suffire en Pixels, refus en Forme/Tracé.
- `mode` ou `smoothing` hors bornes / non finis : valeurs bornées à leur plage, `smoothing`
  non fini ramené à 0,5.
- Annulation (« Annuler le dernier nœud ») répétée jusqu'à vider le brouillon : aucun calque
  ni entrée d'historique ; l'outil reste en attente d'un nouveau tracé.

## Critères d'acceptation

- [ ] Plume : clics successifs produisent des nœuds angulaires sans poignées ; clic + glissement
      produit un nœud lisse avec `in_handle = −out_handle` (symétrie exacte) ; golden
      géométrique sur un tracé mêlant clics, glissements et fermeture.
- [ ] Fermeture par appui sur le premier nœud dans le rayon de capture (16 dp écran) : le
      sous-tracé est fermé, le nombre de nœuds est inchangé, une seule entrée d'historique
      « Plume — Forme/Tracé » ; la terminaison ouverte (double-tap, bouton Terminer, changement
      d'outil) produit un sous-tracé ouvert.
- [ ] Plume libre : pour `smoothing = 0`, le tracé est une polyligne angulaire passant par les
      points simplifiés ; pour `smoothing = 1`, une courbe cubique lisse passant exactement par
      les nœuds retenus, sans boucle, avec dépassement borné par l'enveloppe des poignées
      (golden sur gestes synthétiques, dont un cercle tracé à la main).
- [ ] Modes Forme/Tracé/Pixels : sortie conforme (calque vectoriel fermé rempli / calque
      vectoriel avec contour ouvert ou fermé / pixels sur calque raster sans calque vectoriel),
      noms et entrées d'historique attendus.
- [ ] Annulation : « Annuler le dernier nœud » retire exactement le dernier nœud ; « Annuler le
      tracé » et le second doigt ne laissent aucune entrée d'historique ; undo après validation
      restaure exactement l'état antérieur (pile, sélection, calque/ pixels) ; redo restitue
      le résultat à l'identique.
- [ ] Aperçu en cours à ≥ 60 fps (overlay local Flutter, aucun calcul de pixel de calque en
      Dart) ; en Plume libre, capture des échantillons à ≤ 120 Hz sans perte du dernier point ;
      latence input-to-overlay ≤ 50 ms sur appareil cible.
- [ ] Rendu CPU des tracés validés : remplissage et contour anticrénelés identiques en preview
      et en export ; golden pixel-exact sur un tracé de référence (courbe + ligne + fermeture).
- [ ] Modes Pixels : traits peints identiques au pipeline pinceau M4 (mêmes tuiles, même
      historique), aucune fuite de géométrie vectorielle.
- [ ] Plume libre : gestes courts/longs, bord du canevas, document 1×1 et second doigt
      n'occasionnent ni panique ni entrée d'historique fantôme ; `flutter analyze` et tests
      widget verts ; cibles ≥ 48 dp.

## Différences assumées

- Les formules de lissage de la Plume libre (moyenne mobile, Ramer-Douglas-Peucker avec
  `ε = 0,5 + 3,5 × smoothing`, tangentes Catmull-Rom bornées) sont **définies par nous** : la
  référence documente un réglage de lissage et un rendu lissé, pas l'algorithme exact.
- La Plume crée des poignées symétriques alignées sur le glissement, et la fermeture se fait
  dans un rayon tactile de 16 dp (avec retour visuel de capture) plutôt qu'un ciblage souris
  au pixel près.
- La Plume libre ne module pas l'épaisseur par la pression du stylet en M7 : un tracé
  vectoriel garde une épaisseur constante ; une modulation par pression pourra être étudiée
  ultérieurement en mode Pixels via le pinceau. Aucune sensibilité à l'inclinaison n'est
  utilisée pour la géométrie.
- La Plume libre réutilise les couleurs/épaisseur partagées de la Plume faute de contrôles
  dédiés dans le catalogue ; la terminaison ouverte se fait par double-tap ou action
  explicite, plus adaptée au tactile que la touche Entrée/macOS.
- En mode Forme, un tracé ouvert de moins de 3 nœuds est refusé (ou converti en tracé si un
  contour est défini) pour ne pas créer de polygone dégénéré.
- Le mode Pixels utilise notre pipeline de peinture M4 (tuiles, historique, annulation) et
  n'introduit aucun moteur de rendu distinct.

## Adaptations Android

- Outils Plume et Plume libre accessibles depuis le rail (groupe Vecteur, même emplacement
  contextuel que M4) ; panneau contextuel généré par descripteurs : mode segmenté
  Forme/Tracé/Pixels, couleurs remplissage/contour (pastilles ≥ 48 dp), curseur Épaisseur
  0..100 px, curseur Lissage 0..1 pour la Plume libre ; indicateur de mode actif dans le rail.
- Un doigt/stylet dessine ; deux doigts annulent le brouillon et passent en pan/zoom. Le
  double-tap termine un tracé ouvert ; un bouton « Terminer » (≥ 48 dp) et un bouton
  « Annuler le dernier nœud » sont disponibles dans la barre contextuelle pendant un tracé
  ouvert. Le premier nœud affiche un halo lorsque le doigt entre dans le rayon de fermeture,
  avec retour haptique léger à la fermeture.
- Mode tablette : panneau contextuel et canevas redimensionnés, même ergonomie ; rotation ou
  redimensionnement pendant un tracé en cours termine proprement le brouillon avant de
  recalculer la vue. TalkBack annonce le mode, l'état du brouillon (nombre de nœuds) et les
  actions disponibles.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M7 | Contrats posés — implémentation et validation en cours | `core/pixelity-core/src/vector.rs` (`PathNode::corner`, `PathNode::smooth`, `Subpath`, `VectorPath`) ; `core/pixelity-render-cpu/src/vector.rs` (`rasterize_vector_tile`) ; `ui/lib/domain/catalog.dart` (outils `pen`, `freePen` et options) ; `ui/lib/domain/session.dart` (`addVectorLayer`, `updateVectorLayer`), `ui/lib/data/mock_session.dart` (historique). Restent à implémenter la machine à états Plume/Plume libre, le lissage, le mode Pixels et les tests de gestes/goldens. |
