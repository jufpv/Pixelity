/// Correspondance entre le nom affiché d'un projet et son nom de fichier.
///
/// Le nom du projet correspond exactement au nom du fichier sans son extension
/// native (`.pixelity` ou `.imgn`), sans transformation des espaces ou des
/// underscores.
library;

const List<String> _nativeExtensions = ['.pixelity', '.imgn'];

/// Nom de projet déduit d'un nom de fichier (extension native retirée).
String projectNameFromFileName(String fileName) {
  var base = fileName.replaceAll('\\', '/').split('/').last.trim();
  final lower = base.toLowerCase();
  for (final extension in _nativeExtensions) {
    if (lower.endsWith(extension)) {
      base = base.substring(0, base.length - extension.length);
      break;
    }
  }
  return base.isEmpty ? 'document' : base;
}

/// Nom de fichier `.pixelity` proposé pour un nom de projet.
String fileNameForProject(String projectName, {String extension = 'pixelity'}) {
  var base = projectName.trim();
  base = base.replaceAll(RegExp(r'[\\/:*?"<>|]'), '_');
  if (base.isEmpty || base == '.' || base == '..') base = 'document';
  return '$base.$extension';
}
