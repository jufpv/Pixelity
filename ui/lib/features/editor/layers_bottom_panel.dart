import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/pill_switch.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/session.dart';
import 'panels/layers_panel.dart';

enum _LayersPanelMode { layers, properties }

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
  _LayersPanelMode _panelMode = _LayersPanelMode.layers;
  double _dragDelta = 0;

  @override
  void didUpdateWidget(covariant LayersBottomPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      _dragDelta = 0;
      _multiSelectMode = false;
      _panelMode = _LayersPanelMode.layers;
    }
  }

  void _setExpanded(bool value) {
    if (_expanded == value) return;
    setState(() => _expanded = value);
    widget.onExpandedChanged?.call(value);
  }

  void _toggle() => _setExpanded(!_expanded);

  void _selectPanelMode(_LayersPanelMode mode) {
    if (_panelMode == mode) {
      _setExpanded(true);
      return;
    }
    final wasExpanded = _expanded;
    setState(() {
      _panelMode = mode;
      _expanded = true;
    });
    if (!wasExpanded) widget.onExpandedChanged?.call(true);
  }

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
    final propertiesMode = _panelMode == _LayersPanelMode.properties;
    final headerTitle = propertiesMode
        ? strings.t('layersPropertiesTitle')
        : strings.t('propLayers');
    final header = Semantics(
      button: true,
      expanded: _expanded,
      label: headerTitle,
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
                  headerTitle,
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
              Container(
                key: const ValueKey('layers-bottom-mode-slider'),
                padding: const EdgeInsets.all(2),
                decoration: BoxDecoration(
                  color: Pal.surface.withValues(alpha: 0.55),
                  borderRadius: BorderRadius.circular(Radii.pill),
                  border: Border.all(color: Pal.glassBorder),
                ),
                child: PillSwitch<_LayersPanelMode>(
                  value: _panelMode,
                  options: [
                    PillSwitchOption(
                      value: _LayersPanelMode.layers,
                      icon: Icons.layers_outlined,
                      tooltip: strings.t('propLayers'),
                      key: const ValueKey('layers-bottom-tab-layers'),
                    ),
                    PillSwitchOption(
                      value: _LayersPanelMode.properties,
                      icon: Icons.tune_rounded,
                      tooltip: strings.t('layersPropertiesTitle'),
                      key: const ValueKey('layers-bottom-tab-properties'),
                    ),
                  ],
                  onChanged: _selectPanelMode,
                ),
              ),
            ],
          ),
        ),
      ),
    );

    final actionBar = Container(
      key: const ValueKey('layers-bottom-action-bar'),
      padding: const EdgeInsets.fromLTRB(8, 6, 8, 6),
      child: Row(
        children: [
          Expanded(
            child: _LayersActionButton(
              buttonKey: const ValueKey('layers-bottom-multi-select'),
              icon: Icons.library_add_check_outlined,
              label: strings.t('layersMultiSelect'),
              tooltip: _multiSelectMode
                  ? strings.t('layersMultiSelectStop')
                  : strings.t('layersMultiSelect'),
              active: _multiSelectMode,
              onTap: () => setState(() => _multiSelectMode = !_multiSelectMode),
            ),
          ),
          const SizedBox(width: 8),
          Expanded(
            child: _LayersActionButton(
              buttonKey: const ValueKey('layers-bottom-add'),
              icon: Icons.add_rounded,
              label: strings.t('layersAdd'),
              tooltip: strings.t('newLayer'),
              onTap: widget.onAddLayer,
            ),
          ),
        ],
      ),
    );

    final Widget bodyChild;
    if (propertiesMode) {
      bodyChild = const SizedBox.expand(
        key: ValueKey('layers-bottom-properties-empty'),
      );
    } else {
      bodyChild = Column(
        children: [
          actionBar,
          Expanded(
            child: ListenableBuilder(
              listenable: session,
              builder: (context, _) =>
                  LayersPanel(session: session, multiSelect: _multiSelectMode),
            ),
          ),
        ],
      );
    }

    final body = _expanded
        ? SizedBox(
            key: const ValueKey('layers-bottom-body'),
            height: bodyHeight,
            child: bodyChild,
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

class _LayersActionButton extends StatelessWidget {
  const _LayersActionButton({
    required this.buttonKey,
    required this.icon,
    required this.label,
    required this.tooltip,
    required this.onTap,
    this.active = false,
  });

  final Key buttonKey;
  final IconData icon;
  final String label;
  final String tooltip;
  final VoidCallback? onTap;
  final bool active;

  @override
  Widget build(BuildContext context) {
    final foreground = active ? Pal.accent : Pal.text;
    return Tooltip(
      message: tooltip,
      child: Semantics(
        button: true,
        selected: active,
        label: tooltip,
        excludeSemantics: true,
        child: Material(
          color: active
              ? Pal.accent.withValues(alpha: 0.2)
              : Pal.surface.withValues(alpha: 0.52),
          shape: StadiumBorder(
            side: BorderSide(
              color: active
                  ? Pal.accent.withValues(alpha: 0.75)
                  : Pal.glassBorder,
            ),
          ),
          clipBehavior: Clip.antiAlias,
          child: InkWell(
            key: buttonKey,
            onTap: onTap,
            child: SizedBox(
              height: 40,
              child: Row(
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  Icon(icon, size: 18, color: foreground),
                  const SizedBox(width: 6),
                  Flexible(
                    child: Text(
                      label,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: FontWeight.w600,
                        color: foreground,
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
