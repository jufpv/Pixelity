/// Métadonnées affichées par l'interface.
///
/// La version est également portée par `pubspec.yaml` ; ce fichier est la
/// source unique pour l'affichage (pied de page, à propos).
library;

const String appName = 'Pixelity';
// Version affichée simplifiée : `ui/pubspec.yaml` porte la forme semver
// `0.389.0+389` (patch 0 + versionCode Android croissant) et l'interface
// n'affiche que `0.389`.
const String appVersion = '0.390';
const String appTagline = 'Éditeur d\'images par calques';
const String projectNotice = 'Pixelity — éditeur d\'images par calques.';
