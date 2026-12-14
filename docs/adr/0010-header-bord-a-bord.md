# ADR-0010 — En-tête bord à bord et suppression du dock

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : revue humaine
- **Jalon** : M1 (révision de la disposition)
- **Complète** : ADR-0009 (panneaux flottants)

## Contexte

Deux constats sur la disposition issue de l'ADR-0009 :

1. le **dock** dupliquait des actions déjà présentes ou déplaçables : « Calques » et « Réglages »
   existaient aussi dans le rail, et il consommait 54 px de hauteur sur téléphone ;
2. l'en-tête flottait **sous** la barre d'état : décalage visuel, zone de statut non intégrée,
   sensation de deux barres empilées, et aucun flou derrière les icônes système.

## Options

| Option | Avantages | Inconvénients |
|---|---|---|
| A — garder le dock et descendre la barre d'état dans le header | peu de changement | hauteur perdue, deux zones de navigation |
| B — supprimer le dock, déplacer les panneaux dans le rail, header bord à bord | canevas maximal, une seule rangée d'outils, statut intégré | rail plus long, en-tête qui masque le haut du canevas |
| C — mettre les panneaux dans un menu de l'en-tête | en-tête léger | moins découvrable, plus de gestes |

## Décision

**Option B** :

- le **dock est supprimé** ; les lanceurs de panneaux sont placés dans la **sidebar d'outils**
  (bas du rail, zone fixe) : Calques, Réglages, Effets, Couleur, et Plus sur téléphone ;
  sur tablette/desktop, « Plus » reste le menu de l'en-tête (exporter, propriétés, préférences) ;
- le rail reste **visible en permanence**, y compris quand un panneau est ouvert ; sur téléphone le
  panneau flottant s'arrête à gauche du rail (`right: 62`) ;
- **`GlassHeader`** : composant bord à bord en haut de l'écran, qui inclut la zone de barre d'état
  Android et le menu du document (retour, nom du fichier, annuler/rétablir, zoom, plus), avec flou
  d'arrière-plan, coins supérieurs carrés et inférieurs arrondis ;
- **bord à bord système** : `SystemUiMode.edgeToEdge`, barres de statut et de navigation
  transparentes, icônes claires ; les marges proviennent de `MediaQuery` (`padding.top`,
  `viewPadding.bottom`), et les panneaux sont remontés au-dessus de la barre de navigation ;
- la barre contextuelle reste un panneau flottant sous l'en-tête.

## Conséquences

- **Positives** : +54 px de canevas sur téléphone, zone de statut réellement intégrée (flou
  continu), une seule rangée d'outils, pas d'action dupliquée.
- **Négatives / dette** : rail plus haut (les outils défilent, les panneaux restent fixes en bas) ;
  l'en-tête masque le haut du canevas sur les documents zoomés (comportement assumé, identique à la
  référence) ; sur Android < 15, le mode bord à bord est appliqué par l'application.
- **Impact** : `editor_screen.dart` (disposition, plus de `SafeArea` autour du canevas),
  `core/widgets.dart` (`GlassHeader`), `tool_rail.dart` (`RailPanelAction`), `main.dart` (system UI),
  tests et captures.

## Réversibilité

Moyenne : réintroduire un dock = ajouter un `Positioned` bas et retirer les actions `Plus` du rail ;
remettre l'en-tête flottant = envelopper `_TopBar` dans un `GlassPanel` avec marges.

## Références

- `docs/adr/0009-panneaux-flottants.md`
- `docs/ARCHITECTURE.md` §9
- `ui/lib/core/widgets.dart` (`GlassHeader`)
