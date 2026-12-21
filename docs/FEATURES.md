# Pixelity — Inventaire fonctionnel et priorisation

Référence : Pixelmator Pro pour macOS 26 (guide Apple v5.0).
Chaque ligne est une **capacité à parité**, pas une UI à copier.

**Priorités**

| Code | Sens |
|---|---|
| `MVP` | indispensable au premier jalon utilisable (parcours 1–5 et 12 du plan) |
| `V1` | cible de la première version Android publiable |
| `V2` | après v1 |
| `HORS` | non planifié (dépendance externe, marque, périmètre) |

**Sources** — `G:<slug>` = guide Apple (URL résolues en annexe), `S` = site produit,
`A` = fiche App Store, `O` = observation directe de l'application (capture datée).

---

## 1. Documents et formats

| ID | Fonction | Source | Cible | Prio | Notes |
|---|---|---|---|---|---|
| DOC-01 | Nouveau document (taille, résolution, profil, fond) | G:create-new-document | Android | MVP | presets sociaux/impression en V1 |
| DOC-02 | Ouvrir une image ou un document | G:open-document | Android | MVP | SAF, contenu partagé |
| DOC-03 | Enregistrer / enregistrer sous | G:save-close | Android | MVP | format natif `.imgn` |
| DOC-04 | Autosave et reprise après crash | O | Android | V1 | journal WAL |
| DOC-05 | Modèles et mockups | G:templates | Android | V2 | templates propres, pas ceux d'Apple |
| DOC-06 | Édition depuis une galerie externe | G:photos-edit | Android | V2 | intent `ACTION_EDIT` |
| DOC-07 | Multi-documents / onglets | O | Android | V1 | |
| DOC-08 | Versions antérieures d'un document | O | Android | V2 | |
| DOC-09 | Fichiers sidecar | G:sidecar | — | HORS | spécifique au modèle macOS |
| DOC-10 | RAW (large couverture) | G:raw | Android | V2 | adaptateur optionnel, pas 750 formats |
| DOC-11 | Calques vidéo | G:video-layers | — | HORS | |
| DOC-12 | Import PSD | G:media-formats | Android | V2 | spécification Adobe publique |
| DOC-13 | Export PSD | G:media-formats | Android | V2 | groupes + raster |
| DOC-14 | Import SVG / PDF / AI / EPS | G:media-formats | Android | V2 | AI/EPS : dépendance externe, à arbitrer |
| DOC-15 | Export web optimisé (tailles, qualité) | G:export-web | Android | V1 | |
| DOC-16 | Découpe en tranches (slices) | G:slices | Android | V2 | |
| DOC-17 | Impression | G:print | Android | V2 | service d'impression Android |
| DOC-18 | Partager (feuille de partage) | G:quick-export | Android | MVP | |
| DOC-19 | Copier / coller images et calques | O | Android | V1 | |
| DOC-20 | Glisser-déposer (tablette, split-screen) | O | Android | V1 | |

## 2. Calques

| ID | Fonction | Source | Cible | Prio | Notes |
|---|---|---|---|---|---|
| LYR-01 | Calques raster | G:layers-intro | Android | MVP | tuiles 256² |
| LYR-02 | Groupes et imbrication | G:organize-layers | Android | MVP | |
| LYR-03 | Opacité et modes de fusion | G:blend-mode | Android | MVP | 27 modes, formules documentées |
| LYR-04 | Masques bitmap | G:bitmap-mask | Android | MVP | |
| LYR-05 | Masques vectoriels | G:vector-mask | Android | V1 | |
| LYR-06 | Masque d'écrêtage | G:clipping-mask | Android | V1 | |
| LYR-07 | Masque depuis une sélection | G:selection-to-mask | Android | V1 | |
| LYR-08 | Styles de calque (contour, ombres, remplissage) | G:styles | Android | V1 | |
| LYR-09 | Presets de style de calque | O | Android | V2 | |
| LYR-10 | Calques de réglage | G:apply-adjustment | Android | V1 | |
| LYR-11 | Remplacer l'image d'un calque | G:replace-image-layer | Android | V2 | |
| LYR-12 | Rastériser un calque | G:rasterize | Android | V1 | |
| LYR-13 | Réordonner, renommer, verrouiller, couleur d'étiquette | G:organize-layers | Android | MVP | |
| LYR-14 | Sélection au canevas (clic / alt-clic) | G:navigate-layers-canvas | Android | V1 | |
| LYR-15 | Alignement, distribution, repères intelligents | G:arrange-tool | Android | V1 | |
| LYR-16 | Déplacer / redimensionner / tourner / retourner | G:resize-rotate-flip | Android | MVP | |

## 3. Sélections et masques

| ID | Fonction | Source | Cible | Prio | Notes |
|---|---|---|---|---|---|
| SEL-01 | Sélection rectangle / ellipse | G:geometric-selections | Android | MVP | |
| SEL-02 | Lasso libre / polygone | G:select-by-drawing | Android | MVP | |
| SEL-03 | Baguette magique (tolérance, contigu) | G:selections-intro | Android | V1 | |
| SEL-04 | Sélection par plage de couleurs | G:selections-intro | Android | V1 | |
| SEL-05 | Sélection de sujet | G:intelligent-selections | Android | V1 | segmentation + affinage |
| SEL-06 | Select & Mask (cheveux, poils) | G:modify-selections | Android | V2 | matting guidé |
| SEL-07 | Modifier : contour progressif, dilater, contracter, inverser, lisser | G:modify-selections | Android | V1 | |
| SEL-08 | Mémoriser une sélection | O | Android | V1 | canal alpha nommé |
| SEL-09 | Peindre / gommer la sélection | O | Android | V1 | |
| SEL-10 | Masque de fusion rapide (quick mask) | O | Android | V2 | |

## 4. Couleur et réglages

| ID | Fonction | Source | Cible | Prio | Notes |
|---|---|---|---|---|---|
| ADJ-01 | Balance des blancs | G:white-balance | Android | MVP | pipette de gris |
| ADJ-02 | Exposition, luminosité, contraste | G:exposure | Android | MVP | |
| ADJ-03 | Teinte, saturation, vibrance | G:hue-saturation | Android | MVP | par bandes |
| ADJ-04 | Niveaux | G:levels | Android | V1 | |
| ADJ-05 | Courbes (RGB + canaux) | G:curves | Android | MVP | spline monotone |
| ADJ-06 | Clarté et texture sélectives | G:clarity-texture | Android | V1 | |
| ADJ-07 | Color grading (lift/gamma/gain) | G:color-grade | Android | V1 | |
| ADJ-08 | Mélangeur de canaux | G:channel-mixer | Android | V2 | |
| ADJ-09 | Noir et blanc / monochrome | G:monochrome | Android | V1 | |
| ADJ-10 | Remplacement de couleur | G:remove-replace-color | Android | V2 | |
| ADJ-11 | Inversion | G:invert | Android | V1 | |
| ADJ-12 | LUT 3D | G:lut | Android | V2 | `.cube`, `.3dl` |
| ADJ-13 | Presets de réglage | G:adjustment-presets | Android | V1 | presets propres |
| ADJ-14 | Copier / coller des réglages | O | Android | V1 | |
| ADJ-15 | Comparaison avant / après | O | Android | V1 | |
| ADJ-16 | Effets de finition stylisés | G:finishing-effects | Android | V2 | |
| ADJ-17 | Netteté (réglage de netteté) | G:sharpen | Android | V1 | |
| ADJ-18 | Histogramme | G:histograms | Android | V1 | |

## 5. Gestion de la couleur

| ID | Fonction | Source | Cible | Prio | Notes |
|---|---|---|---|---|---|
| CLR-01 | Profils ICC (sRGB, P3, Adobe RGB) | G:color-management | Android | V1 | `lcms2` |
| CLR-02 | Changement de profil | G:change-profile | Android | V1 | |
| CLR-03 | Profondeur de couleur (8/16 bits) | G:color-depth | Android | V2 | interne f32 |
| CLR-04 | Espace de travail linéaire | G:color-management | Android | MVP | invariant du moteur |
| CLR-05 | Grand gamut sur écran compatible | O | Android | V2 | P3, Android 13+ |

## 6. Effets

| ID | Fonction | Source | Cible | Prio | Notes |
|---|---|---|---|---|---|
| EFF-01 | Flous (gaussien, mouvement, radial, zoom, bokeh…) | G:blur | Android | V1 | M8 intégré : 6 noyaux linéaires prémultipliés alignés + API tuilée halo + pile non destructive/UI ; 12 MP hôte `gaussian` 376 ms, `bokeh` 960 ms, `twirl` 105 ms ; prépass plein buffer (tiled non branché renderer), pas de golden PNG/Android |
| EFF-02 | Distorsions | G:distortion | Android | V2 | M8 intégré : 6 noyaux alignés + pile/UI ; `displace` = identité documentée sans carte (pas de carte fournie), pas de golden PNG/Android |
| EFF-03 | Netteté (effet) | G:sharpen-effect | Android | V1 | M8 intégré : `unsharp`/`edges` alignés, pile non destructive/UI, halo testé ; pas de golden PNG/Android |
| EFF-04 | Effets de couleur | G:effect-categories | Android | V2 | M8 intégré : vintage/crossProcess/bleach/sepia alignés + pile/UI ; pas de golden PNG/Android |
| EFF-05 | Tuilage | G:effect-categories | Android | V2 | M8 intégré : tile/kaleidoscope/offset + pile/UI ; halo global `None` (plein buffer dans le prépass), pas de golden PNG |
| EFF-06 | Stylisation | G:effect-categories | Android | V2 | M8 intégré : posterize/comic/oil/crystallize alignés + pile/UI ; `oil` 324 ms en 12 MP hôte (sommes glissantes), rayons extrêmes non mesurés |
| EFF-07 | Demi-teintes | G:effect-categories | Android | V2 | M8 intégré : halftoneDots/halftoneLines + pile/UI ; pas de golden PNG/Android |
| EFF-08 | Générateurs (bruit, nuages) | G:effect-categories | Android | V2 | M8 intégré : clouds (seed) / noise (graine par instance, 12 uniformes) + pile/UI ; pas de golden PNG |
| EFF-09 | Remplissages (couleur, dégradé, motif) | G:fill | Android | V1 | M8 : porté par les outils/calques de remplissage-dégradé existants ; pas d'effet `fill` ajouté ni motif/preset de remplissage M8 |
| EFF-10 | Presets d'effets | O | Android | V2 | M8 : 8 presets propres mono-effet dans le catalogue + UI détail (appliqués au brouillon de contrôles) ; pas de presets multi-effets, ni d'entrée d'historique « Preset — <nom> », ni presets utilisateur |
| EFF-11 | Empilement non destructif d'effets | G:effects | Android | V1 | M8 intégré Rust+FFI+Dart+UI : instances par calque, prépass avant opacité/masque/transformation/fusion, commandes ajout/toggle/move/remove/rasterize, contrôles par instance, undo/redo coalescé, `.imgn`/WAL, cache assets renderer, panneau pile ; rastérisation raster seulement, prépass plein buffer (`apply_effect_tiled` non branché renderer) |

## 7. Retouche

| ID | Fonction | Source | Cible | Prio | Notes |
|---|---|---|---|---|---|
| RTC-01 | Réparation (suppression d'objet) | G:repair | Android | V1 | M8 : cœur PatchMatch 7×7/5 itérations + modes Objet/Réparation/Correcteur + garde 16 MP, outil UI/session/undo/verrouillage ; `repair` 3 591 ms > 2 s dans la campagne 12 MP (à confirmer/optimiser), seuils 2 % non mesurés, pas de golden/Android |
| RTC-02 | Tampon de clonage | G:repair | Android | V1 | M8 : cœur `CloneSource::Delta/Point`, `aligned`, `sampleAll` (composite lecture seule) testés + outil UI/session/undo ; **non transmis par `session.rs`** (source auto, nouvelle instance/geste, pas de choix source UI) |
| RTC-03 | Éclaircir / assombrir au pinceau | G:lighten-darken | Android | V1 | M8 : outil UI/session/cœur, ±2 EV/plages tonales/alpha/undo testés ; profil radial hardness+pression ; perf de ces brosses non mesurée |
| RTC-04 | Netteté / adoucir au pinceau | G:sharpen-soften | Android | V1 | M8 : outil UI/session/cœur, flou gaussien local + clamp 3×3/alpha/undo testés ; profil hardness+pression ; perf non mesurée |
| RTC-05 | Estompe (smudge) | G:smudge | Android | V2 | M8 : outil UI/session/cœur, tampon porté prémultiplié + `finger` par mélange avant-plan testé ; 19,1 ms hôte trait 2 000 px ; frame/Android non mesurés |
| RTC-06 | Saturation / désaturation au pinceau | G:saturation-brush | Android | V1 | M8 : augmentation locale de saturation uniquement (pas de désaturation au catalogue), formule/chroma/gris/alpha/undo testés ; perf non mesurée |
| RTC-07 | Déformation locale (warp / reshape) | G:reshape, G:warp | Android | V2 | M8 : outil UI/session/cœur, 5 modes testés, champ accumulé appliqué en fin de geste, alpha prémultiplié ; 59,4 ms hôte trait 2 000 px ; Tourner/grands pinceaux/Android non mesurés |
| RTC-08 | Débruitage | G:denoise | Android | V1 | M8 : réglage M5 réécrit bilatéral linéaire (Rapide 3×3, Qualité/IA locale 5×5, YCbCr, detail, alpha) testé ; `IA locale == Qualité` ; `tile_halo`/`apply_buffer_at` définis mais **non branchés dans render.rs** (coutures tuiles possibles) ; benchmark mesure l'ancien `denoise_grid` |
| RTC-09 | Débanding | G:deband | Android | V2 | M8 : réglage M5 réécrit Sobel+3×3+TPDF splitmix64/canal sur coordonnées globales, `preserveDetail`, alpha/déterminisme testés ; halo 1 testé manuellement mais **non branché dans render.rs** ; benchmark mesure l'ancien `deband_grid` |
| RTC-10 | Décontamination des couleurs | G:decontaminate | Android | V2 | Hors lot M8 (V2) |

## 8. Peinture

| ID | Fonction | Source | Cible | Prio | Notes |
|---|---|---|---|---|---|
| PNT-01 | Moteur de pinceau (pression, inclinaison, stabilisation) | G:brushes | Android | MVP | stylet Android |
| PNT-02 | Gomme | G:brushes | Android | MVP | |
| PNT-03 | Pixel Paint (netteté par pixel) | G:pixel-paint | Android | V2 | |
| PNT-04 | Remplissage (tolérance, contigu) | G:fill-areas | Android | V1 | |
| PNT-05 | Dégradés (linéaire, radial, conique) | G:gradient-fill | Android | V1 | |
| PNT-06 | Gomme par couleur | G:color-erase | Android | V2 | |
| PNT-07 | Bibliothèque et réglages de pinceaux | G:manage-brushes, G:brush-settings | Android | V1 | pinceaux propres |
| PNT-08 | Remplir un calque ou une sélection | G:fill-color | Android | V1 | |

## 9. Vecteur et texte

| ID | Fonction | Source | Cible | Prio | Notes |
|---|---|---|---|---|---|
| VEC-01 | Formes prêtes à l'emploi | G:shapes-collections | Android | V1 | bibliothèque propre |
| VEC-02 | Plume (points angulaires et lisses) | G:pen | Android | V1 | |
| VEC-03 | Plume libre | G:freeform-pen | Android | V2 | |
| VEC-04 | Édition de tracés (nœuds, poignées) | G:edit-paths | Android | V1 | |
| VEC-05 | Opérations booléennes | G:combine-shapes | Android | V2 | |
| VEC-06 | Texte sur tracé / circulaire | G:text-on-path | Android | V2 | |
| TYP-01 | Texte basique et édition | G:text-basic | Android | V1 | |
| TYP-02 | Formatage (police, taille, crénage, interligne, ligatures, glyphes) | G:text-characters, G:fonts | Android | V1 | |
| TYP-03 | Alignement et espacement | G:text-align | Android | V1 | |
| TYP-04 | Couleur du texte | G:text-color | Android | V1 | |
| TYP-05 | Presets de style de texte | G:text-presets | Android | V2 | |
| TYP-06 | Texte → contour / forme / pixels | G:text-outline, G:text-to-shape | Android | V1 | |

## 10. Recadrage, taille, orientation

| ID | Fonction | Source | Cible | Prio | Notes |
|---|---|---|---|---|---|
| CRV-01 | Recadrage et redressement | G:crop-straighten | Android | MVP | |
| CRV-02 | Rotation et miroir de l'image | G:rotate-flip | Android | V1 | |
| CRV-03 | Rogner les bords | G:trim | Android | V1 | |
| CRV-04 | Étendre le canevas | G:canvas-size | Android | V1 | |
| CRV-05 | Révéler au-delà du canevas | G:reveal-beyond | Android | V2 | |
| CRV-06 | Redimensionner l'image (rééchantillonnage) | G:resize-image | Android | V1 | Lanczos, plus tard super-résolution |
| CRV-07 | Transformer un calque (libre, perspective) | G:transform | Android | V1 | |

## 11. Intelligence / automatisation

| ID | Fonction | Source | Cible | Prio | Notes |
|---|---|---|---|---|---|
| AIM-01 | Super résolution | G:super-resolution | Android | V2 | M8 intégré session/FFI/Dart/UI : Lanczos-3, facteurs ×1,5..×4, débruitage, `face` no-op, serveur refusé, garde 100 MP, undo/redo exact, document/calques raster/masques/sélection/vecteurs/textes/styles/crop ; grille dense (mémoire), pas de mesure Lanczos 12 MP/Android ; ONNX optionnel M11 |
| AIM-02 | Suppression de fond automatique | G:remove-background | Android | V1 | M8 intégré session/FFI/UI : masque de calque doux éditable/annulable, refus verrouillé/non raster, `sampleAll` composite, pixels sources intacts ; garde-fous conservateurs, pas de matting cheveux/ML (M11) ni golden/Android |
| AIM-03 | Amélioration automatique (couleur) | G:auto-enhance | Android | V1 | M8 intégré session/FFI/UI : analyse déterministe + calques de réglage M5 non destructifs (whiteBalance/exposure/levels/vibrance), une entrée, undo/redo ; pas de mesure du rendu cible ni golden/Android |
| AIM-04 | Correspondance de couleurs entre images | G:color-match | Android | V2 | transfert statistique ; hors lot M8 |
| AIM-05 | Recadrage et redressement automatiques | G:auto-crop | Android | V1 | M8 intégré session/FFI/UI : détection Sobel/Hough (±0,5° testé), rognage bords uniformes/rectangle inscrit/ratios, crop affine non destructif composé + undo ; pas de sémantique de scène, pas de mesure 12 MP/Android |
| AIM-06 | Génération d'image par description | G:generative-image | — | HORS | dépendance externe |
| AIM-07 | Modification générative | G:generative-modify | — | HORS | |
| AIM-08 | Formes génératives | G:generative-shapes | — | HORS | |

## 12. Interface et espace de travail

| ID | Fonction | Source | Cible | Prio | Notes |
|---|---|---|---|---|---|
| UI-01 | Canevas : zoom, pan, rotation de vue, mise à l'échelle écran | O | Android | MVP | 60 fps |
| UI-02 | Règles, grille, repères, magnétisme | G:rulers-guides | Android | V1 | |
| UI-03 | Barre d'outils contextuelle (options par outil) | G:tools, G:toolbar | Android | MVP | |
| UI-04 | Panneaux calques / réglages / couleur | O | Android | MVP | tiroirs + volets tablette |
| UI-05 | Pipette, nuancier, harmonies | G:color-controls | Android | V1 | |
| UI-06 | Annuler / rétablir (profondeur illimitée) | O | Android | MVP | borné par mémoire |
| UI-07 | Historique visuel | O | Android | V2 | |
| UI-08 | Espaces de travail prédéfinis et personnalisés | G:settings | Android | V2 | |
| UI-09 | Personnalisation de la barre d'outils | O | Android | V2 | |
| UI-10 | Raccourcis clavier (macOS, tablette + clavier) | G:shortcuts | Android | V2 | |
| UI-11 | Préférences | G:settings | Android | V1 | |
| UI-12 | Thème sombre / clair, contraste | O | Android | V1 | |
| UI-13 | Accessibilité (TalkBack, cibles, alternatives) | O | Android | V1 | |
| UI-14 | Localisation FR / EN | O | Android | V1 | |

## 13. Plateforme

| ID | Fonction | Source | Cible | Prio | Notes |
|---|---|---|---|---|---|
| PLT-01 | Stockage Android (SAF) et partage | O | Android | MVP | |
| PLT-02 | Import caméra | O | Android | V2 | |
| PLT-03 | Stylet (pression, inclinaison, latence) | O | Android | V1 | S-Pen, USI |
| PLT-04 | Tablette 2 volets, paysage | O | Android | V1 | |
| PLT-05 | Presse-papiers | O | Android | V1 | |
| PLT-06 | macOS : menus, fenêtres, drag & drop, raccourcis | O | macOS | V2 | jalon M9 |
| PLT-07 | Périphériques et écrans externes | O | Android | V2 | |

---

## 14. Synthèse par priorité

| Priorité | Nombre | Rôle |
|---|---|---|
| MVP | 25 | première tranche fonctionnelle branchée sur le cœur |
| V1 | 70 | parité crédible pour la première version publiable |
| V2 | 46 | effets avancés, ML, vecteur poussé |
| HORS | 5 | plateforme Apple, format propriétaire, dépendance générative |
| **Total** | **146** | **141 fonctions hors HORS** |

> Comptage vérifié au jalon M6 (2026-12-14) : 146 lignes d'inventaire dont
> 141 hors HORS ; la synthèse antérieure (118 lignes) était obsolète et a été
> corrigée dans `docs/PARITY.md`.

> **M7 (2026-12-15)** : livraison de `VEC-01` à `VEC-06` (formes, plume,
> plume libre, édition de nœuds, opérations booléennes, texte sur tracé),
> `TYP-01` à `TYP-04`, `TYP-06` (texte, formatage, alignement, couleur,
> conversion en contour) et `LYR-08` (styles de calque : contour, ombres
> portées, remplissage). La priorité `V2` de `VEC-03`/`VEC-05` reste une
> priorité de matrice : ces fonctions sont livrées en M7. `TYP-05` (presets de
> texte) et `LYR-09` (presets de style) restent V2 non livrés ; les styles de
> groupe ne sont pas appliqués. Voir `docs/PARITY.md` (48 / 141 validées au
> jalon M7) et `docs/M7.md`.

> **M8 (audit après fusion `bc51d9a`, 2026-12-16)** : pile d'effets non destructive
> intégrée Rust+FFI+Dart+UI (31 effets linéaires alignés + API tuilée testée ≤ 1 niveau,
> prépass avant opacité/masque/fusion, commandes/historique/undo/coalescence, `.imgn`/WAL,
> cache assets renderer, panneau pile + presets EFF-10 mono-effet) ; actions automatiques
> AIM-01/02/03/05 intégrées session/FFI/Dart/UI (amélioration par réglages M5, détourage par
> masque, recadrage affine non destructif, super-résolution Lanczos-3 garde 100 MP/serveur
> refusé) ; debruiter/débander/super-résolution M5 réécrits conformes ; retouche cœur
> PatchMatch/modes et clone source/aligned/sampleAll. Limites restantes : halo
> `tile_halo`/`apply_buffer_at` **non branché dans `render.rs`**, retouche source/aligned/
> sampleAll **non transmise par `session.rs`**, `repair` 3 591 ms > 2 s dans la campagne,
> prépass effets plein buffer (`apply_effect_tiled` non branché renderer), rastérisation
> raster seulement, presets mono-effet, `displace` sans carte, bokeh 959 ms/oil 324 ms OK
> hôte mais défauts seuls, brosses dodge/burn/sharpen/soften/saturate non mesurées, pas de
> golden PNG/Android. Aucune nouvelle fonction M8 comptée validée à parité complète :
> total maintenu à 48 / 141. Tests : 124 Rust ciblés M8 (697 workspace) et 39 Flutter M8
> (247 + 6 ignorés), `flutter analyze` vert. Voir [`docs/M8.md`](M8.md) et
> [`docs/clean-room/JOURNAL-M8.md`](clean-room/JOURNAL-M8.md) §8.

> **D1** : la cible est la **couverture totale** hors `HORS`. Les priorités expriment un **ordre
> d'implémentation**, pas un abandon : toute ligne `V1`/`V2` est intégrée à un jalon de `docs/PLAN.md`.
> La matrice est gelée à la porte G0 ; toute évolution passe par un ADR.

---

## Annexe — URLs du guide (base `https://support.apple.com/guide/pixelmator-pro/`)

Le guide est consulté en version 5.0. Format : `<slug>  <identifiant>` — URL = base + identifiant + `/mac`.

```
create-new-document         pixcb67cf14d
open-document               pix3732b64d7
templates                   pix2f1795569
save-close                  pix417a32ad5
photos-edit                 pixf6ab30a2f
layers-intro                pixea4964220
organize-layers             pix8f2d79cea
blend-mode                  pix4a1f5998b
bitmap-mask                 pix9feaf6a04
vector-mask                 pix0dfc363fb
clipping-mask                pix8c3811aa7
selection-to-mask           d75p183x6p5k
styles                      pix1a597f9fb
apply-adjustment            hd2gpemy5qre
replace-image-layer         pixbc0a53897
rasterize                   pix42f3d7431
navigate-layers-canvas      pix44ddc8da2
arrange-tool                pix3002bb435
resize-rotate-flip          pix9810872af
geometric-selections        pix92eae1855
select-by-drawing           pix5b65e22a7
selections-intro            pix320ebf970
intelligent-selections      pixefcaa405e
modify-selections           pix6e781ba66
white-balance               pixc1256c396
exposure                    pix1033797c9
hue-saturation              pix44f000742
levels                      pixd88337f00
curves                      pix0accab39b
clarity-texture             pixba90f8dc5
color-grade                 pix341b49983
channel-mixer               pix5315004bc
monochrome                  pix96b22cf98
remove-replace-color        pixc649f3ead
invert                      pixb98a65d80
lut                         pixb0deeff19
adjustment-presets          pix20726fa4e
finishing-effects           pixb8f3ebca8
sharpen                     pix5b2ce3c61
histograms                  pix5e1f7d9e1
color-management            pix91010c515
change-profile              pixb20fc44a5
color-depth                 pixa0ae0513d
blur                        pix29c8be33c
distortion                  pixrw43z36ln
sharpen-effect              pix6g0vn51xp
effect-categories           pix502jmg4lg
effects                     pix6zmny4xl5
fill                        pix38ba7f0c9
repair                      pixc5f9d789e
lighten-darken              pix0cc72b2fc
sharpen-soften              pix55d4027d6
smudge                      pix42f1fe0a7
saturation-brush            pix818ea49a1
reshape                     pixab55580d5
warp                        md49514rvgv2
denoise                     pixb11dfe403
deband                      pix8742a8b3c
decontaminate               pixb5695f282
brushes                     pixdcaa7cd75
pixel-paint                 pix112147674
fill-areas                  pix627a4729e
gradient-fill               pixd232f3f3e
color-erase                 pixa11aaf853
manage-brushes              pixe0e401b62
brush-settings              pixde4369e5e
fill-color                  pix8624c03d8
shapes-collections          pix64860ef0d
pen                         pix772c60322
freeform-pen                pix6d86d460f
edit-paths                  pix96f612bcc
combine-shapes              pixfd33bcf51
text-on-path                pixbf412d0c7
text-basic                  pix41ee61ea3
text-characters             pix2919203b3
fonts                       pix53569f10f
text-align                  pixdb383380b
text-color                  pix48c86f324
text-presets                pix4d3ffb28c
text-outline                pix7bca3be5e
text-to-shape               pix813373f6a
crop-straighten             pixb0ea7e75d
rotate-flip                 pixa53ecd801
trim                        pix41bb7f9ee
canvas-size                 pix7d29e5104
reveal-beyond               pix7a5d1ce4c
resize-image                pix1db05dd71
transform                   pix57476609d
super-resolution            pix1d6f0eac3
remove-background           pix9c48d501c
auto-enhance                pix72e5d7b09
color-match                 pixe0f950ccd
auto-crop                   pixc21dd3a40
generative-image            m70xgqkg89n5
generative-modify           zvg3g88runqn
generative-shapes           z75p04z3wg0m
rulers-guides               s783je260z13
tools                       pixe9d86732d
toolbar                     pixbb01478cd
color-controls              pix6960fa2d3
shortcuts                   pix71a3304c4
settings                    pix9147b23db
export-web                  pixdae75632d
slices                      pix11e423acc
quick-export                pix05996a779
print                       pix390173049
media-formats               a7veyq8q24zq
raw                         pix260d78823
sidecar                     pix1a7b07504
video-layers                pix7fee5c66d
```
