# M9 — instrumentation Android et soak

- **Date de rédaction** : 2026-12-16
- **Base** : `main` (arbre de travail courant, sans commit)
- **Périmètre** : outillage d'intégration Flutter Android, scripts de mesure
  (`am start -W`, `dumpsys gfxinfo`, Perfetto, `dumpsys meminfo`, taille APK),
  soak 8 h (mode court CI 120 s) et job CI instrumenté tolérant.
- **Statut des mesures Android** : ⬜ **non exécutées dans ce lot d'outillage** ;
  les valeurs Android de ce rapport sont donc absentes, pas estimées. Une
  campagne matérielle Fold 8 ultérieure (pinceau, pan, zoom, mode strict) est
  consignée dans [`FOLD8.md`](FOLD8.md) et [`docs/PERFORMANCE.md`](../PERFORMANCE.md).
  Ce qui a été vérifié sur hôte est distingué à la section 6.

> Convention : ✅ = vérifié par exécution réelle dans ce lot ; 🟡 = outillé
> mais non exécuté sur Android ; ⬜ = non mesuré / non exécuté.

## 1. Livrables

| Fichier | Rôle |
|---|---|
| `ui/integration_test/m9_android_test.dart` | Test d'intégration Flutter Android M9 (4 scénarios) |
| `ui/pubspec.yaml` (+ `ui/pubspec.lock`) | Ajout de `integration_test` (SDK Flutter) en `dev_dependencies` |
| `tools/android_integration.sh` | Exécute le test d'intégration sur appareil/émulateur connecté ; `--allow-skip` écrit un SKIP explicite |
| `tools/android_metrics.sh` | Cold start `am start -W`, `dumpsys gfxinfo` (+ framestats), trace Perfetto optionnelle, `dumpsys meminfo`, taille APK, JSON + résumé ; `--gate` optionnel sur budgets de performance |
| `tools/android_soak.sh` | Soak monkey + logcat (`crash`/`events`), rotation périodique, critère 0 crash/ANR ; défaut 8 h, `--short` 120 s |
| `tools/android_ci.sh` | Orchestration CI : démarre un AVD headless si besoin (KVM vérifié sur Linux), intégration, installation APK, métriques, soak court ; SKIP propre si émulateur indisponible |
| `.github/workflows/ci.yml` | Vérifie la syntaxe des scripts dans le job `android` ; ajoute le job tolérant `android-instrumented` |
| `docs/benchmarks/M9-android.md` | Ce rapport (procédure, critères, résultats et limites) |

Aucun fichier `MainActivity.kt`, plugin Kotlin existant ou code applicatif UI
n'a été modifié. Aucun fichier `ui/android/app/src/androidTest/**` n'a été
ajouté : l'instrumentation passe par `integration_test` et les scripts `adb`
(couvrant aussi le besoin UIAutomator/monkey du soak sans dépendance Gradle
supplémentaire).

## 2. Test d'intégration Flutter Android

Commande de référence :

```bash
cd ui
flutter pub get
flutter test integration_test/m9_android_test.dart -d <sérial_ou_avd>
```

Ou via le script (gère l'absence d'appareil et journalise) :

```bash
./tools/android_integration.sh --serial emulator-5554 --out dist/android-integration
```

### 2.1 Scénarios couverts

| Scénario | Test | Contenu vérifié | Limite / double |
|---|---|---|---|
| Démarrage réel | `démarrage réel (cœur Rust ou repli) et stockage natif` | `PlatformIo().getStorageDir()` sur Android, `createAppSession()` (Rust 0.7.0 ou repli `MockSession`), rendu de `PixelityApp` sans exception, accueil `Récents` + `Nouveau document` | `getStorageDir` n'est asserté que si `Platform.isAndroid` |
| Création / ouverture | `création, ouverture, sauvegarde, partage et export de documents` | Import via `PlatformIo.pickDocument`, retour accueil, création via la feuille `Nouveau document`, nom du document et calques | Session `MockSession` + `PlatformIo` double déterministe (pas de sélecteur SAF natif) |
| Export / partage | même test | Panneau Document → `Enregistrer` (`Soak M9.pixelity`, `application/x-pixelity`), feuille d'export → `JPEG` → `Enregistrer sur l'appareil` (`Soak M9.jpg`, `image/jpeg`), octets non vides et toasts ; l'option `Partager (PNG)` n'est plus dans le panneau | Vérifie l'appel et le contrat `PlatformIo` ; la feuille de partage système et le SAF ne sont pas pilotés (interaction utilisateur) |
| Gestes clés | `gestes clés, rotation portrait/paysage et historique` | Pan à la Main sans commande d'outil, pincement deux doigts changeant le zoom affiché, ouverture/fermeture du volet Pinceau puis trait tactile `begin/update/end`, outil Disposition (`flipH`), annulation via `editor-undo-button` (`canRedo`) | Session `_GestureSession` (`usesRustCore = true`) pour activer le chemin gestuel M4/M6 ; historique et transformations via `MockSession` |
| Rotation | même test | Passage de surface 430 × 900 → 900 × 430 → 430 × 900, éditeur et pastilles toujours présents, ouverture du menu Plus sans exception | Rotation simulée par changement de taille de vue dans le test ; le soak ajoute une rotation réelle `adb settings put system user_rotation 0/1` |
| Reprise WAL | `reprise WAL : stockage configuré et bannière de session récupérée` | `getStorageDir` → `configureStorage(dir)`, `recoverAutosave()`, bannière `Session récupérée` et message, document rouvrable ensuite | Session `_TrackingSession` qui renvoie `recoverAutosave = true` ; la reprise WAL réelle côté Rust/FFI est couverte par les tests hôtes `core/pixelity-io/tests/wal.rs` et `ui/test/ffi_session_test.dart` |

## 3. Scripts de mesure et de soak

### 3.1 Mesures Android — `tools/android_metrics.sh`

```bash
./tools/android_metrics.sh \
  --serial emulator-5554 \
  --package fr.dynatech.pixelity \
  --apk dist/pixelity-<version>-arm64-v8a-release.apk \
  --runs 5 \
  --out dist/android-metrics
```

Options utiles : `--perfetto-seconds 0` pour désactiver Perfetto, `--gate` pour
un code retour 1 si un budget de performance mesuré est dépassé (cold start médian
> 1 200 ms, APK > 45 Mo, PSS > 1 536 MiB). Sans `--gate`, le script mesure et
rapporte sans bloquer.

Produit dans `<out>/` :

| Fichier | Contenu |
|---|---|
| `metrics.json` | JSON structuré : appareil, APK, cold start (échantillons/médiane/min/max), frames, Perfetto, mémoire, booléens budgets |
| `summary.txt` | Résumé lisible |
| `cold_start_run_<i>.txt` | Sortie brute `am start -W` par lancement (force-stop avant chaque passe) |
| `gfxinfo.txt`, `gfxinfo_framestats.txt` | Sorties brutes `dumpsys gfxinfo` (reset puis lancement + glissement léger) |
| `perfetto_config.pbtxt`, `perfetto.trace`, `perfetto.log` | Trace Perfetto (ftrace sched/freq/binder + `android.surfaceflinger.frametimeline`, durée 5 s par défaut) si `perfetto` est présent sur l'appareil |
| `meminfo.txt` | Sortie brute `dumpsys meminfo <package>` (TOTAL PSS/RSS) |

Notes de mesure :
- Le cold start est un vrai lancement à froid (`am force-stop` + `am start -W`),
  `TotalTime` parsé en ms ; médiane/min/max sur `--runs` passes.
- `dumpsys gfxinfo` est remis à zéro avant le lancement puis interrogé après
  lancement + glissement ; la trace Perfetto est optionnelle et ne fait pas
  échouer le script si indisponible.
- La mémoire mesurée est celle du processus au premier plan après lancement
  (accueil/éditeur léger). Le scénario **24 MP / 8 calques** exige d'ouvrir la
  fixture dédiée dans l'application avant de lancer la mesure ; le script ne
  pilote pas cette ouverture.

### 3.2 Soak 8 h et mode court CI — `tools/android_soak.sh`

```bash
# Campagne complète (critère M9 : 0 crash / 0 ANR sur 8 h)
./tools/android_soak.sh --serial <sérial> --out dist/android-soak

# Mode court CI (120 s)
./tools/android_soak.sh --short --out dist/android-soak-ci

# Durée explicite
./tools/android_soak.sh --duration 30m --out dist/android-soak-30m
```

Fonctionnement :
- vide les tampons `logcat` (`main`, `crash`, `events`), force-stop puis
  lance le package ;
- découpe la durée en tranches (`--chunk-seconds`, 60 s par défaut) et exécute
  `adb shell monkey -p <package> --throttle 300 --ignore-crashes
  --ignore-timeouts --ignore-security-exceptions --monitor-native-crashes
  --pct-syskeys 0` avec une graine différente par tranche ;
- alterne la rotation réelle `settings put system user_rotation 0/1` (avec
  `accelerometer_rotation 0`) entre tranches, puis restaure les réglages
  d'origine en sortie (`trap`) ; `--no-rotation` désactive l'alternance ;
- relit `logcat -b crash`, `logcat -b events` et `logcat` courant, compte les
  événements `am_crash`/`am_anr` du package, les lignes `Process: <package>`
  et les en-têtes de crash natif `>>> <package> <<<`, ainsi que les abandons
  monkey ;
- critère `pass` : **0 crash, 0 ANR, aucun monkey interrompu** ; tout le reste
  renvoie le code 1.

Produit `soak-summary.json`, `summary.txt`, `soak.log`, `monkey.log`,
`logcat.txt`, `logcat-crash.txt`, `logcat-events.txt`.

### 3.3 Orchestration CI locale — `tools/android_ci.sh`

```bash
./tools/android_ci.sh \
  --avd pixelity-ci \
  --apk dist/app-debug.apk \
  --out dist/android-ci \
  --duration 120s \
  --allow-skip
```

- Si un appareil est déjà connecté, l'utilise ; sinon démarre l'AVD demandé en
  headless (`-no-window -no-audio -no-boot-anim -no-snapshot -gpu
  swiftshader_indirect`), attend `sys.boot_completed` (timeout 420 s) et
  l'arrête en sortie.
- Sur Linux, vérifie `/dev/kvm` accessible avant de lancer un émulateur ; sans
  KVM, avec `--allow-skip`, écrit `skip.txt`/`summary.txt` et sort 0 ; sans
  `--allow-skip`, sort en erreur.
- Enchaîne : test d'intégration, `adb install -r <apk>`, métriques (3 passes,
  Perfetto 5 s), soak court. Un échec d'étape réelle donne `Résultat : fail` et
  un code retour non nul.

## 4. CI — `.github/workflows/ci.yml`

- **Jobs hôtes inchangés et bloquants** : `rust` (fmt/clippy/tests/deny/benches
  garde-fous), `flutter` (pub get, `flutter analyze`, `flutter test`, test FFI
  hôte), `android` (APK debug + vérification `libpixelity_ffi.so`).
- Le job `android` exécute en plus `bash -n tools/android_*.sh`.
- Nouveau job `android-instrumented` (dépend de `android`, télécharge l'APK
  debug) :
  - prépare l'image système `android-34;google_apis;x86_64` et l'AVD
    `pixelity-ci` dans une étape `continue-on-error` ;
  - si la préparation échoue, une étape dédiée publie un avertissement et un
    **SKIP explicite** dans le résumé GitHub (les jobs hôtes restent les portes
    bloquantes) ;
  - si elle réussit, exécute `tools/android_ci.sh --allow-skip --duration 120s`.
    Si l'émulateur ne démarre pas malgré tout (sans KVM, boot timeout),
    `skip.txt` est publié et le job reste vert avec un SKIP visible ; si
    l'émulateur démarre et qu'un test/soak échoue, le job échoue réellement ;
  - publie `dist/android-ci` en artefact (`android-instrumented-report`) même
    en cas d'échec ou de SKIP.

## 5. Critères et budgets (`docs/PERFORMANCE.md`)

| Scénario | Budget de performance | Outil de mesure | Statut dans ce lot |
|---|---:|---|---|
| Cold start | ≤ 1,2 s | `tools/android_metrics.sh` (`am start -W` TotalTime, médiane) | ⬜ non exécuté |
| Pan/zoom 12 MP | 60 fps, ≤ 8 ms côté Rust | `dumpsys gfxinfo` + Perfetto (indicateurs frames/jank) ; côté Rust : campagnes hôtes `docs/benchmarks/M9-performance.md` | ⬜ non exécuté sur Android |
| Trait de pinceau input-to-photon | 60 fps, ≤ 50 ms | Perfetto + instrumentations externes ; non automatisé par les scripts | ⬜ non outillé bout-en-bout |
| Slider réglage preview | ≥ 30 fps | `dumpsys gfxinfo`/Perfetto pendant interaction | ⬜ non exécuté |
| Réglage pleine résolution 12 MP | ≤ 300 ms | hôte (`M9-performance.md`) ; Android à instrumenter | ⬜ non exécuté sur Android |
| Export JPEG q0.9 12 MP | ≤ 800 ms | hôte (`M9-performance.md`) ; Android à instrumenter | ⬜ non exécuté sur Android |
| Mémoire 24 MP / 8 calques | ≤ 1,5 Go | `dumpsys meminfo` (TOTAL PSS) après ouverture de la fixture | ⬜ non exécuté |
| Taille APK arm64 seul | ≤ 45 Mo | `tools/android_metrics.sh --apk <release apk>` (`wc -c`, budget en MiB) | ⬜ non exécuté (un APK debug n'est pas représentatif) |
| Stabilité 8 h | 0 crash / 0 ANR | `tools/android_soak.sh` (défaut 8 h ; CI : 120 s non probant pour le critère 8 h) | ⬜ non exécuté |

## 6. Vérifications réellement exécutées sur hôte (2026-12-16)

Machine : Apple M4, macOS, Flutter 3.50.1 / Dart 3.14.0.

| Vérification | Résultat | Portée |
|---|---|---|
| `cd ui && flutter pub get` | ✅ OK (4 mises à jour signalées, sans changement de contraintes) | Résolution de `integration_test` SDK, `pubspec.lock` mis à jour |
| `cd ui && flutter analyze` | ✅ `No issues found!` | Analyse statique de l'application **et** du nouveau test d'intégration |
| `cd ui && flutter test` (suite hôte existante) | ✅ 276 réussis, 6 ignorés (`All tests passed!`) | Tests hôtes MockSession/UI/FFI |
| `cd ui && flutter test integration_test/m9_android_test.dart` | ✅ 4 tests réussis (≈ 16 s) | **Exécuté sur macOS hôte, pas sur Android** : le build macOS est lancé, le cœur Rust 0.7.0 est actif, `getStorageDir` est ignoré par la garde `Platform.isAndroid` (canal Android absent sur macOS) |
| `bash -n tools/android_*.sh` et `--help` | ✅ OK pour les 4 scripts | Syntaxe et aide CLI |
| Validation YAML de `.github/workflows/ci.yml` | ✅ OK (`YAML OK`) | Structure du workflow ; le job CI lui-même n'a pas été exécuté ici |
| Smoke-test des scripts avec un faux `adb` et des sorties synthétiques | ✅ JSON `metrics.json` et `soak-summary.json` valides, garde-fous de parsing | **Sans valeur de mesure** : vérifie seulement le parsing et la génération de rapports hors appareil |

### Non exécuté / limites hôte

- **Aucune mesure Android réelle** : pas d'appareil connecté (`adb devices` vide
  au démarrage de la session) et pas de build/installation APK ni de boot
  d'émulateur dans ce lot. Les AVD locaux (`pixelity-m2`, `codide-test`) et le
  SDK Android (`/opt/homebrew/share/android-commandlinetools`) sont présents
  sur la machine, mais aucune valeur de cold start, frames, mémoire, APK ou
  soak n'est produite ici.
- **Pas de preuve du critère 0 crash sur 8 h** : le script existe et a été
  validé syntaxiquement/logiquement, mais la campagne 8 h reste à lancer sur
  tablette/émulateur.
- **Doubles de test** : les parcours UI déterministes utilisent `MockSession`
  et un double `PlatformIo` ; le test de démarrage réel exerce
  `createAppSession()` (Rust ou repli) et, sur Android uniquement,
  `getStorageDir`. Les sélecteurs SAF (`pickDocument`, `saveDocument`) et la
  feuille de partage système ne sont pas automatisés (interaction système) ;
  la reprise WAL réelle est couverte par les tests Rust/FFI hôtes, pas par ce
  test d'intégration (qui vérifie la configuration du stockage et la bannière).
- **Rotation** : simulée par changement de dimensions dans le test d'intégration
  et réelle via `adb settings put system user_rotation` dans le soak ; pas de
  test de rotation pendant une session d'intégration Android réelle dans ce lot.
- **GPU / zéro-copie** : cette instrumentation ne pilote pas de scénario 12 MP
  ni d'assertion backend ; la campagne `FOLD8.md` vérifie `backend=gpu`,
  `fallback=false`, `zero_copy=true` et l'absence d'erreur JNI/zéro-copie.
- **CI** : le job `android-instrumented` n'a pas tourné sur GitHub Actions ici ;
  seule la validité YAML et la syntaxe des scripts sont vérifiées localement.
