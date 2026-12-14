import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/session.dart';
import '../settings/settings_screen.dart';
import 'canvas_view.dart';
import 'context_bar.dart';
import 'export_sheet.dart';
import 'panels/adjustments_panel.dart';
import 'panels/color_panel.dart';
import 'panels/effects_panel.dart';
import 'panels/history_panel.dart';
import 'panels/layers_panel.dart';
import 'panels/library_panel.dart';
import 'tool_rail.dart';

class EditorScreen extends StatefulWidget {
  const EditorScreen({super.key, required this.session});

  final ImaginSession session;

  @override
  State<EditorScreen> createState() => _EditorScreenState();
}

class _EditorScreenState extends State<EditorScreen> {
  static const double _wideBreakpoint = 1020;

  int _narrowTab = -1;
  String _widePanel = 'Réglages';
  String? _phonePanel;
  bool _layersOpen = true;
  bool _inspectorOpen = true;

  static const double _chromeTop = 8;
  static const double _topBarHeight = 46;
  static const double _contextHeight = 44;
  static double get _panelTop => _chromeTop + _topBarHeight + Gaps.s + _contextHeight + Gaps.s;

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

        return Scaffold(
          backgroundColor: Pal.bg,
          body: SafeArea(
            child: LayoutBuilder(
              builder: (context, constraints) {
                final wide = constraints.maxWidth >= _wideBreakpoint;
                return Stack(
                  children: [
                    Positioned.fill(
                      child: CanvasPane(
                        session: session,
                        bottomInset: wide ? 0 : 70,
                        leftInset: wide && _layersOpen ? 296 : 0,
                        rightInset: wide
                            ? 54 + (_inspectorOpen ? 346 : 0)
                            : 54,
                      ),
                    ),
                    _buildChrome(context),
                    if (wide) ..._buildWidePanels(context) else ..._buildPhonePanels(context),
                  ],
                );
              },
            ),
          ),
        );
      },
    );
  }

  // --- chrome flottant -----------------------------------------------------
  Widget _buildChrome(BuildContext context) {
    return Positioned(
      top: _chromeTop,
      left: 8,
      right: 8,
      child: Column(
        children: [
          GlassPanel(
            radius: Radii.m,
            child: SizedBox(height: _topBarHeight, child: _TopBar(session: session)),
          ),
          const SizedBox(height: Gaps.s),
          GlassPanel(
            radius: Radii.m,
            child: ContextBar(session: session),
          ),
        ],
      ),
    );
  }

  // --- panneaux flottants (tablette / desktop) -----------------------------
  List<Widget> _buildWidePanels(BuildContext context) {
    return [
      if (_layersOpen)
        Positioned(
          left: 8,
          top: _panelTop,
          bottom: 8,
          width: 288,
          child: GlassPanel(
            child: LayersPanel(
              session: session,
              onClose: () => setState(() => _layersOpen = false),
            ),
          ),
        ),
      Positioned(
        right: 8,
        top: _panelTop,
        bottom: 8,
        width: 46,
        child: GlassPanel(
          radius: 23,
          blur: 22,
          child: ToolRail(
            session: session,
            onPickColor: () => _showWideInspector('Couleur'),
            layersOpen: _layersOpen,
            inspectorOpen: _inspectorOpen,
            onToggleLayers: () => setState(() => _layersOpen = !_layersOpen),
            onToggleInspector: () => setState(() => _inspectorOpen = !_inspectorOpen),
          ),
        ),
      ),
      if (_inspectorOpen)
        Positioned(
          right: 62,
          top: _panelTop,
          bottom: 8,
          width: 338,
          child: GlassPanel(
            child: _Inspector(
              session: session,
              panel: _widePanel,
              onChanged: (p) => setState(() => _widePanel = p),
              onClose: () => setState(() => _inspectorOpen = false),
            ),
          ),
        ),
    ];
  }

  // --- panneaux flottants (téléphone) --------------------------------------
  List<Widget> _buildPhonePanels(BuildContext context) {
    final size = MediaQuery.sizeOf(context);
    final panel = _phonePanel;

    return [
      if (panel != null)
        Positioned(
          left: 8,
          right: 8,
          bottom: 70,
          height: math.min(size.height * 0.58, 520),
          child: GlassPanel(child: _phonePanelWidget(panel)),
        )
      else
        Positioned(
          right: 8,
          top: _panelTop,
          bottom: 70,
          width: 46,
          child: GlassPanel(
            radius: 23,
            blur: 22,
            child: ToolRail(
              session: session,
              onPickColor: () => _selectPhonePanel('Couleur'),
              onToggleLayers: () => _selectPhonePanel('Calques'),
              onToggleInspector: () => _selectPhonePanel('Réglages'),
            ),
          ),
        ),
      Positioned(
        left: 8,
        right: 8,
        bottom: 8,
        child: GlassPanel(
          radius: Radii.l,
          blur: 24,
          child: SizedBox(
            height: 54,
            child: _BottomNav(index: _narrowTab, onChanged: _onDockTap),
          ),
        ),
      ),
    ];
  }

  Widget _phonePanelWidget(String panel) {
    void close() => _closePhonePanel();
    return switch (panel) {
      'Calques' => LayersPanel(session: session, onClose: close),
      'Effets' => EffectsPanel(session: session, onClose: close),
      'Couleur' => ColorPanel(session: session, onClose: close),
      'Historique' => HistoryPanel(session: session, onClose: close),
      'Bibliothèque' => LibraryPanel(session: session, onClose: close),
      'Plus' => _MorePanel(
          session: session,
          onClose: close,
          onSelect: (action) => _onMoreAction(context, action),
        ),
      _ => AdjustmentsPanel(session: session, onClose: close),
    };
  }

  void _selectPhonePanel(String panel) {
    setState(() {
      _phonePanel = _phonePanel == panel ? null : panel;
      _narrowTab = _phonePanel == null ? -1 : _dockIndexFor(panel);
    });
  }

  int _dockIndexFor(String panel) =>
      const ['Calques', 'Réglages', 'Effets', 'Couleur', 'Plus'].indexOf(panel);

  void _closePhonePanel() {
    setState(() {
      _phonePanel = null;
      _narrowTab = -1;
    });
  }

  void _onDockTap(int index) {
    const targets = ['Calques', 'Réglages', 'Effets', 'Couleur', 'Plus'];
    _selectPhonePanel(targets[index]);
  }

  void _showWideInspector(String panel) {
    setState(() {
      _inspectorOpen = true;
      _widePanel = panel;
    });
  }

  void _onMoreAction(BuildContext context, String action) {
    switch (action) {
      case 'Exporter':
        _closePhonePanel();
        _export(context);
      case 'Propriétés':
        _closePhonePanel();
        _showProperties(context);
      case 'Espace de travail':
        _closePhonePanel();
        _showWorkspace(context);
      case 'Préférences':
        _closePhonePanel();
        Navigator.of(context).push(
          MaterialPageRoute<void>(builder: (_) => SettingsScreen(session: session)),
        );
      case 'Fermer le document':
        _closePhonePanel();
        session.closeDocument();
        Navigator.of(context).maybePop();
      default:
        setState(() {
          _phonePanel = action;
          _narrowTab = _dockIndexFor(action);
        });
    }
  }

  Future<void> _export(BuildContext context) async {
    final result = await showExportSheet(context, session);
    if (result != null && context.mounted) {
      session.pushHistory('Export du document', Icons.file_download_outlined);
      showToast(context, result);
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
              _PropRow('Nom', doc.name),
              _PropRow('Dimensions', doc.sizeLabel),
              _PropRow('Résolution', '${doc.resolution.round()} dpi'),
              _PropRow('Profil', doc.colorSpace),
              _PropRow('Profondeur', '${doc.bitDepth} bits/canal'),
              _PropRow('Calques', '${session.layers.length}'),
              _PropRow('Réglages appliqués', '${session.appliedAdjustments.length}'),
              _PropRow('États d\'historique', '${session.history.length}'),
              _PropRow('Format natif', '.imgn (conteneur ZIP versionné)'),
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

class _PropRow extends StatelessWidget {
  const _PropRow(this.label, this.value);
  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 5),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(width: 150, child: Text(label, style: const TextStyle(fontSize: 12, color: Pal.textDim))),
          Expanded(child: Text(value, style: const TextStyle(fontSize: 12))),
        ],
      ),
    );
  }
}

// ---------------------------------------------------------------------------
// Barre supérieure
// ---------------------------------------------------------------------------

class _TopBar extends StatelessWidget {
  const _TopBar({required this.session});
  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    final doc = session.document!;
    final compact = MediaQuery.sizeOf(context).width < 620;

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
          if (!compact) ...[
            _ZoomMenu(session: session),
            const SizedBox(width: 2),
          ],
          _MoreMenu(session: session),
          const SizedBox(width: 4),
        ],
      ),
    );
  }
}

class _ZoomMenu extends StatelessWidget {
  const _ZoomMenu({required this.session});
  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return PopupMenuButton<double>(
      tooltip: 'Zoom',
      initialValue: session.zoom,
      onSelected: session.setZoom,
      color: Pal.surfaceHigh,
      itemBuilder: (_) => [
        for (final z in [0.1, 0.25, 0.32, 0.5, 1.0, 2.0, 4.0])
          PopupMenuItem(value: z, height: 34, child: Text('${(z * 100).round()} %', style: const TextStyle(fontSize: 12))),
        const PopupMenuDivider(),
        PopupMenuItem(
          height: 34,
          onTap: session.fitScreen,
          child: const Text('Ajuster à l\'écran', style: TextStyle(fontSize: 12)),
        ),
      ],
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 6),
        decoration: BoxDecoration(
          color: Pal.surfaceAlt,
          borderRadius: BorderRadius.circular(Radii.s),
          border: Border.all(color: Pal.border),
        ),
        child: Text(
          '${(session.zoom * 100).round()} %',
          style: const TextStyle(fontSize: 11, fontWeight: FontWeight.w600, fontFeatures: [FontFeature.tabularFigures()]),
        ),
      ),
    );
  }
}

class _MoreMenu extends StatelessWidget {
  const _MoreMenu({required this.session});
  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return PopupMenuButton<String>(
      tooltip: 'Plus',
      icon: const Icon(Icons.more_horiz, size: 19, color: Pal.textDim),
      color: Pal.surfaceHigh,
      onSelected: (value) async {
        switch (value) {
          case 'export':
            final result = await showExportSheet(context, session);
            if (result != null && context.mounted) showToast(context, result);
          case 'settings':
            if (context.mounted) {
              Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => SettingsScreen(session: session)));
            }
          case 'close':
            session.closeDocument();
            if (context.mounted) Navigator.of(context).maybePop();
          case 'fit':
            session.fitScreen();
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

class _Inspector extends StatelessWidget {
  const _Inspector({
    required this.session,
    required this.panel,
    required this.onChanged,
    this.onClose,
  });

  final ImaginSession session;
  final String panel;
  final ValueChanged<String> onChanged;
  final VoidCallback? onClose;

  static const _tabs = ['Réglages', 'Effets', 'Couleur', 'Historique', 'Biblio'];

  @override
  Widget build(BuildContext context) {
    final widget = switch (panel) {
      'Effets' => EffectsPanel(session: session),
      'Couleur' => ColorPanel(session: session),
      'Historique' => HistoryPanel(session: session),
      'Biblio' => LibraryPanel(session: session),
      _ => AdjustmentsPanel(session: session),
    };

    return Column(
      children: [
        SizedBox(
          height: 38,
          child: Row(
            children: [
              Expanded(
                child: ListView(
                  scrollDirection: Axis.horizontal,
                  padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 4),
                  children: [
              for (final t in _tabs)
                Padding(
                  padding: const EdgeInsets.only(right: 4),
                  child: InkWell(
                    onTap: () => onChanged(t),
                    borderRadius: BorderRadius.circular(Radii.s),
                    child: Container(
                      padding: const EdgeInsets.symmetric(horizontal: 5),
                      alignment: Alignment.center,
                      decoration: BoxDecoration(
                        color: t == panel ? Pal.accentSoft : Colors.transparent,
                        borderRadius: BorderRadius.circular(Radii.s),
                        border: Border.all(color: t == panel ? Pal.accent.withValues(alpha: 0.5) : Colors.transparent),
                      ),
                      child: Text(
                        t,
                        style: TextStyle(
                          fontFamily: UiFont.family,
                          fontSize: 10.5,
                          fontWeight: t == panel ? FontWeight.w600 : FontWeight.w500,
                          color: t == panel ? Pal.accent : Pal.textDim,
                        ),
                      ),
                    ),
                  ),
                      ),
                  ],
                ),
              ),
              if (onClose != null)
                IconAction(icon: Icons.close, tooltip: 'Fermer le panneau', onPressed: onClose),
              const SizedBox(width: 4),
            ],
          ),
        ),
        const Divider(height: 1),
        Expanded(child: widget),
      ],
    );
  }
}

class _BottomNav extends StatelessWidget {
  const _BottomNav({required this.index, required this.onChanged});

  final int index;
  final ValueChanged<int> onChanged;

  static const _items = [
    (Icons.layers_outlined, 'Calques'),
    (Icons.tune, 'Réglages'),
    (Icons.auto_awesome, 'Effets'),
    (Icons.palette_outlined, 'Couleur'),
    (Icons.more_horiz, 'Plus'),
  ];

  @override
  Widget build(BuildContext context) {
    return Container(
      height: 54,
      color: Colors.transparent,
      child: Row(
        children: [
          for (var i = 0; i < _items.length; i++)
            Expanded(
              child: InkWell(
                onTap: () => onChanged(i),
                child: Column(
                  mainAxisAlignment: MainAxisAlignment.center,
                  children: [
                    Icon(
                      _items[i].$1,
                      size: 19,
                      color: i == index ? Pal.accent : Pal.textDim,
                    ),
                    const SizedBox(height: 2),
                    Text(
                      _items[i].$2,
                      style: TextStyle(
                        fontSize: 9.5,
                        color: i == index ? Pal.accent : Pal.textDim,
                        fontWeight: i == index ? FontWeight.w600 : FontWeight.w400,
                      ),
                    ),
                  ],
                ),
              ),
            ),
        ],
      ),
    );
  }
}

/// Menu « Plus » rendu comme panneau flottant (téléphone).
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
                hint: 'PNG, JPEG, WebP, TIFF, PSD (V2)',
                icon: Icons.file_download_outlined,
                onTap: () => onSelect('Exporter'),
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
