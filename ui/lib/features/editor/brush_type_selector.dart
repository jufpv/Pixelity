import 'package:material_ui/material_ui.dart';

import '../../core/floating_card.dart';
import '../../core/floating_panel_host.dart';
import '../../core/session_listenable.dart';
import '../../core/theme.dart';
import '../../domain/brush_presets.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/models.dart';
import '../../domain/session.dart';

/// Bouton + fenêtre flottante de sélection du **type de pinceau** (préréglage).
///
/// Le bouton 40 × 40 reste dans la pilule des réglages ; un appui ouvre la
/// même fenêtre flottante que le sélecteur de couleur ([FloatingWindow] +
/// [FloatingCard], fond opaque `Pal.surfaceAlt`, en-tête déplaçable et bouton
/// Fermer), centrée puis déplaçable à l'écran. Choisir un type applique ses
/// réglages à l'outil Dessin actif, dont les valeurs masquées (flux,
/// stabilisation, espacement).
class BrushTypeSelector extends StatefulWidget {
  const BrushTypeSelector({super.key, required this.session});

  final PixelitySession session;

  @override
  State<BrushTypeSelector> createState() => _BrushTypeSelectorState();
}

class _BrushTypeSelectorState extends State<BrushTypeSelector> {
  static const String _ownerId = 'tool:draw';

  final OverlayPortalController _portal = OverlayPortalController();
  final FloatingPanelHostController _host = FloatingPanelHostController();
  bool _open = false;
  bool _closing = false;

  void _toggle() {
    if (_open && _portal.isShowing) {
      _close();
      return;
    }
    setState(() {
      _open = true;
      _closing = false;
    });
    _portal.show();
  }

  void _close() {
    if (_closing || (!_open && !_portal.isShowing)) return;
    if (_portal.isShowing) {
      _closing = true;
      _host.close(fallback: _finishClose);
      return;
    }
    _finishClose();
  }

  void _finishClose() {
    if (!mounted) return;
    _portal.hide();
    setState(() {
      _open = false;
      _closing = false;
    });
  }

  void _select(BrushSpec brush) {
    applyBrushPreset(widget.session, _ownerId, brush);
    _close();
  }

  Widget _popup(BuildContext overlayContext) {
    if (!_open) return const SizedBox.shrink();
    return FloatingPanelHost(
      controller: _host,
      windowKey: const ValueKey('brush-type-sheet'),
      onDismissed: _finishClose,
      child: SessionListenableBuilder(
        session: widget.session,
        signature: (session) =>
            brushPresetSignature(session, _BrushTypeSelectorState._ownerId),
        builder: (context) => _BrushTypePanel(
          session: widget.session,
          onClose: _close,
          onSelected: _select,
        ),
      ),
    );
  }

  String _currentBrushName() {
    for (final brush in catalog.brushes) {
      if (brushPresetMatches(widget.session, _ownerId, brush)) {
        return brush.name;
      }
    }
    return 'Personnalisé';
  }

  @override
  Widget build(BuildContext context) {
    return OverlayPortal(
      controller: _portal,
      overlayChildBuilder: _popup,
      child: ListenableBuilder(
        listenable: widget.session,
        builder: (context, _) {
          final name = _currentBrushName();
          return Tooltip(
            message: 'Type de pinceau',
            child: Semantics(
              button: true,
              label: 'Type de pinceau : $name',
              excludeSemantics: true,
              child: Material(
                key: const ValueKey('brush-type-selector-field'),
                color: Pal.surface.withValues(alpha: 0.35),
                shape: RoundedRectangleBorder(
                  borderRadius: BorderRadius.circular(Radii.s),
                  side: BorderSide(
                    color: _open ? Pal.accent : Pal.border,
                    width: 1,
                  ),
                ),
                clipBehavior: Clip.antiAlias,
                child: InkWell(
                  key: const ValueKey('brush-type-selector'),
                  onTap: _toggle,
                  borderRadius: BorderRadius.circular(Radii.s),
                  hoverColor: Colors.white.withValues(alpha: 0.12),
                  child: SizedBox(
                    height: 34,
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 4),
                      child: Row(
                        children: [
                          Expanded(
                            child: Text(
                              name,
                              key: const ValueKey('draw-properties-brush-name'),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: const TextStyle(
                                fontFamily: UiFont.family,
                                fontSize: 12.5,
                                fontWeight: FontWeight.w600,
                                color: Pal.text,
                              ),
                            ),
                          ),
                          const SizedBox(width: 4),
                          Icon(
                            _open ? Icons.expand_less : Icons.expand_more,
                            size: 18,
                            color: _open ? Pal.accent : Pal.textDim,
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ),
          );
        },
      ),
    );
  }
}

/// Icône ondulée du type de pinceau, partagée avec les réglages Dessin.
class BrushTypeWaveIcon extends StatelessWidget {
  const BrushTypeWaveIcon({
    super.key,
    this.color = Colors.white,
    this.size = const Size(22, 18),
  });

  final Color color;
  final Size size;

  @override
  Widget build(BuildContext context) {
    return CustomPaint(
      size: size,
      painter: _BrushTypeWavePainter(color: color),
    );
  }
}

/// Contenu du panneau flottant des types de pinceau.
class _BrushTypePanel extends StatelessWidget {
  const _BrushTypePanel({
    required this.session,
    required this.onClose,
    required this.onSelected,
  });

  final PixelitySession session;
  final VoidCallback onClose;
  final ValueChanged<BrushSpec> onSelected;

  @override
  Widget build(BuildContext context) {
    final sizing = FloatingCardSizing.compact(context);
    final panelWidth = sizing.width;
    final maxHeight = sizing.maxHeight;
    return FloatingCard(
      key: const ValueKey('brush-type-panel'),
      title: 'Type de pinceau',
      onClose: onClose,
      width: panelWidth,
      maxHeight: maxHeight,
      dragHandleKey: const ValueKey('brush-type-drag-handle'),
      closeButtonKey: const ValueKey('brush-type-close'),
      closeTooltip: 'Fermer',
      contentPadding: const EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, Gaps.m),
      child: SingleChildScrollView(
        padding: const EdgeInsets.only(bottom: Gaps.m),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            for (final brush in catalog.brushes)
              _BrushTypeOption(
                key: ValueKey('brush-preset-${brush.name}'),
                brush: brush,
                selected: brushPresetMatches(
                  session,
                  _BrushTypeSelectorState._ownerId,
                  brush,
                ),
                onTap: () => onSelected(brush),
              ),
          ],
        ),
      ),
    );
  }
}

class _BrushTypeOption extends StatelessWidget {
  const _BrushTypeOption({
    super.key,
    required this.brush,
    required this.selected,
    required this.onTap,
  });

  final BrushSpec brush;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final foreground = selected ? Colors.white : Pal.text;
    return Tooltip(
      message: brush.name,
      child: Material(
        color: selected ? Pal.accentSoft : Colors.transparent,
        shape: StadiumBorder(
          side: BorderSide(
            color: selected
                ? Pal.accent.withValues(alpha: 0.55)
                : Colors.transparent,
          ),
        ),
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          key: ValueKey('brush-type-${brush.name}'),
          onTap: onTap,
          customBorder: const StadiumBorder(),
          hoverColor: Colors.white.withValues(alpha: 0.12),
          child: SizedBox(
            height: 40,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 8),
              child: Row(
                children: [
                  SizedBox(
                    width: 30,
                    height: 24,
                    child: CustomPaint(
                      painter: _BrushStrokeGlyphPainter(
                        brush: brush,
                        color: foreground,
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      brush.name,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontFamily: UiFont.family,
                        fontSize: 11.5,
                        fontWeight: selected
                            ? FontWeight.w600
                            : FontWeight.w500,
                        color: selected ? Colors.white : Pal.text,
                      ),
                    ),
                  ),
                  if (selected)
                    const Icon(Icons.check, size: 15, color: Colors.white),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Ondulation symbolique du bouton « Type de pinceau » : même tracé que les
/// glyphes de la liste des préréglages, dans une icône compacte 22 × 18.
class _BrushTypeWavePainter extends CustomPainter {
  const _BrushTypeWavePainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round
      ..strokeWidth = 2.4;
    final w = size.width;
    final h = size.height;
    final path = Path()
      ..moveTo(2.5, h * 0.62)
      ..cubicTo(w * 0.28, h * 0.12, w * 0.48, h * 0.92, w - 2.5, h * 0.34);
    canvas.drawPath(path, paint);
  }

  @override
  bool shouldRepaint(_BrushTypeWavePainter oldDelegate) =>
      oldDelegate.color != color;
}

class _BrushStrokeGlyphPainter extends CustomPainter {
  const _BrushStrokeGlyphPainter({required this.brush, required this.color});

  final BrushSpec brush;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeCap = StrokeCap.round
      ..strokeWidth = (brush.size / 7).clamp(1.6, 7.0);
    final path = Path()
      ..moveTo(3, size.height * 0.62)
      ..cubicTo(
        size.width * 0.28,
        size.height * 0.12,
        size.width * 0.48,
        size.height * 0.92,
        size.width - 3,
        size.height * 0.34,
      );
    canvas.drawPath(path, paint);
  }

  @override
  bool shouldRepaint(_BrushStrokeGlyphPainter oldDelegate) =>
      oldDelegate.color != color ||
      oldDelegate.brush.name != brush.name ||
      oldDelegate.brush.size != brush.size;
}
