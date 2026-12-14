# ADR-0012 — Réglages d'outil en volet flottant, en-tête à une rangée

- **Statut** : accepté
- **Date** : 2026-12-14
- **Jalon** : M1 (finition du chrome)
- **Complète** : ADR-0010, ADR-0011

## Contexte

L'ADR-0011 avait fusionné la barre contextuelle (outil actif + réglages) dans l'en-tête. À l'usage :

1. l'en-tête devenait haut (95 px + statut) et **masquait le canevas** sur toute la largeur ;
2. les réglages de l'outil sont contextuels : ils doivent rester **près des outils**, pas dans la
   barre document ;
3. le bandeau pleine largeur donnait une impression de barre d'application figée.

## Décision

- L'**en-tête revient à une seule rangée** : zone de statut Android + menu document
  (retour, nom, historique, zoom, plus), **bord inférieur franc** (inchangé depuis ADR-0011).
- Les **réglages de l'outil** sont placés dans un **volet flottant** en verre :
  - position : en haut, **à gauche du rail d'outils** (`right: 62`), sous l'en-tête (`top: en-tête + 8`) ;
  - largeur plafonnée à **320 px** (`min(320, largeur écran − 70)`) : « pas trop large » ;
  - hauteur 44 px, contenu = barre contextuelle existante (outil + options + réinitialiser),
    défilement horizontal si l'outil a beaucoup d'options ;
  - l'inspecteur (tablette/desktop) commence **sous** ce volet pour ne pas se chevaucher.
- Le volet est **toujours visible**, y compris quand un panneau est ouvert.

## Conséquences

- **Positives** : en-tête fin, canevas dégagé, réglages au plus près du rail, une seule surface de
  verre par rôle.
- **Négatives** : options d'outil partiellement visibles (défilement horizontal dans 320 px) ;
  l'inspecteur perd ~52 px de hauteur sur tablette/desktop ; le volet recouvre le canevas en haut à
  droite (assumé, il est flottant).
- **Impact** : `editor_screen.dart` (composition), aucune modification des panneaux ni du contrat.
  Captures et APK régénérés.

## Réversibilité

Faible : remettre `ContextBar` dans l'en-tête et supprimer le `Positioned` du volet.

## Références

- `docs/adr/0010-header-bord-a-bord.md`, `docs/adr/0011-header-contextuel.md`
- `docs/ARCHITECTURE.md` §9
