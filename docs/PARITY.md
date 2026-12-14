# Tableau de bord de parité

> Généré à chaque fin de jalon à partir de `FEATURES.md`, des tests et des goldens.
> Ne pas éditer à la main : les valeurs sont produites par les jalons.

## Jalon courant

| | |
|---|---|
| Jalon | M1 — Interface complète |
| Date | 2026-12-14 |
| Fonctions avec point d'entrée UI | 118 / 118 |
| Fonctions validées fonctionnellement | 0 (branchement cœur à partir de M2) |
| Écarts ouverts | actions simulées : export, pipette, actions « M2 » |

> M1 valide la **couverture d'interface**, pas le comportement. La colonne « validées » ne passera à 1
> qu'avec un golden ou un test d'intégration branché sur le cœur Rust.

## Par domaine

| Domaine | Visées | Validées | Écarts | Bloquants | Commentaire |
|---|---|---|---|---|---|
| Documents et formats | | | | | |
| Calques | | | | | |
| Sélections | | | | | |
| Couleur et réglages | | | | | |
| Gestion couleur | | | | | |
| Effets | | | | | |
| Retouche | | | | | |
| Peinture | | | | | |
| Vecteur et texte | | | | | |
| Recadrage / taille | | | | | |
| Intelligence | | | | | |
| Interface | | | | | |
| Plateforme | | | | | |

## Rendu (goldens)

| Classe d'opérateur | Cas | Passés | SSIM min | ΔE00 moyen | ΔE00 max |
|---|---|---|---|---|---|
| Géométrie | | | — | — | — |
| Couleur | | | | | |
| Effets | | | | | |
| Retouche / ML | | | | | |

## Parcours canoniques

| # | Parcours | État | Durée | Notes |
|---|---|---|---|---|
| 1 | Recadrer et exporter | ⬜ | | |
| 2 | Détourer et recomposer | ⬜ | | |
| 3 | Exposition et balance des blancs | ⬜ | | |
| 4 | Courbe en S sur calque de réglage | ⬜ | | |
| 5 | Composition 3 calques + ombre + fusion | ⬜ | | |
| 6 | Réparation (suppression d'objet) | ⬜ | | |
| 7 | Clone | ⬜ | | |
| 8 | Détourage de cheveux | ⬜ | | |
| 9 | Affiche (dégradé, vecteurs, texte sur tracé) | ⬜ | | |
| 10 | Super-résolution ×2 puis export | ⬜ | | |
| 11 | Aplatir, redimensionner web, partager | ⬜ | | |
| 12 | 30 undo/redo sans dérive | ⬜ | | |

## Performance (appareil de référence : à compléter)

| Scénario | Cible | Mesuré | État |
|---|---|---|---|
| Ouverture 12 MP | ≤ 1,5 s | | |
| Pan/zoom 12 MP | 60 fps | | |
| Trait de pinceau 2048² | input-to-photon ≤ 50 ms | | |
| Composition 8 calques | ≤ 120 ms | | |
| Export JPEG 12 MP | ≤ 800 ms | | |
| Mémoire 24 MP / 8 calques | ≤ 1,5 Go | | |
