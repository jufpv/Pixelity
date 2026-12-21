# ADR-0033 — M8 : retouche classique déterministe, effets CPU purs et ML optionnel en M11

- **Statut** : accepté
- **Date** : 2026-12-15
- **Décideurs** : architecture cœur, rendu CPU, UI Flutter
- **Jalon** : M8 (prépare M11)

## Contexte

`docs/PLAN.md` §5 définit M8 comme la **retouche assistée classique** : réparation/clone
(PatchMatch), brosses lumière/ombre/netteté/adoucissement/saturation, estompe, warp,
débruitage/débandage, redressement/recadrage automatiques, détourage et super-résolution par
**algorithmes classiques déterministes, sans modèle IA**. L'intégration de modèles IA locaux
(ONNX Runtime Mobile, segmentation, débruitage, super-résolution, amélioration) est reportée à
**M11 facultative**, derrière le port `pixelity-ml`, avec repli intégral sur les algorithmes
classiques de M8.

Le catalogue UI (`ui/lib/domain/catalog.dart`) expose déjà les outils de retouche `clone`,
`repair`, `smudge`, `dodge`, `burn`, `sharpenBrush`, `softenBrush`, `saturate`, `warp` avec
leurs contrôles, les réglages `denoise`, `deband`, `superResolution` et **31 effets** répartis
en 8 catégories, ainsi que les outils `fill`/`gradient` et le recadrage non destructif.
`docs/FEATURES.md` porte `RTC-01` à `RTC-09` (RTC-10 V2 hors lot), `AIM-01/02/03/05` et
`EFF-01` à `EFF-11`.

Contraintes :

- **déterminisme et parité** : le rendu CPU est la vérité sur toutes les plateformes ; mêmes
  entrées et paramètres → mêmes octets, sans horloge, RNG global, réseau ou ordre de hachage
  non ordonné ;
- **pureté du domaine** : `pixelity-core` reste sans dépendance OS/GPU/FS/temps ; les opérateurs
  de retouche, d'automatisation et d'effets sont des fonctions pures traitant des tampons ou
  des tuiles ; `pixelity-render-cpu` fournit les assets rastérisés par révision et la
  composition déterministe par tuiles 256² ;
- **non destructif par défaut** : effets, réglages, masques (détourage) et recadrage sont des
  données déclaratives dans l'état du document et l'historique COW (ADR-0017/0019/0021/0023) ;
  les brosses et le warp modifient les tuiles du calque actif mais restent exactement
  réversibles par instantané COW, une entrée par geste ;
- **budget mobile** : APK ≤ 45 Mo, opérations M8 < 2 s sur 12 MP sur appareil cible, pas de
  dépendance native lourde ni de modèle obligatoire ; `pixelity-ml` reste un crate socle
  feature-gated sans `ort` requis au build M8 (aucune dépendance ONNX ajoutée) ;
- **clean-room** : documentation publique et concepts algorithmiques publics uniquement ;
  aucune extraction de ressource, preset, modèle ou implémentation tierce copiée ; formules et
  seuils définis par nous et testés sur nos propres mires ;
- **ouverture M11** : les actions M8 doivent pouvoir déléguer plus tard à un modèle local
  optionnel sans casser les commandes, le format `.imgn` ni les goldens de repli.

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Algorithmes classiques déterministes en Rust pur (`pixelity-core`) + tuiles/assets CPU, ML absent du chemin M8 | zéro dépendance ML, APK maîtrisé, résultats reproductibles et testables, clean-room simple, repli officiel pour M11 | qualité inférieure aux modèles sur cas sémantiques difficiles (cheveux, fonds complexes, super-résolution de détail), effort d'implémentation des noyaux | faible à moyen |
| B — Modèles ONNX intégrés dès M8 | qualité potentielle supérieure sur détourage/débruitage | poids APK/modèles, licences, téléchargements, déterminisme matériel plus délicat, dépendance obligatoire contraire au PLAN et au DoD M8 | élevé |
| C — Bibliothèque native externe (OpenCV/ImageMagick) | opérateurs prêts | dépendance native lourde, licences/portabilité Android, déterminisme inter-plateformes à vérifier, frontière domaine polluée | élevé |
| D — Hybride avec ML obligatoire et secours classique partiel | meilleure qualité immédiate | viole « aucune dépendance ML obligatoire » M8, complexité build/CI, goldens non reproductibles sans modèles | élevé |
| E — Effets en Dart/Flutter ou shaders GPU uniquement | prototypage rapide | seconde source de vérité, pas de pixels en Dart (ARCHITECTURE), divergence preview/export, GPU non prévu avant M9 | élevé |

## Décision

**Option A** : toutes les fonctions de retouche, d'automatisation et d'effets de M8 sont
implémentées comme **algorithmes classiques déterministes CPU** dans le cœur pur
(`pixelity-core::retouch`, `pixelity-core::auto_retouch`, `pixelity-core::effects`) et les assets
par tuiles/adaptateurs déterministes de `pixelity-render-cpu`. **Aucune dépendance ONNX/ML
n'est ajoutée en M8** ; `pixelity-ml` demeure un socle optionnel feature-gated réservé à M11.
Les modèles locaux M11 seront branchés **derrière des ports** de `pixelity-app` avec **repli
intégral** sur les opérateurs classiques M8.

### Retouche (RTC-01 à RTC-09)

- **Réparation / clone (RTC-01/02)** : PatchMatch local déterministe borné à une ROI (patch
  7×7, propagation + recherche hachée à rayon décroissant, pyramide bornée, vote de patchs,
  correcteur par haute fréquence + interpolation harmonique basse fréquence) ; clone avec
  tampon source figé au début du trait, modes aligné/non aligné, dureté et échantillonnage
  tous calques. Aucun modèle d'inpainting.
- **Brosses (RTC-03/04/06)** : pinceaux sans mémoire (dodge/burn par exposition en linéaire
  avec masque de plage tonale, netteté/adoucir par masque flou gaussien local et bornage des
  halos, saturation par étirement du chroma autour de la luminance) ; couverture de trait par
  maximum (pas de double effet lié à la vitesse), alpha inchangé, une entrée d'historique par
  trait.
- **Estompe / warp (RTC-05/07)** : estompe par tampon porté et stamps séquentiels à pas fixe
  (`finger` = couleur d'avant-plan ou prélèvement image) ; warp par champ de déplacement
  accumulé (5 modes) appliqué une seule fois en fin de geste par mapping inverse à point fixe
  et échantillonnage bilinéaire prémultiplié. Les deux écrivent le calque actif et sont
  réversibles par snapshot COW.
- **Débruitage / débanding (RTC-08/09)** : filtre bilatéral borné en luminance/opposants
  (`Rapide` rayon 1, `Qualité` rayon 2, `IA locale` → repli `Qualité` en M8) ; débanding par
  lissage doux des zones plates + tramage TPDF haché sur les coordonnées, quantifié 8 bits de
  façon déterministe. Ces opérateurs réutilisent/alignent les descripteurs M5 existants sans
  en changer les contrôles.
- **Actions automatiques (AIM-01/02/03/05)** : super-résolution classique Lanczos-3
  prémultipliée (+ débruitage léger optionnel, garde-fou mémoire, `face` sans effet et
  `engine = Serveur` refusé en M8) ; détourage par modèle de fond de bordure (k-means
  déterministe en OKLab) + propagation géodésique + nettoyage morphologique + raffinement des
  bords, produisant un **masque éditable** non destructif ; amélioration automatique par
  statistiques robustes (percentiles, gray-world, exposition) appliquée via les réglages
  non destructifs M5 ; recadrage/redressement par gradients + Hough déterministe et plus grand
  rectangle inscrit, appliqué par le recadrage affine non destructif (ADR-0021).

### Effets et pile non destructive (EFF-01 à EFF-11)

- **Opérateurs purs** : les 31 effets du catalogue sont des noyaux déterministes en linéaire
  prémultiplié `f32` (sauf quantifications en sRGB encodé pour postérisation/demi-teintes),
  avec bornes de noyaux, échantillonnages bornés, bords clamp et alpha préservé (hors
  générateurs). Les graines procédurales (`clouds.seed`, graine fixe par instance pour
  `noise`) sont explicites ou constantes ; aucun RNG global ni horloge.
- **Pile déclarative** : chaque effet est une instance `{id, effectId, controls, enabled}`
  ordonnée sur un calque (ou calque d'effet), sérialisée dans `.imgn` ; ajout, édition,
  activation, réordonnancement et suppression sont des commandes réversibles (instantanés COW,
  glissements de curseur coalescés). Les effets s'appliquent au contenu du calque **avant**
  opacité/masque/transformation/mode de fusion ; « rastériser les effets » est une action
  explicite et annulable.
- **Tuiles et cache** : évaluation par tuiles 256² avec halo égal au support spatial maximal
  de l'effet (ou tampon étendu), caches indexés par révision/empreinte et paramètres résolus,
  invalidation des seules tuiles touchées, parallélisme `rayon` déterministe (collecte
  ordonnée). Le rendu par tuiles avec halo doit coïncider avec le rendu plein buffer (goldens
  multi-tuiles).
- **Remplissages, presets** : EFF-09 reste porté par les outils/calques de remplissage et
  dégradé existants (contenu déclaratif, motif propre ou fourni) ; EFF-10 est un ensemble de
  **presets définis par nous** (données déclaratives, aucun preset propriétaire).

### Frontière M11 et port ML optionnel

- `pixelity-ml` reste un crate squelette **feature-gated** ; M8 n'ajoute ni `ort` ni modèle, ni
  téléchargement, ni réseau. Le build M8 et l'APK sont identiques avec ou sans fonctionnalité
  ML.
- M11 introduira des ports dans `pixelity-app` (par exemple débruitage, détourage/segmentation,
  super-résolution, suggestion d'amélioration automatique) implémentés par `pixelity-ml` quand
  un modèle local compatible est installé (modèles < 30 Mo, licences permissives, téléchargement
  optionnel et explicite, DoD M11).
- **Repli intégral** : si aucun modèle n'est installé, si le modèle échoue, si la licence/le
  matériel ne convient pas, ou si l'utilisateur choisit le moteur classique, l'action exécute
  exactement l'algorithme M8 décrit dans les fiches `docs/analysis/specs/M8/`. Le choix
  `engine = IA locale` de `denoise` et de `superResolution` est conservé et documenté : en
  l'absence de modèle il se comporte comme `Qualité`/classique sans erreur.
- Les données persistées (effets, paramètres, masques, crop) ne contiennent aucun détail
  d'implémentation ML ; un résultat produit par modèle en M11 reste un masque/effet/réglage
  standard, annulable et modifiable.

## Conséquences

- **Positives** :
  - aucune dépendance ML obligatoire : APK maîtrisé, build reproductible, CI sans modèle,
    fonctionnement hors ligne complet ;
  - déterminisme fort : goldens octet pour octet ou seuils serrés, parité desktop/Android,
    tests sur mires synthétiques sans données propriétaires ;
  - non-destructif et réversibilité : effets/masques/crop/réglages déclaratifs dans l'état et
    l'historique COW ; brosses/warp exactement annulables ; pile d'effets sérialisable ;
  - architecture propre : cœur pur testable sans OS/GPU, adaptateurs CPU par tuiles, UI sans
    calcul de pixels ; halo/tuiles compatibles avec le futur chemin GPU M9 ;
  - chemin d'évolution M11 clair : port optionnel + repli M8 déjà spécifié et testé comme
    référence.
- **Négatives / limites assumées** :
  - qualité classique inférieure aux modèles sur les cas sémantiques difficiles : détourage de
    cheveux/arrière-plans complexes, débruitage très bruité, super-résolution sans détail
    inventé (Lanczos-3 + léger renforcement), amélioration automatique heuristique sans
    détection de visage/sujet ;
  - PatchMatch borné à une ROI peut manquer de contexte global sur de très grandes zones
    (garde-fou de taille, qualité moindre que PatchMatch plein image non borné) ;
  - `face` (super-résolution) et `engine = Serveur` sont sans effet/refusés en M8 ; RTC-10
    (décontamination) et AIM-04 (correspondance de couleurs) restent hors lot V2 ;
  - les brosses, le clone, l'estompe et le warp modifient les pixels du calque actif
    (réversibles par undo, pas par pile d'effets) ; l'utilisateur doit dupliquer le calque
    pour un flux strictement non destructif ;
  - les effets spatiaux coûtent un halo et des échantillonnages bornés (approximations
    esthétiques) ; les noyaux très grands (rayon 200 px) et les piles longues restent soumis
    au budget < 2 s / 12 MP et aux mesures sur appareil cible ;
  - la qualité et les performances effectives restent à prouver par les benchmarks et goldens
    M8 (implémentation en cours) ; aucune revendication de parité pixel à pixel avec la
    référence n'est faite sur ces opérateurs (seuils PLAN §7.1 : retouche SSIM ≥ 0,970,
    ΔE00 moyen ≤ 2,5, max ≤ 6,0 pour les classes comparables).
- **Impacts** : `core/pixelity-core/src/{retouch.rs,auto_retouch.rs,effects.rs,adjustments.rs,lib.rs}`,
  `core/pixelity-core/src/{paint.rs,history}` (gestes), `core/pixelity-render-cpu` (assets/tuiles,
  halos), `core/pixelity-app` (commandes/ports futurs), `core/pixelity-ffi` (exposition Dart),
  `ui/lib/domain/{catalog.dart,models.dart,session.dart}`, `ui/lib/data/mock_session.dart`,
  format `.imgn` (sérialisation de la pile d'effets et des masques), tests unitaires/goldens,
  benchmarks 12 MP, documentation (`docs/analysis/specs/M8/`, journal M8).

## Réversibilité

Coût **faible à moyen**. Les opérateurs sont isolés par domaine et par identifiant stable :

- remplacer un noyau (par ex. PatchMatch, débruitage, flou, Hough) par une meilleure
  implémentation classique ou par un modèle M11 derrière le même port, sans changer les
  commandes de session, les identifiants d'effets, les contrôles du catalogue ni le format
  `.imgn` ;
- ajuster les paramètres internes (taille de patch, itérations, rayons, seuils, halos, bornes
  mémoire) qui ne sont pas exposés dans l'UI ou sont additifs ;
- activer/désactiver le port ML par configuration/feature sans dégrader le repli classique ;
- migrer tout ou partie des effets vers le rendu GPU (M9) en conservant les mêmes formules de
  référence et les mêmes goldens.

Conditions de révision : échec des benchmarks < 2 s / 12 MP sur appareil cible, qualité
insuffisante sur le corpus/goldens M8, besoin d'un modèle local par défaut en M11 (avec
téléchargement/licences), ou demande produit de fonctions sémantiques (détourage fin,
super-résolution générative) qui dépassent les heuristiques classiques. Le retour en arrière
consiste à basculer l'action vers le port ML ou à remplacer l'opérateur isolé ; les snapshots
COW et le format déclaratif garantissent qu'aucune donnée utilisateur n'est perdue.

## Références

- `docs/PLAN.md` §5 (M8, M11), §6 (budgets), §7.1–§7.4
- `docs/ARCHITECTURE.md` §1–§3 (cœur pur, tuiles, non destructif, réglages), §7 (rendu CPU,
  viewport GPU en M9)
- `docs/FEATURES.md` §6 (`EFF-01` à `EFF-11`), §7 (`RTC-01` à `RTC-10`), §11 (`AIM-01` à `AIM-05`)
- `ui/lib/domain/catalog.dart` (outils de retouche, 31 effets, réglages, recadrage)
- `docs/analysis/specs/M8/` : `RTC-01-02-reparation-clone.md`,
  `RTC-03-04-06-brosses-retouche.md`, `RTC-05-07-estompe-deformation.md`,
  `RTC-08-09-debruitage-debanding.md`, `AIM-02-03-05-actions-automatiques.md`,
  `EFF-01-11-effets.md`
- ADR-0002 (rendu CPU/GPU), ADR-0003/0022 (couleur linéaire), ADR-0017 (historique COW),
  ADR-0019 (sélections/masques/tuiles), ADR-0020 (pinceau/gestes), ADR-0021 (crop non
  destructif), ADR-0023 (réglages non destructifs), ADR-0029 (assets par révision),
  ADR-0005 (ML optionnel M11, ligne d'index)
- `core/pixelity-core/src/{retouch.rs,auto_retouch.rs,effects.rs,adjustments.rs}`
- `docs/clean-room/JOURNAL-M8.md`, `docs/clean-room/PROTOCOL.md`
