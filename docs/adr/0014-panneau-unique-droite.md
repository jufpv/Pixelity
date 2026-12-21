# ADR-0014 — Panneau flottant unique à droite (calques inclus)

- **Statut** : accepté
- **Date** : 2026-12-14
- **Jalon** : M1 (unification du chrome)
- **Remplace partiellement** : ADR-0009 (calques à gauche), ADR-0013 (colonne droite unique)

## Contexte

Deux mécaniques coexistaient :

1. les **calques** s'ouvraient à gauche, dans un panneau flottant large, toujours visible sur
   tablette/desktop ;
2. les **autres panneaux** (réglages d'outil, ajustements, effets, couleur, historique,
   bibliothèque, plus) s'ouvraient à droite, à gauche du rail.

Résultat : deux positions, deux largeurs, deux comportements (un panneau gauche persistant, un
panneau droit permutable). Le chrome devient incohérent et le canevas est rogné des deux côtés.

## Décision

- **Un seul type de panneau flottant**, à **droite**, **à gauche du rail d'outils** :
  même position (`right: 62`, sous l'en-tête, jusqu'en bas), même largeur
  (`clamp(34 % de l'écran, 240, 340)`), même habillage de verre, mêmes coins, même ombre.
- **Tous les panneaux** passent par cette colonne, **calques inclus** :
  Outils (réglages de l'outil), Calques, Réglages (ajustements), Effets, Couleur, Historique,
  Bibliothèque, Plus.
- **Un seul panneau à la fois**. Le rail ouvre le panneau demandé ; re-taper le bouton actif ou
  cliquer la croix **ferme** la colonne. Le panneau « Outils » est ouvert par défaut.
- Le calque gauche disparaît : plus de panneau à gauche, le canevas est **plein largeur**.
- Le rail reste fixe à droite et contient, en bas, les lanceurs : Outils, Calques, Réglages,
  Effets, Couleur, Plus.

## Conséquences

- **Positives** : une seule mécanique à apprendre, canevas maximisé, plus de panneaux qui se
  chevauchent, chrome homogène sur téléphone et tablette.
- **Négatives** : les calques ne sont plus visibles en permanence sur desktop ; impossible
  d'afficher calques + réglages côte à côte (assumé : un seul volet) ; la largeur fixe peut être
  étroite pour des listes riches (calques, effets) et large pour les réglages d'outil.
- **Impact** : `editor_screen.dart` (état `_rightPanel` unique, suppression des branches
  gauche/droite et de l'`_Inspector` à onglets), `canvas_view.dart` (plus d'inset gauche),
  captures et APK régénérés. Contrat `PixelitySession` inchangé.

## Réversibilité

Moyenne : restaurer le panneau gauche = réintroduire un `Positioned(left: 8, ...)` pour les
calques et rendre `_layersOpen` indépendant. L'ADR-0014 est le point de bascule.

## Références

- `docs/adr/0009-panneaux-flottants.md`, `docs/adr/0013-colonne-reglages-outil.md`
- `docs/ARCHITECTURE.md` §9
