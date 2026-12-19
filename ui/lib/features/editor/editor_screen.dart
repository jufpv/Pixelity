import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/services.dart' show LogicalKeyboardKey;
import 'package:material_ui/material_ui.dart';

import '../../core/floating_card.dart';
import '../../core/floating_window.dart';
import '../../core/l10n.dart';
import '../../core/pill.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../data/platform_io.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'canvas_view.dart';
import 'canvas_zoom.dart';
import 'export_sheet.dart';
import 'panels/adjustments_panel.dart';
import 'panels/auto_actions_panel.dart';
import 'panels/effects_panel.dart';
import 'panels/history_panel.dart';
import 'panels/layers_panel.dart';
import 'panels/style_panel.dart';
import 'panels/text_panel.dart';
import 'sidebar_groups.dart';
import 'bottom_pen_controls.dart';
import 'bottom_tool_pill.dart';
import 'tool_bottom_router.dart';
import 'tool_rail.dart';
import 'tool_settings_panel.dart';
import 'warp_tool_controller.dart';

enum _AddLayerAction { pixel, vector, text, importFile }

class EditorScreen extends StatefulWidget {
  const EditorScreen({
    super.key,
    required this.session,
    this.migratedBottomPillTools = kMigratedBottomPillTools,
    this.initialRecent,
    this.waitForCanvasFrame = false,
  });

  final ImaginSession session;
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

  /// Panneau actif et son côté : les panneaux s'ouvrent à gauche, sauf
  /// lorsque les calques sont affichés à gauche (outil Sélection de calque
  /// actif) : le panneau bascule alors à droite pour ne pas les recouvrir.
  String? _panel = _toolPanel;
  bool _panelOnLeft = true;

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

  /// Dernière empreinte de l'état qui pilote la coque (en-tête, rails et
  /// présence de la pilule du bas). Les réglages de panneau et les valeurs de
  /// contrôles n'en font pas partie : seuls les sous-arbres concernés écoutent
  /// la session.
  late String _shellSignature;

  /// Clé partagée par toutes les surfaces en verre de l'éditeur (y compris
  /// les popups des pilules du bas rendues via `OverlayPortal`).
  final BackdropKey _backdropKey = BackdropKey();

  @override
  void initState() {
    super.initState();
    _shellSignature = _computeShellSignature();
    _lastActiveToolId = widget.session.activeToolId;
    widget.session.addListener(_onSessionChanged);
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
    await session.openRecentAsync(recent);
    if (!mounted) return;
    _documentReady = true;
    _maybeFinishCanvasLoading();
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
      oldWidget.session.removeListener(_onSessionChanged);
      widget.session.addListener(_onSessionChanged);
      _optionsExpanded = false;
      _lastActiveToolId = widget.session.activeToolId;
    }
    _shellSignature = _computeShellSignature();
  }

  @override
  void dispose() {
    widget.session.removeListener(_onSessionChanged);
    _canvasReady.removeListener(_onCanvasReadyChanged);
    _canvasReady.dispose();
    _cropValidation.dispose();
    _penDraftController.dispose();
    _warpController.dispose();
    _zoom.dispose();
    super.dispose();
  }

  ImaginSession get session => widget.session;

  String _computeShellSignature() {
    final s = session;
    final doc = s.document;
    final document = doc == null
        ? '∅'
        : [
            doc.name,
            doc.dirty,
            doc.width,
            doc.height,
            doc.resolution,
            doc.colorSpace,
            doc.bitDepth,
            doc.seed,
          ].join('\u0001');
    final toolId = s.activeToolId;
    final hasBottomPill =
        usesBottomToolPill(toolId, migrated: widget.migratedBottomPillTools) &&
        (s.activeTool.options.isNotEmpty || toolId == catalog.booleanToolId);
    final layersLayout = s.layers
        .map(
          (l) =>
              '${l.id}:${l.depth}:${l.isGroup ? 1 : 0}:${l.hasMask ? 1 : 0}:'
              '${l.styles != null ? 1 : 0}:${l.effects.isNotEmpty ? 1 : 0}:'
              '${l.locked ? 1 : 0}',
        )
        .join(',');
    return [
      s.language,
      document,
      toolId,
      hasBottomPill ? 'bottom' : 'panel',
      s.canUndo ? 'undo' : '-',
      s.canRedo ? 'redo' : '-',
      layersLayout,
      (s.selectedLayerIds.toList()..sort()).join(','),
    ].join('\u0002');
  }

  bool _toolShowsOptions(String id) {
    if (id == 'hand') return false;
    final tool = catalog.toolById(id);
    return usesBottomToolPill(id, migrated: widget.migratedBottomPillTools) &&
        ((tool?.options.isNotEmpty ?? false) || id == catalog.booleanToolId);
  }

  void _onSessionChanged() {
    if (!mounted) return;
    final activeToolId = session.activeToolId;
    if (activeToolId != _lastActiveToolId) {
      _lastActiveToolId = activeToolId;
      _optionsExpanded = _toolShowsOptions(activeToolId);
    }
    final signature = _computeShellSignature();
    if (signature == _shellSignature) return;
    _shellSignature = signature;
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
      if (!_isEditingText && session.canUndo) session.undo();
    },
    const SingleActivator(LogicalKeyboardKey.keyZ, meta: true): () {
      if (!_isEditingText && session.canUndo) session.undo();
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

    final media = MediaQuery.of(context);
    final statusTop = media.padding.top;
    final navBottom = media.viewPadding.bottom;
    final safeLeft = media.padding.left;
    final safeRight = media.padding.right;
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
        media.size.width - undoPillRight - _rightHeaderPillWidth;
    final filePillAvailableWidth = math.max(
      _pillWidth,
      undoPillLeft - 6.0 - filePillLeft,
    );
    final showFileDetails = filePillAvailableWidth >= _filePillMinExpandedWidth;
    final activeUsesBottomPill = usesBottomToolPill(
      session.activeToolId,
      migrated: widget.migratedBottomPillTools,
    );
    // Zone de calques à gauche : sa largeur s'adapte aux lignes de calques,
    // sans dépasser l'espace utile de l'écran.
    final availableLayersWidth = math.max(
      72.0,
      media.size.width -
          safeLeft -
          safeRight -
          8.0 -
          8.0 -
          _railColumnWidth -
          8.0,
    );
    final layersSidebarWidth = math.min(
      layersPanelWidth(session.layers),
      availableLayersWidth,
    );
    final hasBottomPill =
        activeUsesBottomPill &&
        (session.activeTool.options.isNotEmpty ||
            session.activeToolId == catalog.booleanToolId);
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
                axis: Axis.vertical,
              );
              return pill ?? const SizedBox.shrink();
            },
          )
        : null;
    // Un seul type de panneau : même largeur, même position, même mécanique.
    // Sur téléphone, le panneau occupe l'espace utile entre les zones fixes ;
    // sur tablette il reste borné à 340 px pour préserver le canevas.
    final requestedPanelWidth = (media.size.width * 0.70).clamp(240.0, 340.0);
    final panel = _panel == 'Plus'
        ? null
        : (activeUsesBottomPill && _panel == _toolPanel ? null : _panel);
    final showLayersPanel = session.activeToolId == catalog.layerSelectToolId;
    // Les calques occupent la gauche : un panneau ouvert passe à droite pour
    // rester visible sans les recouvrir, et s'arrête avant le dock d'outils.
    final panelOnLeft = _panelOnLeft && !showLayersPanel;
    final bottomInset = 8.0 + navBottom;
    final toolRight = 8.0 + safeRight;
    final panelRight = toolRight + _railColumnWidth + 6.0;
    final availablePanelWidth = math.max(
      120.0,
      panelOnLeft
          ? media.size.width -
                safeLeft -
                safeRight -
                8.0 -
                8.0 -
                _railColumnWidth -
                6.0
          : media.size.width -
                safeLeft -
                safeRight -
                8.0 -
                layersSidebarWidth -
                6.0 -
                panelRight,
    );
    final panelWidth = math.min(requestedPanelWidth, availablePanelWidth);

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
                            onTap: () => Navigator.of(context).maybePop(),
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
                            onTap: () => _selectPanel('Plus', left: true),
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
                                    onTap: () =>
                                        _selectPanel('Plus', left: true),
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
                                  _panelOnLeft = true;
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
          if (showLayersPanel)
            Positioned(
              key: const ValueKey('editor-layers-panel'),
              left: 8.0 + safeLeft,
              top: panelTop,
              bottom: bottomInset,
              width: layersSidebarWidth,
              child: LayersSidebar(
                session: session,
                onAddLayer: _addLayerWithTypeChoice,
              ),
            ),
          if (panel != null)
            Positioned(
              key: ValueKey(
                panelOnLeft ? 'editor-panel-left' : 'editor-panel-right',
              ),
              left: panelOnLeft ? 8.0 + safeLeft : null,
              right: panelOnLeft ? null : panelRight,
              top: panelTop,
              bottom: bottomInset,
              width: panelWidth,
              child: GlassPanel(
                radius: Radii.m,
                blur: 22,
                child: ListenableBuilder(
                  listenable: session,
                  builder: (context, _) =>
                      _panelWidget(screenContext, panel, l10n),
                ),
              ),
            ),
          Positioned(
            right: toolRight,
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
                    ? const Offset(-1, 0)
                    : const Offset(1, 0);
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
              child: _optionsExpanded && bottomPill != null && panel == null
                  ? KeyedSubtree(
                      key: const ValueKey('editor-options-row'),
                      child: Column(
                        children: [
                          OptionsClosePill(onTap: _closeOptions),
                          const SizedBox(height: Gaps.s),
                          Expanded(child: bottomPill),
                        ],
                      ),
                    )
                  : KeyedSubtree(
                      key: const ValueKey('editor-rail'),
                      child: ToolRailSidebar(
                        session: session,
                        onTool: _onToolSelected,
                        onEffects: () => _selectPanel('Effets', left: true),
                        effectsActive: _panel == 'Effets' && _panelOnLeft,
                        panelActions: _railPanelActions(l10n),
                        activePanels: _activePanels(),
                        onPanel: _onRailPanel,
                      ),
                    ),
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
                    math.max(240.0, media.size.width - 24),
                  ),
                  maxHeight: math.max(
                    180.0,
                    media.size.height - media.padding.vertical - 16,
                  ),
                  dragHandleKey: const ValueKey('plus-window-drag-handle'),
                  closeButtonKey: const ValueKey('plus-window-close'),
                  closeTooltip: l10n.t('close'),
                  contentPadding: EdgeInsets.zero,
                  child: _MorePanel(
                    session: session,
                    strings: l10n,
                    onSelect: (action) => _onMoreAction(screenContext, action),
                  ),
                ),
              ),
            ),
        ],
      ),
    );

    return AppStringsScope(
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
    );
  }

  List<RailPanelAction> _railPanelActions(AppStrings l10n) => [
    RailPanelAction(
      id: 'Styles',
      icon: Icons.auto_awesome,
      tooltip: l10n.t('moreStyles'),
    ),
    RailPanelAction(
      id: 'Automatique',
      icon: Icons.auto_fix_high,
      tooltip: l10n.t('moreAuto'),
    ),
    RailPanelAction(
      id: 'Réglages',
      icon: Icons.tune,
      tooltip: l10n.t('settings'),
    ),
  ];

  Set<String> _activePanels() => {?_panel};

  void _onRailPanel(String id) => _selectPanel(id, left: true);

  /// Cliquer un outil ouvre systématiquement son volet de détails (en
  /// remplaçant tout autre panneau ouvert). Cliquer à nouveau sur l'outil
  /// actif alors que son volet est déjà ouvert ferme le volet sans changer
  /// d'outil : il reste prêt à l'emploi avec ses réglages conservés.
  void _closeOptions() {
    session.selectTool('hand');
    setState(() {
      _optionsExpanded = false;
      _panel = null;
    });
  }

  void _onToolSelected(String id) {
    final resolvedId = id;
    if (usesBottomToolPill(
      resolvedId,
      migrated: widget.migratedBottomPillTools,
    )) {
      // Un second appui sur le Rognage quitte l'outil, valide le cadre en
      // cours et réaffiche la barre d'outils.
      if (resolvedId == 'crop' && session.activeToolId == resolvedId) {
        _requestCropValidation();
        setState(() {
          _panel = null;
          _optionsExpanded = false;
        });
        return;
      }
      session.selectTool(resolvedId);
      final tool = catalog.toolById(resolvedId);
      final hasOptions =
          (tool?.options.isNotEmpty ?? false) ||
          resolvedId == catalog.booleanToolId;
      setState(() {
        _panel = null;
        _optionsExpanded = resolvedId != 'hand' && hasOptions;
      });
      return;
    }
    final opensPanel = catalog.toolById(resolvedId)?.opensPanel ?? true;
    // Outil sans panneau (la Main) : il devient actif et referme tout volet
    // éventuellement ouvert, sans rien afficher à la place.
    if (!opensPanel) {
      session.selectTool(resolvedId);
      setState(() {
        _panel = null;
        _optionsExpanded = false;
      });
      return;
    }
    // Les panneaux d'outils s'ouvrent à gauche, sauf quand les calques sont
    // affichés à gauche : ils passent alors à droite. Un seul panneau à la
    // fois : un autre panneau ouvert est remplacé.
    const panelOnLeft = true;
    final sameTool = session.activeToolId == resolvedId;
    final showingToolPanel =
        _panel == _toolPanel && _panelOnLeft == panelOnLeft;
    if (sameTool && showingToolPanel) {
      setState(() => _panel = null);
      return;
    }
    session.selectTool(resolvedId);
    setState(() {
      _panel = _toolPanel;
      _panelOnLeft = panelOnLeft;
      _optionsExpanded = false;
    });
  }

  /// Bascule un panneau sur le côté demandé ; ouvrir un panneau d'un côté
  /// referme automatiquement celui qui était ouvert de l'autre.
  void _selectPanel(String id, {required bool left}) {
    setState(() {
      if (_panel == id && _panelOnLeft == left) {
        _panel = null;
      } else {
        _panel = id;
        _panelOnLeft = left;
      }
    });
  }

  void _closePanel() => setState(() => _panel = null);

  Widget _panelWidget(BuildContext context, String id, AppStrings l10n) {
    final close = _closePanel;
    return switch (id) {
      'Réglages' => AdjustmentsPanel(session: session, onClose: close),
      'Effets' => EffectsPanel(session: session, onClose: close),
      'Automatique' => AutoActionsPanel(session: session, onClose: close),
      'Historique' => HistoryPanel(session: session, onClose: close),
      'Texte' => TextPanel(session: session, onClose: close),
      'Styles' => StylePanel(session: session, onClose: close),
      _toolPanel => ToolSettingsPanel(session: session, onClose: close),
      _ => ToolSettingsPanel(session: session, onClose: close),
    };
  }

  void _onMoreAction(BuildContext context, String action) {
    switch (action) {
      case 'Exporter':
        _closePanel();
        _export(context);
      case 'Enregistrer':
        _closePanel();
        _saveNative(context);
      case 'Partager':
        _closePanel();
        _sharePng(context);
      case 'Propriétés':
        _closePanel();
        _showProperties(context);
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
        // sous-panneaux s'ouvrent à gauche, comme les autres panneaux.
        setState(() {
          _panel = action;
          _panelOnLeft = true;
        });
    }
  }

  Future<void> _export(BuildContext context) async {
    final result = await showExportSheet(context, session);
    if (result != null && context.mounted) {
      showToast(context, result);
    }
  }

  /// Sérialise le document au format natif et ouvre l'enregistrement natif.
  Future<void> _saveNative(BuildContext context) async {
    final l10n = AppStrings.of(context);
    try {
      final bytes = await session.saveNativeDocument();
      if (!context.mounted) return;
      if (bytes == null) {
        showToast(context, l10n.t('saveImpossible'));
        return;
      }
      final name = '${session.document?.name ?? 'document'}.imgn';
      final saved = await PlatformIo.instance.saveDocument(
        name: name,
        bytes: bytes,
        mimeType: 'application/octet-stream',
      );
      if (!context.mounted) return;
      showToast(
        context,
        saved == null ? l10n.t('saveCancelled') : l10n.t('savedOk'),
      );
    } catch (error) {
      if (context.mounted) {
        showToast(context, l10n.format('saveError', {'error': '$error'}));
      }
    }
  }

  /// Exporte rapidement en PNG puis ouvre la feuille de partage système.
  Future<void> _sharePng(BuildContext context) async {
    final l10n = AppStrings.of(context);
    try {
      final artifact = await session.exportDocumentFile(
        ExportSettings(format: 'png'),
      );
      if (!context.mounted) return;
      if (artifact == null) {
        showToast(context, l10n.t('exportPngImpossible'));
        return;
      }
      final shared = await PlatformIo.instance.shareDocument(
        name: artifact.fileName,
        bytes: artifact.bytes,
        mimeType: artifact.mimeType,
      );
      if (!context.mounted) return;
      showToast(
        context,
        shared
            ? l10n.format('sharedOk', {'name': artifact.fileName})
            : l10n.t('shareCancelled'),
      );
    } catch (error) {
      if (context.mounted) {
        showToast(context, l10n.format('shareError', {'error': '$error'}));
      }
    }
  }

  void _showProperties(BuildContext context) {
    final doc = session.document!;
    final l10n = AppStrings.of(context);
    showDialog<void>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(l10n.t('propertiesTitle')),
        content: SizedBox(
          width: 360,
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
                '.imgn (conteneur ZIP versionné)',
              ),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: Text(l10n.t('close')),
          ),
        ],
      ),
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

  final ImaginSession session;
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
  late String _signature;

  @override
  void initState() {
    super.initState();
    _signature = _computeSignature();
    widget.session.addListener(_onSessionChanged);
  }

  @override
  void didUpdateWidget(covariant _CanvasSessionHost oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      oldWidget.session.removeListener(_onSessionChanged);
      widget.session.addListener(_onSessionChanged);
    }
    _signature = _computeSignature();
  }

  @override
  void dispose() {
    widget.session.removeListener(_onSessionChanged);
    super.dispose();
  }

  String _computeSignature() {
    final s = widget.session;
    final doc = s.document;
    final preview = s.preview;
    final selection = s.selection;
    final crop = s.crop;
    final buffer = StringBuffer()
      ..write(
        doc == null
            ? '∅'
            : '${doc.name}|${doc.width}|${doc.height}|'
                  '${doc.resolution}|${doc.colorSpace}|${doc.bitDepth}|'
                  '${doc.seed}',
      )
      ..write('|tool:${s.activeToolId}')
      ..write(
        '|preview:${preview.exposure},${preview.contrast},'
        '${preview.saturation},${preview.temperature}',
      )
      ..write('|bypass:${s.previewBypass ? 1 : 0}')
      ..write(
        '|view:${s.showRulers ? 1 : 0}${s.showGrid ? 1 : 0}'
        '${s.showGuides ? 1 : 0}${s.brushCursor ? 1 : 0}',
      );
    if (selection == null) {
      buffer.write('|sel:-');
    } else {
      buffer.write(
        '|sel:${selection.x},${selection.y},${selection.width},'
        '${selection.height},${selection.coverage}',
      );
    }
    if (crop == null) {
      buffer.write('|crop:-');
    } else {
      buffer.write(
        '|crop:${crop.x},${crop.y},${crop.width},${crop.height},'
        '${crop.angleDegrees}',
      );
    }
    return buffer.toString();
  }

  void _onSessionChanged() {
    if (!mounted) return;
    final signature = _computeSignature();
    if (signature == _signature) return;
    _signature = signature;
    setState(() {});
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

class _MorePanel extends StatelessWidget {
  const _MorePanel({
    required this.session,
    required this.strings,
    required this.onSelect,
  });

  final ImaginSession session;
  final AppStrings strings;
  final ValueChanged<String> onSelect;

  @override
  Widget build(BuildContext context) {
    return ListView(
      shrinkWrap: true,
      padding: const EdgeInsets.only(bottom: Gaps.l),
      children: [
        ActionRow(
          label: strings.t('moreProperties'),
          icon: Icons.info_outline,
          onTap: () => onSelect('Propriétés'),
        ),
        const Divider(height: 1),
        ActionRow(
          label: strings.t('moreRulers'),
          icon: session.showRulers
              ? Icons.check_box
              : Icons.check_box_outline_blank,
          onTap: () => onSelect('Règles'),
        ),
        ActionRow(
          label: strings.t('moreGrid'),
          icon: session.showGrid
              ? Icons.check_box
              : Icons.check_box_outline_blank,
          onTap: () => onSelect('Grille'),
        ),
        ActionRow(
          label: strings.t('moreGuides'),
          icon: session.showGuides
              ? Icons.check_box
              : Icons.check_box_outline_blank,
          onTap: () => onSelect('Repères'),
        ),
        ActionRow(
          label: strings.t('moreSnap'),
          icon: session.snapEnabled
              ? Icons.check_box
              : Icons.check_box_outline_blank,
          onTap: () => onSelect('Magnétisme'),
        ),
        const Divider(height: 1),
        ActionRow(
          label: strings.t('moreSave'),
          icon: Icons.save_outlined,
          onTap: () => onSelect('Enregistrer'),
        ),
        ActionRow(
          label: strings.t('moreExport'),
          icon: Icons.file_download_outlined,
          onTap: () => onSelect('Exporter'),
        ),
        ActionRow(
          label: strings.t('moreShare'),
          icon: Icons.share_outlined,
          onTap: () => onSelect('Partager'),
        ),
      ],
    );
  }
}
