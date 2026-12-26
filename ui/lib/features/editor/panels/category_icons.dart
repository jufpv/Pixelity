import 'package:material_ui/material_ui.dart';

import '../../../domain/controls.dart';

/// Icône d'une catégorie de réglage (partagée entre la liste et les tuiles).
IconData adjustmentCategoryIcon(String category) => switch (category) {
  'Lumière et couleur' => Icons.wb_sunny_outlined,
  'Couleur' => Icons.palette_outlined,
  'Détail' => Icons.details_outlined,
  'Automatique' => Icons.auto_awesome,
  _ => Icons.tune,
};

/// Icône propre à un réglage, partagée entre la bibliothèque et le détail du
/// panneau Réglages.
IconData adjustmentIcon(AdjustmentSpec spec) => switch (spec.id) {
  'exposure' => Icons.exposure,
  'whiteBalance' => Icons.thermostat,
  'levels' => Icons.bar_chart,
  'curves' => Icons.show_chart,
  'clarity' => Icons.auto_fix_high,
  'hsl' => Icons.color_lens_outlined,
  'vibrance' => Icons.palette_outlined,
  'colorBalance' => Icons.tune,
  'channelMixer' => Icons.gradient,
  'monochrome' => Icons.filter_b_and_w,
  'colorReplace' => Icons.colorize,
  'invert' => Icons.invert_colors,
  'posterize' => Icons.tonality,
  'threshold' => Icons.contrast,
  'lut' => Icons.style_outlined,
  'sharpen' => Icons.details,
  'denoise' => Icons.blur_on,
  'deband' => Icons.blur_linear,
  'colorMatch' => Icons.compare,
  'superResolution' => Icons.zoom_in,
  _ => adjustmentCategoryIcon(spec.category),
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
