import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../data/platform_io.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/session.dart';
import '../settings/settings_screen.dart';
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
import 'tool_bottom_router.dart';
import 'tool_rail.dart';
import 'tool_settings_panel.dart';

class EditorScreen extends StatefulWidget {
  const EditorScreen({
    super.key,
    required this.session,
    this.migratedBottomPillTools = kMigratedBottomPillTools,
  });

  final ImaginSession session;
  final Set<String> migratedBottomPillTools;

  @override
  State<EditorScreen> createState() => _EditorScreenState();
}

class _EditorScreenState extends State<EditorScreen> {
  /// Identifiant interne du volet de détails de l'outil actif (pas de bouton
  /// dédié dans le rail : il s'ouvre en cliquant sur l'outil lui-même).
  static const String _toolPanel = 'Outil';

  /// Panneau actif et son côté : les panneaux de la pilule gauche s'ouvrent à
  /// gauche, ceux des outils et de la couleur à droite. Un seul panneau à la
  /// fois, donc ouvrir d'un côté referme toujours un panneau ouvert de l'autre.
  String? _panel = _toolPanel;
  bool _panelOnLeft = false;
  final CanvasZoom _zoom = CanvasZoom();
  final ValueNotifier<int> _cropValidation = ValueNotifier<int>(0);

  static const double _headerRowHeight = 48;
  static const double _rightHeaderPillWidth = 148;

  @override
  void dispose() {
    _cropValidation.dispose();
    _zoom.dispose();
    super.dispose();
  }

  ImaginSession get session => widget.session;

  void _requestCropValidation() {
    _cropValidation.value++;
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final doc = session.document;
        if (doc == null) {
          return const Scaffold(
            body: Center(child: Text('Aucun document ouvert')),
          );
        }

        final media = MediaQuery.of(context);
        final statusTop = media.padding.top;
        final navBottom = media.viewPadding.bottom;
        // La première rangée de pastilles vit dans la zone d'en-tête, collée
        // sous la barre d'état ; les rails et panneaux commencent en dessous.
        final controlsTop = statusTop + Gaps.s;
        final panelTop = controlsTop + _headerRowHeight + 6;
        // Quitter + Calques occupent la gauche, Annuler|Zoom|Plus la droite :
        // on borne la pastille document centrée pour éviter les chevauchements.
        const leftHeaderEdge = 8.0 + 46.0 + 6.0 + 46.0;
        final halfWidth = media.size.width / 2;
        final docPillMaxWidth = math.max(
          90.0,
          math.min(
                halfWidth - leftHeaderEdge - 6.0,
                media.size.width -
                    8.0 -
                    _rightHeaderPillWidth -
                    6.0 -
                    halfWidth,
              ) *
              2,
        );
        final activeUsesBottomPill = usesBottomToolPill(
          session.activeToolId,
          migrated: widget.migratedBottomPillTools,
        );
        final bottomPill = buildBottomToolPill(
          context,
          session,
          migrated: widget.migratedBottomPillTools,
          onValidateCrop: _requestCropValidation,
        );
        // Un seul type de panneau : même largeur, même position, même mécanique.
        final panelWidth = (media.size.width * 0.34).clamp(240.0, 340.0);
        final panel = activeUsesBottomPill && _panel == _toolPanel
            ? null
            : _panel;
        final panelOnLeft = _panelOnLeft;

        return Scaffold(
          backgroundColor: Pal.bg,
          body: Stack(
            children: [
              Positioned.fill(
                child: ListenableBuilder(
                  listenable: _zoom,
                  builder: (context, _) => CanvasPane(
                    session: session,
                    zoom: _zoom,
                    cropValidation: _cropValidation,
                  ),
                ),
              ),
              if (bottomPill != null)
                Positioned(left: 0, right: 0, bottom: 0, child: bottomPill),
              Positioned(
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
                            left: 8,
                            top: 0,
                            width: 46,
                            child: Pill(
                              key: const ValueKey('editor-back-pill'),
                              child: PillButton(
                                key: const ValueKey('editor-back-button'),
                                icon: Icons.arrow_back,
                                tooltip: 'Retour aux documents',
                                active: false,
                                onTap: () => Navigator.of(context).maybePop(),
                              ),
                            ),
                          ),
                          Positioned(
                            left: 60,
                            top: 0,
                            width: 46,
                            child: Pill(
                              key: const ValueKey('editor-layers-pill'),
                              child: PillButton(
                                key: const ValueKey('rail-panel-Calques'),
                                icon: Icons.layers_outlined,
                                tooltip: 'Calques',
                                active: _panel == 'Calques' && _panelOnLeft,
                                onTap: () => _onRailPanel('Calques'),
                              ),
                            ),
                          ),
                          Positioned.fill(
                            child: Center(
                              child: ConstrainedBox(
                                constraints: BoxConstraints(
                                  maxWidth: docPillMaxWidth,
                                ),
                                child: Pill(
                                  key: const ValueKey('editor-document-pill'),
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 14,
                                    vertical: 6,
                                  ),
                                  child: Row(
                                    mainAxisSize: MainAxisSize.min,
                                    children: [
                                      const Icon(
                                        Icons.insert_drive_file_outlined,
                                        size: 16,
                                        color: Pal.textDim,
                                      ),
                                      const SizedBox(width: 8),
                                      Flexible(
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
                                                      fontWeight:
                                                          FontWeight.w600,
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
                                                          shape:
                                                              BoxShape.circle,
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
                                    ],
                                  ),
                                ),
                              ),
                            ),
                          ),
                          Positioned(
                            right: 8,
                            top: 0,
                            child: Pill(
                              key: const ValueKey('editor-undo-pill'),
                              axis: Axis.horizontal,
                              children: [
                                SizedBox(
                                  width: 46,
                                  child: PillButton(
                                    key: const ValueKey('editor-undo-button'),
                                    icon: Icons.undo,
                                    tooltip:
                                        'Annuler · appui long : historique',
                                    active: false,
                                    onTap: session.canUndo
                                        ? session.undo
                                        : null,
                                    onLongPress: () => setState(() {
                                      _panel = 'Historique';
                                      _panelOnLeft = false;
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
                                  width: 46,
                                  height: 40,
                                  child: _ZoomChip(zoom: _zoom),
                                ),
                                Container(
                                  width: 1,
                                  height: 22,
                                  color: Pal.glassBorder,
                                ),
                                SizedBox(
                                  width: 46,
                                  child: PillButton(
                                    key: const ValueKey('editor-more-button'),
                                    icon: Icons.more_horiz,
                                    tooltip: 'Plus',
                                    active: _panel == 'Plus' && !_panelOnLeft,
                                    onTap: () =>
                                        _selectPanel('Plus', left: false),
                                  ),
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
              if (panel != null)
                Positioned(
                  key: ValueKey(
                    panelOnLeft ? 'editor-panel-left' : 'editor-panel-right',
                  ),
                  left: panelOnLeft ? 62 : null,
                  right: panelOnLeft ? null : 62,
                  top: panelTop,
                  bottom: 8 + navBottom,
                  width: panelWidth,
                  child: GlassPanel(
                    radius: Radii.m,
                    blur: 22,
                    child: _panelWidget(context, panel),
                  ),
                ),
              Positioned(
                key: const ValueKey('editor-left-rail'),
                left: 8,
                top: panelTop,
                bottom: 8 + navBottom,
                width: 46,
                child: LeftSidebar(
                  session: session,
                  lowerPanelActions: _lowerPanelActions(),
                  activePanels: _activePanels(),
                  onPanel: _onRailPanel,
                  onTool: _onToolSelected,
                ),
              ),
              Positioned(
                key: const ValueKey('editor-rail'),
                right: 8,
                top: panelTop,
                bottom: 8 + navBottom,
                width: 46,
                child: RightSidebar(
                  session: session,
                  onTool: _onToolSelected,
                  onEffects: () => _selectPanel('Effets', left: false),
                  effectsActive: _panel == 'Effets' && !_panelOnLeft,
                ),
              ),
            ],
          ),
        );
      },
    );
  }

  List<RailPanelAction> _lowerPanelActions() => const [
    RailPanelAction(id: 'Réglages', icon: Icons.tune, tooltip: 'Réglages'),
  ];

  Set<String> _activePanels() => _panelOnLeft ? {?_panel} : const {};

  void _onRailPanel(String id) => _selectPanel(id, left: true);

  /// Cliquer un outil ouvre systématiquement son volet de détails (en
  /// remplaçant tout autre panneau ouvert). Cliquer à nouveau sur l'outil
  /// actif alors que son volet est déjà ouvert ferme le volet sans changer
  /// d'outil : il reste prêt à l'emploi avec ses réglages conservés.
  void _onToolSelected(String id) {
    if (usesBottomToolPill(id, migrated: widget.migratedBottomPillTools)) {
      // Un second appui sur le Recadrage quitte l'outil et revient à la Main,
      // ce qui valide aussi le cadre de recadrage en cours.
      if (id == 'crop' && session.activeToolId == id) {
        session.selectTool('hand');
      } else {
        session.selectTool(id);
      }
      setState(() => _panel = null);
      return;
    }
    final opensPanel = catalog.toolById(id)?.opensPanel ?? true;
    // Outil sans panneau (la Main) : il devient actif et referme tout volet
    // éventuellement ouvert, sans rien afficher à la place.
    if (!opensPanel) {
      session.selectTool(id);
      setState(() => _panel = null);
      return;
    }
    // Les outils de la pilule de gauche (Main, Disposition, Sélection,
    // Recadrage) ouvrent leur panneau à gauche ; ceux des pilules de droite
    // l'ouvrent à droite. Un seul panneau à la fois : l'autre côté se ferme.
    final panelOnLeft = catalog.isPrimaryTool(id);
    final sameTool = session.activeToolId == id;
    final showingToolPanel =
        _panel == _toolPanel && _panelOnLeft == panelOnLeft;
    if (sameTool && showingToolPanel) {
      setState(() => _panel = null);
      return;
    }
    session.selectTool(id);
    setState(() {
      _panel = _toolPanel;
      _panelOnLeft = panelOnLeft;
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

  Widget _panelWidget(BuildContext context, String id) {
    final close = _closePanel;
    return switch (id) {
      'Calques' => LayersPanel(session: session, onClose: close),
      'Réglages' => AdjustmentsPanel(session: session, onClose: close),
      'Effets' => EffectsPanel(session: session, onClose: close),
      'Automatique' => AutoActionsPanel(session: session, onClose: close),
      'Historique' => HistoryPanel(session: session, onClose: close),
      'Texte' => TextPanel(session: session, onClose: close),
      'Styles' => StylePanel(session: session, onClose: close),
      'Plus' => _MorePanel(
        session: session,
        onClose: close,
        onSelect: (action) => _onMoreAction(context, action),
      ),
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
      case 'Espace de travail':
        _closePanel();
        _showWorkspace(context);
      case 'Préférences':
        _closePanel();
        Navigator.of(context).push(
          MaterialPageRoute<void>(
            builder: (_) => SettingsScreen(session: session),
          ),
        );
      case 'Règles':
        session.toggleRulers();
      case 'Grille':
        session.toggleGrid();
      case 'Repères':
        session.toggleGuides();
      case 'Magnétisme':
        session.toggleSnap();
      case 'Fermer le document':
        _closePanel();
        session.closeDocument();
        Navigator.of(context).maybePop();
      default:
        // Le panneau Plus est ouvert depuis l'en-tête à droite : ses
        // sous-panneaux s'ouvrent du même côté.
        setState(() {
          _panel = action;
          _panelOnLeft = false;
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
    try {
      final bytes = await session.saveNativeDocument();
      if (!context.mounted) return;
      if (bytes == null) {
        showToast(context, 'Impossible d\'enregistrer le document');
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
        saved == null ? 'Enregistrement annulé' : 'Document enregistré',
      );
    } catch (error) {
      if (context.mounted) {
        showToast(context, 'Enregistrement impossible : $error');
      }
    }
  }

  /// Exporte rapidement en PNG puis ouvre la feuille de partage système.
  Future<void> _sharePng(BuildContext context) async {
    try {
      final artifact = await session.exportDocumentFile(
        ExportSettings(format: 'png'),
      );
      if (!context.mounted) return;
      if (artifact == null) {
        showToast(context, 'Export PNG impossible');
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
        shared ? '${artifact.fileName} partagé' : 'Partage annulé',
      );
    } catch (error) {
      if (context.mounted) showToast(context, 'Partage impossible : $error');
    }
  }

  void _showProperties(BuildContext context) {
    final doc = session.document!;
    showDialog<void>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Propriétés du document'),
        content: SizedBox(
          width: 360,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              InfoRow('Nom', doc.name),
              InfoRow('Dimensions', doc.sizeLabel),
              InfoRow('Résolution', '${doc.resolution.round()} dpi'),
              InfoRow('Profil', doc.colorSpace),
              InfoRow('Profondeur', '${doc.bitDepth} bits/canal'),
              InfoRow('Calques', '${session.layers.length}'),
              InfoRow(
                'Réglages appliqués',
                '${session.appliedAdjustments.length}',
              ),
              InfoRow('États d\'historique', '${session.history.length}'),
              InfoRow('Format natif', '.imgn (conteneur ZIP versionné)'),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: const Text('Fermer'),
          ),
        ],
      ),
    );
  }

  void _showWorkspace(BuildContext context) {
    showModalBottomSheet<void>(
      context: context,
      backgroundColor: Pal.surface,
      builder: (sheetContext) => Padding(
        padding: const EdgeInsets.only(bottom: Gaps.l),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const SheetGrabber(),
            const PanelHeader(
              title: 'Espace de travail',
              subtitle: 'Disposition des panneaux',
            ),
            for (final w in catalog.workspacePresets)
              ActionRow(
                label: w,
                icon: w == session.workspace
                    ? Icons.check_circle
                    : Icons.circle_outlined,
                onTap: () {
                  session.setWorkspace(w);
                  Navigator.pop(sheetContext);
                },
              ),
          ],
        ),
      ),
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
    return ListenableBuilder(
      listenable: zoom,
      builder: (context, _) => PopupMenuButton<double>(
        tooltip: 'Zoom',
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
          const PopupMenuItem(
            value: -1,
            height: 34,
            child: Text('Zoom avant', style: TextStyle(fontSize: 12)),
          ),
          const PopupMenuItem(
            value: -2,
            height: 34,
            child: Text('Zoom arrière', style: TextStyle(fontSize: 12)),
          ),
          const PopupMenuItem(
            value: 0,
            height: 34,
            child: Text('Ajuster à l\'écran', style: TextStyle(fontSize: 12)),
          ),
          const PopupMenuDivider(),
          for (final p in [25.0, 50.0, 100.0, 200.0, 400.0])
            PopupMenuItem(
              value: p,
              height: 34,
              child: Text(
                '${p.round()} %',
                style: const TextStyle(fontSize: 12),
              ),
            ),
        ],
        child: SizedBox.expand(
          child: Center(
            child: FittedBox(
              fit: BoxFit.scaleDown,
              child: Text(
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
    required this.onClose,
    required this.onSelect,
  });

  final ImaginSession session;
  final VoidCallback onClose;
  final ValueChanged<String> onSelect;

  @override
  Widget build(BuildContext context) {
    return Column(
      children: [
        PanelHeader(
          title: 'Plus',
          subtitle: 'Document, affichage et préférences',
          onClose: onClose,
        ),
        const Divider(height: 1),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.only(bottom: Gaps.l),
            children: [
              ActionRow(
                label: 'Exporter le document',
                hint: 'PNG, JPEG, WebP, TIFF ou destination',
                icon: Icons.file_download_outlined,
                onTap: () => onSelect('Exporter'),
              ),
              ActionRow(
                label: 'Enregistrer (.imgn)',
                hint: 'Conteneur natif',
                icon: Icons.save_outlined,
                onTap: () => onSelect('Enregistrer'),
              ),
              ActionRow(
                label: 'Partager (PNG)',
                hint: 'Feuille de partage système',
                icon: Icons.share_outlined,
                onTap: () => onSelect('Partager'),
              ),
              const Divider(height: 1),
              ActionRow(
                label: 'Propriétés du document',
                hint:
                    '${session.document?.sizeLabel} · ${session.document?.colorSpace}',
                icon: Icons.info_outline,
                onTap: () => onSelect('Propriétés'),
              ),
              ActionRow(
                label: 'Espace de travail',
                hint: session.workspace,
                icon: Icons.dashboard_customize_outlined,
                onTap: () => onSelect('Espace de travail'),
              ),
              const Divider(height: 1),
              ActionRow(
                label: 'Règles',
                hint: session.showRulers ? 'Affichées' : 'Masquées',
                icon: session.showRulers
                    ? Icons.check_box
                    : Icons.check_box_outline_blank,
                onTap: () => onSelect('Règles'),
              ),
              ActionRow(
                label: 'Grille',
                hint: session.showGrid ? 'Affichée' : 'Masquée',
                icon: session.showGrid
                    ? Icons.check_box
                    : Icons.check_box_outline_blank,
                onTap: () => onSelect('Grille'),
              ),
              ActionRow(
                label: 'Repères',
                hint: session.showGuides ? 'Affichés' : 'Masqués',
                icon: session.showGuides
                    ? Icons.check_box
                    : Icons.check_box_outline_blank,
                onTap: () => onSelect('Repères'),
              ),
              ActionRow(
                label: 'Magnétisme',
                hint: session.snapEnabled ? 'Activé' : 'Désactivé',
                icon: session.snapEnabled
                    ? Icons.check_box
                    : Icons.check_box_outline_blank,
                onTap: () => onSelect('Magnétisme'),
              ),
              const Divider(height: 1),
              ActionRow(
                label: 'Texte et typographie',
                hint: 'Police, corps, texte sur tracé',
                icon: Icons.title,
                onTap: () => onSelect('Texte'),
              ),
              ActionRow(
                label: 'Styles de calque',
                hint: 'Contour, ombre portée, remplissage',
                icon: Icons.auto_awesome,
                onTap: () => onSelect('Styles'),
              ),
              ActionRow(
                key: const ValueKey('auto-actions-entry'),
                label: 'Actions automatiques',
                hint: 'Amélioration, détourage, recadrage, super-résolution',
                icon: Icons.auto_fix_high,
                onTap: () => onSelect('Automatique'),
              ),
              const Divider(height: 1),
              ActionRow(
                label: 'Préférences',
                icon: Icons.settings_outlined,
                onTap: () => onSelect('Préférences'),
              ),
              const Divider(height: 1),
              ActionRow(
                label: 'Fermer le document',
                icon: Icons.close,
                onTap: () => onSelect('Fermer le document'),
              ),
            ],
          ),
        ),
      ],
    );
  }
}
