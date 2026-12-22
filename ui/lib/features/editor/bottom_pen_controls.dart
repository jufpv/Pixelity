import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/pen_tool_icon.dart';
import '../../core/pill.dart';
import '../../core/theme.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'bottom_option_controls.dart';
import 'bottom_pill_layout.dart';
import 'canvas_zoom.dart';
import 'shape_fill_picker.dart';
import 'vector_tools.dart';

/// État partagé de l'ébauche de Plume entre le canevas et la pilule du bas.
///
/// Le canevas reste propriétaire du tracé en cours ; il publie seulement le
/// nombre de points et l'action de validation pour que la pilule standard du
/// bas affiche un unique bouton Valider, toujours présent.
class PenDraftController extends ChangeNotifier {
  int _pointCount = 0;
  VoidCallback? _onFinish;
  VoidCallback? _onUndoLastPoint;

  /// Action du bouton unique Valider, nulle tant que le tracé est trop court.
  VoidCallback? get onValidate => _pointCount >= 2 ? _onFinish : null;

  /// Vrai lorsqu'une ébauche possède au moins un nœud annulable.
  bool get hasDraft => _pointCount > 0 && _onUndoLastPoint != null;

  /// Retire le dernier nœud de l'ébauche en cours. Retourne `false` si aucune
  /// ébauche n'est active, afin que l'appelant puisse annuler l'historique.
  bool undoLastPoint() {
    final callback = _onUndoLastPoint;
    if (_pointCount <= 0 || callback == null) return false;
    callback();
    return true;
  }

  /// Met à jour l'état publié par le canevas.
  void sync({
    required int pointCount,
    VoidCallback? onFinish,
    VoidCallback? onUndoLastPoint,
  }) {
    final changed = _pointCount != pointCount;
    _pointCount = pointCount;
    _onFinish = onFinish;
    _onUndoLastPoint = onUndoLastPoint;
    if (changed) notifyListeners();
  }

  /// Efface l'ébauche publiée (changement d'outil, nouveau document, etc.).
  void clear() {
    sync(pointCount: 0);
  }
}

/// Bouton Plume de la première pilule : désactive le mode Formes. Les formes
/// sont affichées directement sous ce bouton.
class BottomPenModeSwitch extends StatelessWidget {
  const BottomPenModeSwitch({super.key});

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<bool>(
      valueListenable: penShapeMode,
      builder: (context, shapesMode, _) => KeyedSubtree(
        key: const ValueKey('pen-mode-switch'),
        child: SizedBox(
          width: PillButton.width,
          child: PillButton(
            key: const ValueKey('pen-mode-Plume'),
            icon: Icons.draw,
            tooltip: 'Plume',
            active: !shapesMode,
            iconBuilder: (color) => PenToolIcon(size: 18, color: color),
            onTap: () => penShapeMode.value = false,
          ),
        ),
      ),
    );
  }
}

/// Pilule de style de l'outil Plume : Remplissage, Contour puis Épaisseur.
///
/// En mode Formes, elle réutilise exactement les mêmes composants et la même
/// disposition, mais lit/écrit les réglages `tool:shape` et ouvre les
/// sélecteurs compatibles dégradé.
class BottomPenControls extends StatelessWidget {
  const BottomPenControls({
    super.key,
    required this.session,
    required this.toolId,
    this.shapesMode = false,
    this.zoom,
  });

  final PixelitySession session;
  final String toolId;

  /// Vrai lorsque la Plume crée des formes paramétriques.
  final bool shapesMode;

  /// Zoom courant du canevas pour l'aperçu à taille réelle.
  final CanvasZoom? zoom;

  Gradient? _shapeGradient(bool stroke, PixelityLayer? layer) {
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
    final tool = toolById(toolId) ?? session.activeTool;
    final fill = shapesMode
        ? shapeControlById('fill')
        : controlById(tool.options, 'fill');
    final stroke = shapesMode
        ? shapeControlById('stroke')
        : controlById(tool.options, 'stroke');
    final strokeWidth = shapesMode
        ? shapeControlById('strokeWidth')
        : controlById(tool.options, 'strokeWidth');
    final ownerId = shapesMode ? 'tool:shape' : 'tool:$toolId';
    final styleToolId = shapesMode ? 'shape' : toolId;
    final keyPrefix = shapesMode ? 'shape' : 'pen';
    final previewKey = shapesMode
        ? 'shape-stroke-width-preview'
        : 'pen-stroke-width-preview';
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final layer = session.selectedLayer;
        return BottomPillLayout(
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            if (fill != null)
              BottomOptionColorButton(
                session: session,
                ownerId: ownerId,
                control: fill,
                icon: Icons.format_color_fill,
                forceOpaqueInitial: true,
                swatchBuilder: shapesMode
                    ? (context, argb) => PillColorSwatch(
                        argb: argb,
                        gradient: _shapeGradient(false, layer),
                      )
                    : null,
                onTap: shapesMode
                    ? (context, _) => showShapeFillPicker(
                        context,
                        session: session,
                        title: fill.label,
                      )
                    : null,
              ),
            if (stroke != null)
              BottomOptionColorButton(
                session: session,
                ownerId: ownerId,
                control: stroke,
                icon: Icons.border_color,
                stroke: true,
                swatchBuilder: shapesMode
                    ? (context, argb) => PillColorSwatch(
                        argb: argb,
                        stroke: true,
                        gradient: _shapeGradient(true, layer),
                      )
                    : null,
                onTap: shapesMode
                    ? (context, _) => showShapeStrokePicker(
                        context,
                        session: session,
                        title: stroke.label,
                      )
                    : null,
              ),
            if (strokeWidth != null)
              BottomStrokeWidthControl(
                session: session,
                ownerId: ownerId,
                controlId: 'strokeWidth',
                keyPrefix: keyPrefix,
                previewKey: previewKey,
                previewColor: (session) => previewColorForControl(
                  session,
                  ownerId: ownerId,
                  toolId: styleToolId,
                  controlId: 'stroke',
                ),
                zoom: zoom,
              ),
          ],
        );
      },
    );
  }
}

/// Unique bouton Valider de l'ébauche de Plume, toujours affiché.
class PenDraftActions extends StatelessWidget {
  const PenDraftActions({super.key, required this.onValidate});

  final VoidCallback? onValidate;

  @override
  Widget build(BuildContext context) {
    final strings = AppStrings.of(context);
    final enabled = onValidate != null;
    return KeyedSubtree(
      key: const ValueKey('pen-finish-path'),
      child: SizedBox(
        width: PillButton.width,
        child: PillButton(
          key: const ValueKey('pen-validate-path'),
          icon: Icons.done,
          tooltip: strings.t('penValidate'),
          active: false,
          onTap: onValidate,
          iconBuilder: enabled
              ? null
              : (_) => const Icon(Icons.done, size: 18, color: Pal.textFaint),
        ),
      ),
    );
  }
}
