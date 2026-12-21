import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/pen_tool_icon.dart';
import '../../core/pill.dart';
import '../../core/pill_switch.dart';
import '../../core/theme.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_option_controls.dart';
import 'bottom_pill_layout.dart';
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

/// Interrupteur segmenté de la Plume : dessin de tracés/nœuds ou formes.
class BottomPenModeSwitch extends StatelessWidget {
  const BottomPenModeSwitch({super.key});

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<bool>(
      valueListenable: penShapeMode,
      builder: (context, shapesMode, _) => PillSwitch<bool>(
        key: const ValueKey('pen-mode-switch'),
        value: shapesMode,
        axis: BottomPillAxisScope.of(context),
        options: [
          PillSwitchOption<bool>(
            value: false,
            icon: Icons.draw,
            tooltip: 'Plume',
            key: const ValueKey('pen-mode-Plume'),
            iconBuilder: (color) => PenToolIcon(size: 18, color: color),
          ),
          const PillSwitchOption<bool>(
            value: true,
            icon: Icons.category_outlined,
            tooltip: 'Formes',
            key: ValueKey('pen-mode-Formes'),
          ),
        ],
        onChanged: (value) => penShapeMode.value = value,
      ),
    );
  }
}

/// Première pilule de l'outil Plume : Remplissage, Contour puis Épaisseur.
///
/// La couleur et le contour reprennent les pastilles de l'outil. L'épaisseur
/// reprend le système de l'outil Forme : un bouton d'icône ouvre une petite
/// pilule de curseur flottante sous lui.
class BottomPenControls extends StatelessWidget {
  const BottomPenControls({
    super.key,
    required this.session,
    required this.toolId,
  });

  final PixelitySession session;
  final String toolId;

  @override
  Widget build(BuildContext context) {
    final tool = toolById(toolId) ?? session.activeTool;
    final controls = tool.options;
    final fill = controlById(controls, 'fill');
    final stroke = controlById(controls, 'stroke');
    final strokeWidth = controlById(controls, 'strokeWidth');
    final ownerId = 'tool:$toolId';
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) => BottomPillLayout(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          if (fill != null)
            BottomOptionColorButton(
              session: session,
              ownerId: ownerId,
              control: fill,
              icon: Icons.format_color_fill,
              forceOpaqueInitial: true,
            ),
          if (stroke != null)
            BottomOptionColorButton(
              session: session,
              ownerId: ownerId,
              control: stroke,
              icon: Icons.border_color,
              stroke: true,
            ),
          if (strokeWidth != null)
            BottomOptionSliderButtons(
              session: session,
              ownerId: ownerId,
              controlIds: const ['strokeWidth'],
              keyPrefix: 'pen',
              previewControlId: 'strokeWidth',
              previewKey: 'pen-stroke-width-preview',
              previewColor: (session) => previewColorForControl(
                session,
                ownerId: ownerId,
                toolId: toolId,
                controlId: 'stroke',
              ),
            ),
        ],
      ),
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
