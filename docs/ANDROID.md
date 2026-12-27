# Android — build et signature

Cible actuelle : `fr.dynatech.pixelity`, `minSdk 24` (Android 7.0), `targetSdk 36`, Flutter 3.50.

L'application est distribuée aux utilisateurs sur
[Google Play](https://play.google.com/store/apps/details?id=fr.dynatech.pixelity).
Les sections ci-dessous concernent le développement et la publication d'artefacts signés.

## Prérequis (machine de build)

```bash
brew install openjdk@17
brew install --cask android-commandlinetools

export JAVA_HOME="$(brew --prefix openjdk@17)/libexec/openjdk.jdk/Contents/Home"
export ANDROID_HOME="$(brew --prefix android-commandlinetools)"

flutter config --jdk-dir="$JAVA_HOME" --android-sdk="$ANDROID_HOME"

yes | sdkmanager --sdk_root="$ANDROID_HOME" --licenses
yes | sdkmanager --sdk_root="$ANDROID_HOME" \
  "platform-tools" "platforms;android-36" "build-tools;36.0.0" "ndk;28.2.13676358"
```

Vérification : `flutter doctor` doit afficher `[✓] Android toolchain`.

Le script [`tools/build_apk.sh`](../tools/build_apk.sh) retrouve ces chemins tout seul.

## Signature de release

| Élément | Valeur |
|---|---|
| Keystore | `ui/android/app/upload-keystore.jks` (non versionné) |
| Propriétés | `ui/android/key.properties` (non versionné, `chmod 600`) |
| Alias | `pixelity` |
| Clé | RSA 4096, SHA384withRSA, validité 10 000 jours (jusqu'en 2054) |
| DN | `CN=Pixelity, OU=Mobile, O=Pixelity, L=Paris, ST=Ile-de-France, C=FR` |
| Empreinte cert. SHA-256 | `10:df:5c:76:2a:16:d6:dc:0c:31:98:c9:3d:3d:59:f4:e9:de:f2:06:a3:d3:4a:9c:14:8a:bc:ea:01:a8:71:1d` |
| Schémas | APK Signature Scheme **v2 + v3** (v1 désactivé par AGP car `minSdk 24`) |

`ui/android/app/build.gradle.kts` lit `key.properties` via `rootProject.file(...)` ; si le fichier
est absent, le build retombe sur la clé de debug (CI sans secrets). Les contributeurs qui
construisent depuis les sources n'ont pas besoin de la clé de publication : la signature de
debug suffit pour installer et tester l'application localement.

```properties
# ui/android/key.properties — NE JAMAIS COMMITTER
storePassword=…
keyPassword=…
keyAlias=pixelity
storeFile=app/upload-keystore.jks
```

> ⚠️ **Sauvegarder le keystore et les mots de passe hors du dépôt** (gestionnaire de secrets + copie
> hors ligne). Sans eux, plus aucune mise à jour de l'application n'est possible sous le même
> `applicationId` (obligation de publier un nouveau paquet).

Changer de clé plus tard implique une nouvelle identité d'application ou l'usage de
`apksigner rotate`/Play App Signing.

## Construire

```bash
cd ui
flutter build apk --release                 # universel (toutes ABIs)
flutter build apk --release --split-per-abi # arm64-v8a, armeabi-v7a, x86_64
flutter build appbundle --release           # .aab pour le Play Store
```

Sorties : `ui/build/app/outputs/flutter-apk/` et `ui/build/app/outputs/bundle/release/`.
Le script [`tools/build_apk.sh`](../tools/build_apk.sh) copie les artefacts dans `dist/` sous
le nom `pixelity-<version>-…` (version lue dans `ui/pubspec.yaml`).

| Artefact | Taille | Usage |
|---|---|---|
| `pixelity-0.8.308+359-arm64-v8a-release.apk` | ≈ 51 Mo | appareils récents (recommandé) |
| `pixelity-0.8.308+359-armeabi-v7a-release.apk` | ≈ 46 Mo | appareils 32 bits |
| `pixelity-0.8.308+359-x86_64-release.apk` | ≈ 55 Mo | émulateurs x86_64 |
| `pixelity-0.8.308+359-release.aab` | ≈ 136 Mo | bundle pour le Play Store |

Un build universel (`./tools/build_apk.sh`) produit également
`pixelity-<version>-universal-release.apk` (toutes ABIs).

Les APK et leurs sommes sont déposés dans `dist/` (non versionné, voir `.gitignore`).

## Vérifier la signature

```bash
APKSIGNER="$ANDROID_HOME/build-tools/36.0.0/apksigner"
"$APKSIGNER" verify --verbose --print-certs dist/pixelity-0.8.308+359-arm64-v8a-release.apk
shasum -a 256 -c dist/SHA256SUMS
```

Attendu : `Verifies`, `Verified using v2 scheme: true`, `v3 scheme: true`, un seul signataire,
empreinte SHA-256 égale à celle du tableau.

## Installer

```bash
adb install -r "dist/pixelity-0.8.308+359-arm64-v8a-release.apk"
```

Ou transfert manuel : autoriser l'installation depuis une source inconnue, ouvrir le fichier.

## Notes

- **Fichiers et SAF** : l'ouverture et la création de documents passent par
  `ACTION_OPEN_DOCUMENT` / `ACTION_CREATE_DOCUMENT` avec conservation de la
  permission persistante (`takePersistableUriPermission`). Un projet enregistré
  conserve son URI système et « Enregistrer » réécrit directement ce fichier ;
  « Enregistrer sous » redemande toujours un emplacement (désactivé pour un
  projet temporaire). Pour remplacer un fichier existant, sélectionner ce
  fichier dans DocumentsUI : la confirmation d'écrasement système s'affiche
  puis son URI est réécrite (filtre MIME élargi pour garder les fichiers
  `.pixelity` sélectionnables). Les récents enregistrés ne contiennent que leur
  emplacement ; les projets non enregistrés restent dans le stockage interne
  avec un avertissement et sont supprimés des récents s'ils sont abandonnés.
  Le nom du projet suit exactement le nom réel du fichier à l'enregistrement
  et à la réouverture ; l'action Renommer met à jour le nom du projet et le
  nom du fichier système associé.
- `flutter build apk` produit un build **release** optimisé (Icônes Material tree-shakées).
- Pas encore de R8/minification (`isMinifyEnabled = false`) : à activer quand le code Kotlin/Dart
  sera stabilisé, en testant les réflexions des plugins.
- Depuis M2, tout build Android compile `core/pixelity-ffi` via cargokit et embarque
  `libpixelity_ffi.so` (arm64 + x64 en debug ; les ABI demandées en release). La feature
  Cargo `gpu` est active par défaut (`default = ["gpu"]`) et le build embarque `wgpu`.
  Sur Android, le mode est **strict GPU + zéro-copie** : `MainActivity` enregistre
  `ZeroCopyTexturePlugin`, la surface est présentée directement par `wgpu::Surface` et
  l'absence de GPU, de bibliothèque native ou de surface zéro-copie affiche un écran
  bloquant explicite au démarrage ou dans le canevas, sans repli readback/CPU. L'extra
  `pixelity_zero_copy=false` est ignoré et journalisé ; `--es pixelity_renderer cpu` est
  refusé par le démarrage strict.
- Vérification rapide de l'empaquetage : `unzip -l <apk> | grep libpixelity_ffi` doit lister
  `lib/arm64-v8a/libpixelity_ffi.so` (et `x86_64` en debug). Si absent, vérifier le correctif
  cargokit décrit dans `ui/rust_builder/README.md` (normalisation des noms à tiret).
- La taille augmente avec le cœur Rust et les futurs adaptateurs ; mesure M2 : APK release
  arm64 seul de **20 Mo** (dont 716 Ko de `libpixelity_ffi.so`), sous le budget de 45 Mo du
  budgets de performance. L'APK debug universel (arm64 + x86_64) mesure **166 Mo** (165 543 625 octets,
  artefact du 2026-12-14) et n'est pas représentatif.
- En cas d'installation refusée pour signature différente : désinstaller l'ancienne version de
  debug (`adb uninstall fr.dynatech.pixelity`) avant d'installer la release.
- Vérification du renderer au démarrage : `adb logcat | grep PIXELITY_RENDERER` doit montrer
  `backend=gpu`, `fallback=false` et `zero_copy=true` sur un appareil compatible ; le résumé
  est aussi visible dans Préférences → À propos → Rendu.
