# M4 — outils de base : mesures

- **Date** : 2026-12-14
- **Machine** : Apple M4, 10 cœurs (4 performance + 6 efficacité), macOS 27.0.1
- **Profil** : `--release` (`lto = "thin"`, `codegen-units = 1`, `strip = "debuginfo"`)
- **Outils** :
  - `cargo run -p pixelity-render-cpu --release --example stroke_bench`
  - `cargo run -p pixelity-render-cpu --release --example compose_bench`
- **Budgets** : `docs/PLAN.md` §5 (M4) et §6 — trait continu à **120 Hz**,
  **input-to-photon ≤ 50 ms** sur tablette Android ; composition 8 calques 12 MP ≤ 120 ms.

## 1. Trait de pinceau (moteur pur)

### Scénario

- document **2048 × 2048 px** (1 calque, grille creuse) ;
- pinceau rond de **40 px**, dureté 0,7, opacité 1, flux 0,8, espacement 0,08
  (soit 3,2 px entre touches), sensibilité pression 0,6, stabilisation 0,2,
  inclinaison 0,5, mode Normal ;
- **240 échantillons** (2 s à 120 Hz) le long d'une courbe fermée en
  coordonnées légèrement variables, pression variable ;
- chaque `PaintStroke::update` mesure : stabilisation, interpolation à
  l'espacement, incrément d'accumulation, réécriture COW des pixels touchés
  depuis la base immuable, calcul du rectangle sale. **2376 touches** sont
  tamponnées au total ;
- aucune écriture disque, aucune UI.

### Résultats (3 exécutions)

| Exécution | p50 (ms) | p95 (ms) | p99 (ms) | max (ms) | total (ms) |
|---|---|---|---|---|---|
| 1 | 0,163 | 0,270 | 0,313 | 0,358 | 36,48 |
| 2 | 0,149 | 0,248 | 0,304 | 0,352 | 33,62 |
| 3 | 0,146 | 0,244 | 0,287 | 0,326 | 33,37 |
| **Médiane / retenu** | **0,149** | **0,248** | **0,304** | **0,352** | **33,62** |

| Statistique | Valeur | Budget 120 Hz | Marge |
|---|---|---|---|
| p50 par échantillon | 0,149 ms | 8,33 ms | 98 % |
| **p95 par échantillon** | **0,248 ms** | **8,33 ms** | **97 %** |
| p99 par échantillon | 0,304 ms | 8,33 ms | 96 % |
| maximum observé | 0,352 ms | 8,33 ms | 96 % |

Le garde-fou CI utilise un budget de **25 ms** (marge ×3 sur runners 2 vCPU) :
`cargo run -p pixelity-render-cpu --release --example stroke_bench -- --budget-ms 25`.

### Lecture

- Le coût d'un échantillon est dominé par les touches réellement tamponnées
  (≈ 0,14 ms), pas par l'échantillonnage pointeur ni par le lissage ; le p95
  reste 30× sous le pas de 120 Hz.
- Le moteur n'écrit que les tuiles traversées par les touches ; la session
  marque la zone sale correspondante et ne recompose que les tuiles
  invalidées par le renderer (déjà mesuré en M3 : 1 tuile recomposée pour
  256² sale).
- **Limite honnête** : cette mesure couvre le cœur et le coût CPU par
  échantillon. La chaîne complète **input-to-photon** (événement Android →
  Flutter → FFI → frame affichée) n'a pas encore été instrumentée sur tablette
  réelle (décision D6 / appareil cible) ; le pipeline côté application réduit
  l'anti-rebond de viewport à **8 ms pendant un trait** pour laisser la marge
  nécessaire sous 50 ms. La campagne Perfetto/`dumpsys gfxinfo` reste à faire
  au jalon de profilage appareil.

## 2. Composition 8 calques 12 MP (non-régression M3)

Après ajout de la vue de recadrage et de l'échantillonnage bilinéaire, le
chemin rapide identité est conservé. Mesures du 2026-12-14 :

| Passe | Durée |
|---|---|
| 1 | 91,72 ms |
| 2 | 88,27 ms |
| 3 | 89,22 ms |

| Statistique | Valeur | Budget | Marge |
|---|---|---|---|
| minimum | 88,27 ms | 120 ms | 26 % |
| **médiane** | **89,22 ms** | 120 ms | **26 %** |
| maximum | 91,72 ms | 120 ms | 24 % |

Les 12 goldens M3 restent **pixel-exacts** ; 4 goldens M4 ont été ajoutés
(sélection/masque, trait de pinceau, recadrage, transformation bilinéaire).

## 3. Commandes de reproduction

```bash
cd core
cargo run -p pixelity-render-cpu --release --example stroke_bench -- --budget-ms 8.33
cargo run -p pixelity-render-cpu --release --example compose_bench -- --budget-ms 120
cargo test -p pixelity-render-cpu --test golden
./tools/check.sh --bench
```

## Prochaines étapes

- Instrumentation input-to-photon sur tablette Android réelle (Perfetto,
  `dumpsys gfxinfo`), en complément du budget moteur tenu ici.
- M5 : pipeline couleur linéaire/perceptuel et réglages, en réutilisant les
  tuiles et le moteur de rendu.

## Références

- `docs/PLAN.md` §5 (M4), §6 (budget), §7.3
- `docs/M4.md`, ADR-0007, ADR-0019, ADR-0020, ADR-0021
- `core/pixelity-render-cpu/examples/stroke_bench.rs`,
  `core/pixelity-render-cpu/examples/compose_bench.rs`
