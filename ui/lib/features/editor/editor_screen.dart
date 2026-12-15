import 'package:material_ui/material_ui.dart';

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
import 'panels/color_panel.dart';
import 'panels/effects_panel.dart';
import 'panels/history_panel.dart';
import 'panels/layers_panel.dart';
import 'panels/library_panel.dart';
import 'tool_rail.dart';
import 'tool_settings_panel.dart';

class EditorScreen extends StatefulWidget {
  const EditorScreen({super.key, required this.session});

  final ImaginSession session;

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

  static const double _topBarHeight = 50;

  @override
  void dispose() {
    _zoom.dispose();
    super.dispose();
  }

  ImaginSession get session => widget.session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final doc = session.document;
        if (doc == null) {
          return const Scaffold(body: Center(child: Text('Aucun document ouvert')));
        }

        final media = MediaQuery.of(context);
        final statusTop = media.padding.top;
        final navBottom = media.viewPadding.bottom;
        final headerHeight = statusTop + _topBarHeight;
        final panelTop = headerHeight + Gaps.s;
        // Un seul type de panneau : même largeur, même position, même mécanique.
        final panelWidth = (media.size.width * 0.34).clamp(240.0, 340.0);
        final panel = _panel;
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
                    bottomInset: navBottom + 4,
                  ),
                ),
              ),
              Positioned(
                top: 0,
                left: 0,
                right: 0,
                child: GlassHeader(
                  child: SizedBox(
                    height: _topBarHeight,
                    child: _TopBar(
                      session: session,
                      zoom: _zoom,
                      onExport: () => _export(context),
                      onSaveNative: () => _saveNative(context),
                      onShare: () => _sharePng(context),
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
                width: 46,
                child: LeftRail(
                  session: session,
                  panelActions: _panelActions(),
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
                child: ToolRail(
                  session: session,
                  onTool: _onToolSelected,
                  onPickColor: () => _selectPanel('Couleur', left: false),
                ),
              ),
            ],
          ),
        );
      },
    );
  }

  List<RailPanelAction> _panelActions() => const [
        RailPanelAction(id: 'Calques', icon: Icons.layers_outlined, tooltip: 'Calques'),
        RailPanelAction(id: 'Réglages', icon: Icons.tune, tooltip: 'Réglages et couleur'),
        RailPanelAction(id: 'Effets', icon: Icons.auto_awesome, tooltip: 'Effets'),
        RailPanelAction(id: 'Plus', icon: Icons.more_horiz, tooltip: 'Plus'),
      ];

  Set<String> _activePanels() => _panelOnLeft ? {?_panel} : const {};

  void _onRailPanel(String id) => _selectPanel(id, left: true);

  /// Cliquer un outil ouvre systématiquement son volet de détails (en
  /// remplaçant tout autre panneau ouvert). Cliquer à nouveau sur l'outil
  /// actif alors que son volet est déjà ouvert ferme le volet sans changer
  /// d'outil : il reste prêt à l'emploi avec ses réglages conservés.
  void _onToolSelected(String id) {
    var opensPanel = true;
    for (final tool in catalog.tools) {
      if (tool.id == id) {
        opensPanel = tool.opensPanel;
        break;
      }
    }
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
    final panelOnLeft = catalog.primaryToolIds.contains(id);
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
      'Couleur' => ColorPanel(session: session, onClose: close),
      'Historique' => HistoryPanel(session: session, onClose: close),
      'Bibliothèque' => LibraryPanel(session: session, onClose: close),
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
          MaterialPageRoute<void>(builder: (_) => SettingsScreen(session: session)),
        );
      case 'Fermer le document':
        _closePanel();
        session.closeDocument();
        Navigator.of(context).maybePop();
      default:
        // Le panneau Plus appartient à la pilule de gauche : ses sous-panneaux
        // (Historique, Bibliothèque) s'ouvrent également à gauche.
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
      showToast(context, saved == null ? 'Enregistrement annulé' : 'Document enregistré');
    } catch (error) {
      if (context.mounted) showToast(context, 'Enregistrement impossible : $error');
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
              InfoRow('Réglages appliqués', '${session.appliedAdjustments.length}'),
              InfoRow('États d\'historique', '${session.history.length}'),
              InfoRow('Format natif', '.imgn (conteneur ZIP versionné)'),
            ],
          ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: const Text('Fermer')),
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
            const PanelHeader(title: 'Espace de travail', subtitle: 'Disposition des panneaux'),
            for (final w in catalog.workspacePresets)
              ActionRow(
                label: w,
                icon: w == session.workspace ? Icons.check_circle : Icons.circle_outlined,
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

class _TopBar extends StatelessWidget {
  const _TopBar({
    required this.session,
    required this.zoom,
    required this.onExport,
    required this.onSaveNative,
    required this.onShare,
  });

  final ImaginSession session;
  final CanvasZoom zoom;
  final VoidCallback onExport;
  final VoidCallback onSaveNative;
  final VoidCallback onShare;

  @override
  Widget build(BuildContext context) {
    final doc = session.document!;

    return Container(
      height: 46,
      color: Colors.transparent,
      child: Row(
        children: [
          const SizedBox(width: 2),
          IconButton(
            onPressed: () => Navigator.of(context).maybePop(),
            icon: const Icon(Icons.arrow_back, size: 18),
            tooltip: 'Retour aux documents',
            visualDensity: VisualDensity.compact,
          ),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                Row(
                  children: [
                    Flexible(
                      child: Text(
                        doc.name,
                        style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                    if (doc.dirty) ...[
                      const SizedBox(width: 5),
                      Container(width: 5, height: 5, decoration: const BoxDecoration(color: Pal.warn, shape: BoxShape.circle)),
                    ],
                  ],
                ),
                Text(
                  '${doc.sizeLabel} · ${doc.colorSpace}',
                  style: const TextStyle(fontSize: 10, color: Pal.textFaint, fontFeatures: [FontFeature.tabularFigures()]),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ],
            ),
          ),
          IconAction(icon: Icons.undo, tooltip: 'Annuler', onPressed: session.canUndo ? session.undo : null),
          IconAction(icon: Icons.redo, tooltip: 'Rétablir', onPressed: session.canRedo ? session.redo : null),
          _ZoomChip(zoom: zoom),
          const SizedBox(width: 2),
          _MoreMenu(
            session: session,
            onExport: onExport,
            onSaveNative: onSaveNative,
            onShare: onShare,
          ),
          const SizedBox(width: 4),
        ],
      ),
    );
  }
}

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
          const PopupMenuItem(value: -1, height: 34, child: Text('Zoom avant', style: TextStyle(fontSize: 12))),
          const PopupMenuItem(value: -2, height: 34, child: Text('Zoom arrière', style: TextStyle(fontSize: 12))),
          const PopupMenuItem(value: 0, height: 34, child: Text('Ajuster à l\'écran', style: TextStyle(fontSize: 12))),
          const PopupMenuDivider(),
          for (final p in [25.0, 50.0, 100.0, 200.0, 400.0])
            PopupMenuItem(value: p, height: 34, child: Text('${p.round()} %', style: const TextStyle(fontSize: 12))),
        ],
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 6),
          decoration: BoxDecoration(
            color: Pal.surfaceAlt,
            borderRadius: BorderRadius.circular(Radii.s),
            border: Border.all(color: Pal.border),
          ),
          child: Text(
            '${zoom.percent} %',
            style: const TextStyle(
              fontSize: 11,
              fontWeight: FontWeight.w600,
              fontFeatures: [FontFeature.tabularFigures()],
            ),
          ),
        ),
      ),
    );
  }
}

class _MoreMenu extends StatelessWidget {
  const _MoreMenu({
    required this.session,
    required this.onExport,
    required this.onSaveNative,
    required this.onShare,
  });
  final ImaginSession session;
  final VoidCallback onExport;
  final VoidCallback onSaveNative;
  final VoidCallback onShare;

  @override
  Widget build(BuildContext context) {
    return PopupMenuButton<String>(
      tooltip: 'Plus',
      icon: const Icon(Icons.more_horiz, size: 19, color: Pal.textDim),
      color: Pal.surfaceHigh,
      onSelected: (value) {
        switch (value) {
          case 'export':
            onExport();
          case 'save-native':
            onSaveNative();
          case 'share':
            onShare();
          case 'settings':
            if (context.mounted) {
              Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => SettingsScreen(session: session)));
            }
          case 'close':
            session.closeDocument();
            if (context.mounted) Navigator.of(context).maybePop();
          case 'rulers':
            session.toggleRulers();
          case 'grid':
            session.toggleGrid();
          case 'guides':
            session.toggleGuides();
          case 'snap':
            session.toggleSnap();
        }
      },
      itemBuilder: (_) => [
        const PopupMenuItem(value: 'export', height: 36, child: Text('Exporter…', style: TextStyle(fontSize: 12))),
        const PopupMenuItem(value: 'save-native', height: 36, child: Text('Enregistrer (.imgn)', style: TextStyle(fontSize: 12))),
        const PopupMenuItem(value: 'share', height: 36, child: Text('Partager (PNG)', style: TextStyle(fontSize: 12))),
        const PopupMenuDivider(),
        CheckedPopupMenuItem(value: 'rulers', checked: session.showRulers, height: 36, child: const Text('Règles', style: TextStyle(fontSize: 12))),
        CheckedPopupMenuItem(value: 'grid', checked: session.showGrid, height: 36, child: const Text('Grille', style: TextStyle(fontSize: 12))),
        CheckedPopupMenuItem(value: 'guides', checked: session.showGuides, height: 36, child: const Text('Repères', style: TextStyle(fontSize: 12))),
        CheckedPopupMenuItem(value: 'snap', checked: session.snapEnabled, height: 36, child: const Text('Magnétisme', style: TextStyle(fontSize: 12))),
        const PopupMenuDivider(),
        const PopupMenuItem(value: 'settings', height: 36, child: Text('Préférences', style: TextStyle(fontSize: 12))),
        const PopupMenuItem(value: 'close', height: 36, child: Text('Fermer le document', style: TextStyle(fontSize: 12))),
      ],
    );
  }
}

// ---------------------------------------------------------------------------
// Inspecteur (large) et barre inférieure (téléphone)
// ---------------------------------------------------------------------------

class _MorePanel extends StatelessWidget {
  const _MorePanel({required this.session, required this.onClose, required this.onSelect});

  final ImaginSession session;
  final VoidCallback onClose;
  final ValueChanged<String> onSelect;

  @override
  Widget build(BuildContext context) {
    return Column(
      children: [
        PanelHeader(title: 'Plus', subtitle: 'Outils, document et préférences', onClose: onClose),
        const Divider(height: 1),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.only(bottom: Gaps.l),
            children: [
              ActionRow(
                label: 'Bibliothèque de pinceaux et formes',
                hint: '${catalog.brushes.length} pinceaux · ${catalog.shapes.length} formes',
                icon: Icons.brush,
                onTap: () => onSelect('Bibliothèque'),
              ),
              ActionRow(
                label: 'Historique',
                hint: '${session.history.length} états',
                icon: Icons.history,
                onTap: () => onSelect('Historique'),
              ),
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
              ActionRow(
                label: 'Propriétés du document',
                hint: '${session.document?.sizeLabel} · ${session.document?.colorSpace}',
                icon: Icons.info_outline,
                onTap: () => onSelect('Propriétés'),
              ),
              ActionRow(
                label: 'Espace de travail',
                hint: session.workspace,
                icon: Icons.dashboard_customize_outlined,
                onTap: () => onSelect('Espace de travail'),
              ),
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
