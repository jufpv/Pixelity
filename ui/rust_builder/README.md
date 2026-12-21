# Glue de build Rust pour Flutter

Ce dossier est un plugin Flutter FFI minimal (cargokit vendorisé) qui compile
`core/pixelity-ffi` et embarque `libpixelity_ffi` dans l'application. Il est généré
à partir du scaffold validé de `flutter_rust_bridge` puis adapté :

- Android : `cargokit { manifestDir = "../../../core/pixelity-ffi"; ... }`
- iOS/macOS : `cargokit/build_pod.sh ../../../core/pixelity-ffi pixelity_ffi`
- Linux/Windows : `apply_cargokit(... ../../../core/pixelity-ffi pixelity_ffi "")`

Ne pas régénérer avec `flutter_rust_bridge_codegen integrate` : cela écraserait
ces adaptations.

## Correctif cargokit (noms de package à tiret)

Le package Cargo s'appelle `pixelity-ffi` (convention du workspace) alors que les
artefacts produits s'appellent `libpixelity_ffi.so` / `libpixelity_ffi.a`
(underscore). Cargokit comparait le nom de package brut aux fichiers produits :

- **Android** : aucun artefact trouvé, l'APK se construisait sans la bibliothèque
  Rust. Correctif dans `cargokit/build_tool/lib/src/artifacts_provider.dart`
  (`libraryName.replaceAll('-', '_')`).
- **macOS/iOS** : la bibliothèque statique était copiée sous
  `libpixelity-ffi.a` alors que le podspec force-load `libpixelity_ffi.a`, d'où un
  échec de link. Correctif dans `cargokit/build_tool/lib/src/build_pod.dart`
  (même normalisation de `libName`).

Les deux corrections sont locales et à reporter lors d'une mise à jour de
cargokit.

Tests de non-régression :

```bash
# Android : la lib doit être dans l'APK
unzip -l ui/build/app/outputs/flutter-apk/app-debug.apk | grep libpixelity_ffi

# macOS : le build doit linker puis charger le cœur
cd ui && flutter build macos --debug
./build/macos/Build/Products/Debug/pixelity.app/Contents/MacOS/pixelity
# attendu dans la sortie : « Cœur Rust actif — contrat 0.2.0 »
```

