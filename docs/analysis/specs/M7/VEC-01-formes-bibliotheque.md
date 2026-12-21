# VEC-01 — Formes prêtes à l'emploi (bibliothèque propre)

- Statut : implémenté (jalon M7 en cours d'implémentation)
- Domaine : vecteur
- Cible : V1
- Jalon : M7

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:shapes-collections — https://support.apple.com/guide/pixelmator-pro/pix64860ef0d/mac | 2026-12-14 | Guide v5.0 : galerie de formes prêtes à l'emploi classées par catégories, insertion par glissement et personnalisation des formes (reformulé). |
| SRC-02 | G:pen — https://support.apple.com/guide/pixelmator-pro/pix772c60322/mac | 2026-12-14 | Guide v5.0 : forme et tracé créés avec l'outil Plume, mode Forme/Tracé/Pixels, remplissage et contour (reformulé). |
| SRC-03 | G:edit-paths — https://support.apple.com/guide/pixelmator-pro/pix96f612bcc/mac | 2026-12-14 | Guide v5.0 : édition ultérieure des nœuds d'une forme vectorielle, conversion d'une forme en tracé éditable (reformulé). |
| SRC-04 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Outil `shape` (« Forme », groupe Vecteur, raccourci U) : `fill`, `stroke`, `strokeWidth` 0..40 px (défaut 0), `cornerRadius` « Arrondi » 0..100 px (défaut 0). Liste `shapes` de 18 `ShapeSpec` illustratifs (Rectangle, Rectangle arrondi, Ellipse, Polygone, Étoile, Triangle, Cœur, Flèche, Ligne, Anneau, Arc, Vague, Bulle, Engrenage, Croix, Goutte, Pétale, Blob). |
| SRC-05 | `core/pixelity-core/src/vector.rs` | 2026-12-14 | Contrat `ShapeKind` (10 variantes et libellés stables `rectangle`, `roundedRectangle`, `ellipse`, `line`, `triangle`, `diamond`, `pentagon`, `star`, `arrow`, `heart`, `ALL`), `ShapeGeometry { kind, rect, corner_radius, sides, inner_ratio }`, `to_path()`, `VectorData { shape, path, fill, stroke, fill_rule }`. |
| SRC-06 | `core/pixelity-render-cpu/src/vector.rs` | 2026-12-14 | Contrat `rasterize_vector_tile(&VectorData, TileId, doc_width, doc_height)` : rastérisation remplissage + contour d'un calque vectoriel. |
| SRC-07 | `ui/lib/domain/models.dart`, `ui/lib/domain/session.dart`, `ui/lib/data/mock_session.dart` | 2026-12-14 | Miroir Dart `ShapeGeometryData`, `VectorData`, `addVectorLayer` / `updateVectorLayer` ; noms de calque par défaut issus du `switch` sur `shape.kind` dans `MockSession` ; entrée d'historique « Forme — <nom> ». |
| SRC-08 | `docs/FEATURES.md` §9 (VEC-01), `docs/PLAN.md` §5 (M7) et §6, `docs/ARCHITECTURE.md` §3.1, §7.3, §9 | 2026-12-14 | Formes prêtes à l'emploi, cible V1, bibliothèque propre ; rendu vectoriel CPU déterministe (`tiny-skia`/`lyon`), 60 fps d'interaction, non destructif par défaut. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Insérer rapidement des formes géométriques communes sans dessiner chaque sommet à la main,
tout en conservant des paramètres éditables (boîte englobante, arrondi, nombre de côtés, ratio
d'étoile) et un résultat vectoriel non destructif convertible en tracé de Bézier.

## Comportement attendu

- Entrées : outil Forme actif, forme choisie dans la bibliothèque propre (10 formes), geste de
  glissement sur le canevas produisant un rectangle en coordonnées document, valeurs des
  contrôles `fill`, `stroke`, `strokeWidth`, `cornerRadius` et paramètres propres à la forme
  (`sides`, `inner_ratio`) ; calque sélectionné et son `depth` ; transformation de vue pour la
  conversion des seuils écran → document.
- Sorties : nouveau calque `LayerKind::Vector` inséré au-dessus du calque sélectionné (ou en
  tête de pile si aucun calque n'est sélectionné), sélectionné à la fin du geste, portant
  `VectorData { shape: Some(ShapeGeometry), path: VectorPath::from_shape(shape), fill, stroke,
  fill_rule: NonZero }`. Le nom du calque reprend le libellé français de la forme
  (« Rectangle », « Rectangle arrondi », « Ellipse », « Ligne », « Triangle », « Losange »,
  « Pentagone », « Étoile », « Flèche », « Cœur »).
- Non destructif : oui — la forme paramétrique est conservée dans `VectorData.shape` ; le tracé
  résolu `VectorData.path` n'est qu'un cache dérivé. Modifier `corner_radius`, `sides` ou
  `inner_ratio` recalcule `path` sans toucher aux autres calques. Une édition de nœuds (VEC-04)
  ou une opération booléenne (VEC-05) efface `shape` et ne conserve que le tracé libre.
- Interaction avec : historique (une entrée « Forme — <nom> », icône `category_outlined`),
  transformation de calque (LYR-16 : s'applique au rendu du chemin, pas aux paramètres de la
  forme), styles de calque (LYR-08, appliqués après le rendu du contenu), panneau Styles,
  export/format natif (M6/M7, les données `vector` sont sérialisées), rendu CPU par tuiles
  (rasterisation 256²), pile de calques et verrouillage (un calque verrouillé ne peut pas être
  transformé en nœuds, mais sa forme reste rendue).

## Paramètres

### Bibliothèque propre (10 formes)

| Forme (`ShapeKind`) | Libellé stable | Fermée | Paramètres propres | Construction |
|---|---|---|---|---|
| `Rectangle` | `rectangle` | oui | — | 4 nœuds angulaires aux coins du rectangle. |
| `RoundedRectangle` | `roundedRectangle` | oui | `corner_radius` | 8 nœuds ; arcs de coin cubiques de constante `κ = 0,55228475` ; `corner_radius = 0` ⇒ rectangle simple. |
| `Ellipse` | `ellipse` | oui | — | 4 nœuds lisses aux extrémités des axes, poignées cubiques de constante `κ`. |
| `Line` | `line` | non | — | 2 nœuds angulaires, de `(x, y)` à `(x + w, y + h)` (diagonale du rectangle de glissement). |
| `Triangle` | `triangle` | oui | — | Triangle isocèle : sommet au milieu du bord haut, base sur le bord bas. |
| `Diamond` | `diamond` | oui | — | 4 nœuds angulaires aux milieux des quatre côtés du rectangle. |
| `Pentagon` | `pentagon` | oui | `sides` | Polygone régulier inscrit dans le rectangle, `sides` nœuds angulaires, premier sommet en haut. |
| `Star` | `star` | oui | `sides`, `inner_ratio` | Étoile à `sides` branches alternant rayon externe et rayon interne `inner_ratio`, premier sommet en haut. |
| `Arrow` | `arrow` | oui | — | Flèche orientée vers la droite : hampe de hauteur `0,5·h` et de longueur `0,6·w`, pointe pleine hauteur sur les `0,4·w` restants (7 nœuds). |
| `Heart` | `heart` | oui | — | Cœur symétrique en courbes cubiques (4 nœuds lisses : pointe basse, sommets gauche/droit, creux haut), normalisé pour toucher exactement les 4 bords du rectangle. |

### Paramètres de géométrie (`ShapeGeometry`)

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `rect.x`, `rect.y` | flottant | document | 0 | — | px | Coin haut-gauche de la boîte englobante, issu du glissement normalisé. |
| `rect.width`, `rect.height` | flottant | `> 0` | — | — | px | Dimensions positives ; le glissement est normalisé (`min`/`max` des extrémités). |
| `corner_radius` | flottant | `0..min(w,h)/2` | 0 | 1 | px | Borné à la moitié du petit côté ; contrôle catalogue 0..100 px. |
| `sides` | entier | `3..20` | 5 | 1 | — | Nombre de côtés du polygone ou de branches de l'étoile. |
| `inner_ratio` | flottant | `0,05..0,95` | 0,5 | 0,01 | — | Rapport rayon interne / rayon externe de l'étoile. |

### Contrôles de l'outil (`shape` dans `catalog.dart`)

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `fill` | couleur | RGBA8 | transparent `0x00000000` | — | — | Remplissage du calque (`Fill::Solid`) ; si alpha 0, `fill = None`. |
| `stroke` | couleur | RGBA8 | couleur de contour courante | — | — | Contour (`PathStroke`, extrémité `Butt`, jonction `Miter`, sans tirets). |
| `strokeWidth` | curseur | 0..40 | 0 | 1 | px | `0` ⇒ `stroke = None`. |
| `cornerRadius` | curseur | 0..100 | 0 | 1 | px | Appliqué au rectangle arrondi (et ignoré pour les autres formes, ou converti en rayon si la forme le permet). |

### Paramètres d'interaction (définis par nous)

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| Seuil de glissement | dp écran | `≥ 2` | 2 | En dessous, le geste est un appui simple. |
| Taille par défaut sur appui simple | px document | `100 × 100` | 100 | Forme centrée sur le point touché (rayon 50 px), sauf Ligne (`100 × 0` ou 100 px de long horizontale). |
| Contrainte de proportions | règle | optionnelle | inactive | Un appui long pendant le glissement force un carré (ou cercle pour l'ellipse) centré sur le point de départ ; définie par nous pour le tactile. |
| Tolérance de sur-échantillonnage du rendu | px | 4×4 MSAA | 4×4 | Anticrénelage du remplissage et du contour lors de la rastérisation (ou équivalent analytique de `tiny-skia`). |

## Algorithme de référence

Défini par nous : la référence documente l'usage d'une bibliothèque de formes et leur
personnalisation, pas les formules de construction ; les formules ci-dessous sont notre
propriété géométrique, testable sur des formes synthétiques.

1. **Normalisation du geste** : au début du glissement, mémoriser le point document `P0`
   (converti depuis l'écran par la vue). Pendant le glissement, `P1` est le point courant borné
   au canevas (`x ∈ [0, largeur_document]`, `y ∈ [0, hauteur_document]`). Le rectangle de
   glissement est `x = min(P0.x, P1.x)`, `y = min(P0.y, P1.y)`, `w = |P1.x − P0.x|`,
   `h = |P1.y − P0.y|`. Si l'appui simple est détecté (déplacement écran < seuil), le rectangle
   devient `[P0.x − 50, P0.y − 50, 100, 100]` (pour `Line`, de `(P0.x − 50, P0.y)` à
   `(P0.x + 50, P0.y)`). Si `w` et `h` sont strictement positifs à la fin, le calque est créé ;
   sinon aucune entrée d'historique.
2. **Repère normalisé** : toutes les constructions se font dans `[0, 1] × [0, 1]` puis sont
   appliquées par `(u, v) ↦ (x + u·w, y + v·h)`. Les poignées relatives stockées dans
   `PathNode` sont exprimées dans le repère document (`poignée = point de contrôle − ancre`) ;
   une transformation affine (échelle non uniforme, rotation, miroir) transforme ancre et
   poignées par la partie linéaire de l'affine, ce qui préserve les courbes cubiques.
3. **Rectangle** : sous-tracé fermé à 4 nœuds angulaires `(0,0)`, `(1,0)`, `(1,1)`, `(0,1)`,
   sans poignées.
4. **Rectangle arrondi** : rayon effectif `r = min(corner_radius, min(w, h) / 2)`, en fraction
   normalisée `ru = r / w`, `rv = r / h` (si `w` ou `h` nul, traiter comme rectangle simple).
   Pour chaque coin, un arc d'un quart de cercle est représenté par une cubique de Bézier :
   points d'about `(u0 ± ru, v0)` et `(u0, v0 ± rv)` avec poignées de longueur `κ·r` (en pixels,
   soit `κ·r/w` et `κ·r/h` en normalisé), `κ = 4/3·(√2 − 1) ≈ 0,55228475`. Le sous-tracé
   comporte 8 nœuds (deux par coin), tous angulaires entre coins et arcs, avec poignées
   entrante/sortante nulles aux points de jonction arc/segment et poignées cubiques dans les
   arcs ; l'ordre suit le sens horaire en coordonnées écran (y vers le bas).
5. **Ellipse** : centre `(0,5 ; 0,5)`, demi-axes `(0,5 ; 0,5)` en normalisé. Quatre nœuds
   lisses en `(0,5 ; 0)`, `(1 ; 0,5)`, `(0,5 ; 1)`, `(0 ; 0,5)`. Poignées tangentes de longueur
   `κ/2` en normalisé (soit `κ·w/2` et `κ·h/2` en pixels) : par exemple au sommet haut, poignée
   sortante `(+κ/2·w, 0)` et entrante `(−κ/2·w, 0)`. Sous-tracé fermé, `smooth = true`.
6. **Ligne** : sous-tracé **ouvert** à 2 nœuds angulaires `(x, y)` et `(x + w, y + h)` ; aucun
   remplissage par défaut (`fill = None`), contour obligatoire si `stroke` est fourni
   (épaisseur par défaut 1 px si l'outil est en mode tracé).
7. **Triangle** : 3 nœuds angulaires `(0,5 ; 0)`, `(1 ; 1)`, `(0 ; 1)`, fermé.
8. **Losange** : 4 nœuds angulaires `(0,5 ; 0)`, `(1 ; 0,5)`, `(0,5 ; 1)`, `(0 ; 0,5)`, fermé.
9. **Polygone régulier** : `n = sides` borné à `[3, 20]` ; pour `k = 0..n−1`,
   `θ_k = −π/2 + 2πk/n`, `u = 0,5 + 0,5·cos θ_k`, `v = 0,5 + 0,5·sin θ_k` ; nœuds angulaires
   dans l'ordre croissant de `k`, fermé. Le premier sommet est donc en haut au centre.
10. **Étoile** : `n = sides` borné à `[3, 20]`, `r = inner_ratio` borné à `[0,05, 0,95]` ;
    pour `k = 0..2n−1`, `θ_k = −π/2 + πk/n`, rayon `ρ_k = 0,5` si `k` pair sinon `0,5·r`,
    `u = 0,5 + ρ_k·cos θ_k`, `v = 0,5 + ρ_k·sin θ_k` ; nœuds angulaires, fermé. Les branches
    sont donc des pointes en haut, à droite, en bas, etc.
11. **Flèche** : 7 nœuds angulaires en normalisé, sens horaire : `(0 ; 0,25)`,
    `(0,6 ; 0,25)`, `(0,6 ; 0)`, `(1 ; 0,5)`, `(0,6 ; 1)`, `(0,6 ; 0,75)`, `(0 ; 0,75)`,
    fermé. La hampe occupe `u ∈ [0 ; 0,6]` sur la moitié centrale de la hauteur.
12. **Cœur** : 4 nœuds lisses en normalisé, pointe basse `(0,5 ; 1)`, sommet gauche `(0 ; 0,32)`,
    creux haut `(0,5 ; 0,22)`, sommet droit `(1 ; 0,32)` (parcours horaire). Poignées
    cubiques symétriques définies par nos soins :
    - nœud bas `(0,5 ; 1)` : entrante `(+0,26 ; −0,22)`, sortante `(−0,26 ; −0,22)` ;
    - nœud gauche `(0 ; 0,32)` : entrante `(0 ; −0,28)`, sortante `(0 ; +0,28)` ;
    - nœud creux `(0,5 ; 0,22)` : entrante `(−0,18 ; 0)`, sortante `(+0,18 ; 0)` ;
    - nœud droit `(1 ; 0,32)` : entrante `(0 ; +0,28)`, sortante `(0 ; −0,28)`.
    Les courbes sont bornées par le rectangle `[0,1]²` ; les extrémités des courbes coïncident
    avec les poignées pour garantir une boîte englobante exacte `rect`. Toute modification de
    ces constantes est une évolution de spécification (golden à mettre à jour).
13. **Boîte englobante** : pour une forme de la bibliothèque, la boîte englobante géométrique
    est exactement `ShapeGeometry.rect` (les constructions ci-dessus sont normalisées pour
    atteindre les quatre bords, y compris le cœur et l'ellipse). Pour un `VectorPath` libre,
    `bounds()` calcule l'enveloppe serrée des ancres **et** des extrema des segments cubiques
    (racines de la dérivée quadratique sur chaque coordonnée, bornées à `[0, 1]`), puis
    arrondit vers l'extérieur en `Rect` entier (`floor`/`ceil`, largeur/hauteur maximales 0).
    Un tracé vide renvoie `Rect::empty()`. Le cache de rendu peut utiliser cette boîte élargie
    du contour et des styles (LYR-08) pour déterminer les tuiles sales.
14. **Conversion en tracés de Bézier** : `VectorPath::from_shape` produit uniquement des
    `PathNode` (ancre, poignées relative entrante/sortante, indicateur `smooth`) et des
    `Subpath { nodes, closed }` ; aucun type de primitive n'est conservé dans le tracé autre
    que `ShapeGeometry` dans `VectorData.shape`. Tous les nœuds des formes angulaires ont
    `smooth = false` et `in_handle/out_handle = None` ; les nœuds d'arcs et de courbes ont
    `smooth = true` aux points lisses et des poignées explicites aux jonctions.
15. **Rendu** : `rasterize_vector_tile` rastérise pour chaque tuile 256² le remplissage
    (`Fill::Solid` ou dégradé, règle `NonZero`/`EvenOdd`) puis le contour (`PathStroke` :
    couleur, épaisseur en px document, extrémité, jonction, tirets), en coordonnées document
    avec transformation de calque appliquée, en espace linéaire prémultiplié, puis encode en
    RGBA8 sRGB ; une tuile sans pixel non nul renvoie `None`. Le rendu est identique en
    preview et en export (même fonction, même tolérance).
16. **Interaction et historique** : l'aperçu de la forme pendant le glissement est dessiné
    localement côté Flutter (contour et remplissage d'aperçu, sans calcul de pixels de calque) ;
    au relâchement, une seule commande crée le calque et une seule entrée d'historique
    « Forme — <nom> » est ajoutée. Undo retire le calque et restaure la sélection précédente ;
    redo le restaure à l'identique (même identifiant, mêmes paramètres). Un calque verrouillé
    ou masqué n'empêche pas de créer un nouveau calque au-dessus.

## Cas limites

- Glissement de largeur ou hauteur nulle (clic sec ou mouvement strictement vertical/horizontal
  pour une forme 2D) : appui simple → taille par défaut `100 × 100` centrée si le seuil n'est
  pas dépassé ; au-delà du seuil avec une dimension nulle, le geste est ignoré (aucun calque,
  aucune entrée d'historique) pour éviter une forme dégénérée. Pour `Line`, une largeur ou
  hauteur nulle reste valide (ligne horizontale ou verticale).
- `corner_radius` négatif ou supérieur à `min(w,h)/2` : borné ; sur un rectangle plus petit
  que 2 px, rayon nul.
- `sides < 3` ou `> 20` : borné à `[3, 20]` ; `inner_ratio` hors `[0,05, 0,95]` : borné (une
  valeur non finie retombe sur le défaut 0,5).
- Glissement commencé hors canevas : coordonnées de départ bornées au canevas ; forme
  résultante entièrement dans le canevas. Glissement relâché hors canevas : `P1` borné, le
  calque est créé avec le rectangle borné.
- Clic sur un calque verrouillé avec l'outil Forme : le nouveau calque est créé au-dessus du
  calque sélectionné (lecture seule du calque verrouillé, pas de modification).
- Calque sélectionné dans un groupe : le nouveau calque est inséré au même `depth` que le
  calque sélectionné, juste au-dessus de lui.
- `strokeWidth = 0` ou couleur de contour d'alpha 0 : `stroke = None` ; `fill` d'alpha 0 :
  `fill = None` ; un calque sans remplissage ni contour reste valide (stocké, invisible) mais
  l'UI peut afficher un avertissement discret ; pas de suppression automatique.
- Forme immense (glissement sur un document 24 MP) : coordonnées `f32` finies, bornées au
  canevas ; le rendu par tuiles ne matérialise que les tuiles intersectées.
- Document 1×1 ou très petit : formes créées avec des coordonnées fractionnaires, la
  rastérisation applique l'antialiasing et peut produire un pixel partiellement couvert.
- Deux créations successives produisent deux identifiants distincts (`l-<séquence>`) ; undo
  puis redo ne réutilise pas l'identifiant d'un autre calque.
- Transformation de calque non inversible (échelle 0) : le rendu de la forme peut disparaître
  sans panique ; les paramètres de forme restent intacts.
- `updateVectorLayer` avec une forme modifiée : `path` est recalculé depuis `shape` ; si
  l'appel fournit un `path` et une `shape` incohérents, la forme paramétrique fait foi.
- Rendu d'une forme ouverte (`Line`) sans contour : aucun pixel (rien à remplir ni tracer).

## Critères d'acceptation

- [ ] Les 10 formes de `ShapeKind::ALL` produisent un `VectorPath` non vide avec le bon nombre
      de sous-tracés, le bon état `closed` (seule `Line` est ouverte) et des nœuds/poignées
      conformes aux formules ci-dessus (golden géométrique déterministe, comparaison à `1e-5`
      près sur les coordonnées).
- [ ] Pour chaque forme, la boîte englobante serrée du tracé coïncide avec `ShapeGeometry.rect`
      (à `1e-4` px près) ; pour un tracé libre cubique, `bounds()` inclut les extrema des
      courbes (golden d'une courbe dont le sommet dépasse les ancres).
- [ ] Un glissement de `(x0, y0)` à `(x1, y1)` crée un calque vectoriel de rectangle
      `|x1−x0| × |y1−y0|` au bon endroit, avec nom français, sélectionné, et une seule entrée
      d'historique ; un appui simple crée la forme par défaut centrée.
- [ ] `corner_radius`, `sides`, `inner_ratio` sont bornés aux plages ; modifier ces paramètres
      par `updateVectorLayer` met à jour le tracé et le rendu sans changer l'identifiant.
- [ ] Rendu CPU remplissage + contour : golden pixel-exact sur fond transparent pour les 10
      formes à des tailles variées (dont 1 px, 10 px, 512 px), bords anticrénelés ; preview et
      rendu final identiques (même fonction).
- [ ] Aperçu de glissement ≥ 60 fps sur viewport tablette (aucun calcul pixel en Dart, overlay
      local seul) ; création de calque et rasterisation d'une tuile 256² ≤ 16 ms sur appareil
      cible pour une forme simple.
- [ ] Undo restaure exactement l'état antérieur (calque retiré, sélection précédente et ordre
      de pile restaurés) ; redo restaure le même calque avec les mêmes paramètres ; aucune
      entrée d'historique pour un geste annulé ou dégénéré.
- [ ] Non-destructif : éditer un autre calque, un style ou une transformation ne modifie pas
      `vector.shape` ; une édition de nœuds ou un booléen efface `shape` et conserve un
      `path` cohérent.
- [ ] `flutter analyze` sans avertissement ; tests widget de la bibliothèque et de l'outil
      Forme verts ; cibles ≥ 48 dp ; aucun libellé de marque.

## Différences assumées

- La bibliothèque est **propre** et se limite en M7 aux 10 formes du contrat `ShapeKind`
  (rectangle, rectangle arrondi, ellipse, ligne, triangle, losange, pentagone, étoile, flèche,
  cœur), avec des constantes géométriques définies par nous (flèche, cœur, rayon des coins).
  Le catalogue UI contient encore 18 entrées illustratives (`anneau`, `arc`, `vague`, `bulle`,
  `engrenage`, `croix`, `goutte`, `pétale`, `blob`) et ne liste pas explicitement `Losange` :
  l'interface M7 doit exposer exactement les 10 formes de la bibliothèque propre (les autres
  entrées sont masquées ou reportées hors M7), sans réutiliser d'icônes ou de formes de la
  référence.
- L'outil propose un appui simple créant une forme par défaut centrée et une contrainte de
  carré/cercle par appui long : ergonomie tactile définie par nous, absente de la source
  publique.
- Aucune forme n'est un composant bitmap ou un asset ; toutes sont des constructions
  paramétriques en Bézier pur. La forme reste paramétrique tant qu'elle n'est pas convertie
  en tracé éditable, ce qui diverge des outils qui remplacent immédiatement la forme par un
  tracé de nœuds.
- Le contour et le remplissage sont portés par `VectorData` (style de contenu vectoriel) et
  non par `LayerStyle` (LYR-08, styles de calque non destructifs appliqués en surcouche) :
  les deux peuvent se cumuler, le style de calque étant appliqué après le contenu.
- Le rendu est effectué exclusivement par le cœur Rust (`pixelity-render-cpu`) ; Flutter ne
  calcule aucun pixel, seulement un aperçu vectoriel local pendant le geste.

## Adaptations Android

- L'outil Forme est accessible depuis le rail d'outils (groupe Vecteur) et son panneau
  contextuel flottant (`GlassPanel`) est généré depuis le descripteur `shape` : sélecteur de
  forme (grille de 10 formes, cibles ≥ 48 dp), nuanciers remplissage/contour, curseurs
  Épaisseur (0..40 px) et Arrondi (0..100 px), paramètres contextuels Côtés (3..20) et Ratio
  interne (0,05..0,95) affichés pour le pentagone/l'étoile.
- Un doigt ou stylet trace la boîte de la forme ; deux doigts annulent le geste en cours (sans
  entrée d'historique) et passent en pan/zoom, comme en M4. Un appui long pendant le glissement
  contraint à un carré/cercle ; retour haptique léger à la création et à la contrainte.
- L'aperçu est dessiné localement par un `CustomPainter` d'overlay (contour pointillé fin +
  remplissage translucide) pour suivre le doigt sans latence ; le calque définitif n'est
  demandé au cœur qu'au relâchement.
- Mode tablette : panneau contextuel et canevas redimensionnés, cibles et grille de formes
  conservées ; rotation d'écran sans perte du geste en cours. TalkBack annonce la forme
  sélectionnée et les valeurs des contrôles.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M7 | Contrats posés — implémentation et validation en cours | `core/pixelity-core/src/vector.rs` (`ShapeKind::ALL`, `ShapeGeometry`, `to_path`, `VectorPath::bounds`) ; `core/pixelity-render-cpu/src/vector.rs` (`rasterize_vector_tile` à implémenter) ; `ui/lib/domain/models.dart` (`ShapeGeometryData`, `VectorData`), `ui/lib/domain/session.dart` (`addVectorLayer`, `updateVectorLayer`), `ui/lib/data/mock_session.dart` (noms par défaut, historique « Forme — <nom> ») ; `ui/lib/domain/catalog.dart` (outil `shape`, `shapes`). Restent à implémenter `VectorPath::from_shape`, la rastérisation vectorielle, l'interface de la bibliothèque 10 formes et les tests géométriques/goldens. |
