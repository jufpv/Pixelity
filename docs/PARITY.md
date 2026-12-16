# Tableau de bord de parité

> Généré à chaque fin de jalon à partir de `FEATURES.md`, des tests et des goldens.
> Ne pas éditer à la main : les valeurs sont produites par les jalons.

## Jalon courant

| | |
|---|---|
| Jalon | M8 — Retouche classique et effets (🟡 intégré sur hôte, limites ciblées restantes — base `bc51d9a`) |
| Date | 2026-12-16 (audit après fusion `bc51d9a`) |
| Fonctions avec point d'entrée UI | 141 / 141 (toutes les lignes hors HORS ; inventaire `FEATURES.md` : 146 lignes dont 5 HORS) |
| Fonctions validées fonctionnellement | 48 / 141 (inchangé : M4 : 10 ; M5 : 19 ; M6 : 7 — DOC-01, DOC-02, DOC-03, DOC-04, DOC-15, DOC-18, PLT-01 ; M7 : 12 — VEC-01 à VEC-06, TYP-01 à TYP-04, TYP-06, LYR-08 ; **aucune nouvelle fonction M8 comptée comme validée à parité complète** : pile d'effets et actions automatiques intégrées et testées, mais limites ciblées (halo render.rs non branché, retouche source/aligned/sampleAll non transmis par session.rs, repair > 2 s, pas de goldens PNG/Android), voir encadré M8) |
| Écarts ouverts | validation SAF/`ShareSheet` sur appareil réel (hôte/APK debug compilé seulement), DOC-19 presse-papiers système (V1 placeholder), DOC-20 glisser-déposer non livré, WAL complet coûteux sans delta/compaction et préférences `autosave`/`autosaveSeconds` non pilotes, EXIF/ICC non réinjectés à l'export (`keep_metadata` sans effet), WebP exporté sans perte uniquement, HEIC/PSD/PDF/SVG/RAW non exportés/importés (RAW V2), `.imgn` sans historique undo, mesures appareil Android et corpus photos réelles, actions M5 pipette/auto/lissage/LUT fichier/colorMatch source non câblées, finitions ADJ-16 (V2), M7 : styles de groupe non appliqués, presets texte/style V2 (`TYP-05`, `LYR-09`), booléennes polygonales (courbes aplaties), édition de nœuds non coalescée, aucun benchmark 60 fps ni golden/planche-contact M7 ni validation ±1 px famille par famille, **M8** : contrat halo `tile_halo`/`apply_buffer_at` des réglages spatiaux non branché dans `render.rs` (coutures/TPDF local possibles en multi-tuiles), retouche PatchMatch/clone source/aligned/sampleAll disponible dans le cœur mais non transmis depuis `session.rs`, `retouche/repair` 3 591 ms > 2 s dans la campagne complète (à confirmer), rendu des effets en prépass plein buffer (API `apply_effect_tiled` non branchée dans le renderer ; RSS ≈ 646 Mio `gaussian`), `RasterizeEffects` limité aux calques raster, presets EFF-10 mono-effet appliqués au brouillon (pas d'entrée « Preset — <nom> »), `displace` sans carte, cours brosses dodge/burn/sharpen/soften/saturate absentes du benchmark, rayons extrêmes/Lanczos-3/×1,5/×3/×4/preview 30 fps non mesurés, pas de golden PNG M8 ni mesure Android, profil radial retouche avec hardness+pression, IA locale facultative (M11), grand gamut/16 bits, LUT 3D et profils personnalisés (V2/M9) |

> **M8 est intégré sur hôte (audit après fusion `bc51d9a`)** : sont livrés et testés —
> pile d'effets non destructive Rust+FFI+Dart+UI (31 effets linéaires prémultipliés, formules
> alignées, API tuilée avec halo testée sur 31 effets ≤ 1 niveau, `EffectInstance` sur calque,
> prépass avant opacité/masque/transformation/fusion, commandes ajout/édition/toggle/
> réordonnancement/suppression/rastérisation, contrôles `effect:<instance_id>`, historique/
> undo/redo/coalescence, duplication/suppression, `.imgn`/WAL, FFI + Dart + panneau Effets avec
> pile et presets EFF-10 mono-effet, cache d'assets renderer), actions automatiques
> AIM-01/02/03/05 intégrées session/FFI/Dart/UI (amélioration par réglages M5 non destructifs,
> détourage par masque doux annulable, recadrage/redressement affine non destructif,
> super-résolution Lanczos-3 avec garde 100 MP et serveur refusé), débruiter/débander/
> super-résolution réécrits (bilatéral Rapide/Qualité/IA locale, Sobel+TPDF global,
> `apply_super_resolution`, contrat `tile_halo`/`apply_buffer_at`), retouche cœur PatchMatch
> (7×7, modes Objet/Réparation/Correcteur, garde 16 MP) et clone source/aligned/sampleAll.
> **Limites restantes** : contrat halo non branché dans `render.rs` (calques de réglage
> spatiaux tuilés sans halo/origine), retouche source/aligned/sampleAll non transmis par
> `session.rs` (nouvelle instance par geste), `retouche/repair` 3 591 ms > 2 s dans la
> campagne (à confirmer/optimiser), prépass effets plein buffer non branché sur
> `apply_effect_tiled`, rastérisation raster seulement, presets mono-effet sans entrée dédiée,
> `displace` sans carte, bokeh 959,5 ms / oil 324,3 ms OK sur hôte mais défauts seuls et
> mono-thread, brosses dodge/burn/sharpen/soften/saturate absentes du benchmark, pas de
> goldens PNG ni métriques perceptuelles, pas 12 MP Android. Tests : **124 Rust ciblés M8**
> (`cargo test --workspace` 697 verts) et **39 Flutter M8** (`flutter test` 247 verts + 6
> ignorés, `flutter analyze` vert). Détail : `docs/M8.md`, journal `JOURNAL-M8.md` §8, specs
> M8 mises à jour.
>
> **M7 valide** le modèle vectoriel pur et sa rastérisation CPU (10 formes,
> plume, plume libre, édition de nœuds/poignées, opérations booléennes), le
> texte façonné par `cosmic-text`/`swash` avec 20 polices OFL embarquées
> (formatage, alignement, retour à la ligne, texte sur tracé, conversion en
> contour), les styles de calque non destructifs (contour, ombres portées,
> remplissage uni/dégradés) et l'extension additive du format `.imgn` 1.0
> (VEC-01 à VEC-06, TYP-01 à TYP-04, TYP-06, LYR-08 ; pont FFI 0.7.0). Les
> presets de texte (`TYP-05`) et de style (`LYR-09`) restent V2, les styles de
> groupe ne sont pas appliqués, les booléennes produisent des tracés
> polygonaux, et le DoD « ±1 px sur 20 polices » / « édition de nœuds à 60 fps »
> n'est pas couvert par un benchmark, un golden ou une planche-contact dédiés.
> Voir `docs/M7.md` §5 et §6.
>
> **M6 valide** l'import réel JPEG/PNG/WebP/TIFF/HEIC (EXIF, orientation, ICC),
> l'export réel PNG/JPEG/WebP lossless/TIFF, le format natif `.imgn` 1.0 sans
> perte, l'autosave WAL avec reprise, l'export réel/partage Android et la
> sauvegarde `.imgn` (DOC-01/02/03/04/15/18, PLT-01). Les parcours SAF et
> `ShareSheet` sont implémentés et l'APK debug compile, mais ne sont pas encore
> testés sur appareil réel ; le presse-papiers (DOC-19/PLT-05) reste un
> placeholder V1 et le glisser-déposer (DOC-20) n'est pas livré. À la clôture
> M6, les domaines Couleur, Calques, Sélections, Peinture, Recadrage, Effets,
> Retouche, Vecteur et Intelligence restaient dans l'état M5/M4. Voir `docs/M6.md` §5 et §6.
>
> **Correction de comptage** : `FEATURES.md` contient **146** lignes (25 MVP,
> 70 V1, 46 V2, 5 HORS) ; la synthèse précédente (118) et le tableau de bord
> M5 (29 / 118) étaient obsolètes. Le dénominateur retenu est **141** fonctions
> hors HORS ; la synthèse de `FEATURES.md` §14 est alignée sur ces chiffres.

## Par domaine

| Domaine | Visées | Validées | Écarts | Bloquants | Commentaire |
|---|---|---|---|---|---|
| Documents et formats | 20 | 6 | 14 | 0 | M6 : DOC-01/02/03/04/15/18 validés (import/export réels, `.imgn`, WAL/reprise, partage ; hôte/APK compilé, SAF/partage à tester sur appareil). DOC-19 presse-papiers = placeholder V1 ; DOC-20 glisser-déposer non livré ; DOC-05..14,16,17 hors M6 (PSD/PDF/SVG/RAW renvoient `unsupported_format`, RAW V2) |
| Calques | 16 | 3 | 13 | 0 | LYR-10 calques de réglage validés (M5) ; LYR-16 transformations validé (M4) ; LYR-08 styles de calque (contour, ombres portées, remplissage uni/dégradé) validés M7 sur raster/texte/vecteur — styles de groupe non appliqués et presets LYR-09 V2 ; autres LYR en V1/V2 |
| Sélections | 10 | 5 | 5 | 0 | SEL-01..04, SEL-07 validés (golden + tests) ; SEL-05/06/08..10 en V1/V2 |
| Couleur et réglages | 18 | 15 | 3 | 0 | 18 lignes FEATURES : ADJ-02..11, 13..15, 17, 18 validés (corpus 128² + 8 goldens M5 + tests) ; ADJ-01 partielle (actions point gris/auto inertes) ; ADJ-12 LUT = identité sans fichier (lecture LUT non livrée en M6) ; ADJ-16 V2 non traité ; `lut`/`colorMatch`/`superResolution` identités documentées |
| Gestion couleur | 5 | 3 | 2 | 0 | CLR-01/02/04 validés (ICC purs + `lcms2`, ΔE00 moyen ≤ 0,005 / max ≤ 0,619 ; golden P3 ; profil réversible) ; CLR-03 (8/16 bits) et CLR-05 (grand gamut écran) V2 |
| Effets | 11 | 0 | 11 | 0 | M8 intégré hôte : 31 effets linéaires/formules alignées + API tuilée testée (≤ 1 niveau), pile non destructive Rust+FFI+Dart+UI (modèle, prépass, commandes, undo/redo, `.imgn`/WAL, rastérisation raster, cache assets renderer), panneau pile + presets EFF-10 mono-effet ; `bokeh` 959,5 ms / `oil` 324,3 ms (hôte). Limites : prépass plein buffer (`apply_effect_tiled` non branché renderer), presets mono-effet, `displace` sans carte, EFF-09 inchangé, pas de golden PNG |
| Retouche | 10 | 0 | 10 | 0 | M8 cœur+session+UI : 9 outils (26 tests cœur, 4 session, 11 Flutter), PatchMatch/modes/garde 16 MP et clone `CloneSource`/`aligned`/`sampleAll` testés au niveau cœur ; RTC-08/09 opérateurs M5 réécrits conformes et halo testé manuellement. Limites : source/aligned/sampleAll non transmis par `session.rs`, `repair` 3 591 ms > 2 s en campagne, halo non branché dans `render.rs`, pas de golden/Android ; RTC-10 V2 hors lot |
| Peinture | 8 | 2 | 6 | 0 | PNT-01/02 validés ; remplissage/dégradés en V1 |
| Vecteur et texte | 12 | 11 | 1 | 0 | M7 : VEC-01..06 (formes, plume, plume libre, édition de nœuds, booléennes, texte sur tracé) et TYP-01..04, TYP-06 (texte, formatage, alignement, couleur, conversion en contour) validés (17 tests `imagin-core/tests/vector`, 25 tests `m7_*` render-cpu, 9 tests `m7_layers`, 21 tests Flutter M7, FFI 0.7.0) ; TYP-05 presets de texte V2 non livré ; pas de golden/planche-contact ni de validation ±1 px famille par famille |
| Recadrage / taille | 7 | 2 | 5 | 0 | CRV-01 non destructif, CRV-07 bilinéaire validés (LYR-16 compté dans Calques) ; CRV-06 redimensionnement document non livré (l'export M6 applique seulement une échelle de sortie) |
| Intelligence | 8 | 0 | 8 | 0 | M8 intégré session/FFI/Dart/UI : AIM-01/02/03/05 (amélioration M5 non destructive, détourage masque annulable, recadrage affine non destructif, super-résolution Lanczos-3/undo/garde 100 MP/serveur refusé) ; 16 tests cœur, 9 session, 1 FFI, 6 Flutter. Limites : qualité classique sans ML, `face` no-op, pas de mesure Lanczos/analyse 12 MP ni Android/golden ; IA locale M11 facultative/V2 (3 HORS génératif) |
| Interface | 14 | 0 | 14 | 0 | Points d'entrée M1 ; aucune nouvelle validation fonctionnelle comptée en M6/M7 |
| Plateforme | 7 | 1 | 6 | 0 | PLT-01 SAF/partage livré (canal `com.jufpv.imagin/io`, `FileProvider`, APK debug compilé, tests Flutter avec canal mocké) — **à tester sur appareil réel** ; PLT-05 presse-papiers V1 placeholder ; autres V2/V1 |

## Rendu (goldens)

| Classe d'opérateur | Cas | Passés | SSIM min | ΔE00 moyen | ΔE00 max |
|---|---|---|---|---|---|
| Géométrie (16 goldens M3 + M4) | 16 | 16 | — | — | — |
| Couleur — goldens M5 (dont P3 analytique) | 8 | 8 | 1,000000 (P3) | 0,0005 (P3) | 0,4906 (P3) |
| Couleur — corpus M5 (18 réglages, 10 réf. analytiques, profils) | 9 tests / 18 opérateurs | 9 | 0,999998 | 0,0142 | 0,8835 |
| Effets (M8 : 31 empreintes FNV 16×16 + rendu tuilé ≤ 1 niveau, pas de PNG) | 31 | 31 | — | — | — |
| Retouche / ML / réglages M8 (tests comportementaux, aucun golden PNG) | — | — | — | — | — |
| Vecteur / texte / styles (M7, tests ciblés sans golden PNG) | 25 | 25 | — | — | — |

> Goldens : **24** au total (12 M3 + 4 M4 + 8 M5). Les 8 goldens M5 sont des
> seuils de non-régression perceptuels (`SSIM ≥ 0,995`, ΔE00 moyen ≤ 1,0, max
> ≤ 3,0) produits par notre moteur ; `m5_profile_p3` est en plus comparé à une
> référence analytique `f64` (SSIM 1,000000, ΔE00 moyen 0,0005, max 0,4906).
> Métriques `imagin-color` (pur contre `lcms2`) : sRGB 0,000/0,000, Display P3
> moyen 0,005 / max 0,619, Adobe RGB 0,003/0,564, ProPhoto RGB 0,004/0,618,
> aller-retour sRGB→P3→sRGB 0,058/0,630. Corpus `m5_color_corpus.rs` : ΔE00
> moyen maximal 0,0142 (`vibrance`), max maximal 0,8835 (`levels`), SSIM minimal
> 0,999998. Limite spatiale mesurée : 1 952 pixels de bord sur `clarity` 300².
> M6 n'ajoute aucun golden : les 24 goldens M3/M4/M5 restent inchangés ; la
> couverture M6 passe par 26 tests `imagin-io` (17 codec, 5 `.imgn`, 4 WAL),
> les tests FFI (39 côté Rust, 24 côté Dart) et 15 tests Flutter M6.
> M7 n'ajoute **aucun golden PNG ni planche-contact** : les 24 goldens restent
> inchangés ; la couverture M7 passe par 17 tests `imagin-core/tests/vector`,
> 25 tests `imagin-render-cpu/tests/m7_{vector,text,styles}` (10 + 7 + 8),
> 9 tests `core/imagin-app/tests/m7_layers.rs`, 3 tests `.imgn` M7 (8 au total),
> 47 tests FFI Rust (dont les tests M7), 21 tests Flutter M7 et 7 tests FFI
> Dart M7. Le rendu texte ±1 px sur les 20 polices n'est pas mesuré par un
> corpus dédié (registre 20 familles + tests de façonnage/bornes seulement).
>
> M8 n'ajoute **aucun golden PNG** : les 24 goldens M3/M4/M5 restent inchangés.
> La couverture vérifiée le 2026-12-16 sur `bc51d9a` est de **124 tests Rust ciblés M8**
> (`m8_effects` 36, `m8_effects_stack` core 4, `m8_adjustments` 10, `m8_retouch` 26,
> `m8_auto_retouch` 16, `m8_catalog_parity` 5, app `m8_auto_actions` 9,
> app `m8_effects_stack` 6, app `m8_retouch` 4, io `m8_effects` 3, render-cpu `m8_effects` 3,
> FFI M8 2) et **39 tests Flutter M8** ; `cargo test --workspace` = 697 verts et
> `flutter test` = 247 verts + 6 captures ignorées, `flutter analyze` sans problème. Les
> 31 empreintes FNV + test tuilé ne remplacent pas des goldens image ni une validation
> SSIM/ΔE00 ; aucun golden M8 retouche/auto. Voir `docs/M8.md` §3.

## Parcours canoniques

| # | Parcours | État | Durée | Notes |
|---|---|---|---|---|
| 1 | Recadrer et exporter | 🟡 | | recadrage/redressement non destructif livré (M4) ; import réel d'images et export JPEG/PNG/WebP/TIFF livrés (M6, hôte + APK debug compilé) ; import/export SAF non testés sur appareil réel, pas de corpus photo réel 12 MP |
| 2 | Détourer et recomposer | 🟡 | | M8 : suppression de fond automatique intégrée (masque doux annulable, refus verrouillé/non raster) ; pas de matting cheveux/ML, pas de recette combinée complète ni golden |
| 3 | Exposition et balance des blancs | 🟡 | | réglages livrés : opérateurs exposition et balance des blancs, calques de réglage, golden `m5_exposure_wb`, profil ; import JPEG/PNG/WebP/TIFF/HEIC et export réels livrés (M6), mais RAW absent (V2), actions pipette de gris/auto non câblées et SAF à tester sur appareil |
| 4 | Courbe en S sur calque de réglage | ✅ | | test corpus `scenario_canonique_courbe_en_s_sur_calque_masque` (pixel-exact hors masque, tous les pixels masqués modifiés) + golden `m5_levels_curves` + curseur « Courbe en S » UI ; import/export réels `.imgn`/images disponibles depuis M6 (corpus synthétique ; appareil à tester) |
| 5 | Composition 3 calques + ombre + fusion | 🟡 | | briques livrées : 27 modes de fusion et groupes M3, styles de calque et ombre portée M7 (calques raster/texte/vecteur) ; pas de recette de parcours ni de golden dédié, styles de groupe non appliqués |
| 6 | Réparation (suppression d'objet) | 🟡 | | M8 : PatchMatch 7×7/5 itérations + modes Objet/Réparation/Correcteur + garde 16 MP dans le cœur, outil streamé UI/session avec historique/undo/refus ; `repair` 3 591 ms > 2 s dans la campagne hôte (à confirmer/optimiser), pas de golden ni Android |
| 7 | Clone | 🟡 | | M8 : `CloneSource`/`aligned`/`sampleAll` implémentés et testés dans le cœur ; non transmis par `session.rs` (source automatique, nouvelle instance par geste) ; outil UI/session/undo/refus OK, pas de choix de source UI |
| 8 | Détourage de cheveux | ⬜ | | M8 : suppression de fond OKLab/géodésique intégrée en masque de calque annulable sur mires synthétiques ; pas de matting cheveux/ML (M11) |
| 9 | Affiche (dégradé, vecteurs, texte sur tracé) | 🟡 | | briques livrées en M7 : formes vectorielles, remplissages/dégradés, texte sur tracé, styles/ombres ; pas de recette de parcours dédiée ni de golden d'affiche, DoD 60 fps/±1 px non mesurés, presets texte/style V2 |
| 10 | Super-résolution ×2 puis export | 🟡 | | M8 : super-résolution Lanczos-3 intégrée session/FFI/UI (facteurs ×1,5..×4, débruitage, garde 100 MP, serveur refusé, undo/redo exact, document/calques raster/masques/sélection/vecteurs/textes/styles/crop) ; pas de mesure Lanczos 12 MP ni Android, qualité classique |
| 11 | Aplatir, redimensionner web, partager | 🟡 | | export réel avec échelle de sortie, profils et partage Android livrés (M6, hôte + APK debug compilé) ; import/export SAF non testés sur appareil réel ; aplatir le document et redimensionner le document (CRV-06) non livrés ; presse-papiers V1 |
| 12 | 30 undo/redo sans dérive | 🟡 | | undo réel COW depuis M3, gestes pinceau coalescés M4 ; recette 30 opérations complète en M9 |

## Performance (appareil de référence : à compléter)

| Scénario | Cible | Mesuré | État |
|---|---|---|---|
| Ouverture 12 MP (JPEG, décodage seul) | ≤ 1,5 s | 29,12 ms médiane (Apple M4, hôte ; min 28,97 ; p95 29,25 ; décodage + tuiles 41,23 ms ; PNG 16,36 ms) | ✅ hôte ; appareil à faire |
| Pan/zoom 12 MP | 60 fps | | |
| Slider de réglage en preview écran (1600 × 900) | ≥ 30 fps (≤ 33,33 ms) | 26,91 ms médiane (Apple M4, hôte ; p95 29,32 ms, max 30,68 ms) | ✅ hôte ; appareil à faire |
| Application d'un réglage pleine résolution 12 MP | ≤ 300 ms | 208,99 ms médiane (Apple M4, hôte ; max 211,20 ms) | ✅ hôte ; appareil à faire |
| Trait de pinceau 2048² | input-to-photon ≤ 50 ms | moteur p95 0,248 ms/éch. (Apple M4, hôte) | 🟡 moteur OK, mesure appareil à faire |
| Composition 8 calques | ≤ 120 ms | 89,22 ms médiane (8 calques 12 MP, Apple M4) | ✅ |
| Export JPEG 12 MP qualité 0,9 (composition + encodage) | ≤ 800 ms | 186,08 ms médiane (Apple M4, hôte ; composition 99,03 ms + JPEG 87,16 ms ; PNG 28,21 / TIFF 2,99 / WebP lossless 20,20 ms) | ✅ hôte ; appareil à faire |
| Aller-retour `.imgn` 12 MP (sans budget) | sans perte | écriture 190,96 ms / lecture 27,17 ms ; 2,88 Mo ; 192 tuiles identiques (50 331 648 o) | ✅ hôte (mémoire, sans `fsync`) |
| Édition de nœuds (glisser ancre/poignée, M7) | 60 fps | non mesuré — aucun benchmark M7 dédié | 🟡 non mesuré |
| Effet `gaussian` 12 MP (défaut) | ≤ 2 s | **375,77 ms** médiane (Apple M4, hôte, 5 passes, noyau 3σ linéaire prémultiplié) | ✅ hôte ; appareil à faire |
| Effet `bokeh` 12 MP (défaut) | ≤ 2 s | **959,53 ms** médiane (marge 52,0 %, 5 passes ; contre ≈ 2 029 ms avant optimisation) | ✅ hôte ; appareil à faire |
| Effet `twirl` 12 MP (défaut) | ≤ 2 s | **104,66 ms** médiane (marge 94,8 %, 5 passes) | ✅ hôte ; appareil à faire |
| Effet `oil` 12 MP (défaut) | ≤ 2 s | **324,28 ms** médiane (marge 83,8 %, 5 passes ; sommes glissantes O(1)/pixel) | ✅ hôte, rayons extrêmes non mesurés |
| Retouche 12 MP (trait 2 000 px) | ≤ 2 s | clone **26,84** / repair **3 591,12 (DÉPASSEMENT)** / smudge **19,10** / warp **59,44** ms médianes (hôte, campagne 2026-12-16) | ❌ repair > 2 s (campagne pendant réécriture, à confirmer/optimiser) ; brosses dodge/burn/sharpen/soften/saturate non mesurées |
| Actions auto / réglages 12 MP (hôte) | ≤ 2 s | denoise_grid 437,34 / deband_grid 204,93 / background_mask 472,32 / upscale_near 127,59 / upscale_bilinear 902,32 ms | 🟡 hôte ; denoise/deband = utilitaires legacy, opérateurs M5 réécrits non mesurés ; Lanczos-3/×1,5/×3/×4 non mesurés ; RSS gaussian 646 Mio, bokeh/twirl/oil 463 Mio, deband_grid 692 Mio |
| Mémoire 24 MP / 8 calques | ≤ 1,5 Go | | |
