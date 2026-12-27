import 'package:material_ui/material_ui.dart';

/// Correspondance stable entre les noms d'icônes du cœur Rust et les
/// `IconData` de Flutter.
///
/// Le cœur ne connaît que des noms (`folder_open`, `crop`…) ; ce module est le
/// seul endroit où ils sont résolus. Le repli est `Icons.circle` / `circle`.
const Map<String, IconData> _iconsByName = {
  'folder_open': Icons.folder_open,
  'crop': Icons.crop,
  'thermostat': Icons.thermostat,
  'gradient': Icons.gradient,
  'brush': Icons.brush,
  'visibility': Icons.visibility,
  'layers_outlined': Icons.layers_outlined,
  'edit_outlined': Icons.edit_outlined,
  'add': Icons.add,
  'copy': Icons.copy,
  'delete_outline': Icons.delete_outline,
  'create_new_folder_outlined': Icons.create_new_folder_outlined,
  'masks_outlined': Icons.masks_outlined,
  'swap_vert': Icons.swap_vert,
  'tune': Icons.tune,
  'add_box_outlined': Icons.add_box_outlined,
  'circle': Icons.circle,
  'file_download_outlined': Icons.file_download_outlined,
  'file_upload_outlined': Icons.file_upload_outlined,
  'category_outlined': Icons.category_outlined,
  'auto_awesome': Icons.auto_awesome,
  'crop_square': Icons.crop_square,
  'invert_colors': Icons.invert_colors,
  'open_with': Icons.open_with,
  'flip': Icons.flip,
  'rotate_90_degrees_cw': Icons.rotate_90_degrees_cw,
  'restart_alt': Icons.restart_alt,
  'masks': Icons.masks,
  'merge_type': Icons.merge_type,
  'details': Icons.details,
  'blur_circular': Icons.blur_circular,
  'blur_on': Icons.blur_on,
  'exposure': Icons.exposure,
  'cleaning_services_outlined': Icons.cleaning_services_outlined,
  'format_color_fill': Icons.format_color_fill,
  'timeline': Icons.timeline,
  'rounded_corner': Icons.rounded_corner,
  'photo_outlined': Icons.photo_outlined,
};

final Map<IconData, String> _namesByIcon = {
  for (final entry in _iconsByName.entries) entry.value: entry.key,
};

/// Icône stable utilisée quand un nom est inconnu.
const IconData _fallbackIcon = Icons.circle;

/// Nom stable utilisé quand une icône est inconnue.
const String _fallbackIconName = 'circle';

/// Résout un nom stable du cœur en icône Flutter.
IconData iconFromName(String name) => _iconsByName[name] ?? _fallbackIcon;

/// Convertit une icône Flutter en nom stable pour le cœur.
String iconName(IconData icon) => _namesByIcon[icon] ?? _fallbackIconName;
