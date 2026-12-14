# Sources analysées

Journal des sources publiques consultées pour la spécification. Toute fiche `specs/` cite au moins
une ligne de ce tableau.

| Réf | Source | URL | Langue | Consulté le | Version observée | Usage |
|---|---|---|---|---|---|---|
| SRC-01 | Guide utilisateur Pixelmator Pro (Mac) | https://support.apple.com/guide/pixelmator-pro/welcome/macos | EN | 2026-12-14 | guide v5.0 | référence principale : comportements, paramètres, raccourcis |
| SRC-02 | Sommaire du guide (120 pages) | https://support.apple.com/guide/pixelmator-pro/toc | EN | 2026-12-14 | v5.0 | inventaire exhaustif des fonctions |
| SRC-03 | Page produit Pixelmator Pro | https://www.pixelmator.com/pro/ | EN | 2026-12-14 | — | catégories marketing, promesse, ordre de mise en avant |
| SRC-04 | Guide iPad | https://support.apple.com/guide/pixelmator-pro/welcome/ipados | EN | à faire | v5.0 | adaptation tactile (utile pour Android) |
| SRC-05 | Fiche App Store (Mac) | https://apps.apple.com/us/app/id1289583905 | EN | à faire | à relever | captures officielles |
| SRC-06 | Notes de version | à localiser | EN | à faire | — | fonctions récentes |
| SRC-07 | Tutoriels officiels | à localiser | EN | à faire | — | séquences d'usage |

## Constats de cadrage (2026-12-14)

- Le produit est édité par **Apple** depuis le rachat de Pixelmator ; il est distribué via
  l'abonnement **Apple Creator Studio** et en achat unique sur le Mac App Store.
- Plateformes supportées : **macOS 26** et **iPadOS 26** (iPad M1 ou ultérieur). Pas de version
  Android, pas de version Windows : la cible Android est donc un **portage de concepts**, pas une
  migration d'existant.
- Le guide distingue 8 grands domaines : documents, calques, sélections, réglages couleur,
  édition automatique, effets, styles, transformation/retouche, peinture, vecteur, texte, masques,
  IA générative, recadrage, gestion couleur, export. La matrice `FEATURES.md` en dérive.
- Fonctions explicitement liées à l'écosystème Apple (Photos, Universal Control, Apple Pencil,
  Apple Intelligence, presets partagés Mac↔iPad, sidecar) : **hors périmètre**, remplacées par des
  équivalents Android (SAF, partage, stylet USI/S-Pen) ou abandonnées.

## Fonctions verrouillées ou dépendantes d'une plateforme

| Domaine | Dépendance | Traitement |
|---|---|---|
| Super résolution, détourage, débruitage, débanding | ML Apple / Apple Intelligence | modèles ONNX propres ou algorithmes classiques |
| Génération d'images | service externe | hors périmètre |
| Warp | réservé à l'abonnement Creator Studio | inclus dans le plan V2, sans contrainte d'abonnement |
| RAW (750 formats) | Core Image / systèmes Apple | sous-ensemble via `rawler`, V2 |
| Sync Mac↔iPad | iCloud | hors périmètre |
