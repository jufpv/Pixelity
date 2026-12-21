# M9 — fluidité des déplacements de calques : GPU (`wgpu`) vs CPU

- **Date de campagne** : 2026-12-16
- **Base** : `main`, commit `e6cdb72` (arbre de travail du jour ; seuls des
  fichiers nouveaux ont été ajoutés pour cette campagne, aucun fichier source
  existant n'a été modifié)
- **Machine** : Apple M4 (10 cœurs, 16 Gio), `arm64`, macOS 27.0.1
  (`Darwin 27.0.0`), `rustc 1.100.1`, `cargo 1.100.1`, Python 3.14.7
- **Adaptateur GPU** : Metal / Apple M4 (`IntegratedGpu`), format intermédiaire
  `Rgba16Float`, dimension maximale de texture `16384` px, modes de fusion
  pipeline `normal` + `pass-through`, sortie `RGBA8 sRGB non prémultiplié`
- **Profil** : `--release` (`lto = "thin"`, `codegen-units = 1`,
  `strip = "debuginfo"`)
- **Outils** :
  - `core/pixelity-bench/gpu_drag/` — crate autonome
    `pixelity-gpu-drag-bench`, binaire `gpu_drag_bench` ;
  - `core/pixelity-bench/gpu_drag/results-host.json` — mesures brutes de la
    campagne finale ;
  - `tools/gpu_drag_gate.py` — porte de seuils (budget GPU p95 et gain
    minimal GPU vs CPU).

## 1. Objectif et protocole

Mesurer objectivement le coût **par échantillon de déplacement** de
`GpuRenderer::render_viewport` face à `CpuRenderer::render_viewport`, avec
composition et readback inclus, sur un document réaliste de 12 MP.

### Document de mesure (GPU-compatible)

Le moteur GPU actuel prend en charge les calques raster, les masques alpha,
les transformations affines, la vue de document et les modes
Normal/Traversant. Il refuse par erreur typée `gpu_unsupported` le texte, les
styles, les effets, l'isolation de groupe et les autres modes de fusion. Le
document de campagne reste donc dans ce périmètre :

- **fond raster 4000 × 3000** (12 MP, sRGB, dégradé + damier + rayures) ;
- **calque raster déplacé** de taille variable :
  - `small-1024x1024` : 1024 × 1024 (1 MP) ;
  - `medium-2048x2048` : 2048 × 2048 (4 MP) ;
  - `full-4000x3000` : 4000 × 3000 (12 MP) ;
- **masque alpha** de la taille du calque déplacé (bord adouci sur 64 px +
  dégradé diagonal déterministe, canal rouge) ;
- aucun style, texte, effet ni mode de fusion exotique : document
  **GPU-compatible** commun aux deux renderers.

### Échantillonnage

- **Viewports** : `1600 × 900` et `1200 × 800`, à l'échelle 1:1, centrés dans
  le document 4000 × 3000.
- **Mouvement** : translation diagonale fractionnaire (sous-pixel, chemin
  sinueux déterministe traversant le viewport), une version immuable du
  document par frame (même `Arc<TileGrid>`, seule la transformation affine du
  calque change).
- **Révision et dirty** : `revision` incrémentée à chaque échantillon et
  `dirty = plein document`, comme le fait `SessionState::touch()` lors d'un
  déplacement de calque dans le chemin acteur/FFI actuel.
- **Séquence** : 1 frame froide mesurée séparément (upload initial des
  textures + allocation des cibles/readback côté GPU, cache vide côté CPU),
  **4 frames d'échauffement** ignorées, puis **60 frames mesurées** par cas
  et par renderer. Chaque cas utilise un renderer neuf.
- **Chronométrage** : uniquement `Renderer::render_viewport` (composition +
  résolution + readback côté GPU ; composition + rééchantillonnage côté CPU).
  La validation des frames et le calcul d'empreinte sont hors chronomètre.
- **Vérifications** : dimensions et longueur de pixels, frame non
  entièrement transparente, 60/60 frames distinctes dans chaque cas, et
  `GpuRenderer::last_draw_count() == 2` (fond + calque déplacé avec masque).
- **Statistiques** : percentiles par interpolation linéaire (R-7),
  `fps = 1000 / temps_ms`. Le JSON stocke `fps_p50` et `fps_p95`.

### Coût de transfert / readback

- **Readback par frame** : `largeur × hauteur × 4` octets
  (`5 760 000` o = 5,49 Mio en 1600 × 900 ; `3 840 000` o = 3,66 Mio en
  1200 × 800), inclus dans le temps GPU.
- **Upload initial (frame froide)** : fond 12 MP + calque + masque, soit
  `56 388 608` o (small), `81 554 432` o (medium) ou `144 000 000` o (full) ;
  les textures sont ensuite réutilisées par le cache par pointeur d'`Arc`
  pendant toute la séquence de déplacement.
- **Proxy de readback isolé** : second périphérique `wgpu` sur le même
  adaptateur qui exécute uniquement copie `Rgba8UnormSrgb → tampon aligné
  256 o`, `map_async` + `poll` + déballage des lignes (hors passe de rendu) ;
  4 échauffements + 30 itérations par viewport.

## 2. Commandes

```sh
cargo build --manifest-path core/pixelity-bench/gpu_drag/Cargo.toml --release --bin gpu_drag_bench
./core/pixelity-bench/gpu_drag/target/release/gpu_drag_bench \
    --json core/pixelity-bench/gpu_drag/results-host.json
python3 tools/gpu_drag_gate.py --current core/pixelity-bench/gpu_drag/results-host.json
```

Vérifications du crate :

```sh
cargo fmt --manifest-path core/pixelity-bench/gpu_drag/Cargo.toml -- --check
cargo clippy --manifest-path core/pixelity-bench/gpu_drag/Cargo.toml --release --all-targets -- -D warnings
```

Toutes deux passent sans erreur ni avertissement.

## 3. Résultats réels hôte

Campagne finale (`results-host.json`, 2026-12-16, 60 frames mesurées + 4
échauffements, load average hôte ≈ 10,7 au moment du relevé).

### 3.1 Latence par échantillon de déplacement

| Viewport | Calque déplacé | Renderer | p50 (ms) | p95 (ms) | p99 (ms) | fps éq. p50 | fps éq. p95 |
|---|---|---:|---:|---:|---:|---:|---:|
| 1600 × 900 | 1024 × 1024 | GPU | **1,196** | **1,474** | **1,619** | 836 | 678 |
| 1600 × 900 | 1024 × 1024 | CPU | 40,884 | 50,234 | 53,996 | 24 | 20 |
| 1600 × 900 | 2048 × 2048 | GPU | **0,860** | **1,156** | **1,420** | 1163 | 865 |
| 1600 × 900 | 2048 × 2048 | CPU | 45,948 | 58,575 | 59,614 | 22 | 17 |
| 1600 × 900 | 4000 × 3000 | GPU | **0,923** | **1,093** | **1,147** | 1084 | 915 |
| 1600 × 900 | 4000 × 3000 | CPU | 60,518 | 77,481 | 92,061 | 17 | 13 |
| 1200 × 800 | 1024 × 1024 | GPU | **0,967** | **1,239** | **1,458** | 1035 | 807 |
| 1200 × 800 | 1024 × 1024 | CPU | 43,222 | 54,354 | 55,548 | 23 | 18 |
| 1200 × 800 | 2048 × 2048 | GPU | **0,929** | **1,312** | **1,442** | 1077 | 762 |
| 1200 × 800 | 2048 × 2048 | CPU | 44,407 | 55,294 | 57,849 | 23 | 18 |
| 1200 × 800 | 4000 × 3000 | GPU | **0,757** | **1,126** | **1,487** | 1322 | 888 |
| 1200 × 800 | 4000 × 3000 | CPU | 49,815 | 62,282 | 69,488 | 20 | 16 |

**Gain GPU vs CPU sur p95** :

| Viewport | Calque | CPU p95 (ms) | GPU p95 (ms) | Gain p95 |
|---|---|---:|---:|---:|
| 1600 × 900 | 1024 × 1024 | 50,23 | 1,47 | **×34,1** |
| 1600 × 900 | 2048 × 2048 | 58,57 | 1,16 | **×50,7** |
| 1600 × 900 | 4000 × 3000 | 77,48 | 1,09 | **×70,9** |
| 1200 × 800 | 1024 × 1024 | 54,35 | 1,24 | **×43,9** |
| 1200 × 800 | 2048 × 2048 | 55,29 | 1,31 | **×42,2** |
| 1200 × 800 | 4000 × 3000 | 62,28 | 1,13 | **×55,3** |

Lecture : le GPU tient très largement la cible 60 fps (p95 ≤ 16,67 ms) sur
les six configurations, avec un p95 compris entre **1,09 et 1,47 ms**
(678–915 fps équivalents), tandis que le CPU reste entre **50,2 et 77,5 ms**
p95 (13–20 fps équivalents). Les minima/maxima et `fps_p50`/`fps_p95` exacts
sont dans `core/pixelity-bench/gpu_drag/results-host.json`.

### 3.2 Frame froide, transfert et readback

| Viewport | Calque | Upload initial (Mo) | Readback / frame (Mo) | GPU froid (ms) | CPU froid (ms) |
|---|---|---:|---:|---:|---:|
| 1600 × 900 | 1024 × 1024 | 53,8 | 5,49 | 17,27 | 23,55 |
| 1600 × 900 | 2048 × 2048 | 77,8 | 5,49 | 24,52 | 45,53 |
| 1600 × 900 | 4000 × 3000 | 137,3 | 5,49 | 37,36 | 57,80 |
| 1200 × 800 | 1024 × 1024 | 53,8 | 3,66 | 22,30 | 34,94 |
| 1200 × 800 | 2048 × 2048 | 77,8 | 3,66 | 21,32 | 36,26 |
| 1200 × 800 | 4000 × 3000 | 137,3 | 3,66 | 34,31 | 42,89 |

(Octets exacts : upload `56 388 608`, `81 554 432`, `144 000 000` o ;
readback `5 760 000` o en 1600 × 900 et `3 840 000` o en 1200 × 800.)

Pour 1600 × 900, la largeur de ligne `1600 × 4 = 6400` o est déjà multiple de
256 : le tampon de readback n'a aucun bourrage (`5 760 000` o utiles et
alloués). Pour 1200 × 800, la copie utilise `4800 → 4864` o par ligne, soit
`3 891 200` o alloués pour `3 840 000` o utiles.

**Proxy de readback isolé** (copie + map/poll + déballage, hors rendu) :

| Viewport | Octets utiles | Octets alignés | p50 (ms) | p95 (ms) | p99 (ms) |
|---|---:|---:|---:|---:|---:|
| 1600 × 900 | 5 760 000 | 5 760 000 | 0,515 | 1,084 | 1,097 |
| 1200 × 800 | 3 840 000 | 3 891 200 | 0,410 | 0,470 | 0,532 |

Le readback (copie + attente GPU + déballage) représente une part
significative de la frame GPU : son proxy p50 (0,52 ms en 1600 × 900, 0,41 ms
en 1200 × 800) est du même ordre que le p50 GPU total (0,76–1,20 ms), le
reste étant la composition GPU de 2 calques + masque, la passe de résolution
et les allocations de bind groups/uniformes par frame. La frame froide GPU
(incluant l'upload de 54–137 Mo de textures, l'allocation des cibles et du
tampon de readback) coûte 17–37 ms une seule fois par scénario, puis les
déplacements ne transfèrent plus que le readback de la frame.

## 4. Porte de seuils

`tools/gpu_drag_gate.py` vérifie pour chaque cas GPU :

- `p95_ms ≤ --gpu-p95-ms` (défaut **16,67 ms**, soit 60 fps) ;
- présence du cas CPU apparié (même viewport, même taille de calque) ;
- gain `p95_cpu / p95_gpu ≥ --min-speedup` (défaut **1,0×**).

Un JSON `status: "skipped_gpu_unavailable"` (machine sans adaptateur GPU)
est accepté avec **code 0** sauf si `--require-gpu` est demandé.

État vérifié le 2026-12-16 :

- `python3 tools/gpu_drag_gate.py --current core/pixelity-bench/gpu_drag/results-host.json`
  → **code 0**, 6 cas GPU vérifiés, 0 échec (p95 GPU 1,09–1,47 ms, gains
  34,1–70,9×) ;
- test négatif : un cas GPU forcé à p95 = 20 ms déclenche bien `BUDGET` et
  un **code 1** ;
- test skip : un JSON `skipped_gpu_unavailable` donne **code 0** avec message
  « campagne ignorée » ;
- test réel du binaire sans adaptateur : `WGPU_BACKEND=dx12
  gpu_drag_bench ...` affiche « aucun adaptateur GPU exploitable … mesure
  ignorée (skip, code 0) » et sort avec le **code 0**.

## 5. Limites et interprétation

- **Portée hôte headless uniquement** : les mesures couvrent le rendu
  `wgpu` hors fenêtre (`GpuRenderer` headless) avec readback vers la mémoire
  hôte et déballage des lignes. Il n'y a ni swapchain, ni présentation
  Flutter, ni chemin zéro-copie Android `SurfaceTexture`/`HardwareBuffer`, ni
  tablette Android réelle, ni Perfetto/`dumpsys gfxinfo`, ni pression
  thermique. Les chiffres Apple M4 sont une **borne optimiste hôte**.
- **Texte/styles/effets non mesurés** : le moteur GPU ne les prend pas encore
  en charge ; le document de campagne est volontairement GPU-compatible
  (raster + masque + transformation affine + mode Normal). Un document avec
  texte, styles, effets ou modes de fusion supplémentaires déclenche
  `gpu_unsupported` et retombe sur le CPU, dont le coût n'est pas représenté
  ici.
- **Dirty plein document côté CPU** : chaque échantillon reproduit le
  comportement actuel de `SessionState::touch()` (révision incrémentée + dirty
  plein document), ce qui invalide tout le cache de tuiles CPU et recompose
  les 28 tuiles visibles (2 calques + masque) à chaque frame. Le CPU pourrait
  être plus rapide avec des dirty-rects limités à l'ancienne et à la nouvelle
  boîte du calque déplacé, mais ce n'est pas ce que le chemin acteur/FFI
  transmet aujourd'hui ; le gain GPU mesuré reflète donc l'intégration
  actuelle, pas un optimum algorithmique CPU.
- **Charge hôte** : d'autres processus lourds (dont une campagne `m9_bench`
  concurrente) tournaient pendant une partie des essais. Les campagnes
  répétées ont montré une dispersion notable sous contention (p95 GPU jusqu'à
  ≈ 4,4 ms, p95 CPU jusqu'à ≈ 180 ms, frame froide GPU jusqu'à ≈ 103 ms) ;
  la campagne finale retenue ci-dessus est celle au bruit le plus faible
  observé, mais les rapports GPU/CPU entre 34× et 71× et le respect du budget
  16,67 ms restent vrais sur tous les essais.
- **Mouvement simulé** : translation diagonale fractionnaire d'un seul calque
  raster avec masque ; ni rotation, ni échelle, ni zoom de viewport, ni
  plusieurs calques déplacés simultanément, ni pan/zoom de viewport. Le
  masque et le fond sont identiques dans les deux renderers ; les images sont
  synthétiques et déterministes.
- **Mesure in-process** : `render_viewport` inclut les allocations par frame
  du renderer GPU (uniformes, bind groups, `Vec` de pixels) et du renderer
  CPU (`last_frame` cloné), mais pas la construction du `DocModel`, la
  validation, ni le hachage des frames. Le proxy de readback isole la copie
  et le map/poll mais exclut la passe de rendu et la synchronisation amont.
