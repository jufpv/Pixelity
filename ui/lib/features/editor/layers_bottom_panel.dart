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
  bool _multiSelectMode = false;
  double _dragDelta = 0;

  @override
  void didUpdateWidget(covariant LayersBottomPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      _dragDelta = 0;
      _multiSelectMode = false;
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
          height: 58,
          color: Colors.transparent,
          padding: const EdgeInsets.symmetric(horizontal: 4),
          child: Row(
            children: [
              SizedBox(
                width: 44,
                height: 44,
                child: Center(
                  child: AnimatedRotation(
                    turns: _expanded ? 0.5 : 0.0,
                    duration: _animationDuration,
                    curve: Curves.easeOutCubic,
                    child: const Icon(
                      Icons.expand_less,
                      key: ValueKey('layers-bottom-chevron'),
                      size: 30,
                      color: Pal.text,
                    ),
                  ),
                ),
              ),
              const SizedBox(width: 2),
              Expanded(
                child: Text(
                  strings.t('propLayers'),
                  key: const ValueKey('layers-bottom-title'),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontSize: 16,
                    fontWeight: FontWeight.w600,
                    color: Pal.text,
                  ),
                ),
              ),
              Tooltip(
                message: _multiSelectMode
                    ? strings.t('layersMultiSelectStop')
                    : strings.t('layersMultiSelect'),
                child: Semantics(
                  button: true,
                  selected: _multiSelectMode,
                  label: strings.t('layersMultiSelect'),
                  excludeSemantics: true,
                  child: InkWell(
                    key: const ValueKey('layers-bottom-multi-select'),
                    customBorder: const CircleBorder(),
                    onTap: () =>
                        setState(() => _multiSelectMode = !_multiSelectMode),
                    child: SizedBox(
                      width: 44,
                      height: 44,
                      child: Center(
                        child: AnimatedContainer(
                          duration: const Duration(milliseconds: 140),
                          width: 34,
                          height: 34,
                          decoration: BoxDecoration(
                            color: _multiSelectMode
                                ? Pal.accent.withValues(alpha: 0.22)
                                : Colors.transparent,
                            shape: BoxShape.circle,
                            border: _multiSelectMode
                                ? Border.all(
                                    color: Pal.accent.withValues(alpha: 0.7),
                                  )
                                : null,
                          ),
                          child: Icon(
                            Icons.library_add_check_outlined,
                            size: 24,
                            color: _multiSelectMode ? Pal.accent : Pal.text,
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
              Tooltip(
                message: strings.t('newLayer'),
                child: Semantics(
                  button: true,
                  label: strings.t('newLayer'),
                  excludeSemantics: true,
                  child: InkWell(
                    key: const ValueKey('layers-bottom-add'),
                    customBorder: const CircleBorder(),
                    onTap: widget.onAddLayer,
                    child: const SizedBox(
                      width: 44,
                      height: 44,
                      child: Center(
                        child: Icon(
                          Icons.add_rounded,
                          size: 30,
                          color: Pal.text,
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );

    final body = _expanded
        ? SizedBox(
            key: const ValueKey('layers-bottom-body'),
            height: bodyHeight,
            child: ListenableBuilder(
              listenable: session,
              builder: (context, _) =>
                  LayersPanel(session: session, multiSelect: _multiSelectMode),
            ),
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
          header,
        ],
      ),
    );
  }
}
