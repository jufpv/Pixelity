import 'package:material_ui/material_ui.dart';

/// Icône d'une catégorie de réglage (partagée entre la liste et les tuiles).
IconData adjustmentCategoryIcon(String category) => switch (category) {
      'Lumière et couleur' => Icons.wb_sunny_outlined,
      'Couleur' => Icons.palette_outlined,
      'Détail' => Icons.details_outlined,
      'Automatique' => Icons.auto_awesome,
      _ => Icons.tune,
    };

/// Icône d'une catégorie d'effet (partagée entre le navigateur et les cartes).
IconData effectCategoryIcon(String category) => switch (category) {
      'Flou' => Icons.blur_on,
      'Distorsion' => Icons.waves,
      'Netteté' => Icons.details,
      'Couleur' => Icons.palette_outlined,
      'Tuilage' => Icons.grid_view,
      'Stylisation' => Icons.brush,
      'Demi-teintes' => Icons.apps,
      'Générateurs' => Icons.auto_awesome_mosaic,
      'Autres' => Icons.auto_fix_high,
      _ => Icons.auto_awesome,
    };
