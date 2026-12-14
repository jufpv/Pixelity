# Glue de build Rust pour Flutter

Ce dossier est un plugin Flutter FFI minimal (cargokit vendorisé) qui compile
`core/imagin-ffi` et embarque `libimagin_ffi` dans l'application. Il est généré
à partir du scaffold validé de `flutter_rust_bridge` puis adapté :

- Android : `cargokit { manifestDir = "../../../core/imagin-ffi"; ... }`
- iOS/macOS : `cargokit/build_pod.sh ../../../core/imagin-ffi imagin_ffi`
- Linux/Windows : `apply_cargokit(... ../../../core/imagin-ffi imagin_ffi "")`

Ne pas régénérer avec `flutter_rust_bridge_codegen integrate` : cela écraserait
ces adaptations.

## Correctif cargokit (noms de package à tiret)

Le package Cargo s'appelle `imagin-ffi` (convention du workspace) alors que le
binaire produit s'appelle `libimagin_ffi.so` (underscore). Cargokit comparait le
nom de package brut aux fichiers produits et ne trouvait donc aucun artefact :
l'APK se construisait sans la bibliothèque Rust. Le correctif est une
normalisation d'une ligne dans `cargokit/build_tool/lib/src/artifacts_provider.dart`
(`libraryName.replaceAll('-', '_')`).

Conséquence : lors d'une mise à jour de cargokit, vérifier que ce correctif est
toujours présent, sinon l'APK ne contiendra pas `libimagin_ffi.so`. Le test de
non-régression est simple :

```bash
unzip -l ui/build/app/outputs/flutter-apk/app-debug.apk | grep libimagin_ffi
```

