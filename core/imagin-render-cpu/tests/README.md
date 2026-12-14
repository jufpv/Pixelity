# Tests de composition — `imagin-render-cpu`

Corpus de goldens et tests de comportement du jalon M3 (lot C). Tout est
**synthétique** : aucun asset externe, chaque image est générée par le code de
test via `DocModel` / `ContentMap` / `Layer`.

## Fichiers

| Fichier | Rôle |
|---|---|
| `support/mod.rs` | construction de documents, PNG RGBA8 (`png`), comparaison aux goldens, messages d'échec |
| `golden.rs` | 16 scénarios de référence → `tests/golden/*.png` |
| `composition.rs` | propriétés de la composition (formules, coutures, déterminisme, `compose_tile`, révision) |
| `golden/` | références PNG versionnées (produites par nous) |

## Scénarios de référence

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

## Seuils (`docs/PLAN.md` §7.1)

- géométrie, aplats, alpha, masques et groupes : **pixel-exact** ;
- modes de fusion et effets : **SSIM ≥ 0,995**, **ΔE00 moyen ≤ 1,0**,
  **ΔE00 max ≤ 3,0**.

## Régénération des goldens

```sh
# Réécrit tests/golden/*.png à partir du compositeur courant
IMAGIN_UPDATE_GOLDENS=1 cargo test -p imagin-render-cpu --test golden

# Vérification stricte (CI) : aucun écart hors seuil toléré
cargo test -p imagin-render-cpu --test golden
```

Sans `IMAGIN_UPDATE_GOLDENS`, un golden manquant, un changement de dimensions
ou un écart hors seuil fait échouer le test avec le premier pixel divergent et
la commande de régénération. Ne régénérez qu'après avoir vérifié que le
changement de rendu est voulu ; le diff des PNG doit être relu avant commit.

## Portes

```sh
cargo fmt -p imagin-render-cpu
cargo clippy -p imagin-render-cpu --all-targets -- -D warnings
cargo test -p imagin-render-cpu
```
