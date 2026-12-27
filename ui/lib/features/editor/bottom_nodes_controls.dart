import 'package:material_ui/material_ui.dart';

import '../../core/floating_card.dart';
import '../../core/floating_dialog.dart';
import '../../core/pill.dart';
import '../../core/theme.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';
import 'vector_tools.dart';

/// Actions d'édition de nœuds de l'outil Plume dans la pilule standard du bas.
///
/// La pilule expose cinq actions en boutons `PillButton` 40 × 40, icônes
/// seules avec infobulles : **Ajouter un nœud**, **Supprimer le nœud**,
/// **Changer le type de nœud** (cycle coin / lisse / indépendant),
/// **Position du nœud** (fenêtre flottante à deux champs X/Y) puis
/// **Arrondir le coin** (fenêtre flottante de réglage du rayon : angle droit →
/// deux nœuds tangents, rayon 0 → coin net). Aucun texte n'est affiché dans la
/// pilule principale.
class BottomNodesControls extends StatelessWidget {
  const BottomNodesControls({super.key, required this.session});

  final PixelitySession session;

  Widget _actionButton({
    required Key key,
    required IconData icon,
    required String tooltip,
    required VoidCallback? onTap,
  }) {
    final enabled = onTap != null;
    return SizedBox(
      width: PillButton.width,
      child: PillButton(
        key: key,
        icon: icon,
        tooltip: tooltip,
        active: false,
        onTap: onTap,
        iconBuilder: enabled
            ? null
            : (_) => Icon(icon, size: 18, color: Pal.textFaint),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge([session, selectedNodeRef]),
      builder: (context, _) {
        final layer = session.selectedLayer;
        final data = layer != null && layer.kind == LayerKind.vector
            ? layer.vector
            : null;
        final ref = selectedNodeRef.value;
        NodeRef? validRef;
        if (data != null && ref != null) {
          final subpaths = data.path.subpaths;
          if (ref.subpathIndex >= 0 && ref.subpathIndex < subpaths.length) {
            final subpath = subpaths[ref.subpathIndex];
            if (ref.nodeIndex >= 0 && ref.nodeIndex < subpath.nodes.length) {
              validRef = ref;
            }
          }
        }
        final canDelete =
            validRef != null &&
            data!.path.subpaths[validRef.subpathIndex].nodes.length - 1 >= 2;
        var canAdd = false;
        if (validRef != null) {
          final subpath = data!.path.subpaths[validRef.subpathIndex];
          canAdd =
              subpath.closed || validRef.nodeIndex < subpath.nodes.length - 1;
        }

        return BottomPillLayout(
          children: [
            _actionButton(
              key: const ValueKey('vector-node-add'),
              icon: Icons.add_circle_outline,
              tooltip: 'Ajouter un nœud',
              onTap: canAdd ? () => addNodeOnSelectedSegment(session) : null,
            ),
            _actionButton(
              key: const ValueKey('vector-node-delete'),
              icon: Icons.remove_circle_outline,
              tooltip: 'Supprimer le nœud',
              onTap: canDelete ? () => deleteSelectedNode(session) : null,
            ),
            KeyedSubtree(
              key: const ValueKey('vector-node-smooth'),
              child: _actionButton(
                key: const ValueKey('vector-node-type'),
                icon: Icons.gesture,
                tooltip: 'Changer le type de nœud',
                onTap: validRef != null && data != null && layer != null
                    ? () => session.setNodeSmooth(
                        layer.id,
                        validRef!.subpathIndex,
                        validRef.nodeIndex,
                      )
                    : null,
              ),
            ),
            _NodePositionButton(session: session),
            _CornerRadiusButton(session: session),
          ],
        );
      },
    );
  }
}

String _formatNodeCoordinate(double value) {
  if (!value.isFinite) return '0';
  final rounded = (value * 100).roundToDouble() / 100;
  if (rounded == 0) return '0';
  if (rounded == rounded.roundToDouble()) return rounded.toStringAsFixed(0);
  return rounded
      .toStringAsFixed(2)
      .replaceFirst(RegExp(r'0+$'), '')
      .replaceFirst(RegExp(r'\.$'), '');
}

double? _parseNodeCoordinate(String raw) {
  final text = raw.trim().replaceAll(',', '.');
  if (text.isEmpty) return null;
  final value = double.tryParse(text);
  if (value == null || !value.isFinite) return null;
  return value;
}

/// Bouton « Position du nœud » : ouvre une fenêtre flottante centrée à deux
/// champs X/Y pour positionner précisément l'ancre sélectionnée.
class _NodePositionButton extends StatefulWidget {
  const _NodePositionButton({required this.session});

  final PixelitySession session;

  @override
  State<_NodePositionButton> createState() => _NodePositionButtonState();
}

class _NodePositionButtonState extends State<_NodePositionButton> {
  bool _open = false;

  Future<void> _openWindow() async {
    if (_open) return;
    final info = selectedNodeDocumentPosition(widget.session);
    if (info == null) return;
    setState(() => _open = true);
    await showFloatingCardWindow(
      context: context,
      barrierLabel: 'Position du nœud',
      windowKey: const ValueKey('node-position-window'),
      builder: (dialogContext, close) {
        final sizing = FloatingCardSizing.compact(dialogContext);
        return _NodePositionWindow(
          session: widget.session,
          layerId: info.layerId,
          subpath: info.subpath,
          node: info.node,
          initialX: info.x,
          initialY: info.y,
          width: sizing.width,
          maxHeight: sizing.maxHeight,
          onClose: close,
        );
      },
    );
    if (mounted) setState(() => _open = false);
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge([widget.session, selectedNodeRef]),
      builder: (context, _) {
        final enabled = selectedNodeDocumentPosition(widget.session) != null;
        return SizedBox(
          width: PillButton.width,
          child: PillButton(
            key: const ValueKey('vector-node-position'),
            icon: Icons.open_with,
            tooltip: 'Position du nœud',
            active: _open && enabled,
            onTap: enabled ? _openWindow : null,
            iconBuilder: enabled
                ? null
                : (_) => const Icon(
                    Icons.open_with,
                    size: 18,
                    color: Pal.textFaint,
                  ),
          ),
        );
      },
    );
  }
}

/// Fenêtre flottante de saisie du X et du Y document d'un nœud.
class _NodePositionWindow extends StatefulWidget {
  const _NodePositionWindow({
    required this.session,
    required this.layerId,
    required this.subpath,
    required this.node,
    required this.initialX,
    required this.initialY,
    required this.width,
    required this.maxHeight,
    required this.onClose,
  });

  final PixelitySession session;
  final String layerId;
  final int subpath;
  final int node;
  final double initialX;
  final double initialY;
  final double width;
  final double maxHeight;
  final VoidCallback onClose;

  @override
  State<_NodePositionWindow> createState() => _NodePositionWindowState();
}

class _NodePositionWindowState extends State<_NodePositionWindow> {
  late final TextEditingController _xController;
  late final TextEditingController _yController;
  final FocusNode _xFocus = FocusNode();
  final FocusNode _yFocus = FocusNode();

  @override
  void initState() {
    super.initState();
    _xController = TextEditingController(
      text: _formatNodeCoordinate(widget.initialX),
    );
    _yController = TextEditingController(
      text: _formatNodeCoordinate(widget.initialY),
    );
  }

  @override
  void dispose() {
    _xFocus.dispose();
    _yFocus.dispose();
    _xController.dispose();
    _yController.dispose();
    super.dispose();
  }

  void _apply() {
    final x = _parseNodeCoordinate(_xController.text);
    final y = _parseNodeCoordinate(_yController.text);
    if (x == null || y == null) return;
    final applied = setSelectedNodeDocumentPosition(
      widget.session,
      layerId: widget.layerId,
      subpath: widget.subpath,
      node: widget.node,
      x: x,
      y: y,
    );
    if (applied) widget.onClose();
  }

  InputDecoration _decoration(String label) => InputDecoration(
    labelText: label,
    suffixText: 'px',
    border: const OutlineInputBorder(),
  );

  @override
  Widget build(BuildContext context) {
    final x = _parseNodeCoordinate(_xController.text);
    final y = _parseNodeCoordinate(_yController.text);
    final canApply = x != null && y != null;
    final hasError =
        (_xController.text.trim().isNotEmpty && x == null) ||
        (_yController.text.trim().isNotEmpty && y == null);
    return FloatingCard(
      key: const ValueKey('node-position-card'),
      title: 'Position du nœud',
      subtitle: 'Coordonnées du document (px)',
      width: widget.width,
      maxHeight: widget.maxHeight,
      dragHandleKey: const ValueKey('node-position-drag-handle'),
      closeButtonKey: const ValueKey('node-position-close'),
      closeTooltip: 'Fermer',
      onClose: widget.onClose,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: TextField(
                  key: const ValueKey('node-position-x'),
                  controller: _xController,
                  focusNode: _xFocus,
                  autofocus: true,
                  keyboardType: const TextInputType.numberWithOptions(
                    decimal: true,
                    signed: true,
                  ),
                  textInputAction: TextInputAction.next,
                  onChanged: (_) => setState(() {}),
                  onSubmitted: (_) => _yFocus.requestFocus(),
                  style: const TextStyle(
                    fontFamily: UiFont.family,
                    fontSize: 13,
                    color: Pal.text,
                    fontFeatures: [FontFeature.tabularFigures()],
                  ),
                  decoration: _decoration('X'),
                ),
              ),
              const SizedBox(width: Gaps.s),
              Expanded(
                child: TextField(
                  key: const ValueKey('node-position-y'),
                  controller: _yController,
                  focusNode: _yFocus,
                  keyboardType: const TextInputType.numberWithOptions(
                    decimal: true,
                    signed: true,
                  ),
                  textInputAction: TextInputAction.done,
                  onChanged: (_) => setState(() {}),
                  onSubmitted: (_) => _apply(),
                  style: const TextStyle(
                    fontFamily: UiFont.family,
                    fontSize: 13,
                    color: Pal.text,
                    fontFeatures: [FontFeature.tabularFigures()],
                  ),
                  decoration: _decoration('Y'),
                ),
              ),
            ],
          ),
          if (hasError)
            const Padding(
              padding: EdgeInsets.only(top: Gaps.s),
              child: Text(
                'Valeur numérique invalide.',
                key: ValueKey('node-position-error'),
                style: TextStyle(
                  fontFamily: UiFont.family,
                  fontSize: 11.5,
                  color: Pal.danger,
                ),
              ),
            ),
          const SizedBox(height: Gaps.m),
          Row(
            mainAxisAlignment: MainAxisAlignment.end,
            children: [
              TextButton(
                key: const ValueKey('node-position-cancel'),
                onPressed: widget.onClose,
                child: const Text('Annuler'),
              ),
              const SizedBox(width: Gaps.s),
              FilledButton(
                key: const ValueKey('node-position-apply'),
                onPressed: canApply ? _apply : null,
                child: const Text('Appliquer'),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

/// Bouton « Arrondir le coin » : ouvre une fenêtre flottante permettant de
/// définir ou d'ajuster le rayon d'un coin (0 restaure un coin net).
class _CornerRadiusButton extends StatefulWidget {
  const _CornerRadiusButton({required this.session});

  final PixelitySession session;

  @override
  State<_CornerRadiusButton> createState() => _CornerRadiusButtonState();
}

class _CornerRadiusButtonState extends State<_CornerRadiusButton> {
  bool _open = false;

  Future<void> _openWindow() async {
    if (_open) return;
    final info = selectedCornerRadiusInfo(widget.session);
    if (info == null) return;
    setState(() => _open = true);
    await showFloatingCardWindow(
      context: context,
      barrierLabel: 'Arrondir le coin',
      windowKey: const ValueKey('corner-radius-window'),
      builder: (dialogContext, close) {
        final sizing = FloatingCardSizing.compact(dialogContext);
        return _CornerRadiusWindow(
          session: widget.session,
          layerId: info.layerId,
          subpath: info.subpath,
          node: info.node,
          pairStart: info.pairStart,
          isRounded: info.isRounded,
          initialRadius: info.radius,
          maxRadius: info.maxRadius,
          width: sizing.width,
          maxHeight: sizing.maxHeight,
          onClose: close,
        );
      },
    );
    if (mounted) setState(() => _open = false);
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge([widget.session, selectedNodeRef]),
      builder: (context, _) {
        final enabled = selectedCornerRadiusInfo(widget.session) != null;
        return SizedBox(
          width: PillButton.width,
          child: PillButton(
            key: const ValueKey('vector-node-round'),
            icon: Icons.rounded_corner,
            tooltip: 'Arrondir le coin',
            active: _open && enabled,
            onTap: enabled ? _openWindow : null,
            iconBuilder: enabled
                ? null
                : (_) => const Icon(
                    Icons.rounded_corner,
                    size: 18,
                    color: Pal.textFaint,
                  ),
          ),
        );
      },
    );
  }
}

/// Fenêtre flottante de réglage du rayon d'un coin.
class _CornerRadiusWindow extends StatefulWidget {
  const _CornerRadiusWindow({
    required this.session,
    required this.layerId,
    required this.subpath,
    required this.node,
    required this.pairStart,
    required this.isRounded,
    required this.initialRadius,
    required this.maxRadius,
    required this.width,
    required this.maxHeight,
    required this.onClose,
  });

  final PixelitySession session;
  final String layerId;
  final int subpath;
  final int node;
  final int pairStart;
  final bool isRounded;
  final double initialRadius;
  final double maxRadius;
  final double width;
  final double maxHeight;
  final VoidCallback onClose;

  @override
  State<_CornerRadiusWindow> createState() => _CornerRadiusWindowState();
}

class _CornerRadiusWindowState extends State<_CornerRadiusWindow> {
  late final TextEditingController _radiusController;
  late double _sliderValue;

  double get _maxRadius => widget.maxRadius.isFinite && widget.maxRadius > 1e-6
      ? widget.maxRadius
      : 0.01;

  @override
  void initState() {
    super.initState();
    _sliderValue = widget.initialRadius.clamp(0.0, _maxRadius).toDouble();
    _radiusController = TextEditingController(
      text: _formatNodeCoordinate(_sliderValue),
    );
  }

  @override
  void dispose() {
    _radiusController.dispose();
    super.dispose();
  }

  void _setText(String text) {
    if (_radiusController.text == text) return;
    _radiusController.value = TextEditingValue(
      text: text,
      selection: TextSelection.collapsed(offset: text.length),
    );
  }

  void _onSliderChanged(double value) {
    setState(() => _sliderValue = value);
    _setText(_formatNodeCoordinate(value));
  }

  void _apply() {
    final parsed = _parseNodeCoordinate(_radiusController.text);
    if (parsed == null || parsed < 0) return;
    final radius = parsed.clamp(0.0, _maxRadius).toDouble();
    if (!widget.isRounded && radius <= 1e-6) return;
    if (widget.isRounded && radius <= 1e-6) {
      selectedNodeRef.value = NodeRef(widget.subpath, widget.pairStart);
    }
    widget.session.roundNodeCorner(
      widget.layerId,
      widget.subpath,
      widget.node,
      radius,
    );
    widget.onClose();
  }

  @override
  Widget build(BuildContext context) {
    final parsed = _parseNodeCoordinate(_radiusController.text);
    final canApply =
        parsed != null && parsed >= 0 && (widget.isRounded || parsed > 1e-6);
    final hasError = _radiusController.text.trim().isNotEmpty && parsed == null;
    return FloatingCard(
      key: const ValueKey('corner-radius-card'),
      title: 'Arrondir le coin',
      subtitle:
          'Rayon du congé · max ${_formatNodeCoordinate(widget.maxRadius)} px',
      width: widget.width,
      maxHeight: widget.maxHeight,
      dragHandleKey: const ValueKey('corner-radius-drag-handle'),
      closeButtonKey: const ValueKey('corner-radius-close'),
      closeTooltip: 'Fermer',
      onClose: widget.onClose,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              const Text(
                'Rayon',
                style: TextStyle(
                  fontFamily: UiFont.family,
                  fontSize: 12,
                  fontWeight: FontWeight.w600,
                  color: Pal.textDim,
                ),
              ),
              const SizedBox(width: Gaps.xs),
              Expanded(
                child: SliderTheme(
                  data: SliderTheme.of(context).copyWith(
                    trackHeight: 2.5,
                    thumbShape: const RoundSliderThumbShape(
                      enabledThumbRadius: 5.5,
                    ),
                    overlayShape: const RoundSliderOverlayShape(
                      overlayRadius: 12,
                    ),
                    inactiveTrackColor: Pal.glassBorder,
                    activeTrackColor: Colors.white,
                    thumbColor: Colors.white,
                    overlayColor: Colors.white24,
                  ),
                  child: Slider(
                    key: const ValueKey('corner-radius-slider'),
                    value: _sliderValue.clamp(0.0, _maxRadius).toDouble(),
                    min: 0,
                    max: _maxRadius,
                    onChanged: _onSliderChanged,
                  ),
                ),
              ),
              const SizedBox(width: Gaps.xs),
              SizedBox(
                width: 62,
                height: 34,
                child: TextField(
                  key: const ValueKey('corner-radius-field'),
                  controller: _radiusController,
                  keyboardType: const TextInputType.numberWithOptions(
                    decimal: true,
                  ),
                  textInputAction: TextInputAction.done,
                  textAlign: TextAlign.center,
                  onChanged: (_) => setState(() {
                    final value = _parseNodeCoordinate(_radiusController.text);
                    if (value != null && value >= 0) {
                      _sliderValue = value.clamp(0.0, _maxRadius).toDouble();
                    }
                  }),
                  onSubmitted: (_) => _apply(),
                  style: const TextStyle(
                    fontFamily: UiFont.family,
                    fontSize: 12,
                    color: Pal.text,
                    fontFeatures: [FontFeature.tabularFigures()],
                  ),
                  decoration: InputDecoration(
                    isDense: true,
                    contentPadding: const EdgeInsets.symmetric(
                      horizontal: 5,
                      vertical: 7,
                    ),
                    border: OutlineInputBorder(
                      borderRadius: BorderRadius.circular(Radii.s),
                    ),
                  ),
                ),
              ),
            ],
          ),
          if (hasError)
            const Padding(
              padding: EdgeInsets.only(top: Gaps.xs),
              child: Text(
                'Valeur numérique invalide.',
                key: ValueKey('corner-radius-error'),
                style: TextStyle(
                  fontFamily: UiFont.family,
                  fontSize: 11.5,
                  color: Pal.danger,
                ),
              ),
            ),
          if (widget.isRounded)
            const Padding(
              padding: EdgeInsets.only(top: Gaps.xs),
              child: Text(
                'Un rayon de 0 restaure le coin net.',
                style: TextStyle(
                  fontFamily: UiFont.family,
                  fontSize: 11,
                  color: Pal.textFaint,
                ),
              ),
            ),
          const SizedBox(height: Gaps.m),
          Row(
            mainAxisAlignment: MainAxisAlignment.end,
            children: [
              TextButton(
                key: const ValueKey('corner-radius-cancel'),
                onPressed: widget.onClose,
                child: const Text('Annuler'),
              ),
              const SizedBox(width: Gaps.s),
              FilledButton(
                key: const ValueKey('corner-radius-apply'),
                onPressed: canApply ? _apply : null,
                child: const Text('Appliquer'),
              ),
            ],
          ),
        ],
      ),
    );
  }
}
