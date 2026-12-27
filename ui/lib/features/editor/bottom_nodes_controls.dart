import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/pill_popup.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';
import 'vector_tools.dart';

/// Actions d'édition de nœuds de l'outil Plume dans la pilule standard du bas.
///
/// La pilule expose cinq actions en boutons `PillButton` 40 × 40, icônes
/// seules avec infobulles : **Ajouter un nœud**, **Supprimer le nœud**,
/// **Changer le type de nœud** (cycle coin / lisse / indépendant),
/// **Position du nœud** (pilule à deux champs X/Y) puis **Arrondir le coin**
/// (angle droit → deux nœuds tangents). Aucun texte n'est affiché dans la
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
            _actionButton(
              key: const ValueKey('vector-node-round'),
              icon: Icons.rounded_corner,
              tooltip: 'Arrondir le coin',
              onTap: validRef != null && canRoundSelectedNode(session)
                  ? () => roundSelectedNodeCorner(session)
                  : null,
            ),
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

/// Bouton « Position du nœud » : ouvre une pilule voisine à deux champs X/Y
/// pour positionner précisément l'ancre sélectionnée.
class _NodePositionButton extends StatefulWidget {
  const _NodePositionButton({required this.session});

  final PixelitySession session;

  @override
  State<_NodePositionButton> createState() => _NodePositionButtonState();
}

class _NodePositionButtonState extends State<_NodePositionButton>
    with SharedBackdropGroupState<_NodePositionButton> {
  static const double _popupWidth = 168;
  static const double _popupHeight = PillButton.height + 6;

  final OverlayPortalController _portal = OverlayPortalController();
  final LayerLink _link = LayerLink();
  final GlobalKey _triggerKey = GlobalKey();
  final GlobalKey<_NodePositionPillState> _pillKey =
      GlobalKey<_NodePositionPillState>();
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

  void _close({bool commit = true}) {
    if (!_open && !_portal.isShowing) return;
    if (commit) _pillKey.currentState?.commitPending();
    _portal.hide();
    if (mounted) setState(() => _open = false);
  }

  Widget _popup(BuildContext overlayContext) {
    if (!_open) return const SizedBox.shrink();
    return Align(
      alignment: Alignment.topLeft,
      child: PillPopupFollower(
        link: _link,
        triggerKey: _triggerKey,
        popupWidth: _popupWidth,
        popupHeight: _popupHeight,
        child: TapRegion(
          groupId: _tapGroup,
          onTapOutside: (_) => _close(),
          child: ListenableBuilder(
            listenable: Listenable.merge([widget.session, selectedNodeRef]),
            builder: (context, _) {
              final info = selectedNodeDocumentPosition(widget.session);
              if (info == null) return const SizedBox.shrink();
              return inSharedBackdropGroup(
                KeyedSubtree(
                  key: const ValueKey('node-position-popup'),
                  child: _NodePositionPill(
                    key: _pillKey,
                    session: widget.session,
                    layerId: info.layerId,
                    subpath: info.subpath,
                    node: info.node,
                    x: info.x,
                    y: info.y,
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
    return ListenableBuilder(
      listenable: Listenable.merge([widget.session, selectedNodeRef]),
      builder: (context, _) {
        final enabled = selectedNodeDocumentPosition(widget.session) != null;
        if (!enabled && _open) {
          WidgetsBinding.instance.addPostFrameCallback((_) {
            if (mounted) _close(commit: false);
          });
        }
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
                  key: const ValueKey('vector-node-position'),
                  icon: Icons.open_with,
                  tooltip: 'Position du nœud',
                  active: _open && enabled,
                  onTap: enabled ? _toggle : null,
                  iconBuilder: enabled
                      ? null
                      : (_) => const Icon(
                          Icons.open_with,
                          size: 18,
                          color: Pal.textFaint,
                        ),
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}

/// Pilule à deux champs de texte pour saisir le X et le Y document d'un nœud.
class _NodePositionPill extends StatefulWidget {
  const _NodePositionPill({
    super.key,
    required this.session,
    required this.layerId,
    required this.subpath,
    required this.node,
    required this.x,
    required this.y,
  });

  final PixelitySession session;
  final String layerId;
  final int subpath;
  final int node;
  final double x;
  final double y;

  @override
  State<_NodePositionPill> createState() => _NodePositionPillState();
}

class _NodePositionPillState extends State<_NodePositionPill> {
  late final TextEditingController _xController;
  late final TextEditingController _yController;
  final FocusNode _xFocus = FocusNode();
  final FocusNode _yFocus = FocusNode();
  late double _lastX;
  late double _lastY;
  bool _committing = false;

  @override
  void initState() {
    super.initState();
    _lastX = widget.x;
    _lastY = widget.y;
    _xController = TextEditingController(text: _formatNodeCoordinate(widget.x));
    _yController = TextEditingController(text: _formatNodeCoordinate(widget.y));
    _xFocus.addListener(_onFocusChanged);
    _yFocus.addListener(_onFocusChanged);
  }

  @override
  void didUpdateWidget(covariant _NodePositionPill oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.layerId != widget.layerId ||
        oldWidget.subpath != widget.subpath ||
        oldWidget.node != widget.node) {
      _lastX = widget.x;
      _lastY = widget.y;
      _syncFields(force: true);
      return;
    }
    if (oldWidget.x != widget.x || oldWidget.y != widget.y) {
      _lastX = widget.x;
      _lastY = widget.y;
      _syncFields();
    }
  }

  @override
  void dispose() {
    _xFocus.removeListener(_onFocusChanged);
    _yFocus.removeListener(_onFocusChanged);
    _xFocus.dispose();
    _yFocus.dispose();
    _xController.dispose();
    _yController.dispose();
    super.dispose();
  }

  void _onFocusChanged() {
    if (!mounted) return;
    if (_xFocus.hasFocus || _yFocus.hasFocus) return;
    _commit();
  }

  void _syncFields({bool force = false}) {
    final fx = _formatNodeCoordinate(_lastX);
    final fy = _formatNodeCoordinate(_lastY);
    if (force || !_xFocus.hasFocus) {
      _setText(_xController, fx);
    }
    if (force || !_yFocus.hasFocus) {
      _setText(_yController, fy);
    }
  }

  void _setText(TextEditingController controller, String text) {
    if (controller.text == text) return;
    controller.value = TextEditingValue(
      text: text,
      selection: TextSelection.collapsed(offset: text.length),
    );
  }

  /// Valide le contenu en cours avant la fermeture de la pilule.
  void commitPending() => _commit();

  void _commit() {
    if (_committing) return;
    final x = _parseNodeCoordinate(_xController.text);
    final y = _parseNodeCoordinate(_yController.text);
    if (x == null || y == null) {
      _syncFields(force: true);
      return;
    }
    if (x != _lastX || y != _lastY) {
      _committing = true;
      final applied = setSelectedNodeDocumentPosition(
        widget.session,
        layerId: widget.layerId,
        subpath: widget.subpath,
        node: widget.node,
        x: x,
        y: y,
      );
      _committing = false;
      if (!applied) {
        _syncFields(force: true);
        return;
      }
      _lastX = x;
      _lastY = y;
    }
    _syncFields(force: true);
  }

  void _submit() {
    _xFocus.unfocus();
    _yFocus.unfocus();
    _commit();
  }

  InputDecoration _fieldDecoration() => InputDecoration(
    isDense: true,
    filled: true,
    fillColor: Colors.white.withValues(alpha: 0.06),
    contentPadding: const EdgeInsets.symmetric(horizontal: 6, vertical: 7),
    border: OutlineInputBorder(
      borderRadius: BorderRadius.circular(Radii.s),
      borderSide: const BorderSide(color: Pal.border),
    ),
    enabledBorder: OutlineInputBorder(
      borderRadius: BorderRadius.circular(Radii.s),
      borderSide: const BorderSide(color: Pal.border),
    ),
    focusedBorder: OutlineInputBorder(
      borderRadius: BorderRadius.circular(Radii.s),
      borderSide: const BorderSide(color: Pal.accent),
    ),
  );

  Widget _field({
    required String label,
    required Key fieldKey,
    required TextEditingController controller,
    required FocusNode focusNode,
  }) {
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          label,
          style: const TextStyle(
            fontFamily: UiFont.family,
            fontSize: 11,
            fontWeight: FontWeight.w600,
            color: Pal.textDim,
          ),
        ),
        const SizedBox(width: 4),
        SizedBox(
          width: 58,
          height: 32,
          child: TextField(
            key: fieldKey,
            controller: controller,
            focusNode: focusNode,
            keyboardType: const TextInputType.numberWithOptions(
              decimal: true,
              signed: true,
            ),
            textInputAction: TextInputAction.done,
            textAlign: TextAlign.center,
            onSubmitted: (_) => _submit(),
            style: const TextStyle(
              fontFamily: UiFont.family,
              fontSize: 12,
              color: Pal.text,
              fontFeatures: [FontFeature.tabularFigures()],
            ),
            decoration: _fieldDecoration(),
          ),
        ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    return Pill(
      key: const ValueKey('bottom-pill-node-position'),
      axis: Axis.horizontal,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          _field(
            label: 'X',
            fieldKey: const ValueKey('node-position-x'),
            controller: _xController,
            focusNode: _xFocus,
          ),
          const SizedBox(width: Gaps.s),
          _field(
            label: 'Y',
            fieldKey: const ValueKey('node-position-y'),
            controller: _yController,
            focusNode: _yFocus,
          ),
        ],
      ),
    );
  }
}
