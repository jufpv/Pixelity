# Tableau de bord de parité

> Généré à chaque fin de jalon à partir de `FEATURES.md`, des tests et des goldens.
> Ne pas éditer à la main : les valeurs sont produites par les jalons.

## Jalon courant

| | |
|---|---|
| Jalon | M5 — Couleur et réglages |
| Date | 2026-12-14 |
| Fonctions avec point d'entrée UI | 118 / 118 |
| Fonctions validées fonctionnellement | 29 / 118 (M4 : 10 ; M5 : 15 réglages + 3 gestion couleur + LYR-10) |
| Écarts ouverts | export réel/IO (M6), actions pipette/auto/lissage/LUT fichier/colorMatch source (M6), finitions ADJ-16 (V2), texte/vecteur (M7), retouche avancée/ML (M8), mesure input-to-photon tablette Android, preview « ajuster à la fenêtre », grand gamut/16 bits (M9/V2) |

> M5 valide les réglages du catalogue (ADJ-02 à ADJ-11, ADJ-13 à ADJ-15, ADJ-17,
> ADJ-18), la gestion couleur (CLR-01/02/04) et les calques de réglage (LYR-10).
> ADJ-01 est partielle (température/teinte validées ; actions « Définir le point
> gris » et « Balance automatique » présentes mais non câblées), ADJ-12 LUT n'a
> qu'une identité sans fichier chargé (lecture/parsing M6) et ADJ-16 (finitions
> stylisées) reste en V2. Les 18 réglages du catalogue/FEATURES sont couverts
> contre 24 annoncés dans `docs/PLAN.md` §5 (écart de comptage documenté dans
> `docs/M5.md` §1 et §6). Voir `docs/M5.md` §5.

## Par domaine

| Domaine | Visées | Validées | Écarts | Bloquants | Commentaire |
|---|---|---|---|---|---|
| Documents et formats | | | | | |
| Calques | 16 | 2 | 14 | 0 | LYR-10 calques de réglage validés (M5) ; LYR-16 transformations validé (M4) ; autres LYR en M6/M7/V1/V2 |
| Sélections | 10 | 5 | 0 | 0 | SEL-01..04, SEL-07 validés (golden + tests) ; SEL-05/06/08..10 en V1/V2 |
| Couleur et réglages | 18 | 15 | 3 | 0 | 18 lignes FEATURES : ADJ-02..11, 13..15, 17, 18 validés (corpus 128² + 8 goldens M5 + tests) ; ADJ-01 partielle (actions point gris/auto inertes) ; ADJ-12 LUT = identité sans fichier (M6) ; ADJ-16 V2 non traité ; `lut`/`colorMatch`/`superResolution` identités documentées |
| Gestion couleur | 5 | 3 | 2 | 0 | CLR-01/02/04 validés (ICC purs + `lcms2`, ΔE00 moyen ≤ 0,005 / max ≤ 0,619 ; golden P3 ; profil réversible) ; CLR-03 (8/16 bits) et CLR-05 (grand gamut écran) V2 |
| Effets | 11 | 0 | 11 | 0 | M5/M8/M9 |
| Retouche | 10 | 0 | 10 | 0 | M8 (hors pinceau de base) |
| Peinture | 8 | 2 | 6 | 0 | PNT-01/02 validés ; remplissage/dégradés en V1 |
| Vecteur et texte | 17 | 0 | 17 | 0 | M7 |
| Recadrage / taille | 7 | 2 | 5 | 0 | CRV-01 non destructif, CRV-07 bilinéaire validés (LYR-16 compté dans Calques) |
| Intelligence | | | | | |
| Interface | | | | | |
| Plateforme | | | | | |

## Rendu (goldens)

| Classe d'opérateur | Cas | Passés | SSIM min | ΔE00 moyen | ΔE00 max |
|---|---|---|---|---|---|
| Géométrie (16 goldens M3 + M4) | 16 | 16 | — | — | — |
| Couleur — goldens M5 (dont P3 analytique) | 8 | 8 | 1,000000 (P3) | 0,0005 (P3) | 0,4906 (P3) |
| Couleur — corpus M5 (18 réglages, 10 réf. analytiques, profils) | 9 tests / 18 opérateurs | 9 | 0,999998 | 0,0142 | 0,8835 |
| Effets | | | | | |
| Retouche / ML | | | | | |

> Goldens : **24** au total (12 M3 + 4 M4 + 8 M5). Les 8 goldens M5 sont des
> seuils de non-régression perceptuels (`SSIM ≥ 0,995`, ΔE00 moyen ≤ 1,0, max
> ≤ 3,0) produits par notre moteur ; `m5_profile_p3` est en plus comparé à une
> référence analytique `f64` (SSIM 1,000000, ΔE00 moyen 0,0005, max 0,4906).
> Métriques `imagin-color` (pur contre `lcms2`) : sRGB 0,000/0,000, Display P3
> moyen 0,005 / max 0,619, Adobe RGB 0,003/0,564, ProPhoto RGB 0,004/0,618,
> aller-retour sRGB→P3→sRGB 0,058/0,630. Corpus `m5_color_corpus.rs` : ΔE00
> moyen maximal 0,0142 (`vibrance`), max maximal 0,8835 (`levels`), SSIM minimal
> 0,999998. Limite spatiale mesurée : 1 952 pixels de bord sur `clarity` 300².

## Parcours canoniques

| # | Parcours | État | Durée | Notes |
|---|---|---|---|---|
| 1 | Recadrer et exporter | 🟡 | | recadrage/redressement non destructif livré (M4) ; export réel M6 |
| 2 | Détourer et recomposer | ⬜ | | |
| 3 | Exposition et balance des blancs | 🟡 | | réglages livrés : opérateurs exposition et balance des blancs, calques de réglage, golden `m5_exposure_wb`, profil ; RAW/JPEG et export réels M6 ; actions pipette de gris/auto non câblées |
| 4 | Courbe en S sur calque de réglage | ✅ | | test corpus `scenario_canonique_courbe_en_s_sur_calque_masque` (pixel-exact hors masque, tous les pixels masqués modifiés) + golden `m5_levels_curves` + curseur « Courbe en S » UI ; corpus synthétique (chargement/export réels M6) |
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
| Slider de réglage en preview écran (1600 × 900) | ≥ 30 fps (≤ 33,33 ms) | 26,91 ms médiane (Apple M4, hôte ; p95 29,32 ms, max 30,68 ms) | ✅ hôte ; appareil à faire |
| Application d'un réglage pleine résolution 12 MP | ≤ 300 ms | 208,99 ms médiane (Apple M4, hôte ; max 211,20 ms) | ✅ hôte ; appareil à faire |
| Trait de pinceau 2048² | input-to-photon ≤ 50 ms | moteur p95 0,248 ms/éch. (Apple M4, hôte) | 🟡 moteur OK, mesure appareil à faire |
| Composition 8 calques | ≤ 120 ms | 89,22 ms médiane (8 calques 12 MP, Apple M4) | ✅ |
| Export JPEG 12 MP | ≤ 800 ms | | |
| Mémoire 24 MP / 8 calques | ≤ 1,5 Go | | |
