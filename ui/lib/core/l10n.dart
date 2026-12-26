import 'package:material_ui/material_ui.dart';

/// Chaînes FR/EN minimales et structurées de Pixelity.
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
    'cancel': 'Annuler',
    'penValidate': 'Valider',
    'back': 'Retour',
    'apply': 'Appliquer',
    'reset': 'Réinitialiser',
    'settings': 'Réglages',
    'effects': 'Effets',
    'newLayer': 'Nouveau calque',
    'newLayerType': 'Type de calque',
    'layerPixel': 'Pixel',
    'layerVector': 'Vecteur',
    'layerText': 'Texte',
    'backToDocuments': 'Retour aux documents',
    'undo': 'Annuler',
    'undoLong': 'Annuler · appui long : historique',
    'redo': 'Rétablir',
    'more': 'Document',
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
    'moreTitle': 'Document',
    'moreExport': 'Exporter le document',
    'moreRename': 'Renommer',
    'moreSave': 'Enregistrer',
    'moreSaveAs': 'Enregistrer sous',
    'moreSaveAsTemporaryHint': 'Disponible après un premier enregistrement',
    'moreProperties': 'Propriétés du document',
    'moreResizeCanvas': 'Redimensionner le canvas',
    'moreRulers': 'Règles',
    'moreGrid': 'Grille',
    'moreGuides': 'Repères',
    'moreSnap': 'Magnétisme',
    'moreText': 'Texte et typographie',
    'moreStyles': 'Styles de calque',
    'moreAuto': 'Actions automatiques',
    'saveImpossible': 'Impossible d\'enregistrer le document',
    'saveCancelled': 'Enregistrement annulé',
    'savedOk': 'Document enregistré',
    'saveError': 'Enregistrement impossible : {error}',
    'saveLocationFailed': 'Écriture impossible à l\'emplacement du fichier',
    'renameDocumentTitle': 'Renommer le document',
    'documentNameLabel': 'Nom du document',
    'renameFailed': 'Impossible de renommer le fichier',
    'renameError': 'Renommage impossible : {error}',
    'renamedOk': 'Document renommé',
    'recentMissing': 'Fichier introuvable : {name}',
    'recentTemporaryWarning':
        'Non enregistré — sauvegardez pour éviter une perte',
    'unsavedTitle': 'Projet non enregistré',
    'unsavedMessage': 'Ce projet n\'est pas encore enregistré dans le stockage système. Enregistrez-le pour éviter toute perte ou supprimez-le.',
    'unsavedSave': 'Enregistrer',
    'unsavedDiscard': 'Supprimer le projet',
    'sharedOk': '{name} partagé',
    'shareCancelled': 'Partage annulé',
    'shareError': 'Partage impossible : {error}',
    'search': 'Rechercher',
    'searchHint': 'Nom du document',
    'searchNoResults': 'Aucun document récent ne correspond.',
    'preferences': 'Préférences',
    'preferencesSubtitle': 'Comportement de l\'éditeur et de l\'interface',
    'recent': 'Récents',
    'import': 'Importer',
    'openProject': 'Ouvrir',
    'newDocument': 'Nouveau document',
    'imported': '{name} importé',
    'importedLayer': '{name} importé dans le document',
    'importFailed': 'Impossible d\'ouvrir {name}',
    'psdImportConfirmTitle': 'Importer le PSD ?',
    'psdImportConfirmMessage': 'Ce PSD contient des éléments qui seront convertis de façon destructive. Le fichier PSD source ne sera pas modifié ; le document produit sera un .pixelity natif.',
    'psdImportReportTitle': 'Rapport d\'import PSD',
    'psdImportReportSummary': '{name} · {width} × {height} px · {layers} calque(s), {groups} groupe(s) · politique {policy}',
    'psdImportReportNative':
        'Aucune conversion destructive : calques importés nativement.',
    'psdImportReportSourceIntact': 'Le PSD source est resté intact ; le document produit est un .pixelity natif.',
    'psdImportConfirmConvert': 'Convertir et ouvrir',
    'psdImportCloseReport': 'Fermer',
    'psdPolicyStrict': 'Stricte',
    'psdPolicyVisual': 'Compatibilité visuelle',
    'psdPolicyAutomatic': 'Automatique',
    'importLayerFailed': 'Impossible d\'importer {name}',
    'footerRustCore': 'Interface alimentée par le cœur Rust.',
    'footerLocalSession': 'Interface alimentée par une session locale.',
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
    'settingWorkingFolderHint':
        'Stockage interne de l\'application (non modifiable)',
    'workingFolderUnavailable': 'Le dossier de travail est fixé par l\'application et ne peut pas être modifié.',
    'settingPreviewCache': 'Cache des aperçus',
    'settingPreviewCacheHint':
        'Géré automatiquement par le moteur ; aucune purge manuelle',
    'previewCacheUnavailable': 'Le cache d\'aperçus n\'est pas exposé : aucune purge manuelle n\'est disponible.',
    'settingImportExport': 'Importer / exporter les préférences',
    'settingImportExportHint': 'Non disponible dans cette version',
    'settingImportExportUnavailable': 'L\'import / export de configuration n\'est pas disponible dans cette version.',
    'settingsAboutNotice':
        'Pixelity est un éditeur d\'images par calques. '
        'Aucun code, asset ou format propriétaire n\'est utilisé.',
    'aboutEngineSummary': 'Moteur Rust · GPU wgpu actif par défaut',
    'aboutDescription':
        'Cœur Rust (architecture hexagonale) et interface Flutter. '
        'Cible Android puis macOS. Le viewport utilise wgpu (GPU actif par '
        'défaut, repli CPU automatique sur hôte) ; export et composition '
        'restent en CPU déterministe.',
    'aboutEngineLabel': 'Moteur',
    'aboutEngineValue': 'Rust · wgpu · tiny-skia · lcms2 · cosmic-text',
    'aboutRenderLabel': 'Rendu',
    'aboutInterfaceLabel': 'Interface',
    'aboutInterfaceValue': 'Flutter · Material 3',
    'aboutPaletteLabel': 'Palette et typographie',
    'aboutPaletteValue': 'créations originales du projet',
    'aboutLicenseLabel': 'Licence',
    'aboutLicenseValue': 'à définir (décision D3)',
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
    'exportCopyHint':
        'Non disponible : la copie d\'image n\'est pas prise en charge',
    'exportCopyUnavailable': 'La copie d\'image dans le presse-papiers n\'est pas prise en charge dans cette version.',
    'exportExperimentalBadge': 'Exp.',
    'exportExperimentalWarning':
        '{name} : format expérimental non pris en charge dans cette version.',
    'exportPsdCompatibilityHint': 'PSD : copie de compatibilité Adobe. Les calques texte, vecteur, remplissage, réglages, styles et effets sont aplatis en proxies raster ; le fichier .pixelity reste le maître sans perte.',
    'exportExperimentalError':
        'Format {name} non pris en charge dans cette version.',
    'exportNoDocument': 'Aucun document ouvert.',
    'exportFailed': 'Export {format} impossible : format non pris en charge ou document indisponible.',
    'exportError': 'Export impossible : {error}',
    'exportBusy': 'Export en cours…',
    'exportSubmit': 'Exporter · {estimate}',
    'cropValidate': 'Valider le rognage',
  };

  static const Map<String, String> _en = {
    'close': 'Close',
    'cancel': 'Cancel',
    'penValidate': 'Validate',
    'back': 'Back',
    'apply': 'Apply',
    'reset': 'Reset',
    'settings': 'Adjustments',
    'effects': 'Effects',
    'newLayer': 'New layer',
    'newLayerType': 'Layer type',
    'layerPixel': 'Pixel',
    'layerVector': 'Vector',
    'layerText': 'Text',
    'backToDocuments': 'Back to documents',
    'undo': 'Undo',
    'undoLong': 'Undo · long press: history',
    'redo': 'Redo',
    'more': 'Document',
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
    'moreTitle': 'Document',
    'moreExport': 'Export document',
    'moreRename': 'Rename',
    'moreSave': 'Save',
    'moreSaveAs': 'Save as',
    'moreSaveAsTemporaryHint': 'Available after the first save',
    'moreProperties': 'Document properties',
    'moreResizeCanvas': 'Resize canvas',
    'moreRulers': 'Rulers',
    'moreGrid': 'Grid',
    'moreGuides': 'Guides',
    'moreSnap': 'Snap',
    'moreText': 'Text and typography',
    'moreStyles': 'Layer styles',
    'moreAuto': 'Automatic actions',
    'saveImpossible': 'Unable to save the document',
    'saveCancelled': 'Save cancelled',
    'savedOk': 'Document saved',
    'saveError': 'Unable to save: {error}',
    'saveLocationFailed': 'Could not write to the file location',
    'renameDocumentTitle': 'Rename document',
    'documentNameLabel': 'Document name',
    'renameFailed': 'Could not rename the file',
    'renameError': 'Rename failed: {error}',
    'renamedOk': 'Document renamed',
    'recentMissing': 'File not found: {name}',
    'recentTemporaryWarning': 'Not saved — save to avoid losing your work',
    'unsavedTitle': 'Unsaved project',
    'unsavedMessage': 'This project has not been saved to system storage yet. Save it to avoid losing your work, or delete it.',
    'unsavedSave': 'Save',
    'unsavedDiscard': 'Delete project',
    'sharedOk': '{name} shared',
    'shareCancelled': 'Share cancelled',
    'shareError': 'Unable to share: {error}',
    'search': 'Search',
    'searchHint': 'Document name',
    'searchNoResults': 'No recent document matches.',
    'preferences': 'Preferences',
    'preferencesSubtitle': 'Editor and interface behaviour',
    'recent': 'Recent',
    'import': 'Import',
    'openProject': 'Open',
    'newDocument': 'New document',
    'imported': '{name} imported',
    'importedLayer': '{name} imported into the document',
    'importFailed': 'Unable to open {name}',
    'psdImportConfirmTitle': 'Import PSD?',
    'psdImportConfirmMessage': 'This PSD contains elements that will be converted destructively. The source PSD file will not be modified; the resulting document will be a native .pixelity file.',
    'psdImportReportTitle': 'PSD import report',
    'psdImportReportSummary': '{name} · {width} × {height} px · {layers} layer(s), {groups} group(s) · {policy} policy',
    'psdImportReportNative':
        'No destructive conversion: layers imported natively.',
    'psdImportReportSourceIntact': 'The source PSD remained intact; the resulting document is a native .pixelity file.',
    'psdImportConfirmConvert': 'Convert and open',
    'psdImportCloseReport': 'Close',
    'psdPolicyStrict': 'Strict',
    'psdPolicyVisual': 'Visual compatibility',
    'psdPolicyAutomatic': 'Automatic',
    'importLayerFailed': 'Unable to import {name}',
    'footerRustCore': 'Interface powered by the Rust core.',
    'footerLocalSession': 'Interface powered by a local session.',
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
    'settingWorkingFolderHint': 'Internal application storage (read-only)',
    'workingFolderUnavailable':
        'The working folder is fixed by the application and cannot be changed.',
    'settingPreviewCache': 'Preview cache',
    'settingPreviewCacheHint':
        'Managed automatically by the engine; no manual purge',
    'previewCacheUnavailable':
        'The preview cache is not exposed: no manual purge is available.',
    'settingImportExport': 'Import / export preferences',
    'settingImportExportHint': 'Not available in this version',
    'settingImportExportUnavailable':
        'Configuration import / export is not available in this version.',
    'settingsAboutNotice':
        'Pixelity is an independent project, not affiliated with Apple. '
        'No proprietary code, asset or format is used.',
    'aboutEngineSummary': 'Rust engine · wgpu GPU enabled by default',
    'aboutDescription':
        'Rust core (hexagonal architecture) and Flutter interface. '
        'Android target first, then macOS. The viewport uses wgpu (GPU '
        'enabled by default, automatic CPU fallback on host); export and '
        'composition remain deterministic CPU paths.',
    'aboutEngineLabel': 'Engine',
    'aboutEngineValue': 'Rust · wgpu · tiny-skia · lcms2 · cosmic-text',
    'aboutRenderLabel': 'Renderer',
    'aboutInterfaceLabel': 'Interface',
    'aboutInterfaceValue': 'Flutter · Material 3',
    'aboutPaletteLabel': 'Palette and typography',
    'aboutPaletteValue': 'original project creations',
    'aboutLicenseLabel': 'License',
    'aboutLicenseValue': 'to be defined (decision D3)',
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
    'exportCopyHint': 'Not available: image copy is not supported',
    'exportCopyUnavailable':
        'Copying an image to the clipboard is not supported in this version.',
    'exportExperimentalBadge': 'Exp.',
    'exportExperimentalWarning':
        '{name}: experimental format not supported in this version.',
    'exportPsdCompatibilityHint': 'PSD: Adobe compatibility copy. Text, vector, fill, adjustment, style and effect layers are flattened into raster proxies; the .pixelity file remains the lossless master.',
    'exportExperimentalError':
        'Format {name} is not supported in this version.',
    'exportNoDocument': 'No document open.',
    'exportFailed':
        'Export {format} failed: unsupported format or unavailable document.',
    'exportError': 'Export failed: {error}',
    'exportBusy': 'Exporting…',
    'exportSubmit': 'Export · {estimate}',
    'cropValidate': 'Validate crop',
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
