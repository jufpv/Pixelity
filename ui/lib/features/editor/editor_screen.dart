import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/services.dart' show LogicalKeyboardKey;
import 'package:material_ui/material_ui.dart';

import '../../core/file_names.dart';
import '../../core/floating_card.dart';
import 'floating_panel_card.dart';
import '../../core/floating_dialog.dart';
import '../../core/floating_window.dart';
import '../../core/l10n.dart';
import '../../core/pill.dart';
import '../../core/session_listenable.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../data/platform_io.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'canvas_view.dart';
import 'canvas_zoom.dart';
import 'panels/arrange_properties_panel.dart';
import 'panels/crop_properties_panel.dart';
import 'panels/draw_properties_panel.dart';
import 'panels/layer_select_properties_panel.dart';
import 'panels/select_properties_panel.dart';
import 'panels/pen_properties_panel.dart';
import 'panels/text_properties_panel.dart';
import 'panels/warp_properties_panel.dart';
import 'export_sheet.dart';
import 'editor_panel_window.dart';
import 'layers_bottom_panel.dart';
import 'sidebar_groups.dart';
import 'bottom_pen_controls.dart';
import 'bottom_tool_pill.dart';
import 'tool_bottom_router.dart';
import 'warp_tool_controller.dart';

enum _AddLayerAction { pixel, vector, text, fill, importFile }

class EditorScreen extends StatefulWidget {
  const EditorScreen({
    super.key,
    required this.session,
    this.migratedBottomPillTools = kMigratedBottomPillTools,
    this.initialRecent,
    this.waitForCanvasFrame = false,
  });

  final PixelitySession session;
  final Set<String> migratedBottomPillTools;

  /// Récent à ouvrir au montage de l'éditeur ; le canevas reste masqué avec
  /// une roue de chargement jusqu'à la première frame du projet.
  final RecentDocument? initialRecent;

  /// Attendre la première frame du document déjà chargé (ex. import Ouvrir)
  /// avant d'afficher le canevas.
  final bool waitForCanvasFrame;

  @override
  State<EditorScreen> createState() => _EditorScreenState();
}

class _EditorScreenState extends State<EditorScreen> {
  /// Identifiant interne du volet de détails de l'outil actif (pas de bouton
  /// dédié dans le rail : il s'ouvre en cliquant sur l'outil lui-même).
  static const String _toolPanel = 'Outil';

  /// Panneaux Photo hébergés dans le panneau Propriétés plutôt que dans une
  /// fenêtre flottante.
  static const Set<String> _embeddedPanelIds = {
    'Effets',
    'Styles',
    'Automatique',
    'Réglages',
  };

  /// Panneau actif : panneaux Photo dans le panneau Propriétés, les autres
  /// dans la fenêtre flottante opaque commune.
  String? _panel = _toolPanel;

  final GlobalKey<LayersBottomPanelState> _layersPanelKey =
      GlobalKey<LayersBottomPanelState>();

  /// Vrai quand les options de l'outil actif remplacent complètement la
  /// colonne d'outils à droite ; « Fermer » sélectionne la Main et réaffiche
  /// la colonne d'outils.
  bool _optionsExpanded = false;

  final CanvasZoom _zoom = CanvasZoom();
  final PenDraftController _penDraftController = PenDraftController();
  final WarpToolController _warpController = WarpToolController();
  final ValueNotifier<int> _cropValidation = ValueNotifier<int>(0);
  final ValueNotifier<bool> _canvasReady = ValueNotifier<bool>(false);
  bool _canvasLoading = false;
  bool _documentReady = false;
  bool _backDialogOpen = false;
  bool _backTransition = false;
  String _lastActiveToolId = '';

  static const double _headerRowHeight = 48;
  static const double _railWidth = 40;
  static const double _pillWidth = _railWidth + 6;
  static const double _railColumnWidth = _pillWidth;
  static const double _horizontalPillChrome = 6;
  static const double _rightHeaderPillWidth =
      _railWidth * 2 + 1 + _horizontalPillChrome;
  static const double _filePillMinExpandedWidth = 130;
  static const Duration _dockAnimationDuration = Duration(milliseconds: 220);

  /// État dérivé qui pilote la coque (en-tête, rails et présence de la pilule
  /// du bas). Les réglages de panneau et les valeurs de contrôles n'en font
  /// pas partie : seuls les sous-arbres concernés écoutent la session.
  late final SessionValueNotifier<_EditorShellState> _shellState;

  /// Clé partagée par toutes les surfaces en verre de l'éditeur (y compris
  /// les popups des pilules du bas rendues via `OverlayPortal`).
  final BackdropKey _backdropKey = BackdropKey();

  @override
  void initState() {
    super.initState();
    _shellState = SessionValueNotifier(
      session: widget.session,
      select: _computeShellState,
    )..addListener(_onShellStateChanged);
    _lastActiveToolId = widget.session.activeToolId;
    _canvasReady.addListener(_onCanvasReadyChanged);
    final loadCanvas =
        (widget.initialRecent != null || widget.waitForCanvasFrame) &&
        session.usesRustCore;
    if (loadCanvas) {
      _canvasLoading = true;
      _documentReady = widget.initialRecent == null;
    } else {
      _documentReady = true;
    }
    final recent = widget.initialRecent;
    if (recent != null) {
      unawaited(_loadInitialRecent(recent));
    }
  }

  Future<void> _loadInitialRecent(RecentDocument recent) async {
    try {
      await session.openRecentAsync(recent);
    } catch (_) {
      if (!mounted) return;
      showToast(
        context,
        AppStrings.forLanguage(session.language)
            .format('recentMissing', {'name': recent.name}),
      );
      Navigator.of(context).maybePop();
      return;
    }
    if (!mounted) return;
    _documentReady = true;
    _maybeFinishCanvasLoading();
  }

  Future<void> _handleBack(BuildContext context) async {
    final document = session.document;
    if (document == null) {
      if (context.mounted) Navigator.of(context).pop();
      return;
    }
    // Une seule sortie à la fois : évite les doubles dialogues (bouton retour
    // + bouton système) et les enregistrements concurrents.
    if (_backDialogOpen || _backTransition) return;
    _backDialogOpen = true;
    final l10n = AppStrings.forLanguage(session.language);
    final savedOnDisk = !document.temporary;
    String? action;
    try {
      action = await showDialog<String>(
        context: context,
        barrierDismissible: false,
        builder: (dialogContext) => AlertDialog(
          key: const ValueKey('unsaved-document-dialog'),
          title: Text(l10n.t(savedOnDisk ? 'leaveTitle' : 'unsavedTitle')),
          content: Text(
            l10n.t(savedOnDisk ? 'leaveMessage' : 'unsavedMessage'),
          ),
          actions: [
            TextButton(
              key: const ValueKey('unsaved-cancel'),
              onPressed: () => Navigator.of(dialogContext).pop('cancel'),
              child: Text(l10n.t('cancel')),
            ),
            TextButton(
              key: const ValueKey('unsaved-discard'),
              onPressed: () => Navigator.of(dialogContext).pop('discard'),
              child: Text(
                l10n.t(savedOnDisk ? 'leaveDiscard' : 'unsavedDiscard'),
              ),
            ),
            FilledButton(
              key: const ValueKey('unsaved-save'),
              onPressed: () => Navigator.of(dialogContext).pop('save'),
              child: Text(l10n.t('unsavedSave')),
            ),
          ],
        ),
      );
    } finally {
      _backDialogOpen = false;
    }
    if (!mounted || !context.mounted) return;
    if (action != 'discard' && action != 'save') return;
    _backTransition = true;
    var left = false;
    final messenger = ScaffoldMessenger.maybeOf(context);
    try {
      if (action == 'discard') {
        // Projet temporaire : supprime le brouillon et son récent.
        // Projet enregistré : ferme la session sans toucher au fichier ni au
        // récent ; la prochaine ouverture relit la version du disque.
        await session.discardDocument();
        if (mounted && context.mounted) {
          left = true;
          Navigator.of(context).pop();
        }
      } else {
        final saved = await _saveNative(
          context,
          saveAs: false,
          showSuccessToast: false,
        );
        if (saved && mounted && context.mounted) {
          left = true;
          Navigator.of(context).pop();
          // Confirmation affichée après le retour pour rester visible sur
          // l'écran précédent (Documents) et ne pas disparaître avec l'éditeur.
          if (messenger != null) showToastOn(messenger, l10n.t('savedOk'));
        }
      }
    } catch (error) {
      if (context.mounted) {
        showToast(context, l10n.format('leaveError', {'error': '$error'}));
      }
    } finally {
      if (!left) _backTransition = false;
    }
  }

  void _onCanvasReadyChanged() {
    _maybeFinishCanvasLoading();
  }

  void _maybeFinishCanvasLoading() {
    if (!mounted || !_canvasLoading || !_documentReady) return;
    if (session.usesRustCore && !_canvasReady.value) return;
    setState(() => _canvasLoading = false);
  }

  @override
  void didUpdateWidget(covariant EditorScreen oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      _shellState.updateSession(widget.session);
      _optionsExpanded = false;
      _lastActiveToolId = widget.session.activeToolId;
    }
  }

  @override
  void dispose() {
    _shellState.removeListener(_onShellStateChanged);
    _shellState.dispose();
    _canvasReady.removeListener(_onCanvasReadyChanged);
    _canvasReady.dispose();
    _cropValidation.dispose();
    _penDraftController.dispose();
    _warpController.dispose();
    _zoom.dispose();
    super.dispose();
  }

  PixelitySession get session => widget.session;

  _EditorShellState _computeShellState(PixelitySession s) {
    final doc = s.document;
    final toolId = s.activeToolId;
    return _EditorShellState(
      language: s.language,
      documentKey: doc == null
          ? null
          : Object.hash(
              doc.name,
              doc.dirty,
              doc.width,
              doc.height,
              doc.resolution,
              doc.colorSpace,
              doc.bitDepth,
              doc.seed,
            ),
      toolId: toolId,
      hasBottomPill: _toolHasBottomPill(toolId),
      canUndo: s.canUndo,
      canRedo: s.canRedo,
      layersDigest: Object.hashAll([
        for (final layer in s.layers)
          Object.hash(
            layer.id,
            layer.depth,
            layer.isGroup,
            layer.hasMask,
            layer.styles != null,
            layer.effects.isNotEmpty,
            layer.locked,
          ),
      ]),
      selectedLayerIdsKey: (s.selectedLayerIds.toList()..sort()).join(','),
    );
  }

  bool _toolHasOptions(String id) =>
      catalog.toolById(id)?.options.isNotEmpty ?? false;

  bool _toolHasBottomPill(String id) {
    if (id == 'hand' ||
        id == catalog.layerSelectToolId ||
        id == 'arrange' ||
        id == 'crop' ||
        id == 'shape' ||
        id == 'pen' ||
        id == 'select' ||
        id == 'warp' ||
        id == 'draw' ||
        id == 'text') {
      return false;
    }
    return usesBottomToolPill(id, migrated: widget.migratedBottomPillTools) &&
        _toolHasOptions(id);
  }

  /// Outils dont les réglages sont exposés dans le panneau Propriétés.
  bool _toolHasProperties(String id) =>
      id == catalog.layerSelectToolId ||
      id == 'select' ||
      id == 'warp' ||
      id == 'draw' ||
      id == 'arrange' ||
      id == 'crop' ||
      id == 'pen' ||
      id == 'shape' ||
      id == 'text';

  bool _toolUsesProperties(String id) =>
      usesBottomToolPill(id, migrated: widget.migratedBottomPillTools) &&
      _toolHasProperties(id);

  void _openToolProperties(String id) {
    if (!_toolUsesProperties(id)) return;
    _layersPanelKey.currentState?.showProperties();
  }

  bool _toolShowsOptions(String id) => _toolHasBottomPill(id);

  void _onShellStateChanged() {
    if (!mounted) return;
    final activeToolId = session.activeToolId;
    if (activeToolId != _lastActiveToolId) {
      _lastActiveToolId = activeToolId;
      _optionsExpanded = _toolShowsOptions(activeToolId);
      _openToolProperties(activeToolId);
    }
    setState(() {});
  }

  void _requestCropValidation() {
    _cropValidation.value++;
  }

  Future<void> _addLayerWithTypeChoice() async {
    final strings = AppStrings.forLanguage(session.language);
    final action = await showDialog<_AddLayerAction>(
      context: context,
      builder: (dialogContext) => SimpleDialog(
        key: const ValueKey('add-layer-type-dialog'),
        title: Text(strings.t('newLayerType')),
        children: [
          SimpleDialogOption(
            key: const ValueKey('add-layer-type-pixel'),
            onPressed: () =>
                Navigator.pop(dialogContext, _AddLayerAction.pixel),
            child: Row(
              children: [
                const Icon(Icons.photo_size_select_actual_outlined, size: 20),
                const SizedBox(width: 12),
                Text(strings.t('layerPixel')),
              ],
            ),
          ),
          SimpleDialogOption(
            key: const ValueKey('add-layer-type-vector'),
            onPressed: () =>
                Navigator.pop(dialogContext, _AddLayerAction.vector),
            child: Row(
              children: [
                const Icon(Icons.polyline_outlined, size: 20),
                const SizedBox(width: 12),
                Text(strings.t('layerVector')),
              ],
            ),
          ),
          SimpleDialogOption(
            key: const ValueKey('add-layer-type-text'),
            onPressed: () => Navigator.pop(dialogContext, _AddLayerAction.text),
            child: Row(
              children: [
                const Icon(Icons.title, size: 20),
                const SizedBox(width: 12),
                Text(strings.t('layerText')),
              ],
            ),
          ),
          SimpleDialogOption(
            key: const ValueKey('add-layer-type-fill'),
            onPressed: () => Navigator.pop(dialogContext, _AddLayerAction.fill),
            child: const Row(
              children: [
                Icon(Icons.format_color_fill_outlined, size: 20),
                SizedBox(width: 12),
                Text('Remplissage'),
              ],
            ),
          ),
          const Divider(key: ValueKey('add-layer-type-divider'), height: 1),
          SimpleDialogOption(
            key: const ValueKey('add-layer-type-import'),
            onPressed: () =>
                Navigator.pop(dialogContext, _AddLayerAction.importFile),
            child: Row(
              children: [
                const Icon(Icons.file_upload_outlined, size: 20),
                const SizedBox(width: 12),
                Text(strings.t('import')),
              ],
            ),
          ),
        ],
      ),
    );
    if (action == null || !mounted) return;
    if (action == _AddLayerAction.importFile) {
      await _importLayerFile();
      return;
    }
    if (action == _AddLayerAction.fill) {
      session.addFillLayer(FillData.solid(0xFF3B82F6), name: 'Remplissage');
      return;
    }
    final kind = switch (action) {
      _AddLayerAction.vector => LayerKind.vector,
      _AddLayerAction.text => LayerKind.text,
      _ => LayerKind.raster,
    };
    final name = switch (kind) {
      LayerKind.vector => 'Vecteur',
      LayerKind.text => 'Texte',
      _ => 'Calque',
    };
    session.addLayer(kind: kind, name: name);
  }

  Future<void> _importLayerFile() async {
    final strings = AppStrings.forLanguage(session.language);
    final picked = await PlatformIo.instance.pickDocument();
    if (picked == null || !mounted) return;
    final imported = await session.importLayerBytes(
      picked.bytes,
      name: picked.name,
    );
    if (!mounted) return;
    showToast(
      context,
      imported
          ? strings.format('importedLayer', {'name': picked.name})
          : strings.format('importLayerFailed', {'name': picked.name}),
    );
  }

  bool get _isEditingText {
    final context = FocusManager.instance.primaryFocus?.context;
    if (context == null) return false;
    return context.widget is EditableText ||
        context.findAncestorWidgetOfExactType<EditableText>() != null;
  }

  Map<ShortcutActivator, VoidCallback> _keyboardShortcuts() => {
    const SingleActivator(LogicalKeyboardKey.keyZ, control: true): () {
      if (_isEditingText) return;
      if (_penDraftController.undoLastPoint()) return;
      if (session.canUndo) session.undo();
    },
    const SingleActivator(LogicalKeyboardKey.keyZ, meta: true): () {
      if (_isEditingText) return;
      if (_penDraftController.undoLastPoint()) return;
      if (session.canUndo) session.undo();
    },
    const SingleActivator(
      LogicalKeyboardKey.keyZ,
      control: true,
      shift: true,
    ): () {
      if (!_isEditingText && session.canRedo) session.redo();
    },
    const SingleActivator(
      LogicalKeyboardKey.keyZ,
      meta: true,
      shift: true,
    ): () {
      if (!_isEditingText && session.canRedo) session.redo();
    },
    const SingleActivator(LogicalKeyboardKey.escape): () {
      if (_panel != null) {
        setState(() => _panel = null);
      }
    },
  };

  @override
  Widget build(BuildContext context) {
    final l10n = AppStrings.forLanguage(session.language);
    final doc = session.document;
    // Le contexte de l'écran survit à la fermeture du volet : les callbacks
    // du panneau Plus (Exporter, Enregistrer…) l'utilisent après un await.
    final screenContext = context;
    if (doc == null) {
      return AppStringsScope(
        strings: l10n,
        child: Scaffold(body: Center(child: Text(l10n.t('noDocument')))),
      );
    }

    final viewInsets = MediaQuery.paddingOf(context);
    final viewPadding = MediaQuery.viewPaddingOf(context);
    final screenSize = MediaQuery.sizeOf(context);
    final statusTop = viewInsets.top;
    final navBottom = viewPadding.bottom;
    final safeLeft = viewInsets.left;
    final safeRight = viewInsets.right;
    // La première rangée de pastilles vit dans la zone d'en-tête, collée
    // sous la barre d'état ; les rails et panneaux commencent en dessous.
    final controlsTop = statusTop + Gaps.s;
    final panelTop = controlsTop + _headerRowHeight + 6;
    // Quitter occupe la gauche, suivi de la pilule Fichier ; à droite,
    // Annuler/Zoom précède la pilule Main / Sélection de calque tout à droite.
    // Le nom et le sous-titre du document ne s'affichent que si la place
    // reste disponible entre les deux.
    final filePillLeft = safeLeft + 8.0 + _pillWidth + 6.0;
    final undoPillRight = 8.0 + safeRight;
    final undoPillLeft =
        screenSize.width - undoPillRight - _rightHeaderPillWidth;
    final filePillAvailableWidth = math.max(
      _pillWidth,
      undoPillLeft - 6.0 - filePillLeft,
    );
    final showFileDetails = filePillAvailableWidth >= _filePillMinExpandedWidth;
    // Les outils et leurs options occupent la colonne gauche ; le panneau
    // Calques / Propriétés reste ancré en bas à droite, sans recouvrir la
    // colonne d'outils. Sa largeur maximale de 300 px s'applique sur tous les
    // écrans, y compris les petits.
    final toolLeft = 8.0 + safeLeft;
    final layersPanelRightInset = 8.0 + safeRight;
    final availableLayersWidth = math.max(
      240.0,
      screenSize.width -
          (toolLeft + _railColumnWidth + 6.0) -
          layersPanelRightInset,
    );
    final layersBottomPanelWidth = math.min(300.0, availableLayersWidth);
    final hasBottomPill = _toolHasBottomPill(session.activeToolId);
    final Widget? bottomPill = hasBottomPill
        ? ListenableBuilder(
            listenable: session,
            builder: (context, _) {
              final pill = buildBottomToolPill(
                context,
                session,
                migrated: widget.migratedBottomPillTools,
                onValidateCrop: _requestCropValidation,
                penDraft: _penDraftController,
                warpController: _warpController,
                onEffects: () => _selectPanel('Effets'),
                onPanel: _onRailPanel,
                activePanels: _activePanels(),
                axis: Axis.vertical,
                header: OptionsClosePill(onTap: _closeOptions),
                zoom: _zoom,
              );
              return pill ?? const SizedBox.shrink();
            },
          )
        : null;
    final floatingPanel = _panel != null && !_embeddedPanelIds.contains(_panel)
        ? _panel
        : null;
    final panel = floatingPanel == 'Plus'
        ? null
        : (floatingPanel == _toolPanel &&
                  (hasBottomPill ||
                      !_toolHasOptions(session.activeToolId) ||
                      _toolUsesProperties(session.activeToolId))
              ? null
              : floatingPanel);
    final Widget? propertiesContent;
    if (_embeddedPanelIds.contains(_panel)) {
      propertiesContent = ListenableBuilder(
        listenable: session,
        builder: (context, _) => EmbeddedPanelScope(
          embedded: true,
          child: buildEditorPanelContent(_panel!, session, _closePanel),
        ),
      );
    } else if (session.activeToolId == catalog.layerSelectToolId) {
      propertiesContent = LayerSelectPropertiesPanel(session: session);
    } else if (session.activeToolId == 'select') {
      propertiesContent = SelectPropertiesPanel(session: session);
    } else if (session.activeToolId == 'warp') {
      propertiesContent = WarpPropertiesPanel(
        session: session,
        controller: _warpController,
      );
    } else if (session.activeToolId == 'arrange') {
      propertiesContent = ArrangePropertiesPanel(session: session);
    } else if (session.activeToolId == 'crop') {
      propertiesContent = CropPropertiesPanel(
        session: session,
        onValidate: _requestCropValidation,
        onCancel: () => _onToolSelected('hand'),
      );
    } else if (session.activeToolId == 'draw') {
      propertiesContent = DrawPropertiesPanel(session: session, zoom: _zoom);
    } else if (session.activeToolId == 'pen') {
      propertiesContent = PenPropertiesPanel(
        session: session,
        zoom: _zoom,
        draft: _penDraftController,
      );
    } else if (session.activeToolId == 'shape') {
      propertiesContent = ShapePropertiesPanel(session: session, zoom: _zoom);
    } else if (session.activeToolId == 'text') {
      propertiesContent = TextPropertiesPanel(session: session);
    } else {
      propertiesContent = null;
    }
    final bottomInset = 8.0 + navBottom;

    final scaffold = Scaffold(
      backgroundColor: Pal.bg,
      body: Stack(
        children: [
          Positioned.fill(
            child: RepaintBoundary(
              child: _CanvasSessionHost(
                session: session,
                zoom: _zoom,
                cropValidation: _cropValidation,
                loading: _canvasLoading,
                frameReady: _canvasReady,
                penDraftController: _penDraftController,
                warpController: _warpController,
              ),
            ),
          ),
          Positioned(
            key: const ValueKey('editor-header'),
            top: 0,
            left: 0,
            right: 0,
            child: HeaderZone(
              child: Padding(
                padding: const EdgeInsets.only(top: Gaps.s),
                child: SizedBox(
                  height: _headerRowHeight,
                  child: Stack(
                    children: [
                      Positioned(
                        left: 8 + safeLeft,
                        top: 0,
                        width: _pillWidth,
                        child: Pill(
                          key: const ValueKey('editor-back-pill'),
                          child: PillButton(
                            key: const ValueKey('editor-back-button'),
                            icon: Icons.arrow_back,
                            tooltip: l10n.t('backToDocuments'),
                            active: false,
                            onTap: () => _handleBack(context),
                          ),
                        ),
                      ),
                      Positioned(
                        left: filePillLeft,
                        top: 0,
                        child: ConstrainedBox(
                          constraints: BoxConstraints(
                            maxWidth: filePillAvailableWidth,
                          ),
                          child: InkWell(
                            borderRadius: BorderRadius.circular(23),
                            onTap: () => _selectPanel('Plus'),
                            child: Pill(
                              key: const ValueKey('editor-document-pill'),
                              axis: Axis.horizontal,
                              children: [
                                SizedBox(
                                  width: _railWidth,
                                  child: PillButton(
                                    key: const ValueKey(
                                      'editor-document-button',
                                    ),
                                    icon: Icons.insert_drive_file_outlined,
                                    tooltip: l10n.t('more'),
                                    active: _panel == 'Plus',
                                    onTap: () => _selectPanel('Plus'),
                                  ),
                                ),
                                if (showFileDetails) ...[
                                  const SizedBox(width: 4),
                                  Flexible(
                                    child: Padding(
                                      padding: const EdgeInsets.only(
                                        right: Gaps.s,
                                      ),
                                      child: Column(
                                        mainAxisSize: MainAxisSize.min,
                                        crossAxisAlignment:
                                            CrossAxisAlignment.start,
                                        children: [
                                          Row(
                                            mainAxisSize: MainAxisSize.min,
                                            children: [
                                              Flexible(
                                                child: Text(
                                                  doc.name,
                                                  style: const TextStyle(
                                                    fontSize: 12.5,
                                                    fontWeight: FontWeight.w600,
                                                  ),
                                                  maxLines: 1,
                                                  overflow:
                                                      TextOverflow.ellipsis,
                                                ),
                                              ),
                                              if (doc.dirty) ...[
                                                const SizedBox(width: 5),
                                                Container(
                                                  width: 5,
                                                  height: 5,
                                                  decoration:
                                                      const BoxDecoration(
                                                        color: Pal.warn,
                                                        shape: BoxShape.circle,
                                                      ),
                                                ),
                                              ],
                                            ],
                                          ),
                                          Text(
                                            '${doc.sizeLabel} · ${doc.resolution.round()} dpi · ${doc.colorSpace}',
                                            style: const TextStyle(
                                              fontSize: 10,
                                              color: Pal.textFaint,
                                              fontFeatures: [
                                                FontFeature.tabularFigures(),
                                              ],
                                            ),
                                            maxLines: 1,
                                            overflow: TextOverflow.ellipsis,
                                          ),
                                        ],
                                      ),
                                    ),
                                  ),
                                ],
                              ],
                            ),
                          ),
                        ),
                      ),
                      Positioned(
                        right: undoPillRight,
                        top: 0,
                        child: Pill(
                          key: const ValueKey('editor-undo-pill'),
                          axis: Axis.horizontal,
                          children: [
                            SizedBox(
                              width: _railWidth,
                              child: PillButton(
                                key: const ValueKey('editor-undo-button'),
                                icon: Icons.undo,
                                tooltip: l10n.t('undoLong'),
                                active: false,
                                onTap: session.canUndo ? session.undo : null,
                                onLongPress: () => setState(() {
                                  _panel = 'Historique';
                                }),
                              ),
                            ),
                            Container(
                              width: 1,
                              height: 22,
                              color: Pal.glassBorder,
                            ),
                            SizedBox(
                              key: const ValueKey('editor-zoom-chip'),
                              width: _railWidth,
                              height: 40,
                              child: _ZoomChip(zoom: _zoom),
                            ),
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
          Positioned(
            key: const ValueKey('editor-layers-panel'),
            right: layersPanelRightInset,
            bottom: bottomInset,
            width: layersBottomPanelWidth,
            child: LayersBottomPanel(
              key: _layersPanelKey,
              session: session,
              onAddLayer: _addLayerWithTypeChoice,
              propertiesContent: propertiesContent,
            ),
          ),
          Positioned(
            left: toolLeft,
            top: panelTop,
            bottom: bottomInset,
            width: _railColumnWidth,
            child: AnimatedSwitcher(
              duration: _dockAnimationDuration,
              switchInCurve: Curves.easeOutCubic,
              switchOutCurve: Curves.easeInCubic,
              transitionBuilder: (child, animation) {
                final isOptions =
                    child.key == const ValueKey('editor-options-row');
                final begin = isOptions
                    ? const Offset(1, 0)
                    : const Offset(-1, 0);
                return FadeTransition(
                  opacity: animation,
                  child: SlideTransition(
                    position: Tween<Offset>(
                      begin: begin,
                      end: Offset.zero,
                    ).animate(animation),
                    child: child,
                  ),
                );
              },
              child:
                  _optionsExpanded &&
                      bottomPill != null &&
                      (panel == null || session.activeToolId == 'photo')
                  ? KeyedSubtree(
                      key: const ValueKey('editor-options-row'),
                      child: bottomPill,
                    )
                  : KeyedSubtree(
                      key: const ValueKey('editor-rail'),
                      child: ToolRailSidebar(
                        session: session,
                        onTool: _onToolSelected,
                        activePanels: _activePanels(),
                        onPanel: _onRailPanel,
                      ),
                    ),
            ),
          ),
          if (panel != null)
            Positioned.fill(
              child: EditorPanelWindow(
                key: ValueKey('editor-panel-window-$panel'),
                panelId: panel,
                session: session,
                onClosed: _closePanel,
              ),
            ),
          if (_panel == 'Plus')
            Positioned.fill(
              child: FloatingWindow(
                windowKey: const ValueKey('plus-window'),
                surfaceBuilder: (context, child) => child,
                child: FloatingCard(
                  title: l10n.t('moreTitle'),
                  onClose: _closePanel,
                  width: math.min(
                    320.0,
                    math.max(240.0, screenSize.width - 24),
                  ),
                  maxHeight: math.max(
                    180.0,
                    screenSize.height - viewInsets.vertical - 16,
                  ),
                  dragHandleKey: const ValueKey('plus-window-drag-handle'),
                  closeButtonKey: const ValueKey('plus-window-close'),
                  closeTooltip: l10n.t('close'),
                  contentPadding: EdgeInsets.zero,
                  child: ListenableBuilder(
                    listenable: session,
                    builder: (context, _) => _MorePanel(
                      session: session,
                      strings: l10n,
                      onSelect: (action) =>
                          _onMoreAction(screenContext, action),
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );

    return PopScope(
      canPop: false,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) unawaited(_handleBack(context));
      },
      child: AppStringsScope(
        strings: l10n,
        child: CallbackShortcuts(
          bindings: _keyboardShortcuts(),
          child: Focus(
            autofocus: true,
            // Toutes les pilules de l'éditeur partagent un même BackdropGroup :
            // leur flou d'arrière-plan est capturé et calculé une seule fois.
            // Les panneaux et les fenêtres flottantes n'optent pas dans ce
            // groupe et conservent leur propre flou.
            child: BackdropGroup(backdropKey: _backdropKey, child: scaffold),
          ),
        ),
      ),
    );
  }

  Set<String> _activePanels() => {?_panel};

  void _onRailPanel(String id) => _selectPanel(id);

  /// Cliquer un outil ouvre systématiquement son volet de détails (en
  /// remplaçant tout autre panneau ouvert). Cliquer à nouveau sur l'outil
  /// déjà sélectionné le désélectionne (retour Main) et ferme ses options.
  bool get _panelIsEmbedded => _embeddedPanelIds.contains(_panel);

  void _revealLayersAfterEmbeddedClose(bool wasEmbedded) {
    if (wasEmbedded) _layersPanelKey.currentState?.showLayers();
  }

  void _closeOptions() {
    final wasEmbedded = _panelIsEmbedded;
    session.selectTool('hand');
    setState(() {
      _optionsExpanded = false;
      _panel = null;
    });
    _revealLayersAfterEmbeddedClose(wasEmbedded);
  }

  void _onToolSelected(String id) {
    if (id == 'hand') {
      final wasEmbedded = _panelIsEmbedded;
      session.selectTool(id);
      setState(() {
        _panel = null;
        _optionsExpanded = false;
      });
      _revealLayersAfterEmbeddedClose(wasEmbedded);
      return;
    }
    if (session.activeToolId == id) {
      // Un second appui sur l'outil sélectionné le désélectionne : retour au
      // mode racine Main, fermeture des options et du panneau d'outil.
      final wasEmbedded = _panelIsEmbedded;
      if (id == 'crop') _requestCropValidation();
      session.selectTool('hand');
      setState(() {
        _panel = null;
        _optionsExpanded = false;
      });
      _revealLayersAfterEmbeddedClose(wasEmbedded);
      return;
    }
    if (usesBottomToolPill(id, migrated: widget.migratedBottomPillTools)) {
      final wasEmbedded = _panelIsEmbedded;
      session.selectTool(id);
      setState(() {
        _panel = null;
        _optionsExpanded = _toolHasBottomPill(id);
      });
      _revealLayersAfterEmbeddedClose(wasEmbedded);
      _openToolProperties(id);
      return;
    }
    // Un seul panneau à la fois : un autre panneau ouvert est remplacé.
    session.selectTool(id);
    setState(() {
      _panel = _toolPanel;
      _optionsExpanded = false;
    });
    _openToolProperties(id);
  }

  /// Bascule le panneau demandé : les options Photo s'affichent dans le
  /// panneau Propriétés, les autres dans la fenêtre flottante commune.
  void _selectPanel(String id) {
    final wasEmbedded = _panelIsEmbedded;
    final next = _panel == id ? null : id;
    setState(() => _panel = next);
    if (next != null && _embeddedPanelIds.contains(next)) {
      _layersPanelKey.currentState?.showProperties();
    } else if (next == null) {
      _revealLayersAfterEmbeddedClose(wasEmbedded);
    }
  }

  void _closePanel() {
    final wasEmbedded = _panelIsEmbedded;
    setState(() => _panel = null);
    _revealLayersAfterEmbeddedClose(wasEmbedded);
  }

  void _onMoreAction(BuildContext context, String action) {
    switch (action) {
      case 'Exporter':
        _closePanel();
        _export(context);
      case 'Enregistrer':
        _closePanel();
        unawaited(_saveNative(context, saveAs: false));
      case 'Enregistrer sous':
        _closePanel();
        unawaited(_saveNative(context, saveAs: true));
      case 'Propriétés':
        _closePanel();
        unawaited(_showProperties(context));
      case 'Renommer':
        _closePanel();
        unawaited(_renameDocument(context));
      case 'Redimensionner le canvas':
        _closePanel();
        unawaited(_showResizeCanvasDialog(context));
      case 'Règles':
        session.toggleRulers();
      case 'Grille':
        session.toggleGrid();
      case 'Repères':
        session.toggleGuides();
      case 'Magnétisme':
        session.toggleSnap();
      default:
        // Le panneau Plus est ouvert depuis la pastille du document : ses
        // sous-panneaux s'ouvrent dans la fenêtre flottante commune.
        setState(() {
          _panel = action;
        });
    }
  }

  Future<void> _export(BuildContext context) =>
      showExportSheet(context, session);

  /// Sérialise le document au format natif.
  ///
  /// - `saveAs == false` : écrit à l'emplacement existant si le projet est
  ///   enregistré, sinon demande un emplacement système.
  /// - `saveAs == true` : demande toujours un nouvel emplacement (désactivé
  ///   pour un projet temporaire).
  Future<bool> _saveNative(
    BuildContext context, {
    required bool saveAs,
    bool showSuccessToast = true,
  }) async {
    final l10n = AppStrings.of(context);
    final document = session.document;
    final existingLocation = document?.fileLocation;
    if (saveAs && existingLocation == null) return false;
    try {
      if (!saveAs && existingLocation != null) {
        final currentFileName = await PlatformIo.instance.fileNameForLocation(
          existingLocation,
        );
        if (currentFileName != null && currentFileName.isNotEmpty) {
          final projectName = projectNameFromFileName(currentFileName);
          if (projectName != session.document?.name) {
            await session.renameDocument(projectName);
          }
        }
        final bytes = await session.saveNativeDocument();
        if (!context.mounted) return false;
        if (bytes == null) {
          showToast(context, l10n.t('saveImpossible'));
          return false;
        }
        final written = await PlatformIo.instance.writeLocation(
          location: existingLocation,
          bytes: bytes,
        );
        if (!context.mounted) return false;
        if (!written) {
          showToast(context, l10n.t('saveLocationFailed'));
          return false;
        }
        await session.setDocumentLocation(existingLocation);
        if (context.mounted && showSuccessToast) {
          showToast(context, l10n.t('savedOk'));
        }
        return true;
      }
      final suggestedName = fileNameForProject(
        session.document?.name ?? 'document',
      );
      final bytes = await session.saveNativeDocument();
      if (!context.mounted) return false;
      if (bytes == null) {
        showToast(context, l10n.t('saveImpossible'));
        return false;
      }
      final location = await PlatformIo.instance.saveDocument(
        name: suggestedName,
        bytes: bytes,
        mimeType: 'application/x-pixelity',
        initialLocation: existingLocation,
      );
      if (!context.mounted) return false;
      if (location == null) {
        showToast(context, l10n.t('saveCancelled'));
        return false;
      }
      final savedFileName =
          await PlatformIo.instance.fileNameForLocation(location) ??
          suggestedName;
      final projectName = projectNameFromFileName(savedFileName);
      if (projectName != (session.document?.name ?? '')) {
        await session.renameDocument(projectName);
        final renamedBytes = await session.saveNativeDocument();
        if (renamedBytes == null ||
            !await PlatformIo.instance.writeLocation(
              location: location,
              bytes: renamedBytes,
            )) {
          if (context.mounted) showToast(context, l10n.t('saveLocationFailed'));
          return false;
        }
      }
      await session.setDocumentLocation(location);
      if (context.mounted && showSuccessToast) {
        showToast(context, l10n.t('savedOk'));
      }
      return true;
    } catch (error) {
      if (context.mounted) {
        showToast(context, l10n.format('saveError', {'error': '$error'}));
      }
      return false;
    }
  }

  /// Renomme le document courant ; si le projet est enregistré, renomme aussi
  /// son fichier système pour conserver la correspondance nom/fichier.
  Future<void> _renameDocument(BuildContext context) async {
    final document = session.document;
    if (document == null) return;
    final l10n = AppStrings.forLanguage(session.language);
    final controller = TextEditingController(text: document.name);
    String? name;
    await showFloatingCardWindow(
      context: context,
      barrierLabel: l10n.t('renameDocumentTitle'),
      windowKey: const ValueKey('rename-document-window'),
      builder: (dialogContext, close) {
        final sizing = FloatingCardSizing.compact(dialogContext);
        return FloatingCard(
          key: const ValueKey('rename-document-dialog'),
          title: l10n.t('renameDocumentTitle'),
          width: sizing.width,
          maxHeight: sizing.maxHeight,
          dragHandleKey: const ValueKey('rename-document-drag-handle'),
          closeButtonKey: const ValueKey('rename-document-close'),
          closeTooltip: l10n.t('close'),
          onClose: close,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              TextField(
                key: const ValueKey('rename-document-field'),
                controller: controller,
                autofocus: true,
                decoration: InputDecoration(
                  labelText: l10n.t('documentNameLabel'),
                ),
                onSubmitted: (value) {
                  name = value.trim();
                  close();
                },
              ),
              const SizedBox(height: Gaps.m),
              Row(
                mainAxisAlignment: MainAxisAlignment.end,
                children: [
                  TextButton(onPressed: close, child: Text(l10n.t('cancel'))),
                  const SizedBox(width: Gaps.s),
                  FilledButton(
                    key: const ValueKey('rename-document-apply'),
                    onPressed: () {
                      name = controller.text.trim();
                      close();
                    },
                    child: Text(l10n.t('apply')),
                  ),
                ],
              ),
            ],
          ),
        );
      },
    );
    controller.dispose();
    if (name == null || !context.mounted) return;
    final trimmed = name!.trim();
    if (trimmed.isEmpty || trimmed == session.document?.name) return;
    try {
      final location = session.document?.fileLocation;
      if (location == null) {
        await session.renameDocument(trimmed);
      } else {
        final newLocation = await PlatformIo.instance.renameLocation(
          location: location,
          newName: fileNameForProject(trimmed),
        );
        if (!context.mounted) return;
        if (newLocation == null) {
          showToast(context, l10n.t('renameFailed'));
          return;
        }
        await session.renameDocument(trimmed);
        final bytes = await session.saveNativeDocument();
        if (bytes != null) {
          await PlatformIo.instance.writeLocation(
            location: newLocation,
            bytes: bytes,
          );
        }
        await session.setDocumentLocation(newLocation);
      }
      if (context.mounted) showToast(context, l10n.t('renamedOk'));
    } catch (error) {
      if (context.mounted) {
        showToast(context, l10n.format('renameError', {'error': '$error'}));
      }
    }
  }

  Future<void> _showResizeCanvasDialog(BuildContext context) async {
    final doc = session.document;
    if (doc == null) return;
    final strings = AppStrings.of(context);
    ({int width, int height})? size;
    await showFloatingCardWindow(
      context: context,
      barrierLabel: strings.t('moreResizeCanvas'),
      windowKey: const ValueKey('canvas-resize-window'),
      builder: (context, close) => _ResizeCanvasWindow(
        initialWidth: doc.width,
        initialHeight: doc.height,
        strings: strings,
        onClose: close,
        onApply: (width, height) {
          size = (width: width, height: height);
          close();
        },
      ),
    );
    final resized = size;
    if (resized == null) return;
    session.resizeCanvas(width: resized.width, height: resized.height);
  }

  Future<void> _showProperties(BuildContext context) async {
    final doc = session.document;
    if (doc == null) return;
    final l10n = AppStrings.of(context);
    await showFloatingCardWindow(
      context: context,
      barrierLabel: l10n.t('propertiesTitle'),
      windowKey: const ValueKey('properties-window'),
      builder: (context, close) {
        final sizing = FloatingCardSizing.insetAware(context);
        return FloatingCard(
          key: const ValueKey('properties-card'),
          title: l10n.t('propertiesTitle'),
          width: sizing.width,
          maxHeight: sizing.maxHeight,
          dragHandleKey: const ValueKey('properties-window-drag-handle'),
          closeButtonKey: const ValueKey('properties-window-close'),
          closeTooltip: l10n.t('close'),
          onClose: close,
          child: SingleChildScrollView(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                InfoRow(l10n.t('propName'), doc.name),
                InfoRow(l10n.t('propDimensions'), doc.sizeLabel),
                InfoRow(
                  l10n.t('propResolution'),
                  '${doc.resolution.round()} dpi',
                ),
                InfoRow(l10n.t('propProfile'), doc.colorSpace),
                InfoRow(l10n.t('propDepth'), '${doc.bitDepth} bits/canal'),
                InfoRow(l10n.t('propLayers'), '${session.layers.length}'),
                InfoRow(
                  l10n.t('propAdjustments'),
                  '${session.appliedAdjustments.length}',
                ),
                InfoRow(l10n.t('propHistory'), '${session.history.length}'),
                InfoRow(
                  l10n.t('propNativeFormat'),
                  '.pixelity (conteneur ZIP versionné)',
                ),
              ],
            ),
          ),
        );
      },
    );
  }
}

// ---------------------------------------------------------------------------
// Hôte du canevas : ne recrée `CanvasPane` que lorsque son rendu change
// ---------------------------------------------------------------------------

/// Isole `CanvasPane` des ticks de session sans rapport avec le canevas.
///
/// `CanvasPane` écoute déjà la session pour les frames, les gestes live et les
/// changements d'outil. Ce petit hôte ne le reconstruit que lorsque son
/// affichage dépend d'un état qui n'est pas couvert par ces canaux : profil,
/// aperçu procédural, règles/grille/repères, sélection ou recadrage. Un tick
/// de curseur d'outil ne recrée donc pas le canevas.
class _CanvasSessionHost extends StatefulWidget {
  const _CanvasSessionHost({
    required this.session,
    required this.zoom,
    required this.cropValidation,
    required this.loading,
    required this.frameReady,
    required this.penDraftController,
    required this.warpController,
  });

  final PixelitySession session;
  final CanvasZoom zoom;
  final ValueNotifier<int> cropValidation;
  final bool loading;
  final ValueNotifier<bool> frameReady;
  final PenDraftController penDraftController;
  final WarpToolController warpController;

  @override
  State<_CanvasSessionHost> createState() => _CanvasSessionHostState();
}

class _CanvasSessionHostState extends State<_CanvasSessionHost> {
  late final SessionValueNotifier<_CanvasHostState> _state;

  @override
  void initState() {
    super.initState();
    _state = SessionValueNotifier(
      session: widget.session,
      select: _CanvasHostState.of,
    )..addListener(_onStateChanged);
  }

  @override
  void didUpdateWidget(covariant _CanvasSessionHost oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      _state.updateSession(widget.session);
    }
  }

  @override
  void dispose() {
    _state.removeListener(_onStateChanged);
    _state.dispose();
    super.dispose();
  }

  void _onStateChanged() {
    if (mounted) setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    return CanvasPane(
      session: widget.session,
      zoom: widget.zoom,
      cropValidation: widget.cropValidation,
      loading: widget.loading,
      frameReady: widget.frameReady,
      penDraftController: widget.penDraftController,
      warpController: widget.warpController,
    );
  }
}

class _EditorShellState {
  const _EditorShellState({
    required this.language,
    required this.documentKey,
    required this.toolId,
    required this.hasBottomPill,
    required this.canUndo,
    required this.canRedo,
    required this.layersDigest,
    required this.selectedLayerIdsKey,
  });

  final String language;
  final int? documentKey;
  final String toolId;
  final bool hasBottomPill;
  final bool canUndo;
  final bool canRedo;
  final int layersDigest;
  final String selectedLayerIdsKey;

  @override
  bool operator ==(Object other) =>
      other is _EditorShellState &&
      other.language == language &&
      other.documentKey == documentKey &&
      other.toolId == toolId &&
      other.hasBottomPill == hasBottomPill &&
      other.canUndo == canUndo &&
      other.canRedo == canRedo &&
      other.layersDigest == layersDigest &&
      other.selectedLayerIdsKey == selectedLayerIdsKey;

  @override
  int get hashCode => Object.hash(
    language,
    documentKey,
    toolId,
    hasBottomPill,
    canUndo,
    canRedo,
    layersDigest,
    selectedLayerIdsKey,
  );
}

class _CanvasHostState {
  const _CanvasHostState({
    required this.documentKey,
    required this.toolId,
    required this.previewKey,
    required this.previewBypass,
    required this.viewFlags,
    required this.selectionKey,
    required this.cropKey,
  });

  factory _CanvasHostState.of(PixelitySession s) {
    final doc = s.document;
    final preview = s.preview;
    final selection = s.selection;
    final crop = s.crop;
    return _CanvasHostState(
      documentKey: doc == null
          ? null
          : Object.hash(
              doc.name,
              doc.width,
              doc.height,
              doc.resolution,
              doc.colorSpace,
              doc.bitDepth,
              doc.seed,
            ),
      toolId: s.activeToolId,
      previewKey: Object.hash(
        preview.exposure,
        preview.contrast,
        preview.saturation,
        preview.temperature,
      ),
      previewBypass: s.previewBypass,
      viewFlags:
          (s.showRulers ? 1 : 0) |
          (s.showGrid ? 2 : 0) |
          (s.showGuides ? 4 : 0) |
          (s.brushCursor ? 8 : 0),
      selectionKey: selection == null
          ? null
          : Object.hash(
              selection.x,
              selection.y,
              selection.width,
              selection.height,
              selection.coverage,
              selection.outlines.length,
            ),
      cropKey: crop == null
          ? null
          : Object.hash(
              crop.x,
              crop.y,
              crop.width,
              crop.height,
              crop.angleDegrees,
            ),
    );
  }

  final int? documentKey;
  final String toolId;
  final int previewKey;
  final bool previewBypass;
  final int viewFlags;
  final int? selectionKey;
  final int? cropKey;

  @override
  bool operator ==(Object other) =>
      other is _CanvasHostState &&
      other.documentKey == documentKey &&
      other.toolId == toolId &&
      other.previewKey == previewKey &&
      other.previewBypass == previewBypass &&
      other.viewFlags == viewFlags &&
      other.selectionKey == selectionKey &&
      other.cropKey == cropKey;

  @override
  int get hashCode => Object.hash(
    documentKey,
    toolId,
    previewKey,
    previewBypass,
    viewFlags,
    selectionKey,
    cropKey,
  );
}

// ---------------------------------------------------------------------------
// Barre supérieure
// ---------------------------------------------------------------------------

class _ZoomChip extends StatelessWidget {
  const _ZoomChip({required this.zoom});

  final CanvasZoom zoom;

  @override
  Widget build(BuildContext context) {
    final l10n = AppStrings.of(context);
    return PopupMenuButton<double>(
      tooltip: l10n.t('zoom'),
      onSelected: (value) {
        if (value == -1) {
          zoom.zoomBy(1.25);
        } else if (value == -2) {
          zoom.zoomBy(0.8);
        } else if (value == 0) {
          zoom.fitToScreen();
        } else {
          zoom.setPercent(value);
        }
      },
      color: Pal.surfaceHigh,
      itemBuilder: (_) => [
        PopupMenuItem(
          value: -1,
          height: 48,
          child: Text(l10n.t('zoomIn'), style: const TextStyle(fontSize: 12)),
        ),
        PopupMenuItem(
          value: -2,
          height: 48,
          child: Text(l10n.t('zoomOut'), style: const TextStyle(fontSize: 12)),
        ),
        PopupMenuItem(
          value: 0,
          height: 48,
          child: Text(
            l10n.t('fitToScreen'),
            style: const TextStyle(fontSize: 12),
          ),
        ),
        const PopupMenuDivider(),
        for (final p in [25.0, 50.0, 100.0, 200.0, 400.0])
          PopupMenuItem(
            value: p,
            height: 48,
            child: Text('${p.round()} %', style: const TextStyle(fontSize: 12)),
          ),
      ],
      child: SizedBox.expand(
        child: Center(
          child: FittedBox(
            fit: BoxFit.scaleDown,
            child: ListenableBuilder(
              listenable: zoom,
              builder: (context, _) => Text(
                '${zoom.percent} %',
                style: const TextStyle(
                  fontSize: 10.5,
                  fontWeight: FontWeight.w600,
                  fontFeatures: [FontFeature.tabularFigures()],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

// ---------------------------------------------------------------------------
// Inspecteur (large) et barre inférieure (téléphone)
// ---------------------------------------------------------------------------

class _ResizeCanvasWindow extends StatefulWidget {
  const _ResizeCanvasWindow({
    required this.initialWidth,
    required this.initialHeight,
    required this.strings,
    required this.onClose,
    required this.onApply,
  });

  final int initialWidth;
  final int initialHeight;
  final AppStrings strings;
  final VoidCallback onClose;
  final void Function(int width, int height) onApply;

  @override
  State<_ResizeCanvasWindow> createState() => _ResizeCanvasWindowState();
}

class _ResizeCanvasWindowState extends State<_ResizeCanvasWindow> {
  late final TextEditingController _width = TextEditingController(
    text: '${widget.initialWidth}',
  );
  late final TextEditingController _height = TextEditingController(
    text: '${widget.initialHeight}',
  );

  @override
  void dispose() {
    _width.dispose();
    _height.dispose();
    super.dispose();
  }

  int? get _parsedWidth {
    final value = int.tryParse(_width.text.trim());
    return value != null && value >= 1 && value <= 30000 ? value : null;
  }

  int? get _parsedHeight {
    final value = int.tryParse(_height.text.trim());
    return value != null && value >= 1 && value <= 30000 ? value : null;
  }

  void _apply() {
    final width = _parsedWidth;
    final height = _parsedHeight;
    if (width == null || height == null) return;
    widget.onApply(width, height);
  }

  @override
  Widget build(BuildContext context) {
    final canApply = _parsedWidth != null && _parsedHeight != null;
    final sizing = FloatingCardSizing.insetAware(context);
    return FloatingCard(
      key: const ValueKey('canvas-resize-card'),
      title: widget.strings.t('moreResizeCanvas'),
      width: sizing.width,
      maxHeight: sizing.maxHeight,
      dragHandleKey: const ValueKey('canvas-resize-drag-handle'),
      closeButtonKey: const ValueKey('canvas-resize-close'),
      closeTooltip: widget.strings.t('close'),
      onClose: widget.onClose,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: TextField(
                  key: const ValueKey('canvas-resize-width'),
                  controller: _width,
                  keyboardType: TextInputType.number,
                  autofocus: true,
                  onChanged: (_) => setState(() {}),
                  onSubmitted: (_) => _apply(),
                  decoration: InputDecoration(
                    labelText: widget.strings.t('newDocWidth'),
                    suffixText: 'px',
                    border: const OutlineInputBorder(),
                  ),
                ),
              ),
              const Padding(
                padding: EdgeInsets.symmetric(horizontal: Gaps.s),
                child: Text('×'),
              ),
              Expanded(
                child: TextField(
                  key: const ValueKey('canvas-resize-height'),
                  controller: _height,
                  keyboardType: TextInputType.number,
                  onChanged: (_) => setState(() {}),
                  onSubmitted: (_) => _apply(),
                  decoration: InputDecoration(
                    labelText: widget.strings.t('newDocHeight'),
                    suffixText: 'px',
                    border: const OutlineInputBorder(),
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: Gaps.m),
          Row(
            mainAxisAlignment: MainAxisAlignment.end,
            children: [
              TextButton(
                key: const ValueKey('canvas-resize-cancel'),
                onPressed: widget.onClose,
                child: Text(widget.strings.t('cancel')),
              ),
              const SizedBox(width: Gaps.s),
              FilledButton(
                key: const ValueKey('canvas-resize-apply'),
                onPressed: canApply ? _apply : null,
                child: Text(widget.strings.t('apply')),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _MorePanel extends StatelessWidget {
  const _MorePanel({
    required this.session,
    required this.strings,
    required this.onSelect,
  });

  final PixelitySession session;
  final AppStrings strings;
  final ValueChanged<String> onSelect;

  @override
  Widget build(BuildContext context) {
    return ListView(
      shrinkWrap: true,
      scrollCacheExtent: const ScrollCacheExtent.pixels(600),
      padding: const EdgeInsets.only(bottom: Gaps.l),
      children: [
        ActionRow(
          key: const ValueKey('more-rename'),
          label: strings.t('moreRename'),
          icon: Icons.edit_outlined,
          onTap: () => onSelect('Renommer'),
        ),
        ActionRow(
          key: const ValueKey('more-save'),
          label: strings.t('moreSave'),
          icon: Icons.save_outlined,
          onTap: () => onSelect('Enregistrer'),
        ),
        ActionRow(
          key: const ValueKey('more-save-as'),
          label: strings.t('moreSaveAs'),
          icon: Icons.save_as_outlined,
          hint: session.document?.temporary ?? true
              ? strings.t('moreSaveAsTemporaryHint')
              : null,
          enabled: !(session.document?.temporary ?? true),
          onTap: () => onSelect('Enregistrer sous'),
        ),
        ActionRow(
          label: strings.t('moreExport'),
          icon: Icons.file_download_outlined,
          onTap: () => onSelect('Exporter'),
        ),
        const Divider(height: 1),
        ActionRow(
          key: const ValueKey('document-resize-canvas'),
          label: strings.t('moreResizeCanvas'),
          icon: Icons.aspect_ratio,
          onTap: () => onSelect('Redimensionner le canvas'),
        ),
        ToggleRow(
          key: const ValueKey('more-rulers'),
          label: strings.t('moreRulers'),
          value: session.showRulers,
          onChanged: (_) => onSelect('Règles'),
        ),
        ToggleRow(
          key: const ValueKey('more-grid'),
          label: strings.t('moreGrid'),
          value: session.showGrid,
          onChanged: (_) => onSelect('Grille'),
        ),
        ToggleRow(
          key: const ValueKey('more-guides'),
          label: strings.t('moreGuides'),
          value: session.showGuides,
          onChanged: (_) => onSelect('Repères'),
        ),
        ToggleRow(
          key: const ValueKey('more-snap'),
          label: strings.t('moreSnap'),
          value: session.snapEnabled,
          onChanged: (_) => onSelect('Magnétisme'),
        ),
        const Divider(height: 1),
        ActionRow(
          key: const ValueKey('more-properties'),
          label: strings.t('moreProperties'),
          icon: Icons.info_outline,
          onTap: () => onSelect('Propriétés'),
        ),
      ],
    );
  }
}
