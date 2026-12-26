# Pixelity — Inventaire fonctionnel et priorisation

Chaque ligne décrit une **capacité fonctionnelle**, pas une interface à copier.

**Priorités**

| Code | Sens |
|---|---|
| `MVP` | indispensable au premier jalon utilisable (parcours 1–5 et 12) |
| `V1` | cible de la première version Android publiable |
| `V2` | après v1 |
| `HORS` | hors périmètre (dépendance externe, marque, périmètre) |

---

## 1. Documents et formats

| ID | Fonction | Cible | Prio | Notes |
|---|---|---|---|---|
| DOC-01 | Nouveau document (taille, résolution, profil, fond) | Android | MVP | presets sociaux/impression en V1 |
| DOC-02 | Ouvrir une image ou un document | Android | MVP | SAF, contenu partagé ; récents enregistrés associés à leur URI/emplacement système et relus depuis le file system, projets temporaires conservés dans le stockage interne avec avertissement |
| DOC-03 | Enregistrer / enregistrer sous | Android | MVP | format natif `.pixelity` (schéma `1.0` hérité de `.imgn`, conteneur ZIP versionné) ; `.imgn` legacy lu et converti par le convertisseur factice `.imgn` → `.pixelity` (sans transformation pixel) ; Enregistrer demande un emplacement pour un projet temporaire puis réécrit directement l'URI SAF existante ; Enregistrer sous est désactivé tant que le projet est temporaire ; retour d'un projet temporaire avec confirmation Enregistrer / Supprimer ; nom du projet synchronisé avec le nom du fichier ; remplacement d'un fichier existant possible via sa sélection et la confirmation DocumentsUI ; action Renommer dans le panneau Document |
| DOC-04 | Autosave et reprise après crash | Android | V1 | journal WAL `autosave.pixelity.wal` (repli lecture `autosave.imgn.wal`) |
| DOC-05 | Modèles et mockups | Android | V2 | modèles propres |
| DOC-06 | Édition depuis une galerie externe | Android | V2 | intent `ACTION_EDIT` |
| DOC-07 | Multi-documents / onglets | Android | V1 |  |
| DOC-08 | Versions antérieures d'un document | Android | V2 |  |
| DOC-09 | Fichiers sidecar | — | HORS | spécifique au modèle macOS |
| DOC-10 | RAW (large couverture) | Android | V2 | adaptateur optionnel, pas 750 formats |
| DOC-11 | Calques vidéo | — | HORS |  |
| DOC-12 | Import PSD | Android | V2 | **partiel (P3.1–P3.4)** : détection `8BPS`/`.psd`, parseur PSD v1 **8/16 bits RVB, niveaux de gris, indexé, CMJN** Raw/RLE/ZIP/prédiction, ressources ICC/DPI, calques raster, groupes `lsct`, noms `luni`, masques `-2`, import `.pixelity`, conversions couleur/profondeur tracées (16→8, gris/indexé/CMJN→RVB8), fallback image fusionnée si calques sans pixels exploitables ou calque texte/vecteur/réglage/effets visible sans pixels, remplissage couleur unie `SoCo` et dégradés `GdFl` linéaire/radial mappés en calque `Fill` natif, réglages `nvrt` Inversion, `levl` Niveaux, `blnc` Balance couleur, `hue2` Teinte/Saturation, `curv` Courbes, `vibA` Vibrance, `blwh` Noir & blanc, `mixr` Mélangeur, `expA` Exposition, `post` Postérisation et `thrs` Seuil mappés en calques `Adjustment` natifs, **rapport d'import structuré + politiques Stricte/Compatibilité/Automatique + confirmation et rapport UI** ; modes avancés de dégradés `GdFl` (angulaire/réfléchi/losange, autres interpolations, arrêts avant/arrière-plan, bruit), PSB/32 bits/Lab, calques texte/vecteur/réglages natifs/bake EngineData/descripteurs, profils ICC CMJN non livrés ; **corpus/fuzzing/benchmark P3.5 partiels** : fixture psd-tools groupe+masque, mutations sans panique, `write_psd`/`read_psd` 12 MP mesurés (ADR-0037) |
| DOC-13 | Export PSD | Android | V2 | **partiel (P2.1–P2.3, P2.5–P2.6)** : export PSD RGB/RGBA 8 bits RLE avec calques raster multiples, masques `-2`, groupes `lsct`, noms `luni`, ICC/DPI, image fusionnée RLE, **proxies raster texte/vecteur/remplissage, raster avec styles/effets/transformation et calques de réglage aplatis avec les calques inférieurs + rapport d'avertissements FFI/UI**, branché FFI/UI/Android ; validation PhotoCraft/GIMP et styles/effets de groupe restant à faire (ADR-0036) |
| DOC-14 | Import SVG / PDF / AI / EPS | Android | V2 | SVG importé/exporté (sous-ensemble : formes, chemins, groupes, transformations, dégradés, contours, tirets, opacités ; import sans texte/image/`<use>`, export avec calques raster incorporés en PNG base64) ; PDF/AI/EPS non livrés ; import/export `.pixelity` disponibles |
| DOC-15 | Export web optimisé (tailles, qualité) | Android | V1 |  |
| DOC-16 | Découpe en tranches (slices) | Android | V2 |  |
| DOC-17 | Impression | Android | V2 | service d'impression Android |
| DOC-18 | Partager (feuille de partage) | Android | MVP |  |
| DOC-19 | Copier / coller images et calques | Android | V1 |  |
| DOC-20 | Glisser-déposer (tablette, split-screen) | Android | V1 |  |

## 2. Calques

| ID | Fonction | Cible | Prio | Notes |
|---|---|---|---|---|
| LYR-01 | Calques raster | Android | MVP | tuiles 256² |
| LYR-02 | Groupes et imbrication | Android | MVP |  |
| LYR-03 | Opacité et modes de fusion | Android | MVP | 27 modes, formules documentées |
| LYR-04 | Masques bitmap | Android | MVP | densité, plume, inversion, lien et désactivation (`mask_density`, `mask_feather`, `mask_inverted`, `mask_linked`, `mask_disabled`) persistés et rendus CPU/GPU ; UI de dialogue masque bitmap |
| LYR-05 | Masques vectoriels | Android | V1 | `Layer.vector_mask` (PP.4) : modèle, manifeste `.pixelity`, DTO/Dart, rendu CPU/GPU et export SVG pour les calques de remplissage, masque rectangle/ellipse/aucun via `FillLayerEditor` ; masque vectoriel générique appliqué aux calques non-`Fill` (Raster/Vector/Text/Group/Adjustment) en CPU/GPU avec densité/plume/inversion/désactivation et parité headless ; reste édition de nœuds d'un tracé personnalisé, motif raster |
| LYR-06 | Masque d'écrêtage | Android | V1 | clipping (`clipping`) persisté modèle/archive/DTO/Dart, rendu CPU et GPU (parité headless), commande session/FFI et entrée de menu de calque |
| LYR-07 | Masque depuis une sélection | Android | V1 |  |
| LYR-08 | Styles de calque (contour, ombres, remplissage) | Android | V1 | `LayerStyle` étendu (PP.5) : `strokes` multiples (legacy `stroke` conservé, `stroke_list`/`normalize_strokes`), `shadows`, `fill` uni/linéaire/radial, `inner_shadows`, `outer_glow`/`inner_glow`, `bevel`, `satin` ; rendu CPU `pixelity-render-cpu/src/styles.rs` ordre arrière→avant avec `fill_opacity` respecté (styles pleine force), GPU hérité via `CpuAssetCache` + parité `parite_styles_etendus`, archive `.pixelity` additive, DTO/FRB/Dart, panneau Styles (`style_panel.dart`) ; tests `pp5_extended_styles` (8) + `extended_styles_test` (2) ; limites : motifs/pattern non modélisés (repli proxy/avertissement convertisseur), SVG n'exporte pas les nouveaux effets ni contours/ombres existants, satin/biseau procéduraux approximatifs, styles de groupe non appliqués |
| LYR-09 | Presets de style de calque | Android | V2 |  |
| LYR-10 | Calques de réglage | Android | V1 |  |
| LYR-11 | Remplacer l'image d'un calque | Android | V2 |  |
| LYR-12 | Rastériser un calque | Android | V1 |  |
| LYR-13 | Réordonner, renommer, verrouiller, couleur d'étiquette | Android | MVP | verrouillages multiples `lock_transparency` et `lock_position` dans le modèle, le manifeste `.pixelity` et les DTO (PP.3) |
| LYR-14 | Sélection au canevas (clic / alt-clic) | Android | V1 |  |
| LYR-15 | Alignement, distribution, repères intelligents | Android | V1 |  |
| LYR-16 | Déplacer / redimensionner / tourner / retourner | Android | MVP |  |

## 3. Sélections et masques

| ID | Fonction | Cible | Prio | Notes |
|---|---|---|---|---|
| SEL-01 | Sélection rectangle / ellipse | Android | MVP |  |
| SEL-02 | Lasso libre / polygone | Android | MVP |  |
| SEL-03 | Baguette magique (tolérance, contigu) | Android | V1 |  |
| SEL-04 | Sélection par plage de couleurs | Android | V1 |  |
| SEL-05 | Sélection de sujet | Android | V1 | segmentation + affinage |
| SEL-06 | Select & Mask (cheveux, poils) | Android | V2 | matting guidé |
| SEL-07 | Modifier : contour progressif, dilater, contracter, inverser, lisser | Android | V1 |  |
| SEL-08 | Mémoriser une sélection | Android | V1 | canal alpha nommé |
| SEL-09 | Peindre / gommer la sélection | Android | V1 |  |
| SEL-10 | Masque de fusion rapide (quick mask) | Android | V2 |  |

## 4. Couleur et réglages

| ID | Fonction | Cible | Prio | Notes |
|---|---|---|---|---|
| ADJ-01 | Balance des blancs | Android | MVP | pipette de gris |
| ADJ-02 | Exposition, luminosité, contraste | Android | MVP |  |
| ADJ-03 | Teinte, saturation, vibrance | Android | MVP | par bandes ; contrôles structurés PSD `psd.hsl.*` (maître + 6 plages) résolus et rendus CPU/LUT GPU (PP.2) ; éditeur UI PSD livré (`psd_adjustment_editors.dart`), presse-papiers des réglages transportant `psd.*` ; goldens dédiés `pp2_psd_*` |
| ADJ-04 | Niveaux | Android | V1 | contrôles structurés PSD `psd.levels.<canal>.<inBlack,inWhite,gamma,outBlack,outWhite>` (canaux rgb, red, green, blue) résolus et rendus CPU/LUT GPU (PP.2) ; éditeur UI PSD livré, presse-papiers `psd.*` ; goldens dédiés `pp2_psd_*.png` |
| ADJ-05 | Courbes (RGB + canaux) | Android | MVP | spline monotone ; courbes PSD à points par canal `psd.curves.<canal>.<i>.{x,y}` (canaux rgb, red, green, blue) résolues et rendues CPU/LUT GPU (PP.2) ; éditeur UI PSD à points livré ; goldens dédiés `pp2_psd_curves.png` |
| ADJ-06 | Clarté et texture sélectives | Android | V1 |  |
| ADJ-07 | Color grading (lift/gamma/gain) | Android | V1 | étalonnage PSD ombres/moyens tons/hautes lumières `psd.colorBalance.*` résolu et rendu CPU/LUT GPU (PP.2) ; éditeur UI PSD livré, presse-papiers `psd.*` ; goldens dédiés `pp2_psd_*.png` |
| ADJ-08 | Mélangeur de canaux | Android | V2 | mélangeur PSD `psd.mixer.*` (matrice RVB + gris monochrome) résolu et rendu CPU/LUT GPU (PP.2) ; éditeur UI PSD livré, presse-papiers `psd.*` ; goldens dédiés `pp2_psd_*.png` |
| ADJ-09 | Noir et blanc / monochrome | Android | V1 | noir et blanc PSD six plages `psd.bw.*` résolu et rendu CPU/LUT GPU (PP.2) ; éditeur UI PSD livré, presse-papiers `psd.*` ; goldens dédiés `pp2_psd_*.png` |
| ADJ-10 | Remplacement de couleur | Android | V2 |  |
| ADJ-11 | Inversion | Android | V1 |  |
| ADJ-12 | LUT 3D | Android | V2 | `.cube`, `.3dl` |
| ADJ-13 | Presets de réglage | Android | V1 | presets propres |
| ADJ-14 | Copier / coller des réglages | Android | V1 |  |
| ADJ-15 | Comparaison avant / après | Android | V1 |  |
| ADJ-16 | Effets de finition stylisés | Android | V2 |  |
| ADJ-17 | Netteté (réglage de netteté) | Android | V1 |  |
| ADJ-18 | Histogramme | Android | V1 |  |
| ADJ-19 | Postérisation | Android | V1 | réglage `posterize` (2..255 niveaux, quantification sRGB PSD) + import PSD `post` natif |
| ADJ-20 | Seuil | Android | V1 | réglage `threshold` (seuil 1..255, luminance sRGB PSD) + import PSD `thrs` natif |

## 5. Gestion de la couleur

| ID | Fonction | Cible | Prio | Notes |
|---|---|---|---|---|
| CLR-01 | Profils ICC (sRGB, P3, Adobe RGB) | Android | V1 | `lcms2` ; ICC brut conservé dans `Document`/`SessionArchive`/`.pixelity`, conversion d'un ICC arbitraire non catalogué vers sRGB à l'import (ICC brut conservé, ICC invalide toléré), export avec ICC cible embarqué PNG/JPEG/WebP/TIFF (`encode_image_with_icc`, export FFI aligné) ; PP.1 |
| CLR-02 | Changement de profil | Android | V1 |  |
| CLR-03 | Profondeur de couleur (8/16 bits) | Android | V2 | interne f32 |
| CLR-04 | Espace de travail linéaire | Android | MVP | invariant du moteur |
| CLR-05 | Grand gamut sur écran compatible | Android | V2 | P3, Android 13+ |

## 6. Effets

| ID | Fonction | Cible | Prio | Notes |
|---|---|---|---|---|
| EFF-01 | Flous (gaussien, mouvement, radial, zoom, bokeh…) | Android | V1 | M8 intégré + M9 : 6 noyaux linéaires prémultipliés alignés, pile non destructive/UI, prépass d'effets tuilé avec `effect_halo` ; campagne hôte M9 31/31 effets ≤ 2 s (`bokeh` 968 ms max, `motion` 852 ms, `zoom` 713 ms, `gaussian` 348 ms) ; pas de golden PNG/Android |
| EFF-02 | Distorsions | Android | V2 | M8 intégré : 6 noyaux alignés + pile/UI ; `displace` = identité documentée sans carte (pas de carte fournie), pas de golden PNG/Android |
| EFF-03 | Netteté (effet) | Android | V1 | M8 intégré : `unsharp`/`edges` alignés, pile non destructive/UI, halo testé ; pas de golden PNG/Android |
| EFF-04 | Effets de couleur | Android | V2 | M8 intégré : vintage/crossProcess/bleach/sepia alignés + pile/UI ; pas de golden PNG/Android |
| EFF-05 | Tuilage | Android | V2 | M8 intégré : tile/kaleidoscope/offset + pile/UI ; M9 : remappages globaux `effect_halo=None` traités en plein buffer, rendu local tuilé ; pas de golden PNG/Android |
| EFF-06 | Stylisation | Android | V2 | M8 intégré : posterize/comic/oil/crystallize alignés + pile/UI ; M9 : `oil` 324,70 ms en 12 MP hôte (sommes glissantes), rayons extrêmes non mesurés |
| EFF-07 | Demi-teintes | Android | V2 | M8 intégré : halftoneDots/halftoneLines + pile/UI ; pas de golden PNG/Android |
| EFF-08 | Générateurs (bruit, nuages) | Android | V2 | M8 intégré : clouds (seed) / noise (graine par instance, 12 uniformes) + pile/UI ; pas de golden PNG |
| EFF-09 | Remplissages (couleur, dégradé, motif) | Android | V1 | M8 : porté par les outils/calques de remplissage-dégradé existants ; pas d'effet `fill` ajouté ni motif/preset de remplissage M8 ; PP.4 : `LayerKind::Fill` + `Layer.fill` (uni/linéaire/radial) et `Layer.vector_mask` (rectangle/ellipse/aucun) dans modèle/manifeste/FFI/Dart, rendu CPU/GPU, export SVG et `FillLayerEditor` ; masque vectoriel générique appliqué aux calques non-`Fill` (CPU/GPU, export SVG) ; PP.5 : remplissages multiples de vecteurs (`VectorData.fills`) et styles de calque étendus ; limites : édition de nœuds d'un tracé personnalisé, motifs/pattern non modélisés (repli proxy/avertissement convertisseur), motif raster |
| EFF-10 | Presets d'effets | Android | V2 | M8 : 8 presets propres mono-effet dans le catalogue + UI détail (appliqués au brouillon de contrôles) ; pas de presets multi-effets, ni d'entrée d'historique « Preset — <nom> », ni presets utilisateur |
| EFF-11 | Empilement non destructif d'effets | Android | V1 | M8 intégré Rust+FFI+Dart+UI + M9 : instances par calque, prépass avant opacité/masque/transformation/fusion, commandes ajout/toggle/move/remove/rasterize, contrôles par instance, undo/redo coalescé, `.imgn`/WAL, cache assets renderer, panneau pile, rendu tuilé avec `effect_halo` (remappages globaux plein buffer) ; rastérisation raster seulement |

## 7. Retouche

| ID | Fonction | Cible | Prio | Notes |
|---|---|---|---|---|
| RTC-01 | Réparation (suppression d'objet) | Android | V1 | M8 + M9 : cœur PatchMatch 7×7/5 itérations + modes Objet/Réparation/Correcteur + garde 16 MP, outil UI/session/undo/verrouillage ; campagne hôte M9 `repair` 1 016,86 ms, `repair_object` 1 329,61 ms, `repair_heal` 1 176,94 ms — tous ≤ 2 s ; halo `tile_halo`/`apply_buffer_at` branché ; seuils 2 % non mesurés, pas de golden/Android |
| RTC-02 | Tampon de clonage | Android | V1 | M8 + M9 : cœur `CloneSource::Delta/Point`, `aligned`, `sampleAll` (composite lecture seule) testés ; M9 transmet `sourceX`/`sourceY`, `aligned` et `sampleAll` depuis `session.rs` (tests de bout en bout) ; pas de choix de source UI dédié, pas de golden/Android |
| RTC-03 | Éclaircir / assombrir au pinceau | Android | V1 | M8 + M9 : outil UI/session/cœur, ±2 EV/plages tonales/alpha/undo testés ; profil radial hardness+pression ; hôte M9 `dodge` 19,02 ms, `burn` 18,62 ms (trait 2 000 px, 12 MP) ; Android non mesuré |
| RTC-04 | Netteté / adoucir au pinceau | Android | V1 | M8 + M9 : outil UI/session/cœur, flou gaussien local + clamp 3×3/alpha/undo testés ; profil hardness+pression ; hôte M9 `sharpen` 89,85 ms, `soften` 76,42 ms (trait 2 000 px, 12 MP) ; Android non mesuré |
| RTC-05 | Estompe (smudge) | Android | V2 | M8 : outil UI/session/cœur, tampon porté prémultiplié + `finger` par mélange avant-plan testé ; 19,1 ms hôte trait 2 000 px ; frame/Android non mesurés |
| RTC-06 | Saturation / désaturation au pinceau | Android | V1 | M8 + M9 : augmentation locale de saturation uniquement (pas de désaturation au catalogue), formule/chroma/gris/alpha/undo testés ; hôte M9 `saturate` 15,53 ms (trait 2 000 px, 12 MP) ; Android non mesuré |
| RTC-07 | Déformation locale (warp / reshape) | Android | V2 | M8 : outil UI/session/cœur, 5 modes testés, champ accumulé appliqué en fin de geste, alpha prémultiplié ; 59,4 ms hôte trait 2 000 px ; Tourner/grands pinceaux/Android non mesurés |
| RTC-08 | Débruitage | Android | V1 | M8 + M9 : réglage M5 réécrit bilatéral linéaire (Rapide 3×3, Qualité/IA locale 5×5, YCbCr, detail, alpha) testé ; `IA locale == Qualité` ; M9 branche `tile_halo`/`apply_buffer_at` dans `render.rs` (test multi-tuiles `m8_adjustment_halo.rs`) ; hôte M9 `denoise_quality` 1 355 ms, `denoise_grid` 370 ms ; Android non mesuré |
| RTC-09 | Débanding | Android | V2 | M8 + M9 : réglage M5 réécrit Sobel+3×3+TPDF splitmix64/canal sur coordonnées globales, `preserveDetail`, alpha/déterminisme testés ; M9 branche le halo dans `render.rs` (test multi-tuiles) ; hôte M9 `deband` 708,52 ms, `deband_grid` 119,91 ms ; Android non mesuré |
| RTC-10 | Décontamination des couleurs | Android | V2 | Hors lot M8 (V2) |

## 8. Peinture

| ID | Fonction | Cible | Prio | Notes |
|---|---|---|---|---|
| PNT-01 | Moteur de pinceau (pression, inclinaison, stabilisation) | Android | MVP | stylet Android |
| PNT-02 | Gomme | Android | MVP |  |
| PNT-03 | Pixel Paint (netteté par pixel) | Android | V2 |  |
| PNT-04 | Remplissage (tolérance, contigu) | Android | V1 |  |
| PNT-05 | Dégradés (linéaire, radial, conique) | Android | V1 |  |
| PNT-06 | Gomme par couleur | Android | V2 |  |
| PNT-07 | Bibliothèque et réglages de pinceaux | Android | V1 | pinceaux propres |
| PNT-08 | Remplir un calque ou une sélection | Android | V1 |  |

## 9. Vecteur et texte

| ID | Fonction | Cible | Prio | Notes |
|---|---|---|---|---|
| VEC-01 | Formes prêtes à l'emploi | Android | V1 | bibliothèque propre |
| VEC-02 | Plume (points angulaires et lisses) | Android | V1 | vecteurs enrichis (PP.5) : `VectorData.fills`/`strokes` multiples additifs (legacy `fill`/`stroke` conservé, `effective_fills`/`effective_strokes`/`normalize_fills_strokes`), `PathStroke.opacity` dans `[0,1]` (défaut 1,0) ; rendu CPU multi-remplissages/multi-contours + opacité, GPU hérité via assets CPU + parité `parite_vecteurs_enrichis`, archive `.pixelity` additive, export SVG multi-`<path>`, DTO/FRB/Dart ; tests `enriched_vectors`, `imgn`, `svg_masks`, `pp5_enriched_vectors` (4), FFI/Dart ; limites : motifs/pattern hors modèle (proxy/avertissement), UI d'édition complète multi-remplissages/multi-contours pas encore livrée (les APIs legacy éditent le legacy et préservent les listes) |
| VEC-03 | Plume libre | Android | V2 |  |
| VEC-04 | Édition de tracés (nœuds, poignées) | Android | V1 |  |
| VEC-05 | Opérations booléennes | Android | V2 |  |
| VEC-06 | Texte sur tracé / circulaire | Android | V2 |  |
| TYP-01 | Texte basique et édition | Android | V1 |  |
| TYP-02 | Formatage (police, taille, crénage, interligne, ligatures, glyphes) | Android | V1 | texte riche UI (PP.5) : `RichTextControls` (`rich_text_controls.dart`) accessible depuis les fenêtres Police/Graisse de la pilule Texte, plage UTF-16 début/longueur + « Tout le texte », surcharges `characterRuns` (police/corps/graisse/italique/couleur ARGB/interlettrage/crénage/baseline/échelles/ligatures/souligné/barré) et `paragraphRuns` (alignement/direction/césure/interligne/espacements/retraits), fusion/découpage des plages, suppression ciblée/totale via `updateTextLayer` ; tests `rich_text_ui_test.dart` (6) ; limite : pas de sélection canvas réelle exposée (plage saisie en début/longueur) |
| TYP-03 | Alignement et espacement | Android | V1 | surcharges de paragraphe par plage (`paragraphRuns`) éditables via `RichTextControls` (PP.5) : alignement, direction, césure, interligne, espacements, retraits ; `TextParagraphStyleData.copyWith` absent côté modèle (helper local dans l'UI) |
| TYP-04 | Couleur du texte | Android | V1 | couleur de plage dans `RichTextControls` (`characterRuns`, ARGB) ; tests `rich_text_ui_test.dart` (PP.5) |
| TYP-05 | Presets de style de texte | Android | V2 | non livré (V2) ; le texte riche de plage est couvert par TYP-02/TYP-03 (PP.5) |
| TYP-06 | Texte → contour / forme / pixels | Android | V1 |  |

## 10. Recadrage, taille, orientation

| ID | Fonction | Cible | Prio | Notes |
|---|---|---|---|---|
| CRV-01 | Recadrage et redressement | Android | MVP |  |
| CRV-02 | Rotation et miroir de l'image | Android | V1 |  |
| CRV-03 | Rogner les bords | Android | V1 |  |
| CRV-04 | Étendre le canevas | Android | V1 |  |
| CRV-05 | Révéler au-delà du canevas | Android | V2 |  |
| CRV-06 | Redimensionner l'image (rééchantillonnage) | Android | V1 | Lanczos, plus tard super-résolution |
| CRV-07 | Transformer un calque (libre, perspective) | Android | V1 |  |

## 11. Intelligence / automatisation

| ID | Fonction | Cible | Prio | Notes |
|---|---|---|---|---|
| AIM-01 | Super résolution | Android | V2 | M8 intégré session/FFI/Dart/UI : Lanczos-3, facteurs ×1,5..×4, débruitage, `face` no-op, serveur refusé, garde 100 MP, undo/redo exact, document/calques raster/masques/sélection/vecteurs/textes/styles/crop ; grille dense (mémoire), pas de mesure Lanczos 12 MP/Android ; ONNX optionnel M11 |
| AIM-02 | Suppression de fond automatique | Android | V1 | M8 intégré session/FFI/UI : masque de calque doux éditable/annulable, refus verrouillé/non raster, `sampleAll` composite, pixels sources intacts ; garde-fous conservateurs, pas de matting cheveux/ML (M11) ni golden/Android |
| AIM-03 | Amélioration automatique (couleur) | Android | V1 | M8 intégré session/FFI/UI : analyse déterministe + calques de réglage M5 non destructifs (whiteBalance/exposure/levels/vibrance), une entrée, undo/redo ; pas de mesure du rendu cible ni golden/Android |
| AIM-04 | Correspondance de couleurs entre images | Android | V2 | transfert statistique ; hors lot M8 |
| AIM-05 | Recadrage et redressement automatiques | Android | V1 | M8 intégré session/FFI/UI : détection Sobel/Hough (±0,5° testé), rognage bords uniformes/rectangle inscrit/ratios, crop affine non destructif composé + undo ; pas de sémantique de scène, pas de mesure 12 MP/Android |
| AIM-06 | Génération d'image par description | — | HORS | dépendance externe |
| AIM-07 | Modification générative | — | HORS |  |
| AIM-08 | Formes génératives | — | HORS |  |

## 12. Interface et espace de travail

| ID | Fonction | Cible | Prio | Notes |
|---|---|---|---|---|
| UI-01 | Canevas : zoom, pan, rotation de vue, mise à l'échelle écran | Android | MVP | 60 fps |
| UI-02 | Règles, grille, repères, magnétisme | Android | V1 |  |
| UI-03 | Barre d'outils contextuelle (options par outil) | Android | MVP |  |
| UI-04 | Panneaux calques / réglages / couleur | Android | MVP | tiroirs + volets tablette |
| UI-05 | Pipette, nuancier, harmonies | Android | V1 |  |
| UI-06 | Annuler / rétablir (profondeur illimitée) | Android | MVP | borné par mémoire |
| UI-07 | Historique visuel | Android | V2 |  |
| UI-08 | Espaces de travail prédéfinis et personnalisés | Android | V2 |  |
| UI-09 | Personnalisation de la barre d'outils | Android | V2 |  |
| UI-10 | Raccourcis clavier (macOS, tablette + clavier) | Android | V2 |  |
| UI-11 | Préférences | Android | V1 |  |
| UI-12 | Thème sombre / clair, contraste | Android | V1 |  |
| UI-13 | Accessibilité (TalkBack, cibles, alternatives) | Android | V1 |  |
| UI-14 | Localisation FR / EN | Android | V1 |  |

## 13. Plateforme

| ID | Fonction | Cible | Prio | Notes |
|---|---|---|---|---|
| PLT-01 | Stockage Android (SAF) et partage | Android | MVP |  |
| PLT-02 | Import caméra | Android | V2 |  |
| PLT-03 | Stylet (pression, inclinaison, latence) | Android | V1 | S-Pen, USI |
| PLT-04 | Tablette 2 volets, paysage | Android | V1 |  |
| PLT-05 | Presse-papiers | Android | V1 |  |
| PLT-06 | macOS : menus, fenêtres, drag & drop, raccourcis | macOS | V2 | reporté M10 |
| PLT-07 | Périphériques et écrans externes | Android | V2 |  |

---

## 14. Synthèse par priorité

| Priorité | Nombre | Rôle |
|---|---|---|
| MVP | 25 | première tranche fonctionnelle branchée sur le cœur |
| V1 | 70 | parité crédible pour la première version publiable |
| V2 | 46 | effets avancés, ML, vecteur poussé |
| HORS | 5 | plateforme propriétaire, format externe, dépendance générative |
| **Total** | **146** | **141 fonctions hors HORS** |

> **État au jalon M9** : l'inventaire conserve **146** lignes (25 MVP, 70 V1, 46 V2, 5 HORS), soit **141** fonctions hors HORS. Le tableau de bord [`docs/PARITY.md`](PARITY.md) recense **48 / 141** fonctions validées fonctionnellement à ce stade ; aucune validation complète supplémentaire n'est comptée pour M9.

> **D1** : la cible est la **couverture totale** hors `HORS`. Les priorités expriment un **ordre d'implémentation**, pas un abandon.

## 15. Matrice de capacités — Phase 1.5 (compatibilité PSD)

> État factuel au 2026-12-26. La référence de planification complète reste `psd_compatibility.md` ; cette matrice résume ce qui est livré dans le dépôt et ce qui reste avant le convertisseur. **Phase 1.5 (P0-1..P0-4, PP.1–PP.6) close et jalon « Go convertisseur » validé. Le convertisseur PSD est partiellement livré : P2.1–P2.3 solides, P2.5/P2.6 (export RGB 8 bits RLE, calques raster, masques, groupes, ICC/DPI, composite, proxys texte/vecteur/remplissage/raster stylé/réglage aplati, rapport d'avertissements, FFI/UI/Android) et P3.1–P3.4 partiels (parseur PSD v1 8/16 bits RVB/gris/indexé/CMJN, import raster/groupe/masque, conversions couleur/profondeur tracées, fallback image fusionnée, rapport d'import structuré, politiques Stricte/Compatibilité/Automatique, confirmation et rapport UI). Restent non livrés : proxy des calques de réglage, bake natif texte/vecteur/réglages/effets, PSB/32 bits/Lab/ICC CMJN ; P3.5 partiel déjà en place (fixture psd-tools, mutations/fuzzing déterministe, benchmark PSD 12 MP, oracle composite/Photoshop restant).**

| Capacité | État implémenté | Reste / limites | Référence |
|---|---|---|---|
| Format natif `.pixelity` | Extension canonique, MIME `application/x-pixelity`, schéma `1.0` hérité de `.imgn` (ZIP/DEFLATE déterministe, manifeste JSON, tuiles `.imgnr`, écriture atomique) ; SAUVEGARDE UI/FFI/Android `.pixelity` ; champs Phase 1.5 et PP.5 (styles étendus, vecteurs multi-remplissages/contours, texte riche) additifs et rétrocompatibles | `.imgn` reste lu en legacy via convertisseur factice sans transformation pixel ; pas de bump de schéma | ADR-0026, ADR-0036 |
| ICC / couleur (PP.1) | ICC brut dans `Document`/`SessionArchive`/`.pixelity` ; `lcms2` `convert_icc_rgba8` ; ICC arbitraire converti vers sRGB à l'import (brut conservé) ; injection ICC PNG (`iCCP`), JPEG (`APP2`), WebP (`ICCP`), TIFF (`34675`) avec test aller-retour ; export FFI `export_document_bytes_with_icc` vers ICC cible brut arbitraire (`convert_to_icc_rgba8`/`convert_icc_to_icc_rgba8`) ; corpus ΔE00 élargi (2600 pixels, 25 paires de profils, ICC arbitraires) | Pas de 16/32 bits ni CMYK/Lab natifs ; profils Gray arbitraires via référence catalogue | ADR-0022, `psd_compatibility.md` §3.6.1 |
| Réglages compatibles PSD (PP.2) | Contrôles structurés `psd.curves.*`, `psd.levels.*`, `psd.hsl.*`, `psd.mixer.*`, `psd.colorBalance.*`, `psd.bw.*` dans `ControlStore`, résolus dans `AdjustmentOp`, rendus CPU et LUT GPU, tests unitaires + parité GPU headless ; éditeurs UI PSD (`psd_adjustment_editors.dart`, test `psd_adjustment_ui_test.dart`) pour courbes, niveaux, HSL, mélangeur, balance couleur et noir et blanc ; goldens dédiés `pp2_psd_*` (7 PNG + assertions analytiques) ; presse-papiers des réglages transportant `psd.*` | Glisser-déposer des points sur le graphe | `psd_compatibility.md` §3.6.1/§3.6.6 |
| Sémantique de calque PSD (PP.3) | `fill_opacity`, `clipping`, `mask_density`, `mask_feather`, `mask_inverted`, `mask_linked`, `mask_disabled`, `lock_transparency`, `lock_position` dans modèle/manifeste/DTO FFI/Dart ; opacité de remplissage + paramètres de masque rendus CPU/GPU ; clipping rendu CPU et GPU (parité headless) ; opacité de remplissage séparée des styles/effets (les styles gardent leur pleine force avec `fill_opacity` < 1) ; commandes session/FFI/Dart et UI (opacité de remplissage, écrêtage, dialogue masque bitmap) | Pas d'édition UI dédiée des verrouillages | ADR-0031, `psd_compatibility.md` §3.6.6 |
| Calques de remplissage et masques vectoriels (PP.4) | `LayerKind::Fill`, `Layer.fill` (uni/linéaire/radial), `Layer.vector_mask` (rectangle/ellipse/aucun) dans modèle/arbre/manifeste/FFI/Dart ; rendu CPU/GPU (parité), export SVG ; commandes `AddFillLayer`/`SetLayerFill`/`SetLayerVectorMask` ; `FillLayerEditor` ; création depuis le dialogue d'ajout de calque ; masque vectoriel générique appliqué aux calques non-`Fill` (Raster/Vector/Text/Group/Adjustment) en CPU/GPU avec densité/plume/inversion/désactivation et parité headless ; export SVG des masques (`clipPath`/`mask`, densité/inversion) | Positionnement libre/édition des nœuds d'un tracé personnalisé, dégradés > 2 arrêts, motif raster | `psd_compatibility.md` §3.6.6 |
| Styles, texte riche et vecteurs enrichis (PP.5) | **Styles étendus** : `LayerStyle.strokes` multiples (legacy `stroke` conservé, `stroke_list`/`normalize_strokes`), `inner_shadows`, `outer_glow`/`inner_glow`, `bevel`, `satin` en plus de `shadows`/`fill` (uni/linéaire/radial) ; rendu CPU `styles.rs` ordre arrière→avant + `fill_opacity` respecté, GPU hérité via `CpuAssetCache` + test `parite_styles_etendus`, archive `.pixelity` additive, DTO/FRB/Dart, panneau Styles (`style_panel.dart`) ; tests `pp5_extended_styles` (8) + `extended_styles_test` (2). **Texte riche UI** : `RichTextControls` depuis les fenêtres Police/Graisse, plage UTF-16 début/longueur + tout le texte, surcharges `characterRuns`/`paragraphRuns`, fusion/découpage/suppression via `updateTextLayer` ; tests `rich_text_ui_test.dart` (6). **Vecteurs enrichis** : `VectorData.fills`/`strokes` multiples additifs (legacy conservé, `effective_fills`/`effective_strokes`/`normalize_fills_strokes`), `PathStroke.opacity` `[0,1]`, rendu CPU multi-remplissages/multi-contours + opacité, GPU hérité + test `parite_vecteurs_enrichis`, archive additive, export SVG multi-`<path>`, DTO/FRB/Dart ; tests `enriched_vectors`, `imgn`, `svg_masks`, `pp5_enriched_vectors` (4), FFI/Dart | Motifs/pattern non modélisés (repli proxy/avertissement convertisseur) ; SVG n'exporte pas les nouveaux styles (ni contours/ombres existants) ; satin/biseau procéduraux approximatifs ; styles de groupe non appliqués ; texte riche sans sélection canvas réelle (plage saisie) et `TextParagraphStyleData.copyWith` absent (helper local) ; UI d'édition complète multi-remplissages/multi-contours pas encore livrée (APIs legacy préservent les listes) | ADR-0031, `psd_compatibility.md` §3.6.6 |
| Sortie Phase 1.5 / gate (PP.6) | P0-1..P0-4 et PP.1–PP.5 fermés ; ADR-0036/0037 rédigées ; docs et matrice synchronisées ; revue de sortie de Phase 1.5 réalisée et jalon « Go convertisseur » validé (prérequis terminés) | **Convertisseur PSD partiellement livré** (2026-12-26) : export PSD minimal P2.1–P2.3 partiels + import P3.1/P3.3 partiels ; proxys, rapport/politique, PSB/16-32 bits/CMJN et corpus restent à faire | ADR-0036, ADR-0037, `docs/PARITY.md` |
| SVG | Import vectoriel (formes, chemins, groupes, transformations, dégradés, contours, tirets, opacités ; pas de texte/image/`<use>`) et export SVG (calques vectoriels/texte/raster PNG base64, masques vectoriels/bitmap, multi-`<path>` pour vecteurs enrichis) livrés et branchés UI/FFI | Sous-ensemble seulement, pas de promesse SVG complet ; styles de calque non exportés | `core/pixelity-io/src/{svg,svg_export}.rs` |
| Convertisseur d'export PSD (Phase 2) | **P2.1–P2.3, P2.5, P2.6 partiels** : `write_psd` RGB 8 bits RLE, calques raster, masques `-2`, groupes `lsct`, noms `luni`, ICC/DPI, composite, **proxies render texte/vecteur/remplissage/raster avec styles/effets/transformation et calques de réglage aplatis avec les calques inférieurs, groupes `lsct`, rapport d'avertissements FFI/UI**, export branché FFI/UI/Android ; validé `psd-tools` | Non livrés : styles/effets portés par un groupe (signalés), `lyid`/ressource calque actif, validation PhotoCraft/GIMP | ADR-0036, `psd_compatibility.md` §4 |
| Convertisseur d'import PSD/PSB (Phase 3) | **Partiel (P3.1–P3.4)** : `read_psd` PSD v1 8/16 bits RVB/gris/indexé/CMJN (Raw/RLE/ZIP/prédiction), ressources, calques raster, groupes, `luni`, masques `-2`, détection des blocs texte/vecteur/remplissage/effets/réglages/smart objects/Dissolve ; `psd_to_pixelity` raster/groupe/masque, conversions couleur/profondeur tracées, fallback composite (calques absents ou sans pixels), **rapport d'import `PsdImportReport` + politiques Stricte/Compatibilité/Automatique + DTO FFI/Dart + confirmation/rapport UI** | Non livrés : PSB (erreur typée), 32 bits, Lab/Multichannel/Duotone, descripteurs/EngineData et bake natif texte/vecteur/réglages/effets, profils ICC CMJN ; P3.5 partiel (fixture psd-tools, mutations sans panique, benchmark 12 MP), corpus Photoshop/GIMP et oracle composite restant | ADR-0037, `psd_compatibility.md` §5 |

Voir [`docs/PARITY.md`](PARITY.md) pour le détail par domaine et [`docs/PERFORMANCE.md`](PERFORMANCE.md) pour les budgets et mesures.
