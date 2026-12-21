# ADR-0019 — Sélections en tuiles, masques et cycle de vie du contenu

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur et UI
- **Jalon** : M4

## Contexte

Le jalon M4 doit livrer les sélections (rectangle, ellipse, lasso, polygone, baguette magique,
plage de couleurs), leur combinaison, inversion, contour progressif et dilatation/contraction,
ainsi que leur conversion en masque de calque. La sélection limite la peinture et la gomme, et
son overlay Flutter est dessiné à partir d'un résumé (cadre englobant).

M3 a laissé deux dettes documentées (`docs/M3.md` §7) :

- un masque ajouté depuis l'interface est déclaré mais reste vide/opaque de façon factice ;
- les tuiles d'un calque supprimé restent référencées dans `ContentMap`, et l'élagage par
  refcount arrive avec l'édition pixel.

Contraintes : document jusqu'à 24 MP, budget mémoire 1,5 Go (`docs/PLAN.md` §6), historique
par instantanés COW (ADR-0017), contenu raster et masques déjà stockés en `TileGrid` RGBA8
sRGB 8 bits avec canal alpha, composition lisant le canal rouge du masque (ADR-0018),
déterminisme et goldens pixel-exacts pour la classe géométrie/masques/vecteurs (§7.1), API
FFI à faire évoluer en 0.4.1.

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Sélection géométrique persistante (liste de formes, booléens) | compacte, nette à tout zoom | feather, morphologie et baguette produisent des couvertures arbitraires ; conversion en masque et bbox à recalculer | moyen |
| B — Masque pleine image `f32` (1 octet/px ou plus) | précise, simple à raisonner | 12–96 Mio par sélection, incompatible avec le tuilage COW et le format des masques | budget mémoire |
| C — `TileGrid` RGBA8 creux, couverture dans le canal rouge, même taille que le document | partage le format des masques et des tuiles, COW par `Arc`, tuile absente = 0, borné à la boîte utile | couverture quantifiée sur 8 bits ; une écriture clone une tuile 256 Kio | faible |
| D — Texture GPU | rapide à l'écran | casse la vérité CPU déterministe, inutilisable pour les goldens | élevé |

## Décision

**Option C.** La sélection active est un `TileGrid` creux de mêmes dimensions que le document
source :

- la couverture `v ∈ [0, 255]` est portée par le canal rouge ; `g = b = v` et `a = 255` dès
  que `v > 0` ; une tuile absente vaut une couverture nulle ;
- les opérations sont **pures** dans `pixelity_core::selection` : rectangle entier aligné
  pixel-exact, ellipse en sous-échantillonnage 4×4 déterministe (ou test du centre sans
  anticrénelage), lasso/polygone remplis par balayage pair-impair (quatre sous-lignes
  verticales et recouvrement horizontal exact avec anticrénelage), lissage du lasso par passes
  de Chaikin fermées (`ceil(smooth / 2)`), combinaison Nouveau / Ajouter (`max`) / Soustraire
  (`round(v × (1 − m/255))`) / Intersection (`min`), inversion `255 − v`, contour progressif
  par flou gaussien séparable (`σ = feather / 2`, zéro hors document), dilatation/contraction
  par morphologie sur disque exact (voisins hors document neutres : 0 en dilatation, 255 en
  contraction), résumé bornes + couverture ;
- l'état actif est mémorisé dans `SessionState` **et inclus dans `HistoryState`** (avec les
  calques, réglages, contrôles, contenu et recadrage) : chaque commande de sélection crée une
  entrée réversible, et l'annulation/le rétablissement restaurent exactement la sélection ; il
  est exposé dans le snapshot sous forme de résumé (bornes, couverture), pas de pixels de
  masque ;
- la peinture et la gomme multiplient l'alpha de chaque touche par `v / 255` (échantillonnage
  au pixel) ;
- Flutter ne dessine que le **cadre englobant** de la sélection, plus un aperçu local de la
  forme pendant le geste ;
- **sélection → masque de calque** : le masque du calque actif est remplacé ou créé par une
  copie de la grille de sélection (`r = g = b = v`, sélectionné = blanc = visible, extérieur =
  noir = masqué, `a = 255` sur les pixels non nuls), et le calque reçoit `has_mask = true` ;
  l'opération est une édition de calque réversible par l'historique ;
- **masque ajouté** depuis les calques : grille réellement **blanche opaque** (`r = g = b = 255`,
  `a = 255` sur tout le document), et non un masque vide ;
- **cycle de vie du contenu** : `remove_layer` retire l'entrée du calque **et son masque** de
  `ContentMap` ; les `Arc` non référencés sont libérés immédiatement, les anciens instantanés
  d'historique les retiennent seulement jusqu'à leur éviction (profondeur ou budget 512 Mio,
  ADR-0017) ; `duplicate_layer` clone logiquement contenu **et** masque (partage COW des `Arc`,
  copie à la première écriture) ;
- FFI : commandes typées de sélection et de conversion en masque, snapshot enrichi (bornes de
  sélection, couleur de premier plan, transformations), `API_VERSION` 0.4.1.

## Conséquences

- Positives :
  - un seul format pour sélections, masques et contenu ; les opérations pures sont testables
    sans UI et reproductibles pixel pour pixel ; la sélection étant historisée, annuler
    restaure aussi une sélection antérieure ;
  - mémoire proportionnelle à la zone sélectionnée/modifiée grâce aux tuiles creuses et au COW ;
  - suppression d'un calque réellement libératrice côté contenu courant ; plus de fuite liée
    aux entrées de `ContentMap` ;
  - l'overlay coûte un simple rectangle à Flutter ; pas de fourmis volantes coûteuses.
- Négatives / dette assumée :
  - couverture quantifiée sur 8 bits (pas de sélection 16 bits en M4) ;
  - le contour progressif/morphologie sur disque exact sont définis par nous et peuvent différer
    de la référence ;
  - la sélection entre dans l'historique au même titre que les calques : chaque commande de
    sélection ajoute une entrée et un instantané, ce qui épaissit légèrement la pile lors de
    sélections répétées (bornée par la profondeur et le budget mémoire d'ADR-0017) ;
  - les anciens instantanés peuvent retenir des tuiles d'un calque supprimé jusqu'à éviction de
    la pile d'historique ;
  - le rendu de l'overlay ne montre pas le contour exact, seulement le cadre englobant.
- Impacts :
  - `pixelity-core` : module sélection, masques et `ContentMap` (suppression, duplication) ;
  - `pixelity-app` : état de sélection, commandes, instantané, historique ;
  - `pixelity-ffi` : commandes typées, DTO d'instantané, `API_VERSION` 0.4.1 ;
  - Flutter : overlay par cadre, aperçu local, panneau contextuel ;
  - tests : goldens pixel-exacts de sélection/masques, tests de non-fuite à la suppression et
    de duplication avec masque ; budget mémoire §6.

## Réversibilité

Coût **faible à moyen** : la représentation est isolée derrière le type de sélection et les
opérations pures ; passer à une couverture 16 bits, à des tuiles dédiées ou à une sélection
persistante plus riche ne touche ni la peinture (qui lit un facteur `v / 255`), ni le compositeur
(qui lit déjà le rouge du masque), ni les DTO si le résumé reste stable. La sélection est déjà
incluse dans `HistoryState` ; on pourrait l'en sortir si la pile devenait trop dense.
Conditions de révision : besoin de sélections 16 bits, de masques vectoriels (LYR-05) ou de
sélection active non historisée.

## Références

- `docs/PLAN.md` §5 (M4), §6 (budget), §7.1 (seuils)
- `docs/FEATURES.md` SEL-01 à SEL-07, LYR-04, LYR-07
- `docs/analysis/specs/M4/SEL-01-02-selections-geometriques.md`
- `docs/analysis/specs/M4/SEL-03-04-baguette-plage.md`
- `docs/analysis/specs/M4/SEL-07-modifier-selection.md`
- `docs/analysis/specs/M4/UI-03-PLT-03-gestes-stylet.md`
- ADR-0007 (tuiles, cache, dirty-rect), ADR-0017 (historique COW), ADR-0018 (modèle de rendu dérivé)
- `docs/clean-room/JOURNAL-M4.md`
