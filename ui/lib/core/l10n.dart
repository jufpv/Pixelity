import 'package:material_ui/material_ui.dart';

/// Chaînes FR/EN minimales et structurées d'ImagIN.
///
/// L'application n'embarque pas encore de catalogue ARB : ce module fournit
/// une table clé → libellé, avec le français comme langue de repli. Les
/// écrans dérivent les chaînes de `session.language` et publient la table via
/// [AppStringsScope] pour les widgets partagés (en-têtes, feuilles, toasts).
class AppStrings {
  const AppStrings(this.language);

  final String language;

  static const String french = 'Français';
  static const String english = 'English';

  static const AppStrings fr = AppStrings(french);
  static const AppStrings en = AppStrings(english);

  static AppStrings forLanguage(String language) {
    final normalized = language.trim().toLowerCase();
    if (normalized == 'en' ||
        normalized == 'english' ||
        normalized.startsWith('en-') ||
        normalized.startsWith('en_')) {
      return en;
    }
    return fr;
  }

  bool get isEnglish => forLanguage(language) == en;

  /// Chaînes de la portée [AppStringsScope] la plus proche (français sinon).
  static AppStrings of(BuildContext context) => AppStringsScope.of(context);

  String t(String key) {
    final table = isEnglish ? _en : _fr;
    return table[key] ?? _fr[key] ?? key;
  }

  static const Map<String, String> _fr = {
    'close': 'Fermer',
    'back': 'Retour',
    'apply': 'Appliquer',
    'reset': 'Réinitialiser',
    'settings': 'Réglages',
    'effects': 'Effets',
    'layers': 'Calques',
    'backToDocuments': 'Retour aux documents',
    'undo': 'Annuler',
    'undoLong': 'Annuler · appui long : historique',
    'redo': 'Rétablir',
    'more': 'Plus',
    'zoom': 'Zoom',
    'zoomIn': 'Zoom avant',
    'zoomOut': 'Zoom arrière',
    'fitToScreen': 'Ajuster à l\'écran',
    'noDocument': 'Aucun document ouvert',
    'resetToolSettings': 'Réinitialiser les réglages',
    'propertiesTitle': 'Propriétés du document',
    'propName': 'Nom',
    'propDimensions': 'Dimensions',
    'propResolution': 'Résolution',
    'propProfile': 'Profil',
    'propDepth': 'Profondeur',
    'propLayers': 'Calques',
    'propAdjustments': 'Réglages appliqués',
    'propHistory': 'États d\'historique',
    'propNativeFormat': 'Format natif',
    'workspaceTitle': 'Espace de travail',
    'workspaceSubtitle': 'Disposition des panneaux',
    'moreTitle': 'Plus',
    'moreSubtitle': 'Document, affichage et préférences',
    'moreExport': 'Exporter le document',
    'moreExportHint': 'PNG, JPEG, WebP, TIFF ou destination',
    'moreSave': 'Enregistrer (.imgn)',
    'moreSaveHint': 'Conteneur natif',
    'moreShare': 'Partager (PNG)',
    'moreShareHint': 'Feuille de partage système',
    'moreProperties': 'Propriétés du document',
    'moreWorkspace': 'Espace de travail',
    'moreRulers': 'Règles',
    'moreGrid': 'Grille',
    'moreGuides': 'Repères',
    'moreSnap': 'Magnétisme',
    'shownF': 'Affichées',
    'hiddenF': 'Masquées',
    'shownM': 'Affichés',
    'hiddenM': 'Masqués',
    'enabled': 'Activé',
    'disabled': 'Désactivé',
    'moreText': 'Texte et typographie',
    'moreTextHint': 'Police, corps, texte sur tracé',
    'moreStyles': 'Styles de calque',
    'moreStylesHint': 'Contour, ombre portée, remplissage',
    'moreAuto': 'Actions automatiques',
    'moreAutoHint':
        'Amélioration, détourage, recadrage, super-résolution',
    'morePreferences': 'Préférences',
    'moreCloseDoc': 'Fermer le document',
    'saveImpossible': 'Impossible d\'enregistrer le document',
    'saveCancelled': 'Enregistrement annulé',
    'savedOk': 'Document enregistré',
    'saveError': 'Enregistrement impossible : {error}',
    'exportPngImpossible': 'Export PNG impossible',
    'sharedOk': '{name} partagé',
    'shareCancelled': 'Partage annulé',
    'shareError': 'Partage impossible : {error}',
    'search': 'Rechercher',
    'preferences': 'Préférences',
    'preferencesSubtitle': 'Comportement de l\'éditeur et de l\'interface',
    'recent': 'Récents',
    'import': 'Importer',
    'templates': 'Modèles et mockups',
    'templatesHint': 'Modèles livrés avec l\'app',
    'newDocument': 'Nouveau document',
    'newDocumentSubtitle':
        'Photo, réseaux sociaux, impression ou écran',
    'noDocumentWorkspace': 'aucun document',
    'recoveredTitle': 'Session récupérée',
    'recoveredMessage':
        'Le document en cours a été restauré depuis l\'autosave locale.',
    'imported': '{name} importé',
    'importFailed': 'Impossible d\'ouvrir {name}',
    'sectionGeneral': 'Général',
    'sectionEditing': 'Édition',
    'sectionCanvas': 'Canevas et repères',
    'sectionWorkspace': 'Espace de travail',
    'sectionStorage': 'Stockage',
    'sectionAbout': 'À propos',
    'settingTheme': 'Thème',
    'settingLanguage': 'Langue',
    'settingAutosave': 'Sauvegarde automatique',
    'settingAutosaveHint': 'Journal de reprise après fermeture brutale',
    'settingAutosaveInterval': 'Intervalle de sauvegarde',
    'settingUndoDepth': 'Profondeur d\'annulation',
    'settingUndoDepthValue': '{n} états',
    'settingInterpolation': 'Interpolation d\'affichage',
    'settingBrushCursor': 'Curseur pinceau visible',
    'settingBrushCursorHint': 'Cercle de taille sur le canevas',
    'settingRulers': 'Règles',
    'settingGrid': 'Grille',
    'settingGuides': 'Repères',
    'settingSnap': 'Magnétisme',
    'settingToolRail': 'Position de la barre d\'outils',
    'settingCompactPanels': 'Panneaux compacts',
    'settingCompactPanelsHint': 'Densité d\'information réduite',
    'settingWorkingFolder': 'Dossier de travail',
    'settingWorkingFolderHint': 'Stockage interne de l\'application',
    'settingPreviewCache': 'Cache des aperçus',
    'settingPreviewCacheHint':
        'À recalculer si les vignettes semblent obsolètes',
    'settingImportExport': 'Importer / exporter les préférences',
    'settingsAboutNotice':
        'ImagIN est un projet indépendant, non affilié à Apple. '
        'Aucun code, asset ou format propriétaire n\'est utilisé.',
    'themeDark': 'Sombre',
    'themeLight': 'Clair',
    'themeSystem': 'Système',
    'interpNearest': 'Plus proche voisin',
    'interpBilinear': 'Bilinéaire',
    'interpBicubic': 'Bicubique',
    'interpLanczos': 'Lanczos',
    'railLeft': 'Gauche',
    'railRight': 'Droite',
    'newDocTitle': 'Nouveau document',
    'newDocSubtitle': 'Taille, résolution et profil',
    'newDocName': 'Nom',
    'newDocDimensions': 'Dimensions',
    'newDocWidth': 'Largeur',
    'newDocHeight': 'Hauteur',
    'newDocResolution': 'Résolution',
    'newDocProfile': 'Profil colorimétrique',
    'newDocDepth': 'Profondeur',
    'newDocBackground': 'Fond',
    'newDocCreate': 'Créer le document',
    'catPhoto': 'Photo',
    'catSocial': 'Réseaux',
    'catPrint': 'Impression',
    'catScreen': 'Écran',
    'exportTitle': 'Exporter',
    'exportFormat': 'Format',
    'exportQuality': 'Qualité',
    'exportScale': 'Échelle',
    'exportSizePreset': 'Préréglage de taille',
    'exportProfile': 'Profil colorimétrique',
    'exportKeepMetadata': 'Conserver les métadonnées',
    'exportMetadataHint': 'EXIF, XMP, position GPS',
    'exportKeepTransparency': 'Conserver la transparence',
    'exportTransparencyHint': 'Fond alpha',
    'exportDestination': 'Destination',
    'exportSaveDevice': 'Enregistrer sur l\'appareil',
    'exportSaveDeviceHint': 'Fichier exporté via le stockage système',
    'exportShareOther': 'Partager vers une autre application',
    'exportShareOtherHint': 'Feuille de partage système',
    'exportCopy': 'Copier dans le presse-papiers',
    'exportCopyHint': 'Non disponible en M6 (V1)',
    'exportBusy': 'Export en cours…',
    'exportSubmit': 'Exporter · {estimate}',
    'cropValidate': 'Valider le recadrage',
    'panelClose': 'Fermer',
  };

  static const Map<String, String> _en = {
    'close': 'Close',
    'back': 'Back',
    'apply': 'Apply',
    'reset': 'Reset',
    'settings': 'Adjustments',
    'effects': 'Effects',
    'layers': 'Layers',
    'backToDocuments': 'Back to documents',
    'undo': 'Undo',
    'undoLong': 'Undo · long press: history',
    'redo': 'Redo',
    'more': 'More',
    'zoom': 'Zoom',
    'zoomIn': 'Zoom in',
    'zoomOut': 'Zoom out',
    'fitToScreen': 'Fit to screen',
    'noDocument': 'No document open',
    'resetToolSettings': 'Reset tool settings',
    'propertiesTitle': 'Document properties',
    'propName': 'Name',
    'propDimensions': 'Dimensions',
    'propResolution': 'Resolution',
    'propProfile': 'Profile',
    'propDepth': 'Depth',
    'propLayers': 'Layers',
    'propAdjustments': 'Applied adjustments',
    'propHistory': 'History states',
    'propNativeFormat': 'Native format',
    'workspaceTitle': 'Workspace',
    'workspaceSubtitle': 'Panel layout',
    'moreTitle': 'More',
    'moreSubtitle': 'Document, view and preferences',
    'moreExport': 'Export document',
    'moreExportHint': 'PNG, JPEG, WebP, TIFF or destination',
    'moreSave': 'Save (.imgn)',
    'moreSaveHint': 'Native container',
    'moreShare': 'Share (PNG)',
    'moreShareHint': 'System share sheet',
    'moreProperties': 'Document properties',
    'moreWorkspace': 'Workspace',
    'moreRulers': 'Rulers',
    'moreGrid': 'Grid',
    'moreGuides': 'Guides',
    'moreSnap': 'Snap',
    'shownF': 'Shown',
    'hiddenF': 'Hidden',
    'shownM': 'Shown',
    'hiddenM': 'Hidden',
    'enabled': 'Enabled',
    'disabled': 'Disabled',
    'moreText': 'Text and typography',
    'moreTextHint': 'Font, size, text on path',
    'moreStyles': 'Layer styles',
    'moreStylesHint': 'Stroke, drop shadow, fill',
    'moreAuto': 'Automatic actions',
    'moreAutoHint': 'Enhancement, background removal, crop, super-resolution',
    'morePreferences': 'Preferences',
    'moreCloseDoc': 'Close document',
    'saveImpossible': 'Unable to save the document',
    'saveCancelled': 'Save cancelled',
    'savedOk': 'Document saved',
    'saveError': 'Unable to save: {error}',
    'exportPngImpossible': 'PNG export failed',
    'sharedOk': '{name} shared',
    'shareCancelled': 'Share cancelled',
    'shareError': 'Unable to share: {error}',
    'search': 'Search',
    'preferences': 'Preferences',
    'preferencesSubtitle': 'Editor and interface behaviour',
    'recent': 'Recent',
    'import': 'Import',
    'templates': 'Templates and mockups',
    'templatesHint': 'Templates bundled with the app',
    'newDocument': 'New document',
    'newDocumentSubtitle': 'Photo, social media, print or screen',
    'noDocumentWorkspace': 'no document',
    'recoveredTitle': 'Session recovered',
    'recoveredMessage':
        'The current document was restored from the local autosave.',
    'imported': '{name} imported',
    'importFailed': 'Unable to open {name}',
    'sectionGeneral': 'General',
    'sectionEditing': 'Editing',
    'sectionCanvas': 'Canvas and guides',
    'sectionWorkspace': 'Workspace',
    'sectionStorage': 'Storage',
    'sectionAbout': 'About',
    'settingTheme': 'Theme',
    'settingLanguage': 'Language',
    'settingAutosave': 'Autosave',
    'settingAutosaveHint': 'Recovery log after an abrupt close',
    'settingAutosaveInterval': 'Autosave interval',
    'settingUndoDepth': 'Undo depth',
    'settingUndoDepthValue': '{n} states',
    'settingInterpolation': 'Display interpolation',
    'settingBrushCursor': 'Show brush cursor',
    'settingBrushCursorHint': 'Size circle on the canvas',
    'settingRulers': 'Rulers',
    'settingGrid': 'Grid',
    'settingGuides': 'Guides',
    'settingSnap': 'Snap',
    'settingToolRail': 'Toolbar position',
    'settingCompactPanels': 'Compact panels',
    'settingCompactPanelsHint': 'Reduced information density',
    'settingWorkingFolder': 'Working folder',
    'settingWorkingFolderHint': 'Internal application storage',
    'settingPreviewCache': 'Preview cache',
    'settingPreviewCacheHint': 'Rebuild if thumbnails look stale',
    'settingImportExport': 'Import / export preferences',
    'settingsAboutNotice':
        'ImagIN is an independent project, not affiliated with Apple. '
        'No proprietary code, asset or format is used.',
    'themeDark': 'Dark',
    'themeLight': 'Light',
    'themeSystem': 'System',
    'interpNearest': 'Nearest neighbour',
    'interpBilinear': 'Bilinear',
    'interpBicubic': 'Bicubic',
    'interpLanczos': 'Lanczos',
    'railLeft': 'Left',
    'railRight': 'Right',
    'newDocTitle': 'New document',
    'newDocSubtitle': 'Size, resolution and profile',
    'newDocName': 'Name',
    'newDocDimensions': 'Dimensions',
    'newDocWidth': 'Width',
    'newDocHeight': 'Height',
    'newDocResolution': 'Resolution',
    'newDocProfile': 'Colour profile',
    'newDocDepth': 'Bit depth',
    'newDocBackground': 'Background',
    'newDocCreate': 'Create document',
    'catPhoto': 'Photo',
    'catSocial': 'Social',
    'catPrint': 'Print',
    'catScreen': 'Screen',
    'exportTitle': 'Export',
    'exportFormat': 'Format',
    'exportQuality': 'Quality',
    'exportScale': 'Scale',
    'exportSizePreset': 'Size preset',
    'exportProfile': 'Colour profile',
    'exportKeepMetadata': 'Keep metadata',
    'exportMetadataHint': 'EXIF, XMP, GPS location',
    'exportKeepTransparency': 'Keep transparency',
    'exportTransparencyHint': 'Alpha background',
    'exportDestination': 'Destination',
    'exportSaveDevice': 'Save to device',
    'exportSaveDeviceHint': 'File exported via system storage',
    'exportShareOther': 'Share to another app',
    'exportShareOtherHint': 'System share sheet',
    'exportCopy': 'Copy to clipboard',
    'exportCopyHint': 'Not available in M6 (V1)',
    'exportBusy': 'Exporting…',
    'exportSubmit': 'Export · {estimate}',
    'cropValidate': 'Validate crop',
    'panelClose': 'Close',
  };

  String format(String key, Map<String, String> args) {
    var value = t(key);
    for (final entry in args.entries) {
      value = value.replaceAll('{${entry.key}}', entry.value);
    }
    return value;
  }
}

/// Rend les chaînes courantes disponibles aux widgets partagés.
class AppStringsScope extends InheritedWidget {
  const AppStringsScope({
    super.key,
    required this.strings,
    required super.child,
  });

  final AppStrings strings;

  static AppStrings of(BuildContext context) {
    return context
            .dependOnInheritedWidgetOfExactType<AppStringsScope>()
            ?.strings ??
        AppStrings.fr;
  }

  @override
  bool updateShouldNotify(AppStringsScope oldWidget) =>
      oldWidget.strings.language != strings.language;
}
