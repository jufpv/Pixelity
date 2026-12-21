# M3 — composition CPU : mesures

- **Date** : 2026-12-14
- **Machine** : Apple M4, 10 cœurs (4 performance + 6 efficacité), macOS 27.0.1
- **Profil** : `--release` (`lto = "thin"`, `codegen-units = 1`, `strip = "debuginfo"`)
- **Outil** : `cargo run -p pixelity-render-cpu --release --example compose_bench`
- **Budget** : `docs/PERFORMANCE.md` — **composition 8 calques 12 MP ≤ 120 ms**

## Scénario

- document **4000 × 3000 px** (12 Mpx), canevas entièrement couvert ;
- **8 calques raster pleins** de 4000 × 3000, chacun avec son propre contenu
  (8 × 48 Mio de tuiles sources) ;
- modes de fusion : Produit, Superposition, Incrustation sur les trois calques
  du dessus, Normal pour les cinq autres ;
- **3 passes**, cache de tuiles composées vidé entre chaque ; la mesure couvre
  la composition parallèle des 366 tuiles et l'assemblage de la frame 1:1 ;
- aucune écriture disque, aucun rééchantillonnage (viewport = document).

## Résultats

| Passe | Durée |
|---|---|
| 1 | 95,96 ms |
| 2 | 94,10 ms |
| 3 | 103,18 ms |

| Statistique | Valeur | Budget | Marge |
|---|---|---|---|
| minimum | 94,10 ms | 120 ms | 22 % |
| **médiane** | **95,96 ms** | 120 ms | **20 %** |
| maximum | 103,18 ms | 120 ms | 14 % |

Mesures complémentaires (même machine) :

- échantillonnage d'une frame 12 MP depuis un cache **chaud** : **≈ 3 ms**
  (le pan/zoom ne recompose pas, il rééchantillonne les tuiles en cache) ;
- tuiles composées transparentes : **0 octet** de cache (mémorisées comme vides) ;
- deuxième frame d'un viewport inchangé : **0 tuile composée** ;
- invalidation d'un rectangle sale de 256 × 256 : **1 tuile recomposée** sur 4
  pour un viewport 512 × 512.

## Lecture

- Le budget est tenu avec 20 % de marge sur la machine de développement. La
  composition est dominée par le mélange des 8 calques pleins, pas par
  l'ordonnancement : le parallélisme par tuile (`rayon`) donne un facteur ≈ 8 sur
  10 cœurs, l'échantillonnage et le cache sont négligeables.
- Le budget CI est volontairement relâché à **400 ms** (runner 2 vCPU, sans
  turbo stable) : il détecte les régressions franches sans faux positifs. Le
  chiffre nominal reste celui du présent document.
- En debug, la composition est 10 à 20× plus lente : le canevas de
  développement privilégie des frames bornées à l'écran (2 048 px max) et un
  anti-rebond de 90 ms ; aucune mesure de performance n'est tirée d'un build
  debug.

## Prochaines étapes

- M4 : composition incrémentale des gestes (tuile sale par trait) et
  transformations non entières (échantillonnage bilinéaire).
- M9 : backend `wgpu` pour le viewport, SIMD explicite si le budget mobile
  l'exige, chemin zéro-copie vers Flutter.

## Références

- `pixelity-render-cpu/examples/compose_bench.rs`
- `docs/PERFORMANCE.md`
- ADR-0007 (tuiles, cache, dirty-rect)
