import 'package:material_ui/material_ui.dart';

/// État et helpers partagés des navigateurs de catalogue (Effets, Réglages) :
/// recherche insensible aux accents, catégorie sélectionnée et filtrage.
class CatalogBrowserController {
  String category = 'Toutes';
  String query = '';
  final TextEditingController searchController = TextEditingController();

  void dispose() {
    searchController.dispose();
  }

  void reset() {
    category = 'Toutes';
    query = '';
    searchController.clear();
  }

  void clearQuery() {
    query = '';
    searchController.clear();
  }

  bool matches({
    required String name,
    required String category,
    String summary = '',
  }) {
    final byCategory = this.category == 'Toutes' || category == this.category;
    if (!byCategory) return false;
    final q = foldForSearch(query.trim());
    if (q.isEmpty) return true;
    return foldForSearch(name).contains(q) ||
        foldForSearch(summary).contains(q);
  }
}

/// Catégories ordonnées d'un catalogue, préfixées par « Toutes ».
List<String> catalogCategories(Iterable<String> categories) => [
  'Toutes',
  ...{for (final category in categories) category},
];

const Map<String, String> _foldMap = {
  'à': 'a',
  'á': 'a',
  'â': 'a',
  'ä': 'a',
  'ã': 'a',
  'å': 'a',
  'æ': 'ae',
  'ç': 'c',
  'è': 'e',
  'é': 'e',
  'ê': 'e',
  'ë': 'e',
  'ì': 'i',
  'í': 'i',
  'î': 'i',
  'ï': 'i',
  'ñ': 'n',
  'ò': 'o',
  'ó': 'o',
  'ô': 'o',
  'ö': 'o',
  'õ': 'o',
  'œ': 'oe',
  'ù': 'u',
  'ú': 'u',
  'û': 'u',
  'ü': 'u',
  'ý': 'y',
  'ÿ': 'y',
};

/// Minuscule et sans accents, pour une recherche tolérante.
///
/// Les libellés du catalogue sont repliés de nombreuses fois pendant une
/// frappe : un cache borné évite les allocations répétées.
final Map<String, String> _foldCache = <String, String>{};

String foldForSearch(String value) {
  final cached = _foldCache[value];
  if (cached != null) return cached;
  final buffer = StringBuffer();
  for (final rune in value.toLowerCase().runes) {
    final ch = String.fromCharCode(rune);
    buffer.write(_foldMap[ch] ?? ch);
  }
  final folded = buffer.toString();
  if (_foldCache.length >= 512) _foldCache.clear();
  _foldCache[value] = folded;
  return folded;
}
