# ADR-0015 — Indicateur de zoom dynamique dans l'en-tête, pastille du canevas supprimée

- **Statut** : accepté
- **Date** : 2026-12-14
- **Jalon** : M1 (finition du chrome)

## Contexte

Deux contrôles de zoom coexistaient :

1. une **pastille flottante sur le canevas** (`− 32 % +`), en bas de l'écran ;
2. un **chip dans l'en-tête** (en haut à droite) qui affichait une valeur figée : le pincement
   modifiait un facteur *local* à `CanvasPane`, jamais répercuté dans l'en-tête.

Le zoom était donc incohérent entre les deux affichages, et la pastille occupait le canevas.

## Décision

- **Suppression de la pastille** `_ZoomControls` du canevas.
- Le **chip de l'en-tête** devient la seule commande de zoom et il est **dynamique** :
  - il écoute un `CanvasZoom` (`ChangeNotifier`) partagé ; **pincement et double-tap le mettent à
    jour en temps réel** ;
  - le pourcentage affiché est le **zoom réel** (`fitScale × facteur`, 100 % = 1 pixel écran par
    pixel document), et non plus une valeur nominale ;
  - appui → menu : Zoom avant, Zoom arrière, Ajuster à l'écran, puis 25 / 50 / 100 / 200 / 400 % ;
  - visible sur toutes les largeurs (il était masqué sous 620 px).
- Le `fit` est calculé par `CanvasPane` (dimensions du viewport et du document) et publié au
  contrôleur via un callback post-frame ; `factor = 1` correspond à l'ajustement.
- Les méthodes de zoom quittent `PixelitySession` : le zoom est un état de vue, pas de domaine.
  `CanvasZoom` est créé et libéré par l'écran d'édition.

## Conséquences

- **Positives** : une seule commande de zoom, valeur exacte, réaction immédiate au pincement,
  canevas dégagé, contrat de session plus propre.
- **Négatives** : le pourcentage est plus petit qu'avant (7 % sur téléphone, 24 % sur 1360 px)
  puisqu'il reflète la réalité ; le menu remplace les boutons +/− de la pastille.
- **Impact** : `canvas_zoom.dart` (nouveau), `canvas_view.dart` (pastille retirée, zoom délégué),
  `editor_screen.dart` (chip), `session.dart`/`mock_session.dart` (API zoom retirée). Captures et
  APK régénérés.

## Réversibilité

Faible : réintroduire une pastille liée au même `CanvasZoom`, ou remettre l'API de zoom dans la
session si un jour le cœur Rust pilote la vue.

## Références

- `docs/ARCHITECTURE.md` §9
- `ui/lib/features/editor/canvas_zoom.dart`
