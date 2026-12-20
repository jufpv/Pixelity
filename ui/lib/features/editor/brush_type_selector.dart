import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/pill_popup.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/brush_presets.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/models.dart';
import '../../domain/session.dart';

/// Bouton + pilule flottante de sélection du **type de pinceau** (préréglage).
///
/// Le bouton 40 × 40 reste dans la pilule d'options ; un appui ouvre sous lui
/// une petite pilule horizontale listant les pinceaux prédéfinis. Choisir un
/// type applique ses cinq réglages à l'outil Dessin actif.
class BrushTypeSelector extends StatefulWidget {
  const BrushTypeSelector({super.key, required this.session});

  final ImaginSession session;

  @override
  State<BrushTypeSelector> createState() => _BrushTypeSelectorState();
}

class _BrushTypeSelectorState extends State<BrushTypeSelector>
    with SharedBackdropGroupState<BrushTypeSelector> {
  static const String _ownerId = 'tool:draw';

  final OverlayPortalController _portal = OverlayPortalController();
  final LayerLink _link = LayerLink();
  final GlobalKey _triggerKey = GlobalKey();
  final Object _tapGroup = Object();
  bool _open = false;

  void _toggle() {
    if (_open && _portal.isShowing) {
      _close();
      return;
    }
    setState(() => _open = true);
    _portal.show();
  }

  void _close() {
    if (!_open && !_portal.isShowing) return;
    _portal.hide();
    if (mounted) setState(() => _open = false);
  }

  void _select(BrushSpec brush) {
    applyBrushPreset(widget.session, _ownerId, brush);
    _close();
  }

  Widget _popup(BuildContext overlayContext) {
    if (!_open) return const SizedBox.shrink();
    final screen = MediaQuery.sizeOf(overlayContext);
    final width = math.min(250.0, math.max(160.0, screen.width - 24));
    final maxHeight = math.min(420.0, math.max(120.0, screen.height - 180));
    return Align(
      alignment: Alignment.topLeft,
      child: PillPopupFollower(
        link: _link,
        triggerKey: _triggerKey,
        popupWidth: width,
        popupHeight: math.min(406.0, maxHeight),
        child: TapRegion(
          groupId: _tapGroup,
          onTapOutside: (_) => _close(),
          child: ListenableBuilder(
            listenable: widget.session,
            builder: (context, _) {
              return inSharedBackdropGroup(
                Pill(
                  key: const ValueKey('brush-type-pill'),
                  child: SizedBox(
                    width: width,
                    child: ConstrainedBox(
                      constraints: BoxConstraints(maxHeight: maxHeight),
                      child: SingleChildScrollView(
                        child: Column(
                          mainAxisSize: MainAxisSize.min,
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            for (final brush in catalog.brushes)
                              _BrushTypeOption(
                                key: ValueKey('brush-preset-${brush.name}'),
                                brush: brush,
                                selected: brushPresetMatches(
                                  widget.session,
                                  _ownerId,
                                  brush,
                                ),
                                onTap: () => _select(brush),
                              ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              );
            },
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return OverlayPortal(
      controller: _portal,
      overlayChildBuilder: _popup,
      child: CompositedTransformTarget(
        key: _triggerKey,
        link: _link,
        child: TapRegion(
          groupId: _tapGroup,
          child: SizedBox(
            width: PillButton.width,
            child: PillButton(
              key: const ValueKey('brush-type-selector'),
              icon: Icons.gesture,
              tooltip: 'Type de pinceau',
              active: _open,
              onTap: _toggle,
              iconBuilder: (color) => CustomPaint(
                key: const ValueKey('brush-type-wave-icon'),
                size: const Size(22, 18),
                painter: _BrushTypeWavePainter(color: color),
              ),
            ),
          ),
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
    final foreground = selected ? Colors.white : Colors.white70;
    return Tooltip(
      message: brush.name,
      child: Material(
        color: selected
            ? Colors.white.withValues(alpha: 0.16)
            : Colors.transparent,
        borderRadius: BorderRadius.circular(18),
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
      oldDelegate.color != color || oldDelegate.brush.name != brush.name;
}
