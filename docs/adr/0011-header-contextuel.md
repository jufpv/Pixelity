# ADR-0011 — Barre contextuelle intégrée à l'en-tête et bords francs

- **Statut** : accepté
- **Date** : 2026-12-14
- **Jalon** : M1 (finition de l'en-tête)
- **Complète** : ADR-0010

## Contexte

L'ADR-0010 a livré un en-tête bord à bord (document + barre d'état) et une **barre contextuelle
flottante séparée** sous celui-ci. Deux défauts visuels :

1. deux surfaces de verre empilées avec un intervalle, alors qu'elles forment une seule barre
   d'outils dans la référence ;
2. les **coins inférieurs arrondis** de l'en-tête le faisaient lire comme une carte flottante,
   pas comme un bandeau de chrome.

## Décision

- La **barre contextuelle** (outil actif + réglages de l'outil) est **intégrée à l'en-tête** :
  une seule surface de verre, deux rangées séparées par un filet de 1 px (`Pal.glassBorder`).
- Hauteur totale = `padding.top` système + 50 px (document) + 1 px + 44 px (contexte).
- **Bord inférieur franc** : `GlassHeader.bottomRadius = 0` par défaut, plus de rayon en bas.
  Le composant reste paramétrable si un usage futur veut arrondir.
- Les panneaux flottants commencent sous l'en-tête (`en-tête + 8`), comme auparavant sous la barre
  contextuelle.

## Conséquences

- **Positives** : une seule bande de chrome, continuité du flou, lecture immédiate des réglages de
  l'outil, canevas dégagé (plus d'intervalle entre deux barres).
- **Négatives** : l'en-tête est plus haut (95 px + zone de statut) et masque davantage le canevas en
  haut ; sur écran très court, les options d'outil défilent horizontalement (déjà le cas).
- **Impact** : `editor_screen.dart` (composition de l'en-tête), `core/widgets.dart`
  (`GlassHeader.bottomRadius = 0`), captures régénérées. Aucun changement de contrat.

## Réversibilité

Très faible : passer `bottomRadius: Radii.l` et ressortir `ContextBar` dans un `GlassPanel` séparé.

## Références

- `docs/adr/0010-header-bord-a-bord.md`
- `docs/ARCHITECTURE.md` §9
