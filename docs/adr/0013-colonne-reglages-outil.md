# ADR-0013 — Réglages d'outil en colonne verticale, badge document supprimé

- **Statut** : accepté
- **Date** : 2026-12-14
- **Jalon** : M1 (finition du chrome)
- **Complète** : ADR-0012

## Contexte

Le volet de réglages d'outil était une bande **horizontale** de 44 px : la plupart des options
(8 réglages pour le pinceau) restaient invisibles derrière un défilement horizontal peu
découvrable. Par ailleurs, la **pastille d'informations du document** en bas à droite
(« Pinceau · 5472 × 2736 px · sRGB · 8 bits ») chevauchait les panneaux flottants et le rail.

## Décision

- **Suppression du badge document** en bas à droite (`_DocumentBadge`). Le zoom reste en bas à
  gauche ; les informations du document sont dans l'en-tête et la boîte « Propriétés ».
- Les réglages d'outil deviennent une **colonne verticale flottante** :
  - à gauche du rail, sous l'en-tête, **pleine hauteur** (`top: en-tête + 8`, `bottom: 8 + barre système`) ;
  - largeur `clamp(34 % de l'écran, 220, 320)` — « pas trop large », lisible sur téléphone ;
  - contenu : en-tête d'outil (icône, nom, groupe, raccourci, réinitialiser) puis **liste verticale
    défilante** des contrôles (`ControlList`), pas de défilement horizontal.
- **Colonne droite unique** : c'est la même zone qui accueille l'inspecteur (Réglages, Effets,
  Couleur, Historique, Bibliothèque) ou le panneau « Plus » quand on l'ouvre depuis le rail.
  Fermer le panneau (✕) fait revenir les réglages d'outil.
- Sur tablette/desktop, l'inspecteur est **fermé par défaut** : colonne de gauche = calques,
  colonne de droite = réglages d'outil, canevas dégagé. L'inspecteur s'ouvre à la demande.

## Conséquences

- **Positives** : tous les réglages d'outil lisibles au même endroit, défilement naturel, plus de
  chevauchement badge/panneaux, une seule colonne à droite (moins de verre superposé).
- **Négatives** : les choix longs (27 modes de fusion) occupent beaucoup de hauteur ; à remplacer
  plus tard par un sélecteur déroulant. L'inspecteur n'est plus visible par défaut sur desktop.
- **Impact** : `editor_screen.dart` (colonne droite unique), `tool_settings_panel.dart` (nouveau),
  `canvas_view.dart` (badge retiré), `context_bar.dart` supprimé. Captures et APK régénérés.

## Réversibilité

Faible : `ContextBar` peut être réintroduite depuis l'historique Git ; le badge se remet en une
dizaine de lignes dans `CanvasPane`.

## Références

- `docs/adr/0012-volet-reglages-outil.md`
- `docs/ARCHITECTURE.md` §9
