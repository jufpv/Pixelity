# `tools/compare/` — parité d'images et recettes de non-régression

Outils hôte Node.js stdlib uniquement (aucun paquet npm, PNG décodé/encodé via `node:zlib`).

## 1. Comparaison d'images (`image_diff.mjs`)

```bash
node tools/compare/image_diff.mjs a.png b.png
node tools/compare/image_diff.mjs a.png b.png --json
node tools/compare/image_diff.mjs a.png b.png --diff diff.png --gain 4
node tools/compare/image_diff.mjs a.png b.png --max-rmse 0.01 --min-ssim 0.995 --max-delta-e 3.0
```

Code retour : `0` succès (seuils respectés si fournis), `1` seuil dépassé, `2` erreur d'entrée/format/dimensions.

Métriques calculées sur les canaux **RGB 8 bits** ; l'alpha est mesuré séparément (`alpha_max_diff`) :

| Métrique | Définition |
|---|---|
| `rmse` | racine de l'erreur quadratique moyenne normalisée sur `[0,1]` (3 canaux RGB) |
| `mae` | erreur absolue moyenne normalisée sur `[0,1]` |
| `max_diff` | écart absolu maximal par canal (`0..255`) |
| `different_pixels` | nombre de pixels dont au moins un canal RGB diffère |
| `ssim` | **SSIM global simple** sur la luminance Rec. 709 linéaire sRGB : moyennes/variances/covariance globales, `C1 = 0,01²`, `C2 = 0,03²`, sans fenêtrage local ni carte SSIM perceptuelle |
| `delta_e76_mean`, `delta_e76_max` | **ΔE CIE76** par pixel (sRGB → linéaire → XYZ D65 → Lab), moyenne et maximum |
| `diff.png` | option `--diff` : image RGBA8 où chaque canal RGB vaut `min(255, |a-b| × gain)` (alpha 255), gain par défaut `4` |

Limites assumées :

- PNG **8 bits non entrelacés** uniquement, types couleur 0/2/3/4/6 (gris, RGB, palette + PLTE/tRNS, gris+alpha, RGBA). Les PNG 16 bits et Adam7 sont rejetés avec un message explicite ; les dimensions différentes sont refusées.
- ΔE76 est plus simple que ΔE00 (pas de non-uniformité CIEDE2000) ; SSIM est global (une petite zone modifiée peut fortement déplacer le score, comportement suffisant pour un tri de régression mais pas pour une validation perceptuelle par blocs).
- Le diff n'est pas un aperçu colorimétrique : c'est une amplification par canal.

## 2. Runner de recettes JSON (`recipe_runner.mjs`)

Rejoue des étapes `command` (shell), `session` (session mock déterministe ou vraie session Rust `pixelity_app::SessionState`) et `imageDiff`.

```bash
# Recette d'exemple : 30 ajouts, 30 undo, 30 redo (compteurs historique/calques)
node tools/compare/recipe_runner.mjs tools/compare/recipes/30_undo_redo.json
node tools/compare/recipe_runner.mjs tools/compare/recipes/30_undo_redo.json --session rust

# Smoke : commande shell + variable, gen_parity --check, geste annulé
node tools/compare/recipe_runner.mjs tools/compare/recipes/smoke_commands.json

# Simulation sans rien exécuter, variables surchargées
node tools/compare/recipe_runner.mjs ma-recette.json --dry-run --var lamp=1

# Binaire Rust déjà compilé / pas de build automatique
node tools/compare/recipe_runner.mjs ma-recette.json --session rust \
  --rust-bin tools/compare/rust_session/target/debug/pixelity-parity-rust-session --no-build
```

Le backend Rust est un petit CLI autonome (`tools/compare/rust_session/`, dépendances locales `pixelity-app`/`pixelity-core`, `unsafe_code = "forbid"`, aucune dépendance externe). Il est compilé à la demande dans `tools/compare/rust_session/target/` (ignoré par git) au premier appel `--session rust`, ou fourni via `--rust-bin` / `PIXELITY_RUST_SESSION_BIN`.

### Schéma de recette (schema 1)

```json
{
  "schema": 1,
  "name": "exemple",
  "session": "mock",
  "variables": { "nom": "Calque" },
  "steps": [
    {
      "type": "session",
      "op": "add_layer",
      "kind": "Raster",
      "name": "${nom}",
      "repeat": 30,
      "expect": { "ok": true, "layers": 35, "history": 35, "history_index": 34 }
    },
    {
      "type": "command",
      "command": "printf 'ok-${nom}\\n'",
      "expectExit": 0,
      "expectStdoutContains": "ok-",
      "timeoutMs": 5000
    },
    {
      "type": "imageDiff",
      "a": "ref.png",
      "b": "out.png",
      "maxRmse": 0.01,
      "minSsim": 0.995,
      "maxDeltaE": 3.0,
      "expectMaxDiff": 8,
      "diff": "diff.png"
    }
  ]
}
```

- Substitution `${variable}` dans toutes les chaînes (`variables` de la recette + `--var clé=valeur`).
- Étape `command` : `command` (chaîne shell via `/bin/sh -c`), `cwd` (défaut racine dépôt), `env`, `expectExit` (défaut 0), `expectStdoutContains` / `expectStderrContains` (chaîne ou liste), `timeoutMs` (défaut 120000), `recordStdout`.
- Étape `session` : `op`, `repeat` (défaut 1), `expect` (sous-ensemble attendu de la réponse), `expectEach` (vérifié à chaque itération). Les réponses contiennent : `ok`, `error`, `has_document`, `layers`, `history`, `history_index`, `can_undo`, `can_redo`, `active_tool`, `controls`.
- Ops session (mock et Rust) : `reset`, `snapshot`, `add_layer` (`kind`, `name`), `select_tool` (`tool`), `set_number`/`set_choice` (`owner`/`control`/`value`), `begin_stroke`/`update_stroke` (`x`, `y`, `pressure`, `tilt_x`, `tilt_y`), `end_stroke`, `cancel_stroke`, `undo`, `redo`.
- Étape `imageDiff` : mêmes métriques/seuils que la CLI (`maxRmse`, `minSsim`, `maxDeltaE`, `expectMaxDiff`, `diff`, `gain`).

Limites : `session: "mock"` est une simulation déterministe des compteurs d'historique/calques/contrôles et des règles undo/redo (pas de pixels ni de rendu) ; `session: "rust"` exécute la vraie `SessionState` Rust (calques, historique, contrôles, gestes, annulation) via un protocole minimal sans rendu pixel. La recette 30 undo/redo vérifie donc des compteurs et la cohérence de pile, pas une égalité pixel à pixel ni l'interface Android.

### Recettes fournies

- `recipes/30_undo_redo.json` : 30 ajouts de calque → 30 `undo` → 30 `redo`, vérifie `layers`/`history`/`history_index`/`can_undo`/`can_redo` sur mock et Rust.
- `recipes/smoke_commands.json` : commande shell avec variable, `node tools/gen_parity.mjs --check`, sélection d'outil et geste annulé.

## 3. Tests

```bash
node --test tools/gen_parity.test.mjs tools/compare/image_diff.test.mjs tools/compare/recipe_runner.test.mjs
```

- `image_diff.test.mjs` : PNG aller-retour, images identiques, pixel modifié + diff PNG, alpha/dimensions, CLI `--json`/`--diff`/seuils/codes retour.
- `recipe_runner.test.mjs` : MockSession 30 undo/redo, recette réelle sur mock et sur session Rust compilée, commande + variable + imageDiff, échec d'attente, CLI `--dry-run`/smoke.
- `../gen_parity.test.mjs` : compteurs, budgets de performance, parcours, mode `--check` et dérive.
