# Tableau de bord de parité

> Généré à chaque fin de jalon à partir de `FEATURES.md`, des tests et des goldens.
> Ne pas éditer à la main : les valeurs sont produites par les jalons.

## Jalon courant

| | |
|---|---|
| Jalon | M4 — Outils de base |
| Date | 2026-12-14 |
| Fonctions avec point d'entrée UI | 118 / 118 |
| Fonctions validées fonctionnellement | 10 / 118 (outils M4 + sélections/retouche de base) |
| Écarts ouverts | export réel/IO (M6), réglages couleur (M5), texte/vecteur (M7), retouche avancée (M8), mesure input-to-photon appareil |

> M4 valide les sélections (SEL-01/02/03/04/07), le pinceau et la gomme
> (PNT-01/02), le recadrage/redressement (CRV-01), la transformation libre
> (CRV-07/LYR-16) et les gestes stylet côté canevas (UI-03/PLT-03, mesure
> appareil restante). Voir `docs/M4.md` §5.

## Par domaine

| Domaine | Visées | Validées | Écarts | Bloquants | Commentaire |
|---|---|---|---|---|---|
| Documents et formats | | | | | |
| Calques | | | | | |
| Sélections | 10 | 5 | 0 | 0 | SEL-01..04, SEL-07 validés (golden + tests) ; SEL-05/06/08..10 en V1/V2 |
| Couleur et réglages | 18 | 0 | 18 | 0 | M5 |
| Gestion couleur | 5 | 0 | 5 | 0 | M5 |
| Effets | 11 | 0 | 11 | 0 | M5/M8/M9 |
| Retouche | 10 | 0 | 10 | 0 | M8 (hors pinceau de base) |
| Peinture | 8 | 2 | 6 | 0 | PNT-01/02 validés ; remplissage/dégradés en V1 |
| Vecteur et texte | 17 | 0 | 17 | 0 | M7 |
| Recadrage / taille | 7 | 2 | 5 | 0 | CRV-01 non destructif, CRV-07/LYR-16 bilinéaire validés |
| Intelligence | | | | | |
| Interface | | | | | |
| Plateforme | | | | | |

## Rendu (goldens)

| Classe d'opérateur | Cas | Passés | SSIM min | ΔE00 moyen | ΔE00 max |
|---|---|---|---|---|---|
| Géométrie (16 goldens M3 + M4) | 16 | 16 | — | — | — |
| Couleur | | | | | |
| Effets | | | | | |
| Retouche / ML | | | | | |

## Parcours canoniques

| # | Parcours | État | Durée | Notes |
|---|---|---|---|---|
| 1 | Recadrer et exporter | 🟡 | | recadrage/redressement non destructif livré (M4) ; export réel M6 |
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
| 12 | 30 undo/redo sans dérive | 🟡 | | undo réel COW depuis M3, gestes pinceau coalescés M4 ; recette 30 opérations complète en M9 |

## Performance (appareil de référence : à compléter)

| Scénario | Cible | Mesuré | État |
|---|---|---|---|
| Ouverture 12 MP | ≤ 1,5 s | | |
| Pan/zoom 12 MP | 60 fps | | |
| Trait de pinceau 2048² | input-to-photon ≤ 50 ms | moteur p95 0,248 ms/éch. (Apple M4, hôte) | 🟡 moteur OK, mesure appareil à faire |
| Composition 8 calques | ≤ 120 ms | 89,22 ms médiane (8 calques 12 MP, Apple M4) | ✅ |
| Export JPEG 12 MP | ≤ 800 ms | | |
| Mémoire 24 MP / 8 calques | ≤ 1,5 Go | | |
