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
| DOC-02 | Ouvrir une image ou un document | Android | MVP | SAF, contenu partagé |
| DOC-03 | Enregistrer / enregistrer sous | Android | MVP | format natif `.imgn` |
| DOC-04 | Autosave et reprise après crash | Android | V1 | journal WAL |
| DOC-05 | Modèles et mockups | Android | V2 | modèles propres |
| DOC-06 | Édition depuis une galerie externe | Android | V2 | intent `ACTION_EDIT` |
| DOC-07 | Multi-documents / onglets | Android | V1 |  |
| DOC-08 | Versions antérieures d'un document | Android | V2 |  |
| DOC-09 | Fichiers sidecar | — | HORS | spécifique au modèle macOS |
| DOC-10 | RAW (large couverture) | Android | V2 | adaptateur optionnel, pas 750 formats |
| DOC-11 | Calques vidéo | — | HORS |  |
| DOC-12 | Import PSD | Android | V2 | spécification Adobe publique |
| DOC-13 | Export PSD | Android | V2 | groupes + raster |
| DOC-14 | Import SVG / PDF / AI / EPS | Android | V2 | AI/EPS : dépendance externe, à arbitrer |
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
| LYR-04 | Masques bitmap | Android | MVP |  |
| LYR-05 | Masques vectoriels | Android | V1 |  |
| LYR-06 | Masque d'écrêtage | Android | V1 |  |
| LYR-07 | Masque depuis une sélection | Android | V1 |  |
| LYR-08 | Styles de calque (contour, ombres, remplissage) | Android | V1 |  |
| LYR-09 | Presets de style de calque | Android | V2 |  |
| LYR-10 | Calques de réglage | Android | V1 |  |
| LYR-11 | Remplacer l'image d'un calque | Android | V2 |  |
| LYR-12 | Rastériser un calque | Android | V1 |  |
| LYR-13 | Réordonner, renommer, verrouiller, couleur d'étiquette | Android | MVP |  |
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
| ADJ-03 | Teinte, saturation, vibrance | Android | MVP | par bandes |
| ADJ-04 | Niveaux | Android | V1 |  |
| ADJ-05 | Courbes (RGB + canaux) | Android | MVP | spline monotone |
| ADJ-06 | Clarté et texture sélectives | Android | V1 |  |
| ADJ-07 | Color grading (lift/gamma/gain) | Android | V1 |  |
| ADJ-08 | Mélangeur de canaux | Android | V2 |  |
| ADJ-09 | Noir et blanc / monochrome | Android | V1 |  |
| ADJ-10 | Remplacement de couleur | Android | V2 |  |
| ADJ-11 | Inversion | Android | V1 |  |
| ADJ-12 | LUT 3D | Android | V2 | `.cube`, `.3dl` |
| ADJ-13 | Presets de réglage | Android | V1 | presets propres |
| ADJ-14 | Copier / coller des réglages | Android | V1 |  |
| ADJ-15 | Comparaison avant / après | Android | V1 |  |
| ADJ-16 | Effets de finition stylisés | Android | V2 |  |
| ADJ-17 | Netteté (réglage de netteté) | Android | V1 |  |
| ADJ-18 | Histogramme | Android | V1 |  |

## 5. Gestion de la couleur

| ID | Fonction | Cible | Prio | Notes |
|---|---|---|---|---|
| CLR-01 | Profils ICC (sRGB, P3, Adobe RGB) | Android | V1 | `lcms2` |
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
| EFF-09 | Remplissages (couleur, dégradé, motif) | Android | V1 | M8 : porté par les outils/calques de remplissage-dégradé existants ; pas d'effet `fill` ajouté ni motif/preset de remplissage M8 |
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
| VEC-02 | Plume (points angulaires et lisses) | Android | V1 |  |
| VEC-03 | Plume libre | Android | V2 |  |
| VEC-04 | Édition de tracés (nœuds, poignées) | Android | V1 |  |
| VEC-05 | Opérations booléennes | Android | V2 |  |
| VEC-06 | Texte sur tracé / circulaire | Android | V2 |  |
| TYP-01 | Texte basique et édition | Android | V1 |  |
| TYP-02 | Formatage (police, taille, crénage, interligne, ligatures, glyphes) | Android | V1 |  |
| TYP-03 | Alignement et espacement | Android | V1 |  |
| TYP-04 | Couleur du texte | Android | V1 |  |
| TYP-05 | Presets de style de texte | Android | V2 |  |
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

Voir [`docs/PARITY.md`](PARITY.md) pour le détail par domaine et [`docs/PERFORMANCE.md`](PERFORMANCE.md) pour les budgets et mesures.
