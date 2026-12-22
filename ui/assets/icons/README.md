# Icônes tierces

- `pen-tool.svg` : icône « Pen tool » récupérée du dépôt git PhotoCraft
  (`storytold/photocraft`, `assets/icons/pen-tool.svg`, commit
  `16941f7198da`), utilisée pour l'outil **Plume**.
- `eraser.svg` : icône « Gomme » récupérée du même dépôt
  (`assets/icons/eraser.svg`, commit `16941f7198da`), utilisée pour l'outil
  **Gomme**.
- Licence : Lucide Icons (ISC), voir `LICENSE-lucide.txt`.
- `smudge.svg` : icône « Smudge Tool » de PhotoCraft (ArtCraft), mappée sur
  l'icône `pointer` du catalogue framework
  (`storytold/photocraft`, `crates/ui-egui/src/panels/tool_commands.rs`,
  `ToolCommand::Smudge`, commit `881168808590583eebcdcfaef71812c4c0f5ca77` ;
  dessin repris de `storytold/craft-libs`,
  `crates/ui-contract/icons/lucide/pointer.svg`, commit
  `af81ae11a00df835a43ee38d31f0fbe0f3c1f2cb`), utilisée pour l'outil
  **Estompe**.

## Icônes Blender (`blender/`)

- `blender/select_set.svg`, `blender/select_extend.svg`,
  `blender/select_subtract.svg`, `blender/select_intersect.svg` et
  `blender/select_difference.svg` : icônes de sélection récupérées du dépôt
  Blender (`blender/blender`, branche `main`,
  `release/datafiles/icons_svg/`, commit
  `4a01b11e06460c9c1c2e1e0e1f92e2f2fe4a6cba`) :
  https://projects.blender.org/blender/blender/src/branch/main/release/datafiles/icons_svg
- Licence : GNU GPL (Blender, voir `COPYING` du dépôt source).
- Utilisées dans l'outil **Sélection de calque** et dans les modes de
  **Sélection de pixels** : Nouveau (`select_set`), Ajouter (`select_extend`) et
  Soustraire (`select_subtract`). `select_set` sert aussi d'icône à l'outil
  **Sélection**.
