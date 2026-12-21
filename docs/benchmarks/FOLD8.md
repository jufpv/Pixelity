# Fold 8 — benchmark de fluidité (pinceau, pan, zoom)

Cible : Samsung Galaxy Z Fold 8 (`SM-F971B`), Android 17, écran déplié
`2448 × 1848` à `420 dpi`, 120 Hz, Adreno 840. Package
`fr.dynatech.pixelity`.

> **État des résultats** : ce document décrit le protocole et le modèle de
> rapport. Aucun chiffre réel n'est inventé ici ; l'agent principal
> complétera la section « Derniers résultats » après la campagne sur
> l'appareil connecté.

## 1. Outil

```bash
# Mesure complète (APK déjà installé)
./tools/fold8_perf.sh \
  --serial R5GL9577YFY \
  --out dist/fold8-perf \
  --runs 3 \
  --stroke-ms 2000

# Installation de l'APK avant mesure
./tools/fold8_perf.sh \
  --serial R5GL9577YFY \
  --out dist/fold8-perf \
  --apk dist/pixelity-<version>-arm64-v8a-release.apk \
  --install \
  --runs 3

# Aide
./tools/fold8_perf.sh --help
```

Options principales : `--serial <id>` (défaut `ANDROID_SERIAL` ou premier
appareil prêt), `--out <dir>` (défaut `dist/fold8-perf`), `--apk <chemin>`,
`--install`, `--runs <n>` (défaut 3), `--stroke-ms <ms>` (défaut 2000),
`--startup-wait <s>` (défaut 5), `--package <pkg>`, `--no-zoom`, `--no-fail`.
`adb` est cherché dans `ADB`, `ADB_BIN`, le `PATH`, puis
`ANDROID_HOME/ANDROID_SDK_ROOT/platform-tools/adb`.

Le script exige `python3`. Il ne faut pas le lancer pendant qu'un autre
opérateur pilote l'appareil (les taps, logcat et `timestats` sont globaux à
l'appareil).

## 2. Déroulé

1. **Vérifications appareil** : état `device`, modèle, Android/API/ABI,
   taille/densité, `peak_refresh_rate` / `min_refresh_rate` et lignes
   `dumpsys display`. Un modèle différent ou un pic non détecté à 120 Hz
   produit un avertissement (pas un échec).
2. **Installation / lancement** : `adb install -r` si `--install`,
   `am force-stop`, `logcat -c`, lancement par
   `monkey -p fr.dynatech.pixelity -c android.intent.category.LAUNCHER 1`,
   attente, capture du PID et des lignes logcat de démarrage.
3. **Vérification GPU / zéro-copie** : le script lit la ligne
   `PIXELITY_RENDERER=...` et échoue (code 1, sauf `--no-fail`) si :
   - la ligne `PIXELITY_RENDERER` est absente ;
   - `backend=cpu` (ou backend absent / inattendu) ;
   - `fallback=true` ;
   - `UnsatisfiedLinkError`, `ZeroCopyTexturePlugin.*indisponible` ou
     `Surface zéro-copie indisponible` apparaissent dans le logcat de
     démarrage ou final.

   Le champ `zero_copy=...` est rapporté ; `zero_copy=false` ou absent est un
   avertissement, car l'ancien diagnostic pouvait afficher `zero_copy=true`
   malgré un repli JNI : la vérification fiable repose sur les champs
   `backend`/`fallback` **et** sur l'absence des erreurs ci-dessus.
4. **Ouverture du document et des outils** : taps aux coordonnées de l'écran
   déplié (carte récente de l'accueil, rail pinceau, outil Main). Le layer
   SurfaceFlinger est résolu dynamiquement après lancement :
   `dumpsys SurfaceFlinger --list`, filtre
   `SurfaceView[fr.dynatech.pixelity` hors `Background`, extraction de `#<id>`.
   Un nouveau processus donne un nouveau layer ID ; ne pas réutiliser un ID
   d'une session précédente.
5. **Mesures** : `dumpsys SurfaceFlinger --timestats -enable`, puis pour
   chaque geste un snapshot `--timestats -dump` avant et après :
   - `brush` : outil pinceau, `input swipe 450 1050 800 1400 <stroke-ms>` ;
   - `pan` : outil Main, `input swipe 700 1200 400 1400 <stroke-ms>` ;
   - `zoom_50pct`, `zoom_100pct`, `zoom_200pct` (passe 1 uniquement, si
     `--no-zoom` n'est pas passé) : tap sur la puce zoom `(1632,186)`, dump
     `uiautomator` pour retrouver le libellé `50%` / `100%` / `200%` dans le
     menu (élément sous l'en-tête `y > 220`), tap au centre, attente 0,8 s.
     Si le libellé est introuvable, la mesure est enregistrée comme ignorée
     avec la raison et le XML brut est conservé ; ce n'est pas un échec
     critique.
6. **CPU / mémoire** : `top -b -n 10 -d 0.2 -H -p <pid>` est capturé en
   arrière-plan pendant le trait pinceau de la passe 1 ; `dumpsys meminfo`
   est capturé en fin de campagne.

Les gestes répètent les taps d'outil avant chaque passe ; les coordonnées
correspondent au Fold 8 déplié et peuvent devoir être ajustées si l'UI change.

## 3. Métriques et définitions

`dumpsys gfxinfo` ne remonte pas de frames pour Flutter (0 frame) : la source
principale est `dumpsys SurfaceFlinger --timestats -dump`. Le script extrait
les sections dont `layerName` porte `#<layer_id>` (plusieurs sections de taux
de rafraîchissement sont additionnées), `totalFrames`, `droppedFrames` et
l'histogramme `present2present` (buckets `Nms=compte`, borne inférieure en
ms, ligne « `present2present histogram is as below:` »).

Pour chaque mesure, le delta `après − avant` donne :

| Métrique | Définition |
| --- | --- |
| `frames` | delta de `totalFrames` du layer |
| `intervals` | somme des deltas de l'histogramme `present2present` (≈ `frames − 1` ; un intervalle est l'écart entre deux presentations successives) |
| `duration_ms` | temps mural mesuré autour de la commande `input swipe` (pinceau/pan) ou autour du tap + attente 0,8 s (zoom) |
| `average_fps` | `frames × 1000 / duration_ms` |
| `<=9 ms` (`le9_pct`) | part des intervalles dans les buckets 0 à 9 ms — cadence 120 Hz |
| `10–18 ms` (`ms10_18_pct`) | part des buckets 10 à 18 ms — cadence ~60–90 Hz |
| `>18 ms` (`gt18_pct`) | part des buckets > 18 ms — jank |
| `max_bin_ms` / `max_bin_frames` | bucket le plus peuplé et son nombre d'intervalles |
| `dropped_frames_delta` | delta de `droppedFrames` du layer |

Notes d'interprétation :

- les pourcentages sont calculés sur `intervals` ; si aucun intervalle n'est
  présent (delta nul), ils valent `null` / `n/a` ;
- les buckets `present2present` Android sont des bornes inférieures
  (histogramme jusqu'à 1000 ms), pas des mesures exactes à la ms ;
- pour le zoom, `duration_ms` inclut l'attente de stabilisation de 0,8 s :
  `average_fps` n'est donc pas une cadence d'animation pure, seuls les
  deltas de frames et la distribution des intervalles importent ;
- `duration_ms` du pinceau/pan inclut la latence de la commande `adb shell
  input` (quelques dizaines de ms) ;
- le bang de puissance, la luminosité et l'état thermique ne sont pas
  contrôlés par le script : consigner les conditions et éviter une campagne
  concurrente ;
- `top_threads.txt` est conservé brut (pas de résumé CPU automatique dans
  `metrics.json`) ; `meminfo.txt` donne PSS/RSS totaux.

## 4. Fichiers produits dans `<out>/`

- `summary.txt` — résumé lisible (texte imprimé aussi sur stdout) ;
- `metrics.json` — JSON structuré : appareil, APK, config, layer, renderer,
  mesures, mémoire, avertissements, échecs critiques, statut ;
- `measurements.jsonl` — une ligne JSON par mesure (ou mesure ignorée) ;
- `startup_logcat.txt`, `logcat_final.txt`, `renderer_line.txt`,
  `errors_found.txt` — preuves renderer / erreurs ;
- `device_info.txt`, `display_info.txt`, `sf_layers.txt`, `layer_id.txt`,
  `layer_name.txt`, `pid.txt`, `launch.txt`, `install.txt` (si `--install`) ;
- `<test>_run<k>_before.txt` / `_after.txt` — dumps SurfaceFlinger bruts
  (`brush`, `pan`, `zoom_50pct`, `zoom_100pct`, `zoom_200pct`) ;
- `zoom_ui_*pct.xml` — dumps uiautomator bruts ;
- `top_threads.txt`, `meminfo.txt` ;
- `parse_errors.log` — erreurs éventuelles du parseur Python embarqué.

Code de sortie : `0` si la vérification GPU/zero-copy est OK et que les
mesures se déroulent (les skips zoom sont tolérés), `1` sur échec critique
(renderer, erreurs JNI/zéro-copie, layer introuvable, parsing impossible),
sauf `--no-fail` qui conserve le rapport avec `status: "failed"` et sort `0`.
Les erreurs d'usage ou d'appareil (adb absent, appareil hors ligne, package
absent, APK introuvable) sortent en erreur sans attendre.

## 5. Modèle de rapport (à remplir par l'agent principal)

```markdown
### Campagne Fold 8 — <date ISO>

- Appareil : `SM-F971B`, sérial `<serial>`, Android <version> / API <sdk>,
  ABI `<abi>`, écran `<wm size>` / `<density>`, pic refresh `<valeur> Hz`
- APK : `<chemin>` (installé : oui/non), package `fr.dynatech.pixelity`
- Conditions : <luminosité, mode avion/Wi-Fi, batterie, température, écran
  déplié, aucune mesure concurrente>
- Commande : `./tools/fold8_perf.sh --serial <serial> --out <dir> --runs <n>
  --stroke-ms <ms>` (+ options)
- Renderer : `backend=<...> fallback=<...> zero_copy=<...>` · erreurs
  JNI/zéro-copie : <0|n> · statut : <OK|ÉCHEC>
- Layer SurfaceFlinger : `#<id>` `<nom>`
- Sortie brute : `<dir>/` (`summary.txt`, `metrics.json`, ...)

| Test | Passe | Frames | Durée (ms) | Avg FPS | ≤9 ms | 10–18 ms | >18 ms | Max bin | Dropped |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | ---: |
| brush | 1 | <n> | <ms> | <fps> | <pct>% | <pct>% | <pct>% | <ms> ms × <n> | <n> |
| brush | 2 | ... | | | | | | | |
| brush | 3 | ... | | | | | | | |
| pan | 1 | <n> | <ms> | <fps> | <pct>% | <pct>% | <pct>% | <ms> ms × <n> | <n> |
| pan | 2 | ... | | | | | | | |
| pan | 3 | ... | | | | | | | |
| zoom 50 % | 1 | <n> | <ms> | <fps> | <pct>% | <pct>% | <pct>% | <ms> ms × <n> | <n> |
| zoom 100 % | 1 | <n> | <ms> | <fps> | <pct>% | <pct>% | <pct>% | <ms> ms × <n> | <n> |
| zoom 200 % | 1 | <n> | <ms> | <fps> | <pct>% | <pct>% | <pct>% | <ms> ms × <n> | <n> |

- Mémoire : TOTAL PSS `<valeur>` MiB · TOTAL RSS `<valeur>` MiB
- CPU par thread : voir `<dir>/top_threads.txt` (pic indicatif : <...>)
- Zoom : menu retrouvé via uiautomator : <oui/non> ; mesures ignorées : <liste
  et raison>
- Observations / limites : <jank résiduel, thermique, stabilité des taps,
  changements d'UI, etc.>

**Derniers résultats réels** — campagne du 2026-12-16 sur Fold 8, APK
`dist/pixelity-0.8.76+127-arm64-v8a-release.apk`
(SHA-256 `2c641490c9e7460dcf959df4f09c31b2b14c32bdac25c99bb69888e6e07b6f5a`).

- Appareil : `SM-F971B` (h8q), sérial `R5GL9577YFY`, Android 17 / API 37,
  `arm64-v8a`, `2448 × 1848` / `420 dpi`, 120 Hz (pic non exposé par les
  réglages système), écran déplié, batterie ~100 %, aucune mesure concurrente.
- Commande : `./tools/fold8_perf.sh --serial R5GL9577YFY --out <dir> --apk
  dist/pixelity-0.8.76+127-arm64-v8a-release.apk --install --runs 3 --stroke-ms 2000`.
- Renderer : `PIXELITY_RENDERER=auto backend=gpu fallback=false
  zero_copy=true`, Adreno (TM) 840 / Vulkan, 0 erreur JNI/zéro-copie,
  statut `OK`.
- Layer SurfaceFlinger : `#252790`.
- Sortie brute : campagne locale `fold8-final/` (`summary.txt`, `metrics.json`,
  `measurements.jsonl`, snapshots `*_before/after.txt`, `top_threads.txt`,
  `meminfo.txt`).

| Test | Passe | Frames | Durée (ms) | Avg FPS | ≤9 ms | 10–18 ms | >18 ms | Max bin | Dropped |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | ---: |
| brush | 1 | 222 | 2083 | 106,6 | 89,19 % | 9,91 % | 0,90 % | 8 ms × 198 | 0 |
| brush | 2 (200 %) | 240 | 2086 | 115,1 | 98,33 % | 1,25 % | 0,42 % | 8 ms × 236 | 0 |
| brush | 3 (200 %) | 240 | 2103 | 114,1 | 97,50 % | 2,08 % | 0,42 % | 8 ms × 234 | 0 |
| pan | 1 | 239 | 2096 | 114,0 | 99,58 % | 0,00 % | 0,42 % | 8 ms × 238 | 0 |
| pan | 2 (200 %) | 239 | 2097 | 114,0 | 99,58 % | 0,00 % | 0,42 % | 8 ms × 238 | 0 |
| pan | 3 (200 %) | 240 | 2099 | 114,3 | 99,58 % | 0,00 % | 0,42 % | 8 ms × 239 | 0 |
| zoom 50 % | 1 | 39 | 890 | 43,8 | 92,31 % | 5,13 % | 2,56 % | 8 ms × 36 | 0 |
| zoom 100 % | 1 | 38 | 908 | 41,9 | 92,11 % | 5,26 % | 2,63 % | 8 ms × 35 | 0 |
| zoom 200 % | 1 | 38 | 913 | 41,6 | 92,11 % | 5,26 % | 2,63 % | 8 ms × 35 | 0 |

- Mémoire : TOTAL PSS `1407,5 MiB` · TOTAL RSS `1490,6 MiB`.
- Mesures complémentaires (même APK, `input swipe` 2 s) : pinceau à **400 %**
  `112,2 fps` (95,2 % ≤9 ms), pan à 400 % `116,6 fps` ; clonage sur contenu à
  l'échelle ajustée `104,2 fps`, à 200 % `73,4 fps` (aperçu vivant exact).
- Zoom : les 3 entrées de menu ont été retrouvées via `uiautomator` ; l'`avg_fps`
  inclut l'attente de stabilisation de 0,8 s, les intervalles `present2present`
  sont majoritairement à 8 ms (120 Hz) avec 1 intervalle de 1000 ms
  correspondant à l'inactivité après le saut.
- Vérification du mode strict : lancement forcé `--es pixelity_renderer cpu`
  → écran bloquant « Démarrage impossible » avec raison `backend=cpu ...`,
  aucun repli CPU/readback.
- Observations : le trait pinceau était auparavant à ~25 fps à 200 % (une frame
  par nouvelle touche, espacement documentaire) ; l'aperçu vivant exact côté
  Rust porte le tracé à ~115 fps sans modifier le résultat final du trait.
  Aucun jank >18 ms significatif (≤0,9 %) et aucun frame dropped.

## 6. Validation de l'outil

- `bash -n tools/fold8_perf.sh` (bash système macOS et bash 5 si disponible) ;
- `./tools/fold8_perf.sh --help` ;
- test avec un `adb` factice dans un répertoire temporaire (fixtures
  `SurfaceFlinger --timestats -dump` avec plusieurs layers, arbre
  `uiautomator` XML, logcat sain / `backend=cpu` / `UnsatisfiedLinkError`) :
  vérifie le parsing des deltas, les pourcentages, la sélection du layer par
  ID, la sélection des coordonnées du menu zoom, les codes de sortie 0 / 1 /
  `--no-fail`. Aucune commande réelle n'a été envoyée au Fold 8 par l'auteur
  de l'outil.
