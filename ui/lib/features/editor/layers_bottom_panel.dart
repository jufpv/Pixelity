import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/pill.dart';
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
    this.propertiesContent,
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

  /// Contenu affiché dans le panneau Propriétés (panneaux Photo notamment).
  final Widget? propertiesContent;

  @override
  State<LayersBottomPanel> createState() => LayersBottomPanelState();
}

class LayersBottomPanelState extends State<LayersBottomPanel> {
  static const Duration _animationDuration = Duration(milliseconds: 220);

  /// Même hauteur et même rayon qu'une pilule d'outil (PillButton 40 + 2×3),
  /// dans les deux états replié et déployé.
  static const double _pillHeight = PillButton.height + 6;
  static const double _pillRadius = _pillHeight / 2;
  static const double _headerHorizontalPadding = 8;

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
    // Sans propriétés disponibles, l'onglet Propriétés est automatiquement
    // désélectionné au profit des calques.
    if (widget.propertiesContent == null &&
        _panelMode == _LayersPanelMode.properties) {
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
      _toggle();
      return;
    }
    final wasExpanded = _expanded;
    setState(() {
      _panelMode = mode;
      _expanded = true;
    });
    if (!wasExpanded) widget.onExpandedChanged?.call(true);
  }

  /// Ouvre et déploie le panneau Propriétés (utilisé par les options Photo).
  void showProperties() {
    if (_panelMode == _LayersPanelMode.properties && _expanded) return;
    final wasExpanded = _expanded;
    setState(() {
      _panelMode = _LayersPanelMode.properties;
      _expanded = true;
    });
    if (!wasExpanded) widget.onExpandedChanged?.call(true);
  }

  /// Revient à la vue Calques sans changer l'état déplié/replié.
  void showLayers() {
    if (_panelMode == _LayersPanelMode.layers) return;
    setState(() => _panelMode = _LayersPanelMode.layers);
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
    final header = Semantics(
      expanded: _expanded,
      label: propertiesMode
          ? strings.t('layersPropertiesTitle')
          : strings.t('propLayers'),
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onVerticalDragStart: _onVerticalDragStart,
        onVerticalDragUpdate: _onVerticalDragUpdate,
        onVerticalDragEnd: _onVerticalDragEnd,
        child: Container(
          key: const ValueKey('layers-bottom-header'),
          height: _pillHeight,
          color: Colors.transparent,
          padding: const EdgeInsets.symmetric(
            horizontal: _headerHorizontalPadding,
          ),
          child: Row(
            children: [
              Expanded(
                child: _LayersModeSwitch(
                  height: _pillHeight - _headerHorizontalPadding * 2,
                  expanded: _expanded,
                  propertiesEnabled: widget.propertiesContent != null,
                  value: _panelMode,
                  layersLabel: strings.t('propLayers'),
                  propertiesLabel: strings.t('layersProperties'),
                  layersSemanticLabel: strings.t('propLayers'),
                  propertiesSemanticLabel: strings.t('layersPropertiesTitle'),
                  onChanged: _selectPanelMode,
                ),
              ),
            ],
          ),
        ),
      ),
    );

    final actionBar = SizedBox(
      key: const ValueKey('layers-bottom-action-bar'),
      height: 48,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 6),
        child: Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            _LayersIconAction(
              buttonKey: const ValueKey('layers-bottom-multi-select'),
              icon: Icons.library_add_check_outlined,
              tooltip: _multiSelectMode
                  ? strings.t('layersMultiSelectStop')
                  : strings.t('layersMultiSelect'),
              active: _multiSelectMode,
              onTap: () => setState(() => _multiSelectMode = !_multiSelectMode),
            ),
            _LayersIconAction(
              buttonKey: const ValueKey('layers-bottom-add'),
              icon: Icons.add_rounded,
              tooltip: strings.t('newLayer'),
              onTap: widget.onAddLayer,
            ),
          ],
        ),
      ),
    );

    final Widget bodyChild;
    if (propertiesMode) {
      bodyChild = widget.propertiesContent == null
          ? const SizedBox(
              key: ValueKey('layers-bottom-properties-empty'),
              height: 0,
            )
          : KeyedSubtree(
              key: const ValueKey('layers-bottom-properties-content'),
              child: widget.propertiesContent!,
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

    final Widget body;
    if (!_expanded) {
      body = const SizedBox(
        key: ValueKey('layers-bottom-body-collapsed'),
        height: 0,
      );
    } else if (propertiesMode) {
      body = ConstrainedBox(
        key: const ValueKey('layers-bottom-body'),
        constraints: BoxConstraints(maxHeight: bodyHeight),
        child: bodyChild,
      );
    } else {
      body = SizedBox(
        key: const ValueKey('layers-bottom-body'),
        height: bodyHeight,
        child: bodyChild,
      );
    }

    return GlassPanel(
      key: const ValueKey('layers-bottom-panel'),
      radius: _pillRadius,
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

class _LayersModeSwitch extends StatelessWidget {
  const _LayersModeSwitch({
    required this.height,
    required this.expanded,
    required this.propertiesEnabled,
    required this.value,
    required this.layersLabel,
    required this.propertiesLabel,
    required this.layersSemanticLabel,
    required this.propertiesSemanticLabel,
    required this.onChanged,
  });

  /// Hauteur commune aux deux boutons et à la sélection blanche : les zones
  /// tactiles et les animations de clic couvrent exactement la sélection.
  final double height;

  /// Panneau déployé : seul un panneau ouvert affiche une sélection.
  final bool expanded;

  /// Faux quand l'outil actif n'expose aucune propriété.
  final bool propertiesEnabled;
  final _LayersPanelMode value;
  final String layersLabel;
  final String propertiesLabel;
  final String layersSemanticLabel;
  final String propertiesSemanticLabel;
  final ValueChanged<_LayersPanelMode> onChanged;

  @override
  Widget build(BuildContext context) {
    final properties =
        value == _LayersPanelMode.properties && propertiesEnabled;
    return SizedBox(
      key: const ValueKey('layers-bottom-mode-slider'),
      height: height,
      child: Stack(
        fit: StackFit.expand,
        children: [
          if (expanded)
            AnimatedAlign(
              duration: const Duration(milliseconds: 180),
              curve: Curves.easeOutCubic,
              alignment: properties
                  ? Alignment.centerRight
                  : Alignment.centerLeft,
              child: FractionallySizedBox(
                widthFactor: 0.5,
                heightFactor: 1,
                child: DecoratedBox(
                  key: const ValueKey('layers-bottom-mode-selection'),
                  decoration: BoxDecoration(
                    color: Colors.white,
                    borderRadius: BorderRadius.circular(Radii.pill),
                  ),
                ),
              ),
            ),
          Row(
            children: [
              Expanded(
                child: _LayersModeSegment(
                  buttonKey: const ValueKey('layers-bottom-tab-layers'),
                  label: layersLabel,
                  labelKey: const ValueKey('layers-bottom-title'),
                  semanticLabel: layersSemanticLabel,
                  selected: expanded && !properties,
                  onTap: () => onChanged(_LayersPanelMode.layers),
                ),
              ),
              Expanded(
                child: _LayersModeSegment(
                  buttonKey: const ValueKey('layers-bottom-tab-properties'),
                  label: propertiesLabel,
                  semanticLabel: propertiesSemanticLabel,
                  selected: expanded && properties,
                  onTap: propertiesEnabled
                      ? () => onChanged(_LayersPanelMode.properties)
                      : null,
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _LayersModeSegment extends StatelessWidget {
  const _LayersModeSegment({
    required this.buttonKey,
    required this.label,
    required this.semanticLabel,
    required this.selected,
    required this.onTap,
    this.labelKey,
  });

  final Key buttonKey;
  final String label;
  final Key? labelKey;
  final String semanticLabel;
  final bool selected;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final enabled = onTap != null;
    return Semantics(
      button: true,
      enabled: enabled,
      selected: selected,
      label: semanticLabel,
      excludeSemantics: true,
      child: Material(
        type: MaterialType.transparency,
        shape: const StadiumBorder(),
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          key: buttonKey,
          customBorder: const StadiumBorder(),
          onTap: onTap,
          child: Center(
            child: Text(
              label,
              key: labelKey,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                fontSize: 14,
                fontWeight: FontWeight.w700,
                color: selected
                    ? Colors.black
                    : (enabled ? Pal.text : Pal.textFaint),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _LayersIconAction extends StatelessWidget {
  const _LayersIconAction({
    required this.buttonKey,
    required this.icon,
    required this.tooltip,
    required this.onTap,
    this.active = false,
  });

  final Key buttonKey;
  final IconData icon;
  final String tooltip;
  final VoidCallback? onTap;
  final bool active;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tooltip,
      child: Semantics(
        button: true,
        selected: active,
        label: tooltip,
        excludeSemantics: true,
        child: InkWell(
          key: buttonKey,
          customBorder: const CircleBorder(),
          onTap: onTap,
          child: SizedBox(
            width: 44,
            height: 44,
            child: Center(
              child: Icon(
                icon,
                size: 24,
                color: active ? Pal.accent : Pal.text,
              ),
            ),
          ),
        ),
      ),
    );
  }
}
