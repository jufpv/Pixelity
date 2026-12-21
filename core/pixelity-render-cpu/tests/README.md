# Tests de composition — `pixelity-render-cpu`

Corpus de goldens et tests de comportement des jalons M3 (lot C), M4 et M5.
Tout est **synthétique** : aucun asset externe, chaque image est générée par le
code de test via `DocModel` / `ContentMap` / `Layer` (et
`DocModel::from_layers_with_render` pour les réglages et profils M5).

## Fichiers

| Fichier | Rôle |
|---|---|
| `support/mod.rs` | construction de documents (dont calques de réglage), PNG RGBA8 (`png`), comparaison aux goldens, référence colorimétrique analytique f64 indépendante |
| `golden.rs` | 24 scénarios de référence (16 M3/M4 + 8 M5) → `tests/golden/*.png` |
| `composition.rs` | propriétés de la composition M3 (formules, coutures, déterminisme, `compose_tile`, révision) |
| `m5_adjustments.rs` | intégration M5 dans `compose_document`, `compose_tile` et `CpuRenderer` (réglages, masques, profil) |
| `m5_color_corpus.rs` | corpus couleur M5 128 × 128 : 18 réglages, références analytiques, effets directionnels, cohérence multi-tuiles, profils P3/Adobe, scénario canonique masqué |
| `golden/` | références PNG versionnées (produites par nous) |

## Scénarios de référence M3/M4

| Golden | Taille | Ce qui est éprouvé |
|---|---|---|
| `flat_solid` | 128² | aplats opaques, ordre de peinture |
| `alpha_partial` | 128² | alpha partiel et empilement de translucides |
| `blend_board` | 504 × 168 | planche des **27 modes de fusion** (9 × 3 cases de 56 px) |
| `mask_binary` | 128² | masque binaire (bande + cercle) |
| `mask_soft` | 128² | masque doux (dégradé radial) |
| `group_isolated` | 256² | groupe isolé (opacité 0,5, enfant à 0,6) |
| `group_passthrough` | 256² | groupe traversant (enfants Produit/Superposition) |
| `opacity_visibility` | 256² | opacité de calque et visibilité |
| `gradient` | 512² | dégradé continu à travers x = 256 |
| `checker_fine` | 512² | damier 2 px, lignes de 1 px sur x/y = 256 |
| `translate_integer` | 320 × 256 | translation entière de calque (77, 41) |
| `empty_document` | 128² | document vide, frame entièrement transparente |
| `m4_selection_mask` | 192 × 128 | masque produit par le module de sélection (ellipse + rectangle, contraction) |
| `m4_brush_stroke` | 256² | trait de pinceau (pression, flux, opacité, clipping de sélection) |
| `m4_crop_translate` | 160 × 144 | recadrage non destructif par vue affine |
| `m4_transform_bilinear` | 256² | rotation + échelle bilinéaire d'un calque |

La planche `blend_board` se lit de gauche à droite puis ligne par ligne, dans
l'ordre de `BlendMode::ALL` (Normal … Traversant). Un index binaire de 5 blocs
en haut à gauche de chaque case rappelle son numéro. Un calque « Traversant »
se comporte comme « Normal ».

## Scénarios de référence M5 (calques de réglage et profils)

Tous passent par `AdjustmentOp::resolve` + `ControlStore` et
`DocModel::from_layers_with_render`, et sont comparés en tolérance
`Tolerance::PERCEPTUAL` (seuils §7.1 ci-dessous). Chaque scénario vérifie des
garde-fous avant de comparer/écrire le PNG : nombre minimal de couleurs
distinctes et nombre minimal de pixels modifiés par rapport au document sans
réglage.

| Golden | Taille | Ce qui est éprouvé |
|---|---|---|
| `m5_exposure_wb` | 256² | exposition + contraste + point noir + récupération (calque) et balance des blancs chaud/teinte sur mire de teintes, dégradés et rampe de gris |
| `m5_levels_curves` | 256² | niveaux (entrée/sortie, gamma) puis courbe en S (`strength`) sur calque de réglage, mire tonale et chromatique |
| `m5_hsl_vibrance` | 256² | roue chromatique, deux bandes HSL (Vert, Rouge) et vibrance + saturation avec protection des peaux |
| `m5_color_balance_mixer` | 256² | étalonnage lift/gain (ombres bleutées, hautes lumières chaudes) + mélangeur de canaux Rouge/Bleu |
| `m5_adjustment_mask_opacity` | 256² | calque de réglage masqué (bande binaire + rampe douce), opacité 0,7, calque raster au-dessus non affecté (vérifié pixel à pixel hors masque) |
| `m5_profile_p3` | 256² | mire interprétée en **Display P3** avec sortie sRGB ; comparaison à une référence analytique f64 indépendante (SSIM, ΔE00) ; diffère de l'interprétation sRGB |
| `m5_detail_clarity_sharpen` | 320² | texte synthétique 3× + damier haute fréquence, clarté + texture + netteté ; traverse x/y = 256 |
| `m5_color_replace_invert` | 256² | remplacement de couleur ciblé (tolérance/adoucissement) puis inversions partielles des canaux Rouge et Bleu |

**Halo des opérations spatiales** : `m5_detail_clarity_sharpen` (320 × 320)
traverse les frontières x = 256 et y = 256. Les opérateurs spatiaux (clarté,
netteté, débruitage, débanding, super-résolution locale) sont évalués sur un
tampon étendu de leur halo (`tile_halo`) à l'origine document : le golden et
les rendus multi-tuiles sont sans couture et identiques au plein buffer. Les
opérations ponctuelles et spatiales sont vérifiées bit à bit dans
`m5_color_corpus.rs` sur une image 300 × 300, et
`m8_adjustment_halo.rs` couvre l'enchaînement de réglages spatiaux ainsi que
masque et opacité.

## Corpus couleur M5 (`m5_color_corpus.rs`)

Corpus synthétique déterministe 128 × 128 (dégradés RGB/CMJ, rampe de gris,
teintes saturées, tons de peau, aplats sombres/clairs, transparence
partielle) avec neuf tests :

1. **Couverture des 18 réglages** de `DESCRIPTORS` : résultat déterministe
   (deux compositions et deux `apply_buffer` identiques), borné dans `[0, a]`,
   alpha préservé par calque et par opérateur, transparence inchangée ; les
   réglages identité documentés (`lut`, `colorMatch`, `superResolution`) sont
   exactement identiques au document sans réglage, les autres modifient au
   moins un pixel. L'inversion du canal `Alpha` est testée séparément via
   `apply_buffer` (exception explicite à la préservation d'alpha).
2. **Références analytiques f64 indépendantes** pour `exposure`, `levels`,
   `curves`, `monochrome`, `channelMixer`, `invert`, auxquels s'ajoutent
   `hsl`, `vibrance`, `colorBalance`, `colorReplace` : comparaison par
   `compare_images`, seuils colorimétriques §7.1 (SSIM ≥ 0,995, ΔE00 moyen
   ≤ 1,0, max ≤ 3,0). Les formules sont réimplémentées en f64 dans le test,
   sans appel au moteur ; pour les quatre opérateurs couleur, il s'agit d'une
   seconde implémentation de formules internes maison (pas d'une référence
   tierce externe). Les PNG `m5_*.png` restent, eux, des seuils de
   non-régression produits par notre moteur.
3. **Effets directionnels** : désaturation de la bande Verte HSL sans toucher
   au bleu, vibrance positive et protection des peaux, ombres bleutées en
   priorité sur les tons clairs, remplacement de la cible sans toucher une
   couleur hors tolérance, inversion partielle du seul canal Rouge.
4. **Cohérence multi-tuiles** (image 300 × 300 traversant x/y = 256) :
   `compose_document`, recomposition `compose_tile` et `CpuRenderer`
   (viewport 1:1) sont identiques pour exposition et courbes, sans couture au
   voisinage des frontières ; pour la clarté spatiale, égalité à l'intérieur de
   la tuile et mesure de la limite de bords de tuile.
5. **Profils Display P3 / Adobe RGB** : `doc.profile` est pris en compte par
   `compose_document`, les pixels colorés diffèrent de l'interprétation sRGB,
   les gris restent neutres, et la sortie correspond à la référence analytique
   f64 (SSIM/ΔE00 §7.1).
6. **Scénario canonique** : courbe en S (`curves` + `strength`) sur calque de
   réglage masqué → pixel-exact identique hors masque, tous les pixels couverts
   changent.
7. **Neutralité exacte** : `AdjustmentOp::resolve` avec les valeurs par défaut
   des réglages neutres ne modifie aucun pixel (composition et `apply_buffer`) ;
   neutralisations explicites aussi vérifiées pour `invert`, `sharpen`,
   `denoise`, `deband`.

## Seuils (`docs/PLAN.md` §7.1)

- géométrie, aplats, alpha, masques et groupes : **pixel-exact** ;
- réglages colorimétriques, profils et effets ponctuels : **SSIM ≥ 0,995**,
  **ΔE00 moyen ≤ 1,0**, **ΔE00 max ≤ 3,0** (`Tolerance::PERCEPTUAL`) ;
- dans `golden.rs`, même les scénarios M5 (`clarity`/`sharpen` compris)
  utilisent `Tolerance::PERCEPTUAL`, plus strict que la classe « effets » du
  PLAN (0,990 / 1,5 / 4,0).

## Régénération des goldens

```sh
# Réécrit tous les tests/golden/*.png à partir du compositeur courant
PIXELITY_UPDATE_GOLDENS=1 cargo test -p pixelity-render-cpu --test golden

# Ou seulement les nouveaux goldens M5 (sans toucher aux 16 PNG M3/M4)
PIXELITY_UPDATE_GOLDENS=1 cargo test -p pixelity-render-cpu --test golden m5_

# Vérification stricte (CI) : aucun écart hors seuil toléré
cargo test -p pixelity-render-cpu --test golden
```

Sans `PIXELITY_UPDATE_GOLDENS`, un golden manquant, un changement de dimensions
ou un écart hors seuil fait échouer le test avec le premier pixel divergent et
la commande de régénération. Ne régénérez qu'après avoir vérifié que le
changement de rendu est voulu ; le diff des PNG doit être relu avant commit.
Les 16 goldens M3/M4 ne doivent pas être régénérés sans raison : leur contenu
doit rester identique bit à bit.

## Portes

```sh
cargo fmt --all
cargo clippy -p pixelity-render-cpu --all-targets -- -D warnings
cargo test -p pixelity-render-cpu
```
