# Tableau de bord de parité

<!-- BEGIN GENERATED PARITY -->
> Fichier **généré** par `tools/gen_parity.mjs` à partir de `docs/FEATURES.md`, `tools/parity_status.json`, `docs/PERFORMANCE.md`, `docs/M9.md`, `core/pixelity-bench/m9/baseline.json` et des annotations de tests/sources locales.
> Ne pas éditer à la main : lancer `node tools/gen_parity.mjs` puis vérifier la synchronisation avec `node tools/gen_parity.mjs --check`.

## Jalon courant

| | |
|---|---|
| Jalon | M9 — Parité, performance, finition |
| Date | 2026-12-16 |
| Base | `main` HEAD `2ed60f1` — main (branche M9 finale après fusion GPU/performance/robustesse) |
| Statut | 🟡 en cours — GPU `wgpu` actif par défaut (`default = ["gpu"]`) avec repli CPU sur hôte, mode strict Android GPU + zéro-copie câblé et validé sur Fold 8, budgets M8 sous 2 s, accessibilité/FR-EN-ES/layout et outillage de parité ; mesures Android complètes (24 MP, APK, input-to-photon, soak 8 h) et parité 141/141/ΔE00 stricte encore ouvertes. |
| Inventaire `FEATURES.md` | **148** lignes : 25 MVP, 72 V1, 46 V2, 5 HORS ; **143** fonctions hors HORS |
| Fonctions avec point d'entrée UI | 143 / 143 (toutes les lignes hors HORS) |
| Fonctions validées fonctionnellement | **48 / 143** — compteur calculé depuis `tools/parity_status.json` (M4 : 10 ; M5 : 19 ; M6 : 7 ; M7 : 12) ; aucune nouvelle validation complète M9 |
| Identifiants validés | ADJ-02 (M5), ADJ-03 (M5), ADJ-04 (M5), ADJ-05 (M5), ADJ-06 (M5), ADJ-07 (M5), ADJ-08 (M5), ADJ-09 (M5), ADJ-10 (M5), ADJ-11 (M5), ADJ-13 (M5), ADJ-14 (M5), ADJ-15 (M5), ADJ-17 (M5), ADJ-18 (M5), CLR-01 (M5), CLR-02 (M5), CLR-04 (M5), CRV-01 (M4), CRV-07 (M4), DOC-01 (M6), DOC-02 (M6), DOC-03 (M6), DOC-04 (M6), DOC-15 (M6), DOC-18 (M6), LYR-08 (M7), LYR-10 (M5), LYR-16 (M4), PLT-01 (M6), PNT-01 (M4), PNT-02 (M4), SEL-01 (M4), SEL-02 (M4), SEL-03 (M4), SEL-04 (M4), SEL-07 (M4), TYP-01 (M7), TYP-02 (M7), TYP-03 (M7), TYP-04 (M7), TYP-06 (M7), VEC-01 (M7), VEC-02 (M7), VEC-03 (M7), VEC-04 (M7), VEC-05 (M7), VEC-06 (M7) |
| Écarts ouverts | Voir la section [Écarts ouverts](#écarts-ouverts) ci-dessous (liste complète, non tronquée). |

## État M9 et faits actuels

**Statut M9** : 🟡 en cours — GPU `wgpu` actif par défaut (`default = ["gpu"]`) avec repli CPU sur hôte, mode strict Android GPU + zéro-copie câblé et validé sur Fold 8, budgets M8 sous 2 s, accessibilité/FR-EN-ES/layout et outillage de parité ; mesures Android complètes (24 MP, APK, input-to-photon, soak 8 h) et parité 141/141/ΔE00 stricte encore ouvertes.

- **GPU** : moteur `pixelity-render-gpu` (`wgpu`/`bytemuck`) actif par défaut (`default = ["gpu"]`), contrat FFI `0.7.0` (`requestViewport`, `presentViewport`, `attachViewportSurface`/`resizeViewportSurface`/`detachViewportSurface`, `rendererDiagnostics`) ; repli CPU automatique sur hôte, mode strict Android GPU + zéro-copie (aucun repli readback/CPU, écran bloquant si indisponible) ; couverture réelle par prépass statique des assets (texte/vecteur/styles/effets), groupes isolés, 27 modes de fusion WGSL, réglages ponctuels par LUT 3D, canevas résident tuilé/mipmappé, composition directe avec checkpoints, transport prémultiplié + patches et coalescing ; validation Fold 8 `backend=gpu fallback=false zero_copy=true`, pinceau 106–115 fps, pan 114 fps, zoom 38–39 frames ; limites : profils non sRGB, réglages spatiaux, masque racine, parité ΔE00 stricte sur 20 documents non clôturée ; benchmark glisser hôte GPU p95 1,1–1,5 ms vs CPU 50–77 ms.
- **Halo et effets tuilés** : contrat `tile_halo`/`apply_buffer_at` branché dans `render.rs` pour les réglages spatiaux (tests multi-tuiles `m8_adjustment_halo.rs`) ; prépass d'effets par tuile avec `effect_halo` dans le renderer (remappages globaux plein buffer), API tuilée testée sur 31 effets ≤ 1 niveau (`m8_effects.rs`).
- **Retouche** : `repair` sous 2 s sur hôte 12 MP (1 016,86 ms Réparation, 1 329,61 ms Objet, 1 176,94 ms Correcteur) ; source de clone (`sourceX`/`sourceY`), `aligned` et `sampleAll` transmis depuis `session.rs` ; campagne hôte M9 : 11/11 retouche (`sharpen` 89,85 ms, `soften` 76,42 ms) et 8/8 auto sous 2 s, 0 dépassement enforced sur 63 métriques.
- **Accessibilité / FR-EN-ES / layout** : contraste AA et focus visible, cibles ≥ 48 dp avec sémantique et tooltips, raccourcis clavier, catalogue FR/EN/ES avec bascule depuis les préférences, tests téléphone/paysage/tablette/safe area (`m9_accessibility_test.dart`, `m9_l10n_test.dart`, `m9_layout_test.dart`, `m9_smoke_test.dart`).
- **Benchmarks hôte (Apple M4, 2026-12-16)** : budgets de `docs/PERFORMANCE.md` tenus sur hôte pour ouverture (58,21 ms), pan/zoom p95 (0,51/0,62 ms), slider (27,01 ms), réglage 12 MP (217,54 ms), composition 8 calques (89,14 ms), export JPEG (185,08 ms), mémoire 24 MP/8 calques (898,17 MiB pic RSS) et cold-ish (75,18 ms) ; 31/31 effets et 11/11 retouche < 2 s ; Fold 8 : pinceau/pan/zoom/mode strict validés ; restent cold start applicatif, APK arm64, 24 MP, input-to-photon et soak 8 h.
- **Limites Android / parité** : safe/data/partage Android à tester sur appareil réel ; zéro-copie strict branché et validé sur Fold 8 ; input-to-photon pinceau, cold start applicatif, taille APK ≤ 45 Mo, PSS 24 MP et 0 crash sur 8 h non mesurés ; 48 / 141 fonctions validées fonctionnellement (aucune nouvelle validation complète M9).
- **Phase 1.5 — close (P0-1..P0-4, PP.1–PP.6), jalon « Go convertisseur » validé** : P0-1 ICC/couleur (export ICC cible arbitraire inclus), P0-2 réglages PSD + UI + goldens `pp2_psd_*` + presse-papiers, P0-3 sémantique de calque + clipping GPU + opacité de remplissage séparée des styles/effets, P0-4 calques de remplissage + masque vectoriel générique CPU/GPU + export SVG des masques + UI avancée, PP.5 styles étendus (`LayerStyle.strokes`, `inner_shadows`, `outer_glow`/`inner_glow`, `bevel`, `satin`) + panneau Styles + `pp5_extended_styles` (8) / `extended_styles_test` (2) + parité GPU `parite_styles_etendus`, texte riche UI (`RichTextControls`, `characterRuns`/`paragraphRuns` + `rich_text_ui_test.dart` (6)), vecteurs enrichis (`VectorData.fills`/`strokes` multiples, `PathStroke.opacity`, SVG multi-`<path>`, `pp5_enriched_vectors` (4), `enriched_vectors`, `imgn`, `svg_masks`, parité `parite_vecteurs_enrichis`) ; ADR-0036/0037 et docs/matrice synchronisées. Revue de sortie de Phase 1.5 réalisée. Le convertisseur PSD (P2.x/P3.x) reste **non implémenté** : aucun code PSD écrit, ni import PSD/PSB ni export `.psd`, aucun lot P2.x/P3.x démarré. **Convertisseur PSD partiellement livré (2026-12-26)** : P2.1–P2.3/P2.6 partiels (export PSD RGB 8 bits RLE, calques raster, masques, groupes `lsct`, `luni`, ICC/DPI, composite, branché FFI/UI/Android) et P3.1/P3.3 partiels (parseur PSD v1 RGB 8 bits Raw/RLE/ZIP/prédiction, import raster/groupe/masque, détection `8BPS`) ; proxys raster, rapport d'export/import, politique destructive, PSB/16-32 bits/CMJN/Lab et corpus/fuzzing restent à faire. **Convertisseur PSD avancé (2026-12-26)** : P2.1–P2.3 (export PSD RGB 8 bits RLE, calques raster, masques, groupes `lsct`, `luni`, ICC/DPI, composite), P2.5 partiel (proxies texte/vecteur/remplissage/raster avec styles/effets/transformation + rapport d'avertissements), P3.1–P3.3 partiels (parseur PSD v1 RGB 8 bits Raw/RLE/ZIP/prédiction, import raster/groupe/masque, rapport d'import structuré, politiques Strict/Visual/Auto, confirmation et rapport UI) ; restent proxy des calques de réglage, bake destructif P3.4, PSB/16-32 bits/CMJN/Lab, corpus/fuzzing P3.5. **Convertisseur PSD avancé (2026-12-26)** : P2.1–P2.3 (export PSD RGB 8 bits RLE, calques raster, masques, groupes `lsct`, `luni`, ICC/DPI, composite), P2.5 partiel (proxies texte/vecteur/remplissage/raster avec styles/effets/transformation + rapport d'avertissements), P3.1–P3.4 partiels (parseur PSD v1 8/16 bits RVB/gris/indexé/CMJN Raw/RLE/ZIP/prédiction, import raster/groupe/masque, conversions 16→8 et gris/indexé/CMJN→RVB8 tracées, fallback image fusionnée, rapport d'import structuré, politiques Strict/Visual/Auto, confirmation et rapport UI) ; restent proxy des calques de réglage, bake natif texte/vecteur/réglages/effets, PSB/32 bits/Lab/ICC CMJN et corpus/fuzzing P3.5. **P3.5 partiel (2026-12-26)** : fixture de référence psd-tools (groupe+masques), mutations/fuzzing déterministe sans panique avec erreurs typées, benchmark hôte PSD 12 MP (`write_psd` 67,79 ms / `read_psd` 83,89 ms / 26,59 Mo, `docs/benchmarks/PSD.md`). **P2.5 livré** : calques de réglage aplatis avec les calques inférieurs du groupe en proxy `[Converti] …` (remplacement des calques remplacés), en plus des proxies texte/vecteur/remplissage/raster stylé ; styles/effets portés par un groupe signalés mais non proxyfiés. **P2.3 alpha** : composite PSD 4 canaux RGBA avec compte de calques négatif quand la transparence est présente (validé `psd-tools` RGBA), RGB 3 canaux conservé pour les documents opaques. **P3.4 remplissages** : descripteur `SoCo` minimal (RVB/gris/CMJN) lu et mappé nativement en `LayerKind::Fill` (`Fill::Solid`) avec masque bitmap conservé, sans avertissement destructif ; fixture `psd-tools` `solid_fill_red.psd`. **P3.4 réglages** : calque PSD `nvrt` (Inversion) mappé en `LayerKind::Adjustment` + `AppliedAdjustment` natif (masque/opacité conservés), rendu d'inversion vérifié par test FFI, fixture `psd-tools` `invert_adjustment.psd`. **P3.4 réglages** : calques PSD `nvrt` (Inversion) et `levl` (Niveaux, 4 canaux via `psd.levels.*`) mappés en `LayerKind::Adjustment` + `AppliedAdjustment` natifs avec contrôles structurés, rendu vérifié par tests FFI, fixtures `psd-tools` `invert_adjustment.psd`/`levels_adjustment.psd`. **P3.4 balance couleur** : calque PSD `blnc` mappé en `LayerKind::Adjustment` (`colorBalance`) avec contrôles `psd.colorBalance.*` et `preserveLuminosity`, rendu vérifié par test FFI, fixture `psd-tools` `color_balance_adjustment.psd`. **P3.4 HSL/Courbes** : calques PSD `hue2` et `curv` mappés en `LayerKind::Adjustment` (`hsl`/`curves`) avec contrôles `psd.hsl.*`/`psd.curves.*`, rendu vérifié par tests FFI, fixtures `psd-tools` `hsl_adjustment.psd`/`curves_adjustment.psd`. **P3.4 Vibrance** : calque PSD `vibA` mappé en `LayerKind::Adjustment` (`vibrance`) avec contrôles `vibrance`/`saturation`, rendu vérifié par test FFI, fixture `psd-tools` `vibrance_adjustment.psd`. **P3.4 Noir & blanc** : calque PSD `blwh` mappé en `LayerKind::Adjustment` (`monochrome`) avec contrôles `psd.bw.*` (normalisation autour de 50), rendu gris vérifié par test FFI, fixture `psd-tools` `black_white_adjustment.psd`. **P3.4 mélangeur/exposition** : calques PSD `mixr` (matrice de mélange `psd.mixer.*`) et `expA` (exposition/offset → `exposure`/`blackPoint`, gamma≈1) mappés nativement en `Adjustment`, rendus vérifiés par tests FFI, fixtures `psd-tools` `channel_mixer_adjustment.psd`/`exposure_adjustment.psd`. **P3.4 dégradés** : calques PSD `GdFl` linéaire/radial mappés en `LayerKind::Fill` natifs (`Fill::LinearGradient`/`RadialGradient`) avec arrêts couleur/opacité fusionnés, lissage Classique échantillonné, angle/échelle/inversion/décalage ; rendus vérifiés par tests FFI, fixtures `psd-tools` `gradient_fill_linear.psd`/`gradient_fill_radial.psd`. **P3.4 postérisation/seuil** : réglages natifs `posterize` (niveaux 2..255) et `threshold` (seuil 1..255) ajoutés au catalogue cœur/UI, calques PSD `post`/`thrs` mappés en `Adjustment` avec rendu vérifié par tests FFI, fixtures `psd-tools` `posterize_adjustment.psd`/`threshold_adjustment.psd`.

### Preuves locales détectées par le générateur

| Preuve | Détectée | Source / détail |
|---|---|---|
| Dépendance `wgpu` dans `pixelity-render-gpu` | ✅ | core/pixelity-render-gpu/Cargo.toml |
| Feature Cargo `gpu` active par défaut (`default = ["gpu"]`, `gpu = ["dep:pixelity-render-gpu"]`) | ✅ | core/pixelity-ffi/Cargo.toml |
| Contrat halo `tile_halo`/`apply_buffer_at` branché dans `render.rs` | ✅ | core/pixelity-core/src/render.rs |
| Prépass d'effets tuilé avec `effect_halo` dans le renderer | ✅ | core/pixelity-render-cpu/src/renderer.rs |
| Source clone, `aligned` et `sampleAll` transmis par `session.rs` | ✅ | core/pixelity-app/src/session.rs |
| `repair` sous 2 s (≤ 2 000 ms) sur hôte 12 MP | ✅ | baseline.json : 1016,86 ms (budget 2000 ms) |
| Tests accessibilité / FR-EN-ES / layout présents | ✅ | ui/test/m9_*_test.dart |
| Campagne hôte M9 présente (budgets PERFORMANCE.md mesurés sur hôte) | ✅ | core/pixelity-bench/m9/baseline.json |
| Mesures Android réelles présentes dans le dépôt | ❌ | aucun appareil/Perfetto/gfxinfo/APK arm64 mesuré (limite documentée) |
| Parité complète 141 / 141 validée | ❌ | 48 / 141 validées fonctionnellement |

## Par domaine

| Domaine | Visées | Validées | Écarts | Bloquants | Commentaire |
|---|---:|---:|---:|---:|---|
| Documents et formats | 18 | 6 | 12 | 0 | M6 : DOC-01/02/03/04/15/18 validés (import/export réels, `.imgn`, WAL/reprise, partage ; hôte/APK compilé, SAF/partage à tester sur appareil). DOC-19 presse-papiers = placeholder V1 ; DOC-20 glisser-déposer non livré ; DOC-05..14,16,17 hors M6 (PSD/PDF/RAW renvoient `unsupported_format` ; SVG est importé/exporté depuis M6 ; RAW V2). M9 : mesures hôte ouverture 58,21 ms / export JPEG 185,08 ms ; pas de mesure Android réelle. |
| Calques | 16 | 3 | 13 | 0 | LYR-10 calques de réglage validés (M5) ; LYR-16 transformations validé (M4) ; LYR-08 styles de calque (contour, ombres portées, remplissage uni/dégradé) validés M7 sur raster/texte/vecteur ; PP.5 étend `LayerStyle` (contours multiples `strokes` + legacy `stroke`, `inner_shadows`, `outer_glow`/`inner_glow`, `bevel`, `satin`), rendu CPU `styles.rs` ordre arrière→avant avec `fill_opacity` respecté, GPU hérité (`parite_styles_etendus`), panneau Styles et tests `pp5_extended_styles` (8) + `extended_styles_test` (2) ; limites : motifs/pattern non modélisés (proxy/avertissement convertisseur), SVG n'exporte pas les styles, satin/biseau procéduraux approximatifs, styles de groupe non appliqués, presets LYR-09 V2 ; autres LYR en V1/V2. M9 : halo `tile_halo`/`apply_buffer_at` branché dans `render.rs` et testé en multi-tuiles (`m8_adjustment_halo.rs`). |
| Sélections et masques | 10 | 5 | 5 | 0 | SEL-01..04, SEL-07 validés (golden + tests) ; SEL-05/06/08..10 en V1/V2. |
| Couleur et réglages | 20 | 15 | 5 | 0 | 20 lignes FEATURES : ADJ-02..11, 13..15, 17..20 validés (corpus 128² + 8 goldens M5 + tests) ; ADJ-01 partielle (actions point gris/auto inertes) ; ADJ-12 LUT = identité sans fichier (lecture LUT non livrée en M6) ; ADJ-16 V2 non traité ; `lut`/`colorMatch`/`superResolution` identités documentées. M9 : preview 27,01 ms (< 33,33 ms) et réglage 12 MP 217,54 ms (< 300 ms) sur hôte Apple M4 ; Android non mesuré. |
| Gestion de la couleur | 5 | 3 | 2 | 0 | CLR-01/02/04 validés (ICC purs + `lcms2`, ΔE00 moyen ≤ 0,005 / max ≤ 0,619 ; golden P3 ; profil réversible) ; CLR-03 (8/16 bits) et CLR-05 (grand gamut écran) V2. |
| Effets | 11 | 0 | 11 | 0 | M8/M9 intégré hôte : 31 effets linéaires/formules alignées + API tuilée avec halo testée sur 31 effets ≤ 1 niveau, pile non destructive Rust+FFI+Dart+UI (modèle, prépass, commandes, undo/redo, `.imgn`/WAL, rastérisation raster, cache assets renderer), panneau pile + presets EFF-10 mono-effet ; rendu renderer par tuile avec `effect_halo` (remappages globaux plein tampon), le prépass plein buffer M8 est remplacé pour les opérateurs locaux. Mesures hôte M9 : 31/31 effets ≤ 2 s (`bokeh` 968,05 ms, `oil` 324,70 ms, `gaussian` 347,50 ms). Limites : `displace` sans carte, presets mono-effet, EFF-09 inchangé, pas de golden PNG ni mesure Android ; GPU couvre désormais aussi les assets texte/vecteur/styles/effets et les groupes/modes de fusion via préparation CPU statique. |
| Retouche | 10 | 0 | 10 | 0 | M9 : 9 outils cœur+session+UI ; halo `tile_halo`/`apply_buffer_at` branché dans `render.rs` ; source de clone (`sourceX`/`sourceY`), `aligned` et `sampleAll` transmis par `session.rs` et testés de bout en bout ; `repair` sous 2 s sur hôte (Réparation 1 016,86 ms, Objet 1 329,61 ms, Correcteur 1 176,94 ms), ancien chiffre 3 591 ms non reproduit ; campagne hôte courante : 11/11 cas de retouche sous 2 s (incluant `sharpen`/`soften` optimisés, valeurs dans §Performance). Limites : pas de golden PNG/Android ; RTC-10 V2 hors lot. |
| Peinture | 8 | 2 | 6 | 0 | PNT-01/02 validés ; remplissage/dégradés en V1. |
| Vecteur et texte | 12 | 11 | 1 | 0 | M7 : VEC-01..06 (formes, plume, plume libre, édition de nœuds, booléennes, texte sur tracé) et TYP-01..04, TYP-06 (texte, formatage, alignement, couleur, conversion en contour) validés (17 tests `pixelity-core/tests/vector`, 25 tests `m7_*` render-cpu, 9 tests `m7_layers`, 21 tests Flutter M7, FFI 0.7.0) ; PP.5 : vecteurs enrichis (`VectorData.fills`/`strokes` multiples additifs, legacy conservé, `PathStroke.opacity` `[0,1]`, rendu CPU multi-remplissages/multi-contours, GPU hérité `parite_vecteurs_enrichis`, archive additive, SVG multi-`<path>`, tests `enriched_vectors`, `imgn`, `svg_masks`, `pp5_enriched_vectors` (4), FFI/Dart) et texte riche UI (`RichTextControls` depuis les fenêtres Police/Graisse, plage UTF-16 début/longueur + tout le texte, surcharges `characterRuns`/`paragraphRuns`, fusion/découpage/suppression via `updateTextLayer`, tests `rich_text_ui_test.dart` (6)) ; limites : motifs/pattern hors modèle (proxy/avertissement), UI d'édition multi-fills/strokes pas encore complète (APIs legacy préservent les listes), texte riche sans sélection canvas réelle, `TextParagraphStyleData.copyWith` absent (helper local) ; TYP-05 presets de texte V2 non livré ; pas de golden/planche-contact ni de validation ±1 px famille par famille. |
| Recadrage, taille, orientation | 7 | 2 | 5 | 0 | CRV-01 non destructif, CRV-07 bilinéaire validés (LYR-16 compté dans Calques) ; CRV-06 redimensionnement document non livré (l'export M6 applique seulement une échelle de sortie). |
| Intelligence / automatisation | 5 | 0 | 5 | 0 | M8/M9 intégré session/FFI/Dart/UI : AIM-01/02/03/05 (amélioration M5 non destructive, détourage masque annulable, recadrage affine non destructif, super-résolution Lanczos-3/undo/garde 100 MP/serveur refusé) ; 16 tests cœur, 9 session, 1 FFI, 6 Flutter. Limites : qualité classique sans ML, `face` no-op, pas de mesure Android/golden ; campagne hôte 12 MP : `super_resolution_x2` et opérateurs spatiaux M5 réécrits mesurés dans le tableau §Performance ; IA locale M11 facultative/V2 (3 HORS génératif). |
| Interface et espace de travail | 14 | 0 | 14 | 0 | M9 : accessibilité (contraste AA, focus visible, cibles 48 dp, sémantique, raccourcis clavier Échap/Ctrl+Z), catalogue FR/EN/ES et bascule de langue, layout téléphone/paysage/tablette/safe area testés Flutter (`m9_accessibility_test.dart`, `m9_l10n_test.dart`, `m9_layout_test.dart`, `m9_smoke_test.dart`) ; aucune nouvelle validation fonctionnelle complète comptée (les lignes UI restent majoritairement V1/V2). |
| Plateforme | 7 | 1 | 6 | 0 | PLT-01 SAF/partage livré (canal `fr.dynatech.pixelity/io`, `FileProvider`, APK debug compilé, tests Flutter avec canal mocké) — à tester sur appareil réel ; PLT-05 presse-papiers V1 placeholder ; PLT-06 macOS reporté M10 ; autres V2/V1 ; M9 : zéro-copie Android strict GPU + zéro-copie branché (`ZeroCopyTexturePlugin`, `android_surface.rs`, `present_viewport`, `CanvasPane` direct) et validé sur Fold 8 (`backend=gpu fallback=false zero_copy=true`, 0 erreur JNI/zéro-copie). |

> Synthèse recalculée : 143 visées hors HORS, 48 validées, 95 écarts ; 5 lignes HORS exclues. Les priorités restent un ordre d'implémentation (D1), pas un abandon.

## Rendu (goldens)

| Classe d'opérateur | Cas | Passés | SSIM min | ΔE00 moyen | ΔE00 max |
|---|---|---:|---|---|---|
| Géométrie (16 goldens M3 + M4) | 16 | 16 | — | — | — |
| Couleur — goldens M5 (dont P3 analytique) | 8 | 8 | 1,000000 (P3) | 0,0005 (P3) | 0,4906 (P3) |
| Couleur — corpus M5 (20 réglages, 10 réf. analytiques, profils) | 9 tests / 20 opérateurs | 9 | 0,999998 | 0,0142 | 0,8835 |
| Effets (M8/M9 : 31 empreintes FNV 16×16 + rendu tuilé halo ≤ 1 niveau, pas de PNG) | 31 | 31 | — | — | — |
| Retouche / ML / réglages M8/M9 (tests comportementaux, aucun golden PNG) | — | — | — | — | — |
| Vecteur / texte / styles (M7, tests ciblés sans golden PNG) | 25 | 25 | — | — | — |

> PNG versionnés détectés dans `core/pixelity-render-cpu/tests/golden/` : **31**.

> Goldens : **31** au total (12 M3 + 4 M4 + 8 M5 + 7 PP.2 `pp2_psd_*`), tous synthétiques et versionnés sous `core/pixelity-render-cpu/tests/golden/`. Les 7 goldens PP.2 couvrent les réglages PSD structurés (mire 128×128, seuils perceptuels SSIM ≥ 0,995 / ΔE00 moyen ≤ 1,0 / max ≤ 3,0 + assertions analytiques). Les 8 goldens M5 sont des seuils de non-régression perceptuels (`SSIM ≥ 0,995`, ΔE00 moyen ≤ 1,0, max ≤ 3,0) produits par notre moteur ; `m5_profile_p3` est comparé à une référence analytique `f64` (SSIM 1,000000, ΔE00 moyen 0,0005, max 0,4906).
>
> Métriques `pixelity-color` (pur contre `lcms2`) : sRGB 0,000/0,000, Display P3 moyen 0,005 / max 0,619, Adobe RGB 0,003/0,564, ProPhoto RGB 0,004/0,618, aller-retour sRGB→P3→sRGB 0,058/0,630. Corpus `m5_color_corpus.rs` : ΔE00 moyen maximal 0,0142 (`vibrance`), max maximal 0,8835 (`levels`), SSIM minimal 0,999998. Limite spatiale mesurée : 1 952 pixels de bord sur `clarity` 300².
>
> M6 n'ajoute aucun golden (couverture 26 tests `pixelity-io` : 17 codec, 5 `.imgn`, 4 WAL ; 39 tests FFI Rust, 24 côté Dart, 15 tests Flutter M6). M7 n'ajoute aucun golden PNG ni planche-contact (17 tests `vector`, 25 tests `m7_*`, 9 tests `app/m7_layers`, 47 tests FFI Rust, 21 tests Flutter M7, 7 tests FFI Dart M7 ; rendu texte ±1 px sur 20 polices non mesuré).
>
> M8 n'ajoute aucun golden PNG : les 24 goldens M3/M4/M5 restent inchangés (7 goldens PP.2 `pp2_psd_*` ajoutés en Phase 1.5) (golden `m5_detail_clarity_sharpen` mis à jour pour le halo branché). Couverture M8 vérifiée : 124 tests Rust ciblés M8 (697 verts workspace) et 39 tests Flutter M8 (247 verts + 6 ignorés). Les 31 empreintes FNV + test tuilé ne remplacent pas des goldens image ni une validation SSIM/ΔE00 ; aucun golden M8 retouche/auto.
>
> M9 n'ajoute aucun golden PNG : la couverture M9 passe par le moteur GPU headless (`headless_gpu.rs`, tests ignorés sans adaptateur), les tests de repli/diagnostic `pixelity-ffi`, les tests halo multi-tuiles, les tests Flutter accessibilité/FR-EN-ES/layout/GPU et les tests de parité de session Rust. La parité CPU/GPU ΔE00 stricte sur 20 documents reste à clôturer.

## Budgets de performance (`docs/PERFORMANCE.md`) — complets

Les **10** lignes du budget de performance sont reprises ci-dessous dans l'ordre de `docs/PERFORMANCE.md` (10 / 10 rendues).

| Scénario | Cible | Mesuré hôte | Statut hôte | Statut Android |
|---|---|---|---|---|
| Ouverture 12 MP JPEG (affichage complet) | ≤ 1,5 s | affichage complet 58,21 ms médiane (p95 58,38 ms) | ✅ hôte | ⬜ non mesuré |
| Pan/zoom document 12 MP | 60 fps, ≤ 8 ms côté Rust | pan p95 0,51 ms (méd. 0,47) ; zoom p95 0,62 ms (méd. 0,53) (cache chaud, 1600×900) | ✅ hôte (≤ 8 ms Rust ; 60 fps écran non mesuré) | ⬜ non mesuré |
| Trait de pinceau 2048² | 60 fps, input-to-photon ≤ 50 ms | p95 0,25 ms/éch. (moteur Rust, budget 120 Hz 8,33 ms) ; input-to-photon ≤ 50 ms non mesuré | 🟡 hôte moteur OK, bout-en-bout non mesuré | ⬜ non mesuré |
| Slider de réglage (preview écran) | ≥ 30 fps | tick 27,01 ms médiane (p95 28,35 ms) | ✅ hôte | ⬜ non mesuré |
| Application d'un réglage pleine résolution 12 MP | ≤ 300 ms | application 217,54 ms médiane (p95 217,98 ms) | ✅ hôte | ⬜ non mesuré |
| Composition 8 calques 12 MP | ≤ 120 ms | 89,14 ms médiane (p95 92,17 ms) | ✅ hôte | ⬜ non mesuré |
| Export JPEG qualité 90, 12 MP | ≤ 800 ms | 185,08 ms médiane (p95 185,09 ms) | ✅ hôte | ⬜ non mesuré |
| Mémoire, document 24 MP / 8 calques | ≤ 1,5 Go | pic RSS 898,17 MiB (budget 1536 MiB) | ✅ hôte | ⬜ non mesuré |
| Taille APK (arm64 seul) | ≤ 45 Mo | non mesuré (aucun build/mesure APK arm64 dans la campagne hôte) | ⬜ non mesuré | ⬜ non mesuré |
| Cold start | ≤ 1,2 s | cold-ish hôte 75,18 ms médiane (processus Rust neuf + ouverture/frame, pas démarrage app Android) | 🟡 proxy cold-ish hôte (≠ cold start Android) | ⬜ non mesuré |

> Campagne hôte : Apple M4 / Darwin arm64 (27.0.0), 2026-12-16, profil release, mires synthétiques. Une mesure hôte est une borne optimiste : aucune tablette Android réelle n'est mesurée.

## Performance hôte — synthèse et détail

- Métriques `baseline.json` : **68** ; métriques budgétées/enforced : **63** ; dépassements : **0**.
- Effets : **31 / 31** sous 2 s ; plus lent : `m8/effect/bokeh` 968,05 ms (marge 51,6 %).
- Retouche : **11 / 11** sous 2 s ; `repair` 1016,86 ms.
- `m9_gate.py --scope m9` : 15 métriques M9 vérifiées, 10 / 10 budgets enforced tenus ; `--scope all` : 0 dépassement(s) enforced (passe si 0).
- Mesure la plus lente du JSON : `m8/adjust/denoise_quality` 1355,44 ms.

### Détail complet des métriques (`core/pixelity-bench/m9/baseline.json`)

| Métrique | Portée | Unité | Stat | Éch. | Valeur | Budget | Statut |
|---|---|---|---|---:|---:|---:|---|
| opening/decode_jpeg | m9 | ms | median | 3 | 28,44 | — | info |
| opening/tiles | m9 | ms | median | 3 | 11,34 | — | info |
| opening/display_full | m9 | ms | median | 3 | 58,21 | 1500 | ✅ OK |
| composition/eight_layers_full | m9 | ms | median | 3 | 89,14 | 120 | ✅ OK |
| panzoom/pan | m9 | ms | p95 | 60 | 0,51 | 8 | ✅ OK |
| panzoom/zoom | m9 | ms | p95 | 60 | 0,62 | 8 | ✅ OK |
| preview/slider_tick | m9 | ms | median | 20 | 27,01 | 33,33 | ✅ OK |
| adjustment/full_res_12mp | m9 | ms | median | 3 | 217,54 | 300 | ✅ OK |
| brush/stroke_update | m9 | ms | p95 | 239 | 0,25 | 8,33 | ✅ OK |
| export/jpeg_12mp_q90 | m9 | ms | median | 3 | 185,08 | 800 | ✅ OK |
| export/compose_reference | m9 | ms | median | 3 | 96,96 | — | info |
| export/jpeg_encode_only | m9 | ms | median | 3 | 85,51 | — | info |
| m8/effect/gaussian | m8 | ms | median | 3 | 347,50 | 2000 | ✅ OK |
| m8/effect/motion | m8 | ms | median | 3 | 852,45 | 2000 | ✅ OK |
| m8/effect/radial | m8 | ms | median | 3 | 703,69 | 2000 | ✅ OK |
| m8/effect/zoom | m8 | ms | median | 3 | 713,15 | 2000 | ✅ OK |
| m8/effect/bokeh | m8 | ms | median | 3 | 968,05 | 2000 | ✅ OK |
| m8/effect/lens | m8 | ms | median | 3 | 529,30 | 2000 | ✅ OK |
| m8/effect/bump | m8 | ms | median | 3 | 153,31 | 2000 | ✅ OK |
| m8/effect/pinch | m8 | ms | median | 3 | 160,47 | 2000 | ✅ OK |
| m8/effect/twirl | m8 | ms | median | 3 | 105,30 | 2000 | ✅ OK |
| m8/effect/glass | m8 | ms | median | 3 | 235,20 | 2000 | ✅ OK |
| m8/effect/ripple | m8 | ms | median | 3 | 157,49 | 2000 | ✅ OK |
| m8/effect/displace | m8 | ms | median | 3 | 100,30 | 2000 | ✅ OK |
| m8/effect/unsharp | m8 | ms | median | 3 | 202,46 | 2000 | ✅ OK |
| m8/effect/edges | m8 | ms | median | 3 | 144,27 | 2000 | ✅ OK |
| m8/effect/vintage | m8 | ms | median | 3 | 136,80 | 2000 | ✅ OK |
| m8/effect/crossProcess | m8 | ms | median | 3 | 581,94 | 2000 | ✅ OK |
| m8/effect/bleach | m8 | ms | median | 3 | 488,80 | 2000 | ✅ OK |
| m8/effect/sepia | m8 | ms | median | 3 | 121,54 | 2000 | ✅ OK |
| m8/effect/tile | m8 | ms | median | 3 | 139,35 | 2000 | ✅ OK |
| m8/effect/kaleidoscope | m8 | ms | median | 3 | 241,52 | 2000 | ✅ OK |
| m8/effect/offset | m8 | ms | median | 3 | 128,20 | 2000 | ✅ OK |
| m8/effect/posterize | m8 | ms | median | 3 | 436,49 | 2000 | ✅ OK |
| m8/effect/comic | m8 | ms | median | 3 | 488,99 | 2000 | ✅ OK |
| m8/effect/oil | m8 | ms | median | 3 | 324,70 | 2000 | ✅ OK |
| m8/effect/crystallize | m8 | ms | median | 3 | 371,49 | 2000 | ✅ OK |
| m8/effect/halftoneDots | m8 | ms | median | 3 | 334,67 | 2000 | ✅ OK |
| m8/effect/halftoneLines | m8 | ms | median | 3 | 291,46 | 2000 | ✅ OK |
| m8/effect/clouds | m8 | ms | median | 3 | 328,86 | 2000 | ✅ OK |
| m8/effect/noise | m8 | ms | median | 3 | 149,64 | 2000 | ✅ OK |
| m8/effect/vignette | m8 | ms | median | 3 | 143,60 | 2000 | ✅ OK |
| m8/effect/glow | m8 | ms | median | 3 | 535,68 | 2000 | ✅ OK |
| m8/retouch/clone | m8 | ms | median | 3 | 26,64 | 2000 | ✅ OK |
| m8/retouch/repair | m8 | ms | median | 3 | 1016,86 | 2000 | ✅ OK |
| m8/retouch/repair_object | m8 | ms | median | 3 | 1329,61 | 2000 | ✅ OK |
| m8/retouch/repair_heal | m8 | ms | median | 3 | 1176,94 | 2000 | ✅ OK |
| m8/retouch/smudge | m8 | ms | median | 3 | 18,99 | 2000 | ✅ OK |
| m8/retouch/warp | m8 | ms | median | 3 | 60,34 | 2000 | ✅ OK |
| m8/retouch/dodge | m8 | ms | median | 3 | 19,02 | 2000 | ✅ OK |
| m8/retouch/burn | m8 | ms | median | 3 | 18,62 | 2000 | ✅ OK |
| m8/retouch/sharpen | m8 | ms | median | 3 | 89,85 | 2000 | ✅ OK |
| m8/retouch/soften | m8 | ms | median | 3 | 76,42 | 2000 | ✅ OK |
| m8/retouch/saturate | m8 | ms | median | 3 | 15,53 | 2000 | ✅ OK |
| m8/auto/analyze_auto_enhance | m8 | ms | median | 3 | 5,79 | 2000 | ✅ OK |
| m8/auto/detect_straighten_angle | m8 | ms | median | 3 | 113,61 | 2000 | ✅ OK |
| m8/auto/auto_crop_bounds | m8 | ms | median | 3 | 102,57 | 2000 | ✅ OK |
| m8/auto/plan_auto_crop | m8 | ms | median | 3 | 101,58 | 2000 | ✅ OK |
| m8/auto/background_mask | m8 | ms | median | 3 | 392,71 | 2000 | ✅ OK |
| m8/auto/denoise_grid | m8 | ms | median | 3 | 369,57 | 2000 | ✅ OK |
| m8/auto/deband_grid | m8 | ms | median | 3 | 119,91 | 2000 | ✅ OK |
| m8/auto/super_resolution_x2 | m8 | ms | median | 3 | 553,78 | 2000 | ✅ OK |
| m8/adjust/denoise_quality | m8 | ms | median | 3 | 1355,44 | 2000 | ✅ OK |
| m8/adjust/deband | m8 | ms | median | 3 | 708,52 | 2000 | ✅ OK |
| m8/adjust/super_resolution_spatial | m8 | ms | median | 3 | 1191,47 | 2000 | ✅ OK |
| memory24/source_bytes | m9 | MiB | value | 1 | 768,00 | — | info |
| memory24/peak_rss | m9 | MiB | peak | 1 | 898,17 | 1536 | ✅ OK |
| cold/start_wall | m9 | ms | median | 3 | 75,18 | 1200 | ✅ OK |

## Parcours canoniques

| # | Parcours | État | Durée | Notes |
|---:|---|---|---|---|
| 1 | Recadrer et exporter | 🟡 | — | recadrage/redressement non destructif livré (M4) ; import réel d'images et export JPEG/PNG/WebP/TIFF livrés (M6, hôte + APK debug compilé) ; M9 hôte : ouverture 12 MP 58,21 ms, export JPEG q0,9 185,08 ms ; import/export SAF non testés sur appareil réel, pas de corpus photo réel 12 MP. |
| 2 | Détourer et recomposer | 🟡 | — | M8 : suppression de fond automatique intégrée (masque doux annulable, refus verrouillé/non raster) ; pas de matting cheveux/ML, pas de recette combinée complète ni golden. |
| 3 | Exposition et balance des blancs | 🟡 | — | réglages livrés : opérateurs exposition et balance des blancs, calques de réglage, golden `m5_exposure_wb`, profil ; import JPEG/PNG/WebP/TIFF/HEIC et export réels livrés (M6), mais RAW absent (V2), actions pipette de gris/auto non câblées et SAF à tester sur appareil ; M9 hôte : slider 27,01 ms (< 33,33 ms), réglage 12 MP 217,54 ms (< 300 ms) ; Android non mesuré. |
| 4 | Courbe en S sur calque de réglage | ✅ | — | test corpus `scenario_canonique_courbe_en_s_sur_calque_masque` (pixel-exact hors masque, tous les pixels masqués modifiés) + golden `m5_levels_curves` + curseur « Courbe en S » UI ; import/export réels `.imgn`/images disponibles depuis M6 (corpus synthétique ; appareil à tester). |
| 5 | Composition 3 calques + ombre + fusion | 🟡 | — | briques livrées : 27 modes de fusion et groupes M3, styles de calque et ombre portée M7 (calques raster/texte/vecteur) ; M9 hôte : composition 8 calques 12 MP 89,14 ms (< 120 ms) ; pas de recette de parcours ni de golden dédié, styles de groupe non appliqués, Android non mesuré. |
| 6 | Réparation (suppression d'objet) | 🟡 | — | M9 : PatchMatch 7×7/5 itérations + modes Objet/Réparation/Correcteur + garde 16 MP dans le cœur, outil streamé UI/session avec historique/undo/refus ; campagne hôte 12 MP : `repair` 1 016,86 ms (Réparation), `repair_object` 1 329,61 ms, `repair_heal` 1 176,94 ms — tous ≤ 2 s (ancien 3 591 ms non reproduit) ; halo `tile_halo`/`apply_buffer_at` branché dans `render.rs` ; pas de golden PNG ni mesure Android. |
| 7 | Clone | 🟡 | — | M9 : `CloneSource`/`aligned`/`sampleAll` transmis depuis `session.rs` et testés de bout en bout (source explicite `sourceX`/`sourceY`, persistance du décalage aligné, lecture composite `sampleAll`) ; outil UI/session/undo/refus ; `clone` 26,64 ms sur hôte ; pas de golden PNG ni mesure Android. |
| 8 | Détourage de cheveux | ⬜ | — | M8 : suppression de fond OKLab/géodésique intégrée en masque de calque annulable sur mires synthétiques ; pas de matting cheveux/ML (M11). |
| 9 | Affiche (dégradé, vecteurs, texte sur tracé) | 🟡 | — | briques livrées en M7 : formes vectorielles, remplissages/dégradés, texte sur tracé, styles/ombres ; pas de recette de parcours dédiée ni de golden d'affiche, DoD 60 fps/±1 px non mesurés, presets texte/style V2. |
| 10 | Super-résolution ×2 puis export | 🟡 | — | M8 : super-résolution Lanczos-3 intégrée session/FFI/UI (facteurs ×1,5..×4, débruitage, garde 100 MP, serveur refusé, undo/redo exact, document/calques raster/masques/sélection/vecteurs/textes/styles/crop) ; campagne hôte 12 MP : valeurs `super_resolution_x2` et réglage spatial dans la section Performance ; pas de mesure Android/golden, qualité classique. |
| 11 | Aplatir, redimensionner web, partager | 🟡 | — | export réel avec échelle de sortie, profils et partage Android livrés (M6, hôte + APK debug compilé) ; import/export SAF non testés sur appareil réel ; aplatir le document et redimensionner le document (CRV-06) non livrés ; presse-papiers V1 ; taille APK ≤ 45 Mo non mesurée. |
| 12 | 30 undo/redo sans dérive | 🟡 | — | undo réel COW depuis M3, gestes pinceau coalescés M4 ; M9 : recette outillée `tools/compare/recipes/30_undo_redo.json` rejouable sur session mock et session Rust (`tools/compare/recipe_runner.mjs`), validant les compteurs d'historique/calques après 30 ajouts, 30 undo et 30 redo ; validation pixel-exacte complète, golden et mesure Android restent à faire. |

## Écarts ouverts

- Validation SAF/`ShareSheet` sur appareil réel (hôte/APK debug compilé seulement) et import/export caméra/partage Android.
- DOC-19 presse-papiers système (V1 placeholder), DOC-20 glisser-déposer non livré, PLT-06 macOS reporté M10.
- WAL complet coûteux sans delta/compaction et préférences `autosave`/`autosaveSeconds` non pilotes ; EXIF/ICC non réinjectés à l'export (`keep_metadata` sans effet), WebP exporté sans perte uniquement, HEIC/PSD/PDF/SVG/RAW non exportés/importés (RAW V2), `.imgn` sans historique undo.
- Mesures Android complètes absentes : cold start applicatif, `input-to-photon ≤ 50 ms`, 60 fps Flutter par scénario, taille APK ≤ 45 Mo, mémoire/PSS 24 MP / 8 calques, stabilité 8 h ; Fold 8 valide pinceau/pan/zoom/mode strict et PSS 1407,5 MiB.
- Actions M5 pipette/auto/lissage/LUT fichier/colorMatch source non câblées ; finitions ADJ-16 (V2), CLR-03 (8/16 bits), CLR-05 grand gamut, LUT 3D et profils personnalisés (V2/M9).
- M7 : styles de groupe non appliqués, presets texte/style V2 (`TYP-05`, `LYR-09`), booléennes polygonales (courbes aplaties), édition de nœuds non coalescée, aucun benchmark 60 fps ni golden/planche-contact M7 ni validation ±1 px famille par famille.
- M8/M9 : `displace` sans carte, presets EFF-10 mono-effet sans entrée « Preset — <nom> », rastérisation raster seulement, rayons extrêmes/×1,5/×3/×4 non mesurés, pas de golden PNG M8/M9.
- M9 GPU/finition : parité CPU/GPU ΔE00 stricte (SSIM/ΔE00, 20 documents, allowlist) non clôturée ; couverture GPU partielle (profils non sRGB, réglages spatiaux, masque racine) ; plateau 48/141 inchangé et 141/141 non atteint ; recette 30 undo/redo pixel-exacte et Android restant à valider.
- Convertisseur PSD (DOC-12/13) partiellement livré au 2026-12-26 : export PSD RGB/RGBA 8 bits RLE avec calques raster, masques, groupes, ICC/DPI, composite RGB/RGBA, proxies texte/vecteur/remplissage/raster stylé et calques de réglage aplatis avec les calques inférieurs, rapport d'avertissements FFI/UI ; import PSD v1 8/16 bits RVB/gris/indexé/CMJN avec conversions couleur/profondeur tracées, fallback image fusionnée (calques sans pixels ou calque texte/vecteur/réglage/effets visible sans pixels), remplissage couleur unie `SoCo` et dégradés `GdFl` linéaire/radial mappés en `Fill` natif, réglages `nvrt` Inversion, `levl` Niveaux, `blnc` Balance couleur, `hue2` Teinte/Saturation, `curv` Courbes, `vibA` Vibrance et `blwh` Noir & blanc, `mixr` Mélangeur, `expA` Exposition, `post` Postérisation et `thrs` Seuil natifs, rapport d'import structuré, politiques Stricte/Compatibilité/Automatique et confirmation/rapport UI ; P3.5 partiel (fixture psd-tools, mutations/fuzzing déterministe, benchmark PSD 12 MP) ; manquent styles/effets portés par un groupe, modes avancés `GdFl` (angulaire/réfléchi/losange, autres interpolations, bruit), bake natif texte/vecteur/réglages/effets (ActionDescriptor/EngineData), PSB/32 bits/Lab/ICC CMJN, corpus Photoshop/GIMP/Krita et oracle composite ΔE00/SSIM ; restes PP.5 : motifs/pattern non modélisés, SVG sans styles étendus, satin/biseau procéduraux approximatifs, styles de groupe non appliqués, texte riche sans sélection canvas réelle, UI d'édition multi-fills/strokes incomplète (APIs legacy préservent les listes).
- IA locale facultative (M11) ; grand gamut/16 bits ; LUT 3D et profils personnalisés (V2/M9).

## Limites M9 / M10

- **M9** : GPU = viewport seul ; export/goldens/histogramme/retouche/ML restent CPU ; couverture GPU partielle (profils non sRGB, réglages spatiaux, masque racine) avec repli CPU par frame sur hôte ou erreur typée sur Android ; zéro-copie Android strict via `TextureRegistry.SurfaceProducer` → `Surface` → `ANativeWindow*` (JNI/NDK confiné dans `android_surface.rs`, ADR-0035) → `wgpu::Surface`, validé sur Fold 8 ; pas d'interopérabilité Vulkan externe/`AHardwareBuffer`/GLES directe ; pas de compute obligatoire ; pas de multi-documents ; pas de macOS ; pas de promesse « tout GPU ».
- **Benchmarks** : chiffres hôte Apple M4 (release, mires synthétiques, mono-thread) = borne optimiste, pas preuve appareil ; résultats de `m9_gate.py` calculés dans `docs/PERFORMANCE.md` à partir de `baseline.json` (0 dépassement enforced) ; Fold 8 : pinceau/pan/zoom/mode strict validés, autres mesures Android restantes.
- **Android** : API 31+ cible ; mode strict GPU + zéro-copie obligatoire (`pixelity_zero_copy=false` ignoré, `pixelity_renderer=cpu` refusé au démarrage), aucun repli readback/CPU ; APK arm64/latence bout-en-bout/stabilité 8 h non instrumentés.

## Historique des jalons (informations préservées)

**M8 est intégré sur hôte (audit après fusion `bc51d9a`, 2026-12-16)** : sont livrés et testés — pile d'effets non destructive Rust+FFI+Dart+UI (31 effets linéaires prémultipliés, formules alignées, API tuilée avec halo testée sur 31 effets ≤ 1 niveau, `EffectInstance` sur calque, prépass avant opacité/masque/transformation/fusion, commandes ajout/édition/toggle/réordonnancement/suppression/rastérisation, contrôles `effect:<instance_id>`, historique/undo/redo/coalescence, duplication/suppression, `.imgn`/WAL, FFI + Dart + panneau Effets avec pile et presets EFF-10 mono-effet, cache d'assets renderer), actions automatiques AIM-01/02/03/05 intégrées session/FFI/Dart/UI (amélioration par réglages M5 non destructifs, détourage par masque doux annulable, recadrage/redressement affine non destructif, super-résolution Lanczos-3 avec garde 100 MP et serveur refusé), débruiter/débander/super-résolution réécrits (bilatéral Rapide/Qualité/IA locale, Sobel+TPDF global, `apply_super_resolution`, contrat `tile_halo`/`apply_buffer_at`), retouche cœur PatchMatch (7×7, modes Objet/Réparation/Correcteur, garde 16 MP) et clone source/aligned/sampleAll. Les limites M8 ciblées (halo non branché, source/aligned/sampleAll non transmis, repair 3 591 ms) ont été corrigées par la vague M9 ; la campagne hôte M9 courante (0 dépassement enforced) fait référence dans `docs/PERFORMANCE.md` (presets mono-effet, `displace` sans carte, pas de golden PNG/Android restent des limites). Tests M8 : 124 Rust ciblés (697 verts workspace) et 39 Flutter M8 (247 verts + 6 ignorés, `flutter analyze` vert).

**M7 valide** le modèle vectoriel pur et sa rastérisation CPU (10 formes, plume, plume libre, édition de nœuds/poignées, opérations booléennes), le texte façonné par `cosmic-text`/`swash` avec 20 polices OFL embarquées (formatage, alignement, retour à la ligne, texte sur tracé, conversion en contour), les styles de calque non destructifs (contour, ombres portées, remplissage uni/dégradés) et l'extension additive du format `.imgn` 1.0 (VEC-01 à VEC-06, TYP-01 à TYP-04, TYP-06, LYR-08 ; pont FFI 0.7.0). Les presets de texte (`TYP-05`) et de style (`LYR-09`) restent V2, les styles de groupe ne sont pas appliqués, les booléennes produisent des tracés polygonaux, et le DoD « ±1 px sur 20 polices » / « édition de nœuds à 60 fps » n'est pas couvert par un benchmark, un golden ou une planche-contact dédiés. Voir `docs/M7.md` sections 5 et 6.

**M6 valide** l'import réel JPEG/PNG/WebP/TIFF/HEIC (EXIF, orientation, ICC), l'export réel PNG/JPEG/WebP lossless/TIFF, le format natif `.imgn` 1.0 sans perte, l'autosave WAL avec reprise, l'export réel/partage Android et la sauvegarde `.imgn` (DOC-01/02/03/04/15/18, PLT-01). Les parcours SAF et `ShareSheet` sont implémentés et l'APK debug compile, mais ne sont pas encore testés sur appareil réel ; le presse-papiers (DOC-19/PLT-05) reste un placeholder V1 et le glisser-déposer (DOC-20) n'est pas livré. Voir `docs/M6.md` sections 5 et 6.

**Correction de comptage** : `FEATURES.md` contient **146** lignes (25 MVP, 70 V1, 46 V2, 5 HORS) ; la synthèse antérieure (118) et le tableau de bord M5 (29 / 118) étaient obsolètes. Le dénominateur retenu est **141** fonctions hors HORS ; la synthèse de `FEATURES.md` §14 est alignée sur ces chiffres.

## Vérification et outils

- Annotations de tests Rust détectées dans `core/` (hors `target/`) : **1085** `#[test]` ; tests Flutter détectés dans `ui/test/` : **559** (`test`/`testWidgets`).
- Goldens PNG versionnés : **31**.

| Preuve ciblée M9/M8 | Fichier | Tests détectés |
|---|---|---:|
| Moteur GPU headless | `core/pixelity-render-gpu/tests/headless_gpu.rs` | 35 |
| Halo réglages multi-tuiles | `core/pixelity-render-cpu/tests/m8_adjustment_halo.rs` | 2 |
| Effets tuilés / halo | `core/pixelity-render-cpu/tests/m8_effects.rs` | 5 |
| Retouche session M8/M9 | `core/pixelity-app/tests/m8_retouch.rs` | 7 |
| Repli / diagnostic GPU FFI | `core/pixelity-ffi/src/renderer.rs` | 14 |

| Tests Flutter M9 | Fichier | Tests détectés |
|---|---:|---|
| `ui/test/m9_accessibility_test.dart` | 5 |
| `ui/test/m9_gpu_test.dart` | 6 |
| `ui/test/m9_l10n_test.dart` | 4 |
| `ui/test/m9_layout_test.dart` | 4 |
| `ui/test/m9_placeholders_test.dart` | 9 |
| `ui/test/m9_smoke_test.dart` | 2 |

```bash
# Génération / contrôle du présent tableau de bord
node tools/gen_parity.mjs
node tools/gen_parity.mjs --check
node --test tools/gen_parity.test.mjs tools/compare/*.test.mjs

# Campagne hôte M9 et porte de seuils
python3 tools/m9_bench.py --output core/pixelity-bench/m9/target/m9-results.json
python3 tools/m9_gate.py --scope m9 \
  --baseline core/pixelity-bench/m9/baseline.json \
  --current core/pixelity-bench/m9/target/m9-results.json

# Comparaison d'images et rejeu de recettes JSON
node tools/compare/image_diff.mjs a.png b.png --json --diff diff.png
node tools/compare/recipe_runner.mjs tools/compare/recipes/30_undo_redo.json
node tools/compare/recipe_runner.mjs tools/compare/recipes/30_undo_redo.json --session rust
```

<!-- END GENERATED PARITY -->
