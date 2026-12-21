# Outillage de parité M9

Outils hôte sans dépendance lourde (Node.js ≥ 20 / Python stdlib), à lancer depuis la racine du dépôt.

## `gen_parity.mjs` — génération de `docs/PARITY.md`

Le générateur lit les sources du dépôt et réécrit `docs/PARITY.md` :

- `docs/FEATURES.md` : inventaire, priorités, lignes HORS (compteurs recalculés : 146 lignes, 141 hors HORS) ;
- `tools/parity_status.json` : annotations de validation M4–M7 (compteur validé calculé : 48 / 141), commentaires par domaine, 12 parcours canoniques, faits M9, limites et historique M6/M7/M8 préservé ;
- `docs/PERFORMANCE.md` : les 10 budgets de performance, rendus intégralement ;
- `core/pixelity-bench/m9/baseline.json` : campagne hôte M9, synthèse et détail complet des 68 métriques ;
- `docs/M9.md` : statut courant M9 ;
- sources/tests locaux : présence de `wgpu`, feature Cargo `gpu` active par défaut (`default = ["gpu"]`), halo `tile_halo`/`apply_buffer_at` branché, `effect_halo` dans le renderer, transmission source/aligned/sampleAll dans `session.rs`, `repair` sous 2 s, tests M9 accessibilité/FR-EN/layout, annotations `#[test]` / `test(...)`, goldens PNG.

Le rapport est encadré par `<!-- BEGIN GENERATED PARITY -->` / `<!-- END GENERATED PARITY -->`. Toute la section est générée de façon déterministe ; `--check` compare octet à octet et échoue avec la première ligne divergente si `docs/PARITY.md` n'est pas à jour.

```bash
node tools/gen_parity.mjs             # régénère docs/PARITY.md
node tools/gen_parity.mjs --check     # code 0 si synchronisé, 1 sinon
node tools/gen_parity.mjs --root /chemin/vers/depot --out /tmp/PARITY.md
```

Limites : le générateur ne remplace pas une validation fonctionnelle ; les statuts de validation/parcours et les faits/limites restent des annotations explicites dans `tools/parity_status.json`, recoupées avec les preuves locales et `baseline.json`. La date et le commit de base sont lus dans les sources (date annotée, HEAD git).

Tests : `node --test tools/gen_parity.test.mjs` (comptage, 10 budgets, 12 parcours, baseline complète, mode `--check` et détection de dérive, dépôt fixture avec compteurs calculés).

## `tools/compare/` — comparaison d'images et recettes JSON

Voir [`tools/compare/README.md`](compare/README.md). Tests : `node --test tools/compare/*.test.mjs`.

```bash
node --test tools/gen_parity.test.mjs tools/compare/*.test.mjs
```
