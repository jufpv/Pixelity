# ADR-0007 — Tuiles 256², cache LRU et dirty-rect

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur
- **Jalon** : M3

## Contexte

Le document doit accueillir des images de 12 à 24 mégapixels, avec plusieurs
calques, sur une tablette Android dont le budget mémoire est de 1,5 Go
(`docs/PERFORMANCE.md`). Composer l'image entière à chaque trait, à chaque curseur
ou à chaque frame de pan/zoom est incompatible avec le budget de 16 ms par
commande et avec les 60 fps du viewport.

Trois questions se posent :

1. quel découpage pour permettre la composition partielle et le parallélisme ?
2. quel format de stockage pour tenir en mémoire sans dégrader les dégradés ?
3. comment ne recalculer que ce qui a changé ?

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| Image pleine par calque (`Vec<f32>`) | accès direct, simple | 192 Mio par calque 12 MP, 1,5 Go pour 8 calques | budget dépassé |
| Tuiles 256² RGBA8 sRGB, creuses, `Arc` | 256 Kio/tuile, partage COW, parallélisme trivial | conversion linéaire à la composition | précision 8 bits |
| Tuiles f16 prémultipliées | pas de conversion, 8 octets/px | mémoire doublée, support `f16` instable | portabilité |
| Découpage par bandes (scanlines) | peu de mémoire | mauvais pour le parallélisme et les calques décalés | perf |

## Décision

- **Tuiles de 256 × 256 pixels**, grille **creuse** : une tuile absente est
  entièrement transparente. Une tuile fait toujours 256 Kio.
- Stockage **RGBA8 sRGB non prémultiplié** (`pixelity_core::tile::Tile`), format
  compact et sans perte pour les images importées.
- **Composition en `f32` linéaire prémultiplié** (`pixelity_core::color::LinRgba`),
  conversion par tables (`u8 → f32` exacte, `f32 → u8` sur 65 536 pas).
- **COW** : `TileGrid` ne contient que des `Arc<Tile>` ; écrire clone la tuile
  touchée. Un instantané d'historique ne coûte que les tuiles modifiées.
- **Cache LRU** des tuiles composées (`pixelity_core::tile::LruCache`), budget par
  défaut **256 Mio** (environ 1 024 tuiles), éviction déterministe.
- **Dirty-rect** : `DirtyRegion` fusionne les rectangles sales, les replie sur
  leur boîte englobante au-delà de 64 entrées, et le renderer n'invalide que
  les tuiles concernées.
- Les tuiles **transparentes composées** sont mémorisées comme vides pour ne pas
  être recomposées à chaque frame.

## Conséquences

- Positives : mémoire proportionnelle au contenu réel, parallélisme par tuile
  sans accumulation flottante (donc déterminisme), invalidation ciblée.
- Négatives / dette assumée : conversion sRGB↔linéaire sur le chemin chaud
  (LUT, coût maîtrisé) ; la tuile de bord est complétée de transparent ; une
  écriture de pixel clone 256 Kio (acceptable pour les gestes coalescés de M4).
- Impacts : `pixelity-core` (tuiles, cache, dirty), `pixelity-render-cpu` (cache
  versionné, viewport), `pixelity-app` (révision de rendu, zones sales), tests
  goldens.
- Budget : 8 calques 12 MP composés en < 120 ms mesuré par
  `pixelity-render-cpu/examples/compose_bench.rs` (voir `docs/benchmarks/M3-composition.md`).

## Réversibilité

Le format de tuile est isolé derrière `Tile`, `TileGrid` et
`Rgba8::to_linear_premultiplied` : passer à des tuiles RGBA16 ou f16 ne touche
ni la composition ni l'interface. Le cache et le dirty-rect sont des
optimisations : les désactiver ne change aucun résultat.

## Références

- `docs/M3.md`, section 6 (budget), §10 (risques)
- `docs/ARCHITECTURE.md` §3.1, §7
- ADR-0003 (modèle couleur), ADR-0017 (historique), ADR-0018 (modèle de rendu)
