import 'package:material_ui/material_ui.dart';

/// Représentation `#RRGGBB` (sans alpha) d'une couleur.
String hexOf(Color color) =>
    '#${color.toARGB32().toRadixString(16).padLeft(8, '0').substring(2).toUpperCase()}';
