# `imagin-render-gpu` — rendu headless wgpu (M9)

Adaptateur GPU headless qui implémente `imagin_app::ports::Renderer` au-dessus
de `wgpu` (Metal/Vulkan/DX12/GLES) et renvoie une `Frame` RGBA8 sRGB identique
au rendu CPU, avec repli typé (`NoAdapter`/`DeviceRequest`) quand aucun GPU
n'est disponible.

## Pipeline et performances

- **Prépass statique par calque** : les calques texte, vectoriels, stylés et à
  effets non destructifs sont rastérisés/prépassés par
  `imagin_render_cpu::CpuAssetCache` puis uploadés comme textures GPU. La clé
  de cache porte sur la source du calque (données, style, pile d'effets,
  contrôles d'effets) ; une translation, rotation, opacité, masque, fusion ou
  un changement d'ordre ne change que les uniformes de la frame.
- **Textures par `Arc<TileGrid>`** : un contenu ou masque inchangé n'est pas
  ré-uploadé.
- **Réglages ponctuels via LUT 3D** : `AdjustmentOp::apply_pixel` est évalué
  une fois par opérateur sur une grille sRGB-codée 33³ (`Rgba32Float`)
  mise en cache ; le shader échantillonne la LUT en trilinéaire. `colorBalance`
  (Étalonnage) et tous les autres réglages ponctuels sont ainsi couverts sans
  recomposition CPU pendant les déplacements.
- **Composition ping-pong GPU** : chaque calque/groupe/réglage est une passe
  plein écran lit-fond → écrit-cible en linéaire prémultiplié
  (`Rgba16Float`, repli `Rgba8Unorm`), puis résolution sRGB et readback.

## Couvert

- Calques raster, texte, vectoriels, stylés (contour/ombre/remplissage) et à
  effets non destructifs (prépass via `apply_effect_stack`).
- Groupes isolés (opacité < 1, masque, mode de fusion autre que
  Normal/Traversant) et groupes aplatis, avec masque de groupe transformé.
- Les **27 modes de fusion** (`BlendMode::ALL`), y compris HSL (Teinte,
  Saturation, Couleur, Luminosité) et les modes densité/soustraction/division,
  évalués en WGSL selon les mêmes formules que `imagin_core::blend`.
- Calques de réglage ponctuels : `exposure`, `whiteBalance`, `levels`,
  `curves`, `hsl`, `vibrance`, `colorBalance` / Étalonnage, `channelMixer`,
  `monochrome`, `colorReplace`, `invert` RVB, `lut`/`colorMatch` neutres.
  Opacité, masque transformé, vue du document et mode de fusion du calque de
  réglage sont respectés ; les pixels transparents restent transparents.
- Transformations affines (translation entière exacte, bilinéaire sinon),
  masques alpha, vue de document (crop/redressement), viewport pan/zoom.
- Profil sRGB.

## Limites restantes (erreur typée `gpu_unsupported`)

- **Profils non sRGB** (`Display P3`, `Adobe RGB`, `ProPhoto RGB`, `Gray`) :
  les shaders composent en linéaire sRGB.
- **Masque racine** (`UnsupportedFeature { feature: "root-mask" }`).
- **Réglages spatiaux** (`feature: "adjustment-spatial"`) : clarté/texture,
  netteté, débruitage, débanding, super-résolution locale — nécessitent un
  voisinage de pixels (halo) non encore exprimé en shaders.
- **Inversion du canal alpha** (`feature: "adjustment-alpha"`) : la LUT 3D ne
  transporte que la couleur droite, l'alpha est préservé.
- **Pas de dirty-rect GPU / composition incrémentale** : `dirty` est renvoyé
  plein cadre et le readback est complet à chaque frame ; la fluidité repose
  sur le fait que la frame ne rejoue que des passes GPU (aucune rasterisation
  ni prépass CPU plein cadre pendant le mouvement).
- Sur un adaptateur sans rendu `Rgba16Float`, la cible intermédiaire retombe en
  `Rgba8Unorm` (parité perceptuelle, pas bit-exacte).

## Tests

`tests/headless_gpu.rs` compare le rendu GPU au rendu CPU (métriques ΔE00/SSIM
et écart canal max) sur : source-over/opacité, masques, transformations,
viewport/crop, groupes isolés, tous les modes de fusion, texte/vecteur/styles/
effets, réglages `colorBalance` avec masque/opacité, démo Painted Hills, et un
test de déplacement de calque sur deux frames vérifiant pixels, positions et
absence de reconstruction des assets CPU pendant la translation.
Les tests affichent un saut réussi si aucun adaptateur GPU headless n'existe.
