# ADR-0021 — Recadrage non destructif par spécification affine et transformation libre des calques

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur, rendu et UI
- **Jalon** : M4

## Contexte

M4 doit livrer le recadrage avec redressement (§5 M4 : « recadrage non destructif réversible »)
et la transformation libre des calques (déplacer, échelle, rotation, miroir). M3 ne connaît
que l'identité exacte et un échantillonnage au plus proche voisin pour les transformations ;
l'échelle et la rotation produisent des bords crénelés (`docs/M3.md` §7). Les 12 goldens M3
incluent une translation entière et doivent rester inchangés.

Contraintes :

- recadrage non destructif : contenu source intact, dimensions effectives mises à jour,
  annulation et effacement restaurent l'image entière, composition de recadrages successifs ;
- redressement avec angle réglable (−45..45° dans le catalogue UI) et proportions prédéfinies ;
- transformation de calque : translation, échelle, rotation, miroir, stockée dans l'état de
  session et l'historique, réversible ; masque solidaire du contenu ;
- composition déterministe en linéaire prémultiplié (ADR-0003/0007), échantillonnage bilinéaire ;
- mémoire maîtrisée (pas de recopie ni de rééchantillonnage à chaque recadrage) et budget
  viewport 60 fps ;
- FFI typé, snapshot enrichi, `API_VERSION` 0.4.1 ; aperçu local Flutter du cadre de
  recadrage et des poignées de transformation.

## Options

### Recadrage

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Rastériser le recadrage dans de nouvelles tuiles (destructif) | rendu simple | perte des pixels hors cadre, undo coûteux, rééchantillonnages répétés | hors exigence non destructive |
| B — Zone de vue rectangulaire sans angle | simple | ne couvre pas le redressement ; composition uniquement translationnelle | fonctionnel incomplet |
| C — `CropSpec { x, y, width, height, angle_degrees }` + affine sortie → source stockée dans l'état/historique | non destructif, composition par affines, annulation triviale, source unique | rendu passe par un échantillonnage à chaque frame (atténué par le cache) | faible |
| D — Conserver une pile de recadrages et les rejouer | traçabilité | pile à composer au rendu, état d'historique plus complexe | moyen |

### Transformation de calque

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Modifier les tuiles du calque | une seule fois | destructif, undo copies complètes, qualité dégradée à chaque application | élevé |
| B — Échantillonnage au plus proche voisin (M3) | exact pour translations entières, peu coûteux | crénelage en rotation/échelle, sous le niveau attendu | qualité |
| C — `Layer.transform: Affine` + échantillonnage bilinéaire linéaire prémultiplié, chemin exact identité/translation entière conservé | non destructif, réversible, compatible goldens M3, masque solidaire | coût d'échantillonnage par pixel au rendu, léger flou | faible |
| D — Rendu GPU dédié | rapide | hors vérité CPU déterministe de M4/M3 | élevé |

## Décision

### Recadrage

- Le recadrage est décrit par `CropSpec { x, y, width, height, angle_degrees }` : la sortie de
  dimensions `width × height` a pour centre `(x + width/2, y + height/2)` dans la source, et la
  transformation **sortie → source** est
  `T(centre) · R(angle_degrees) · T(−width/2, −height/2)`.
- `CropSpec::new` borne `width` et `height` à au moins 1 et ramène les valeurs non finies à 0 ;
  `applyCrop` borne ensuite la fenêtre au document source (`clamped` : dimensions au plus
  celles de la source, centre ramené dans le document). `CropSpec` est stocké dans l'état de
  session et dans `HistoryState` (ADR-0017). Les dimensions effectives du document deviennent
  `width × height` ; le contenu source reste intact dans `ContentMap`.
- Rendu : chemin direct exact si `angle = 0` et `x`, `y` entiers (et pour les rotations
  multiples de 90°), sinon échantillonnage bilinéaire 2×2 en linéaire prémultiplié `f32`,
  centres de texels en `k + 0,5`, hors source transparent.
- `applyCrop` applique ou compose un recadrage (composition des affines en conservant un
  `CropSpec` unique : angle somme, centre obtenu par `M1` sur le centre de sortie 2, mêmes
  dimensions que le second recadrage) ; `clearCrop` restaure l'identité, les dimensions source
  et l'image entière. Annulation/rétablissement restaurent exactement le recadrage et les
  dimensions précédents.
- Le toggle « Supprimer les pixels hors zone » (défaut 1) pilote l'effacement logique hors
  cadre dans le document effectif ; l'effacement physique n'a pas lieu en M4, le contenu source
  restant récupérable.

### Transformation libre des calques

- `Layer.transform: Affine` (translation, échelle, rotation, miroir) est ajouté à la vue
  aplatie des calques, donc inclus dans les instantanés d'historique et exposé dans le
  snapshot. La valeur par défaut est l'identité.
- Commandes session/historique réversibles : `setLayerTransform`, `translateLayer`,
  `flipLayer(id, horizontal)` (miroir horizontal si vrai, vertical sinon), `rotateLayer(id,
  degrees)` (degrés, rotation horaire écran) et `resetLayerTransform`. Les rotations et miroirs
  utilisent par défaut le centre de la boîte englobante transformée du contenu (ou du rectangle
  source complet pour un calque vide) ; la translation convertit le delta affiché en
  coordonnées source via la vue de recadrage. Chaque commande qui change effectivement la
  matrice crée une entrée d'historique ; une commande sans changement est ignorée. Une matrice
  singulière ne peut pas être inversée : le rendu retombe sur l'identité sans panique.
- Rendu dans `pixelity_core::render` :
  - **chemin exact conservé** pour l'identité et la translation entière (mapping direct M3) afin
    que les goldens M3 restent pixel-exacts ;
  - sinon échantillonnage inverse au centre de pixel `(x + 0,5 ; y + 0,5)` par bilinéaire 2×2
    en linéaire prémultiplié `f32`, hors contenu transparent ;
  - le **masque de calque est solidaire** : même transformation inverse et mêmes poids
    bilinéaires sur le canal rouge, multiplié au facteur alpha du calque ;
  - la zone sale est bornée à la boîte englobante transformée du contenu.
- UI Flutter : poignées et contour local à partir de la transformation du snapshot, un
  doigt sur les poignées/le calque, deux doigts réservés au pan/zoom du canevas ; validation par
  commande typée.

### FFI

- Nouvelles commandes typées : `applyCrop`, `clearCrop`, `setLayerTransform`,
  `translateLayer`, `flipLayer`, `rotateLayer`, `resetLayerTransform` (en plus des sélections
  et du trait de peinture, ADR-0019 et ADR-0020) ; snapshot enrichi (recadrage et dimensions
  effectives, transformations des calques, bornes de sélection, couleur de premier plan) ;
  `API_VERSION` 0.4.1.

## Conséquences

- Positives :
  - recadrage et redressement réversibles sans perte ni rééchantillonnage intermédiaire ;
  - un seul échantillonnage bilinéaire au rendu, cohérent entre recadrage et transformation ;
  - zéro régression des goldens M3 grâce au chemin exact identité/translation entière ;
  - masque et contenu restent alignés par construction ;
  - historique exact et peu coûteux (les snapshots partagent les tuiles `Arc`) ; recadrage et
    transformations sont annulés/rétablis avec le même mécanisme que les calques et sélections.
- Négatives / dette assumée :
  - coût d'échantillonnage par pixel au rendu hors chemin exact, atténué par le cache de
    tuiles composées (256 Mio, ADR-0007) ; le viewport reste borné à l'écran ;
  - bords transparents possibles après redressement ou rotation si les coins tournés dépassent
    la source ;
  - la fenêtre de recadrage est bornée aux dimensions de la source en M4 (pas d'extension du
    canevas par recadrage) ;
  - le bilinéaire adoucit légèrement les rotations/échelles par rapport à un noyau plus large ;
  - la transformation perspective de CRV-07 n'est pas couverte en M4 (affine seulement) ;
  - `deleteOutside` n'efface pas physiquement les pixels hors zone en M4 ;
  - pas de fusion des recadrages avec la transformation des calques : les affines se composent
    au rendu.
- Impacts :
  - `pixelity-core` : module `crop`, `render` (bilinéaire, masque solidaire, chemin exact), `tree`
    et `geom` ;
  - `pixelity-app` : recadrage dans l'état/historique, commandes de transformation, dimensions
    effectives dans le snapshot ;
  - `pixelity-ffi` : commandes et DTO, `API_VERSION` 0.4.1 ;
  - Flutter : aperçu local du cadre/grille/poignées, gestes un doigt / deux doigts ;
  - tests : non-régression des 12 goldens M3, nouveaux goldens recadrage/transformation/masque,
    tests d'annulation exacte, comparaison à la référence selon §7.1.

## Réversibilité

Coût **faible à moyen** : `CropSpec` et `Affine` sont des valeurs de domaine isolées ; le
rendu peut changer de noyau (Lanczos en CRV-06, GPU en M9) ou le stockage passer à un recadrage
généralisé (matrice projective pour la perspective) sans toucher les commandes ni les DTO. Si
le coût de l'échantillonnage au rendu devenait critique, une tuile mémoire de rendu ou un cache
par calque transformé pourrait être ajouté. Conditions de révision : ajout de la perspective
(CRV-07 V1), besoin de recadrage redimensionnant (échelle dans `CropSpec`), ou profil de
performance imposant un rendu GPU du viewport transformé.

## Références

- `docs/PLAN.md` §5 (M4), §6 (budget), §7.1 (seuils)
- `docs/FEATURES.md` CRV-01, CRV-07, LYR-16, UI-03
- `docs/analysis/specs/M4/CRV-01-recadrage-redressement.md`
- `docs/analysis/specs/M4/CRV-07-LYR-16-transformation-libre.md`
- `docs/analysis/specs/M4/UI-03-PLT-03-gestes-stylet.md`
- `docs/M3.md` §6.3 (goldens), §7 (limites)
- ADR-0003 (modèle couleur), ADR-0007 (tuiles), ADR-0017 (historique), ADR-0018 (modèle de rendu)
- `docs/clean-room/JOURNAL-M4.md`
