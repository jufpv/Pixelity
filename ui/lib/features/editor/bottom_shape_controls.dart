import 'package:material_ui/material_ui.dart';

import '../../core/boolean_icons.dart';
import '../../core/floating_card.dart';
import '../../core/floating_window.dart';
import '../../core/pill.dart';
import '../../core/theme.dart';
import '../../domain/controls.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'bottom_option_controls.dart';
import 'bottom_pill_layout.dart';
import 'shape_fill_picker.dart';
import 'vector_tools.dart';

const String _shapeOwnerId = 'tool:shape';

ControlSpec? _shapeControl(String id) => shapeControlById(id);

/// Pilule « Formes » du mode Formes de la Plume : les quatre formes
/// principales, puis un bouton « … » ouvrant les autres formes.
class BottomShapeShapesControls extends StatelessWidget {
  const BottomShapeShapesControls({super.key});

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge([selectedShapeKind, penShapeMode]),
      builder: (context, _) {
        final selected = selectedShapeKind.value;
        final shapesMode = penShapeMode.value;
        return BottomPillLayout(
          children: [
            for (final spec in primaryShapeLibrary)
              SizedBox(
                width: 40,
                child: PillButton(
                  key: ValueKey('shape-chip-${spec.kind}'),
                  icon: spec.icon,
                  tooltip: spec.label,
                  active: shapesMode && selected == spec.kind,
                  onTap: () {
                    selectedShapeKind.value = spec.kind;
                    penShapeMode.value = true;
                  },
                ),
              ),
            const _ShapeMoreButton(),
          ],
        );
      },
    );
  }
}

class _ShapeMoreButton extends StatefulWidget {
  const _ShapeMoreButton();

  @override
  State<_ShapeMoreButton> createState() => _ShapeMoreButtonState();
}

class _ShapeMoreButtonState extends State<_ShapeMoreButton> {
  final OverlayPortalController _portal = OverlayPortalController();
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

  void _select(VectorShapeSpec spec) {
    selectedShapeKind.value = spec.kind;
    penShapeMode.value = true;
    _close();
  }

  Widget _popup(BuildContext overlayContext) {
    if (!_open) return const SizedBox.shrink();
    final sizing = FloatingCardSizing.compact(context);
    final halfScreen = MediaQuery.sizeOf(context).height * 0.5;
    final maxHeight = halfScreen < sizing.maxHeight
        ? halfScreen
        : sizing.maxHeight;
    return FloatingWindow(
      windowKey: const ValueKey('shape-more-window'),
      surfaceBuilder: (context, child) => child,
      child: FloatingCard(
        title: 'Plus de formes',
        width: sizing.width,
        maxHeight: maxHeight,
        dragHandleKey: const ValueKey('shape-more-window-drag-handle'),
        closeButtonKey: const ValueKey('shape-more-window-close'),
        onClose: _close,
        contentPadding: const EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, Gaps.m),
        child: SingleChildScrollView(
          padding: const EdgeInsets.only(bottom: Gaps.m),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              for (final spec in moreShapeLibrary)
                _ShapeMoreOption(
                  key: ValueKey('shape-chip-${spec.kind}'),
                  spec: spec,
                  selected:
                      penShapeMode.value &&
                      selectedShapeKind.value == spec.kind,
                  onTap: () => _select(spec),
                ),
            ],
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge([selectedShapeKind, penShapeMode]),
      builder: (context, _) {
        final selectedMore =
            penShapeMode.value &&
            moreShapeLibrary.any(
              (spec) => spec.kind == selectedShapeKind.value,
            );
        return OverlayPortal(
          controller: _portal,
          overlayChildBuilder: _popup,
          child: SizedBox(
            width: 40,
            child: PillButton(
              key: const ValueKey('shape-more-button'),
              icon: Icons.more_horiz,
              tooltip: 'Plus de formes',
              active: _open || selectedMore,
              onTap: _toggle,
            ),
          ),
        );
      },
    );
  }
}

class _ShapeMoreOption extends StatelessWidget {
  const _ShapeMoreOption({
    super.key,
    required this.spec,
    required this.selected,
    required this.onTap,
  });

  final VectorShapeSpec spec;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Material(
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
        onTap: onTap,
        customBorder: const StadiumBorder(),
        hoverColor: Colors.white.withValues(alpha: 0.12),
        child: SizedBox(
          height: 40,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 8),
            child: Row(
              children: [
                Icon(
                  spec.icon,
                  size: 20,
                  color: selected ? Colors.white : Pal.text,
                ),
                const SizedBox(width: 10),
                Expanded(
                  child: Text(
                    spec.label,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontFamily: UiFont.family,
                      fontSize: 12,
                      fontWeight: selected ? FontWeight.w600 : FontWeight.w500,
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
    );
  }
}

/// Pilule « Couleurs » : contour puis remplissage, en pastilles d'icônes.
class BottomShapeColorsControls extends StatelessWidget {
  const BottomShapeColorsControls({super.key, required this.session});

  final PixelitySession session;

  Gradient? _gradientFor(bool stroke, PixelityLayer? layer) {
    final isVector = layer != null && layer.kind == LayerKind.vector;
    return shapeFillPreviewGradient(
      stroke
          ? (session.shapeStrokeGradient ??
                ShapeFillGradientData.fromFill(
                  isVector ? layer.vector?.stroke?.gradient : null,
                ))
          : (session.shapeFillGradient ??
                ShapeFillGradientData.fromFill(
                  isVector ? layer.vector?.fill : null,
                )),
    );
  }

  @override
  Widget build(BuildContext context) {
    final stroke = _shapeControl('stroke');
    final fill = _shapeControl('fill');
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final layer = session.selectedLayer;
        return BottomPillLayout(
          children: [
            if (fill != null)
              BottomOptionColorButton(
                session: session,
                ownerId: _shapeOwnerId,
                control: fill,
                icon: Icons.format_color_fill,
                swatchBuilder: (context, argb) => PillColorSwatch(
                  argb: argb,
                  gradient: _gradientFor(false, layer),
                ),
                onTap: (context, _) => showShapeFillPicker(
                  context,
                  session: session,
                  title: fill.label,
                ),
              ),
            if (stroke != null)
              BottomOptionColorButton(
                session: session,
                ownerId: _shapeOwnerId,
                control: stroke,
                icon: Icons.border_color,
                stroke: true,
                swatchBuilder: (context, argb) => PillColorSwatch(
                  argb: argb,
                  stroke: true,
                  gradient: _gradientFor(true, layer),
                ),
                onTap: (context, _) => showShapeStrokePicker(
                  context,
                  session: session,
                  title: stroke.label,
                ),
              ),
          ],
        );
      },
    );
  }
}

/// Pilule « Valeurs » : bouton d'icône pour l'épaisseur du trait. Le curseur
/// n'apparaît qu'après appui, dans une petite pilule flottante sous le bouton.
class BottomShapeValuesControls extends StatelessWidget {
  const BottomShapeValuesControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return BottomOptionSliderButtons(
      session: session,
      ownerId: _shapeOwnerId,
      controlIds: const ['strokeWidth'],
      keyPrefix: 'shape',
      previewControlId: 'strokeWidth',
      previewKey: 'shape-stroke-width-preview',
      previewColor: (session) => previewColorForControl(
        session,
        ownerId: _shapeOwnerId,
        toolId: 'shape',
        controlId: 'stroke',
      ),
    );
  }
}

/// Pilule « Opérations booléennes » de l'outil Sélection de calque : union,
/// soustraction, intersection et exclusion entre le calque actif (Vecteur ou
/// Pixel) et le calque compatible situé en dessous.
class BottomShapeBooleanControls extends StatelessWidget {
  const BottomShapeBooleanControls({super.key, required this.session});

  final PixelitySession session;

  static const List<(String, IconData, String)> _actions = [
    ('union', Icons.join_full, 'Union'),
    ('subtract', Icons.circle_outlined, 'Soustraction'),
    ('intersect', Icons.join_inner, 'Intersection'),
    ('exclude', Icons.circle_outlined, 'Exclusion'),
  ];

  void _run(BuildContext context, String operation) {
    final ok = applyBooleanOperation(session, operation);
    if (ok) return;
    final selected = session.selectedLayer;
    final validSelection =
        selected != null &&
        (selected.kind == LayerKind.raster ||
            (selected.kind == LayerKind.vector && selected.vector != null));
    final message = !validSelection
        ? 'Sélectionnez un calque vectoriel ou pixel'
        : 'Aucun calque vectoriel ou pixel en dessous dans la pile';
    showVectorToast(context, message);
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        return BottomPillLayout(
          children: [
            for (final (id, icon, label) in _actions)
              SizedBox(
                width: 40,
                child: PillButton(
                  key: ValueKey('vector-boolean-$id'),
                  icon: icon,
                  iconBuilder: switch (id) {
                    'subtract' => (color) => BooleanSubtractIcon(
                      size: 18,
                      color: color,
                    ),
                    'exclude' => (color) => BooleanExclusionIcon(
                      size: 18,
                      color: color,
                    ),
                    _ => null,
                  },
                  tooltip: label,
                  active: false,
                  onTap: () => _run(context, id),
                ),
              ),
          ],
        );
      },
    );
  }
}
