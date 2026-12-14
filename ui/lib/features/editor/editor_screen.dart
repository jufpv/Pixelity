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

  int _narrowTab = 0;
  String _widePanel = 'Réglages';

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
            child: Column(
              children: [
                _TopBar(session: session),
                ContextBar(session: session),
                Expanded(
                  child: LayoutBuilder(
                    builder: (context, constraints) {
                      final wide = constraints.maxWidth >= _wideBreakpoint;
                      return wide ? _buildWide(context) : _buildNarrow(context);
                    },
                  ),
                ),
                if (MediaQuery.sizeOf(context).width < _wideBreakpoint)
                  _BottomNav(
                    index: _narrowTab,
                    onChanged: (i) => _onTab(context, i),
                  )
                else
                  _StatusBar(session: session),
              ],
            ),
          ),
        );
      },
    );
  }

  // --- dispositions -------------------------------------------------------
  Widget _buildWide(BuildContext context) {
    return Row(
      children: [
        ToolRail(session: session, onPickColor: () => _openPanel(context, 'Couleur')),
        Container(width: 1, color: Pal.border),
        SizedBox(width: 288, child: LayersPanel(session: session)),
        Container(width: 1, color: Pal.border),
        Expanded(child: CanvasPane(session: session)),
        Container(width: 1, color: Pal.border),
        SizedBox(width: 340, child: _Inspector(session: session, panel: _widePanel, onChanged: (p) => setState(() => _widePanel = p))),
      ],
    );
  }

  Widget _buildNarrow(BuildContext context) {
    return Row(
      children: [
        ToolRail(session: session, onPickColor: () => _onTab(context, 3)),
        Container(width: 1, color: Pal.border),
        Expanded(child: CanvasPane(session: session)),
      ],
    );
  }

  // --- navigation ---------------------------------------------------------
  void _onTab(BuildContext context, int index) {
    setState(() => _narrowTab = index);
    switch (index) {
      case 0:
        _openSheet(context, 'Calques', LayersPanel(session: session));
      case 1:
        _openSheet(context, 'Réglages', AdjustmentsPanel(session: session));
      case 2:
        _openSheet(context, 'Effets', EffectsPanel(session: session));
      case 3:
        _openSheet(context, 'Couleur', ColorPanel(session: session));
      case 4:
        _openMore(context);
    }
  }

  void _openPanel(BuildContext context, String kind) {
    switch (kind) {
      case 'Couleur':
        _openSheet(context, 'Couleur', ColorPanel(session: session));
      case 'Historique':
        _openSheet(context, 'Historique', HistoryPanel(session: session));
      case 'Bibliothèque':
        _openSheet(context, 'Bibliothèque', LibraryPanel(session: session));
    }
  }

  void _openSheet(BuildContext context, String title, Widget panel) {
    showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      backgroundColor: Pal.surface,
      builder: (sheetContext) => FractionallySizedBox(
        heightFactor: 0.8,
        child: Column(
          children: [
            const SheetGrabber(),
            Expanded(
              child: _withClose(panel, () => Navigator.pop(sheetContext)),
            ),
          ],
        ),
      ),
    );
  }

  Widget _withClose(Widget panel, VoidCallback onClose) {
    if (panel is LayersPanel) return LayersPanel(session: session, onClose: onClose);
    if (panel is AdjustmentsPanel) return AdjustmentsPanel(session: session, onClose: onClose);
    if (panel is EffectsPanel) return EffectsPanel(session: session, onClose: onClose);
    if (panel is ColorPanel) return ColorPanel(session: session, onClose: onClose);
    if (panel is HistoryPanel) return HistoryPanel(session: session, onClose: onClose);
    if (panel is LibraryPanel) return LibraryPanel(session: session, onClose: onClose);
    return panel;
  }

  void _openMore(BuildContext context) {
    showModalBottomSheet<void>(
      context: context,
      backgroundColor: Pal.surface,
      builder: (sheetContext) => Padding(
        padding: const EdgeInsets.only(bottom: Gaps.l),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const SheetGrabber(),
            const PanelHeader(title: 'Plus', subtitle: 'Outils, document et préférences'),
            const Divider(height: 1),
            ActionRow(
              label: 'Bibliothèque de pinceaux et formes',
              hint: '${catalog.brushes.length} pinceaux · ${catalog.shapes.length} formes',
              icon: Icons.brush,
              onTap: () {
                Navigator.pop(sheetContext);
                _openSheet(context, 'Bibliothèque', LibraryPanel(session: session));
              },
            ),
            ActionRow(
              label: 'Historique',
              hint: '${session.history.length} états',
              icon: Icons.history,
              onTap: () {
                Navigator.pop(sheetContext);
                _openSheet(context, 'Historique', HistoryPanel(session: session));
              },
            ),
            ActionRow(
              label: 'Exporter le document',
              hint: 'PNG, JPEG, WebP, TIFF, PSD (V2)',
              icon: Icons.file_download_outlined,
              onTap: () {
                Navigator.pop(sheetContext);
                _export(context);
              },
            ),
            ActionRow(
              label: 'Propriétés du document',
              hint: '${session.document?.sizeLabel} · ${session.document?.colorSpace}',
              icon: Icons.info_outline,
              onTap: () {
                Navigator.pop(sheetContext);
                _showProperties(context);
              },
            ),
            ActionRow(
              label: 'Espace de travail',
              hint: session.workspace,
              icon: Icons.dashboard_customize_outlined,
              onTap: () {
                Navigator.pop(sheetContext);
                _showWorkspace(context);
              },
            ),
            ActionRow(
              label: 'Préférences',
              icon: Icons.settings_outlined,
              onTap: () {
                Navigator.pop(sheetContext);
                Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => SettingsScreen(session: session)));
              },
            ),
            const Divider(height: 1),
            ActionRow(
              label: 'Fermer le document',
              icon: Icons.close,
              onTap: () {
                Navigator.pop(sheetContext);
                session.closeDocument();
                Navigator.of(context).pop();
              },
            ),
          ],
        ),
      ),
    );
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
      height: 50,
      decoration: const BoxDecoration(
        color: Pal.surface,
        border: Border(bottom: BorderSide(color: Pal.border)),
      ),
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
  const _Inspector({required this.session, required this.panel, required this.onChanged});

  final ImaginSession session;
  final String panel;
  final ValueChanged<String> onChanged;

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
                      padding: const EdgeInsets.symmetric(horizontal: 7),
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
      height: 56,
      decoration: const BoxDecoration(
        color: Pal.surface,
        border: Border(top: BorderSide(color: Pal.border)),
      ),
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

class _StatusBar extends StatelessWidget {
  const _StatusBar({required this.session});
  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return Container(
      height: 26,
      padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
      decoration: const BoxDecoration(
        color: Pal.surface,
        border: Border(top: BorderSide(color: Pal.border)),
      ),
      child: Row(
        children: [
          Text(
            '${session.workspace} · ${session.activeTool.name}',
            style: const TextStyle(fontSize: 10.5, color: Pal.textDim),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          ),
          const Spacer(),
          _MiniStatus(icon: Icons.touch_app_outlined, label: '2 doigts : naviguer'),
          const SizedBox(width: Gaps.m),
          _MiniStatus(icon: Icons.colorize, label: 'appui long : pipette'),
          const SizedBox(width: Gaps.m),
          _MiniStatus(icon: Icons.straighten, label: session.document!.sizeLabel),
        ],
      ),
    );
  }
}

class _MiniStatus extends StatelessWidget {
  const _MiniStatus({required this.icon, required this.label});
  final IconData icon;
  final String label;

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        Icon(icon, size: 11, color: Pal.textFaint),
        const SizedBox(width: 4),
        Text(label, style: const TextStyle(fontSize: 10.5, color: Pal.textFaint)),
      ],
    );
  }
}
