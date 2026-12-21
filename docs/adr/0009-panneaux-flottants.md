# ADR-0009 — Panneaux flottants avec flou d'arrière-plan

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : D2 (cadrage), revue humaine
- **Jalon** : M1 (révision de la disposition)

## Contexte

M1 livrait des panneaux **docked** (calques à gauche, inspecteur à droite), hérités d'une
disposition « bureau ». Or :

1. la référence fonctionnelle place les panneaux **au-dessus du canevas**, en surfaces flottantes
   translucides, ce qui garde l'image visible et le canevas plein cadre ;
2. la cible est tactile : un canevas plein écran est plus naturel, et les panneaux doivent pouvoir
   se fermer pour libérer la surface ;
3. les composants d'écran déjà produits (calques, réglages, effets, couleur, historique,
   bibliothèque) doivent être **conservés** : seule la composition du chrome change.

## Options

| Option | Avantages | Inconvénients |
|---|---|---|
| A — conserver les panneaux docked | simple, pas de flou, densité constante | réduit le canevas, s'éloigne de la référence |
| B — feuilles modales systématiques | mobile-friendly | masque le canevas, pas de travail en parallèle panneau/canevas |
| C — panneaux flottants en verre | canevas plein cadre, plusieurs panneaux ouverts, vision de l'image au travers | coût du flou, contraste variable, plus de gestion d'état |

## Décision

**Option C** :

- le canevas est **plein cadre** (`Positioned.fill`) et les panneaux sont des surfaces flottantes
  (`GlassPanel` : `BackdropFilter` + teinte sombre + liseré clair + ombre) ;
- panneaux **fermables** (croix dans l'en-tête), réouverture par le rail d'outils ou le dock ;
- barycentre tactile identique : sur téléphone, un seul panneau flottant au-dessus du dock ;
  sur tablette/desktop, calques à gauche, inspecteur à droite, rail d'outils flottant à droite ;
- les pastilles du canevas (zoom, informations) sont **décalées** des panneaux (`leftInset`,
  `rightInset`, `bottomInset`) ;
- les règles sont désactivées par défaut : elles seraient masquées par le chrome flottant
  (le réglage reste disponible).

## Conséquences

- **Positives** : fidélité au principe de la référence, canevas utile sur toute la surface,
  composants existants réutilisés sans réécriture, plusieurs panneaux ouverts simultanément.
- **Négatives / dette** :
  - un `BackdropFilter` par panneau visible ; sur appareil faible, prévoir une option
    « réduire la transparence » (`GlassPanel.blurOverride = 0`) et un flou plus faible ;
  - contraste variable derrière le verre : la palette texte reste claire et les surfaces internes
    (champs, cartes) gardent un fond opaque local ;
  - les panneaux interceptent les gestes : le canevas n'est manipulable que hors panneaux ;
  - deux niveaux d'en-tête dans l'inspecteur (onglets + en-tête de panneau) : assumé à ce stade,
    à fusionner si la densité devient un problème.
- **Impact** : `ui/lib/features/editor/editor_screen.dart` (composition), `core/widgets.dart`
  (`GlassPanel`), `tool_rail.dart` (bascules de panneaux), `canvas_view.dart` (insets).
  Aucune modification des panneaux eux-mêmes. Captures régénérées dans `docs/screenshots/`.

## Réversibilité

Faible : remplacer `GlassPanel` par un conteneur opaque et passer la disposition en `Row` suffit à
revenir à des panneaux docked. Le contrat `PixelitySession` n'est pas concerné.

## Références

- `docs/PLAN.md` §5 (M1), §4.6
- `docs/ARCHITECTURE.md` §9 (Flutter)
- `ui/lib/core/widgets.dart` (`GlassPanel`)
