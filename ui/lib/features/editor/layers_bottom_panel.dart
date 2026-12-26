import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/session.dart';
import 'panels/layers_panel.dart';

/// Panneau dédié aux calques, ancré en bas de l'éditeur.
///
/// Son en-tête reste visible en permanence en bas de l'écran ; le corps se
/// déroule vers le haut comme une feuille, au clic sur l'en-tête ou par
/// glissement vertical. Le composant est volontairement autonome afin de
/// pouvoir personnaliser son en-tête, son corps ou ses gestes sans toucher à
/// l'écran d'édition.
class LayersBottomPanel extends StatefulWidget {
  const LayersBottomPanel({
    super.key,
    required this.session,
    this.onAddLayer,
    this.initiallyExpanded = false,
    this.maxBodyHeight = 480,
    this.bodyHeightFactor = 0.55,
    this.onExpandedChanged,
  });

  final PixelitySession session;

  /// Ouvre le choix du type de calque depuis le bouton « + » du panneau.
  final VoidCallback? onAddLayer;

  /// État initial du tiroir (replié par défaut).
  final bool initiallyExpanded;

  /// Hauteur maximale du corps déroulé, en pixels logiques.
  final double maxBodyHeight;

  /// Fraction maximale de la hauteur d'écran occupée par le corps déroulé.
  final double bodyHeightFactor;

  /// Notifié à chaque changement d'état replié/déroulé.
  final ValueChanged<bool>? onExpandedChanged;

  @override
  State<LayersBottomPanel> createState() => _LayersBottomPanelState();
}

class _LayersBottomPanelState extends State<LayersBottomPanel> {
  static const Duration _animationDuration = Duration(milliseconds: 220);

  late bool _expanded = widget.initiallyExpanded;
  double _dragDelta = 0;

  @override
  void didUpdateWidget(covariant LayersBottomPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      _dragDelta = 0;
    }
  }

  void _setExpanded(bool value) {
    if (_expanded == value) return;
    setState(() => _expanded = value);
    widget.onExpandedChanged?.call(value);
  }

  void _toggle() => _setExpanded(!_expanded);

  void _onVerticalDragStart(DragStartDetails details) {
    _dragDelta = 0;
  }

  void _onVerticalDragUpdate(DragUpdateDetails details) {
    _dragDelta += details.primaryDelta ?? 0;
  }

  void _onVerticalDragEnd(DragEndDetails details) {
    final velocity = details.primaryVelocity ?? 0;
    if (!_expanded && (_dragDelta < -18 || velocity < -250)) {
      _setExpanded(true);
    } else if (_expanded && (_dragDelta > 18 || velocity > 250)) {
      _setExpanded(false);
    }
    _dragDelta = 0;
  }

  @override
  Widget build(BuildContext context) {
    final strings = AppStrings.of(context);
    final session = widget.session;
    final screenHeight = MediaQuery.sizeOf(context).height;
    final bodyHeight = math.min(
      widget.maxBodyHeight,
      math.max(120.0, screenHeight * widget.bodyHeightFactor),
    );
    final header = Semantics(
      button: true,
      expanded: _expanded,
      label: strings.t('propLayers'),
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: _toggle,
        onVerticalDragStart: _onVerticalDragStart,
        onVerticalDragUpdate: _onVerticalDragUpdate,
        onVerticalDragEnd: _onVerticalDragEnd,
        child: Container(
          key: const ValueKey('layers-bottom-header'),
          height: 54,
          color: Colors.transparent,
          padding: const EdgeInsets.symmetric(horizontal: 10),
          child: ListenableBuilder(
            listenable: session,
            builder: (context, _) {
              final currentSelected = session.selectedLayer;
              final currentCount = session.layers.length;
              final currentSubtitle = currentSelected == null
                  ? '$currentCount ${currentCount == 1 ? 'calque' : 'calques'}'
                  : '$currentCount ${currentCount == 1 ? 'calque' : 'calques'} · ${currentSelected.name}';
              return Row(
                children: [
                  AnimatedRotation(
                    turns: _expanded ? 0.5 : 0.0,
                    duration: _animationDuration,
                    curve: Curves.easeOutCubic,
                    child: const Icon(
                      Icons.expand_less,
                      key: ValueKey('layers-bottom-chevron'),
                      size: 20,
                      color: Pal.textDim,
                    ),
                  ),
                  const SizedBox(width: 4),
                  const Icon(
                    Icons.layers_outlined,
                    size: 18,
                    color: Pal.text,
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Column(
                      mainAxisAlignment: MainAxisAlignment.center,
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          strings.t('propLayers'),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(
                            fontSize: 12.5,
                            fontWeight: FontWeight.w600,
                            color: Pal.text,
                          ),
                        ),
                        const SizedBox(height: 1),
                        Text(
                          currentSubtitle,
                          key: const ValueKey('layers-bottom-subtitle'),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(
                            fontSize: 10.5,
                            color: Pal.textFaint,
                          ),
                        ),
                      ],
                    ),
                  ),
                  const SizedBox(width: 8),
                  Tooltip(
                    message: strings.t('newLayer'),
                    child: Semantics(
                      button: true,
                      label: strings.t('newLayer'),
                      excludeSemantics: true,
                      child: Material(
                        color: Pal.surfaceHigh,
                        shape: RoundedRectangleBorder(
                          borderRadius: BorderRadius.circular(10),
                          side: const BorderSide(color: Pal.borderSoft),
                        ),
                        clipBehavior: Clip.antiAlias,
                        child: InkWell(
                          key: const ValueKey('layers-bottom-add'),
                          onTap: widget.onAddLayer,
                          child: const SizedBox(
                            width: 34,
                            height: 30,
                            child: Center(
                              child: Icon(
                                Icons.add_rounded,
                                size: 20,
                                color: Pal.text,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ],
              );
            },
          ),
        ),
      ),
    );

    final body = _expanded
        ? SizedBox(
            key: const ValueKey('layers-bottom-body'),
            height: bodyHeight,
            child: LayersPanel(session: session),
          )
        : const SizedBox(
            key: ValueKey('layers-bottom-body-collapsed'),
            height: 0,
          );

    return GlassPanel(
      key: const ValueKey('layers-bottom-panel'),
      radius: Radii.l,
      blur: Pal.pillBlur,
      tint: Pal.pillTint,
      grouped: true,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ClipRect(
            child: AnimatedSize(
              duration: _animationDuration,
              curve: Curves.easeOutCubic,
              alignment: Alignment.bottomCenter,
              child: body,
            ),
          ),
          if (_expanded) const Divider(height: 1),
          header,
        ],
      ),
    );
  }
}
