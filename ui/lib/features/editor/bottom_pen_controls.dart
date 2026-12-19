import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/pill.dart';
import '../../core/pill_popup.dart';
import '../../core/pill_slider.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';
import 'panels/color_picker.dart';

/// État partagé de l'ébauche de Plume entre le canevas et la pilule du bas.
///
/// Le canevas reste propriétaire du tracé en cours ; il publie seulement le
/// nombre de points et l'action de validation pour que la pilule standard du
/// bas affiche un unique bouton Valider, toujours présent.
class PenDraftController extends ChangeNotifier {
  int _pointCount = 0;
  VoidCallback? _onClose;
  VoidCallback? _onFinish;

  /// Nombre de points actuellement posés dans l'ébauche.
  int get pointCount => _pointCount;

  /// Vrai si une ébauche est en cours.
  bool get hasDraft => _pointCount > 0;

  /// Vrai si le tracé peut être fermé (au moins deux points).
  bool get canClose => _pointCount >= 2;

  /// Vrai si l'ébauche peut être validée (au moins deux points).
  bool get canValidate => _pointCount >= 2;

  /// Action de fermeture du tracé, nulle si indisponible.
  VoidCallback? get onClose => canClose ? _onClose : null;

  /// Action de fin du tracé, nulle sans ébauche.
  VoidCallback? get onFinish => hasDraft ? _onFinish : null;

  /// Action du bouton unique Valider, nulle tant que le tracé est trop court.
  VoidCallback? get onValidate => canValidate ? _onFinish : null;

  /// Met à jour l'état publié par le canevas.
  void sync({
    required int pointCount,
    VoidCallback? onClose,
    VoidCallback? onFinish,
  }) {
    final changed = _pointCount != pointCount;
    _pointCount = pointCount;
    _onClose = onClose;
    _onFinish = onFinish;
    if (changed) notifyListeners();
  }

  /// Efface l'ébauche publiée (changement d'outil, nouveau document, etc.).
  void clear() {
    sync(pointCount: 0);
  }
}

/// Première pilule de l'outil Plume : Remplissage, Contour puis Épaisseur.
///
/// La couleur et le contour reprennent les pastilles de l'outil. L'épaisseur
/// reprend le système de l'outil Forme : un bouton d'icône ouvre une petite
/// pilule de curseur flottante sous lui.
class BottomPenControls extends StatefulWidget {
  const BottomPenControls({
    super.key,
    required this.session,
    required this.toolId,
  });

  final ImaginSession session;
  final String toolId;

  @override
  State<BottomPenControls> createState() => _BottomPenControlsState();
}

class _BottomPenControlsState extends State<BottomPenControls>
    with SharedBackdropGroupState<BottomPenControls> {
  final OverlayPortalController _portal = OverlayPortalController();
  final LayerLink _thicknessLink = LayerLink();
  final GlobalKey _thicknessKey = GlobalKey();
  final Object _tapGroup = Object();
  bool _sliderOpen = false;

  ImaginSession get _session => widget.session;

  String get _ownerId => 'tool:${widget.toolId}';

  ControlSpec? _findControl(List<ControlSpec> controls, String id) {
    for (final control in controls) {
      if (control.id == id) return control;
    }
    return null;
  }

  void _toggleSlider() {
    if (_sliderOpen && _portal.isShowing) {
      _closeSlider();
      return;
    }
    setState(() => _sliderOpen = true);
    _portal.show();
  }

  void _closeSlider() {
    if (!_sliderOpen && !_portal.isShowing) return;
    _portal.hide();
    if (mounted) setState(() => _sliderOpen = false);
  }

  Widget _thicknessTrigger(ControlSpec control) {
    return CompositedTransformTarget(
      key: _thicknessKey,
      link: _thicknessLink,
      child: TapRegion(
        groupId: _tapGroup,
        child: SizedBox(
          width: PillButton.width,
          child: PillButton(
            key: ValueKey('control-slider-$_ownerId-${control.id}'),
            icon: Icons.line_weight,
            tooltip: control.label,
            active: _sliderOpen,
            onTap: _toggleSlider,
          ),
        ),
      ),
    );
  }

  Widget _popup(BuildContext overlayContext) {
    if (!_sliderOpen) return const SizedBox.shrink();
    final tool = toolById(widget.toolId) ?? _session.activeTool;
    final control = _findControl(tool.options, 'strokeWidth');
    if (control == null) return const SizedBox.shrink();
    final strokeColorControl = _findControl(tool.options, 'stroke');
    final strokeArgb = strokeColorControl == null
        ? 0xFFF2E6D8
        : _session.numberValue(_ownerId, strokeColorControl).toInt();
    final previewColor = Color(strokeArgb).a == 0
        ? Colors.white
        : Color(strokeArgb);
    return Align(
      alignment: Alignment.topLeft,
      child: PillPopupFollower(
        link: _thicknessLink,
        triggerKey: _thicknessKey,
        popupWidth: PillSliderWithPreview.slotWidth,
        popupHeight: StrokeSizePreview.height + 4 + PillButton.height + 6,
        child: TapRegion(
          groupId: _tapGroup,
          onTapOutside: (_) => _closeSlider(),
          child: ListenableBuilder(
            listenable: _session,
            builder: (context, _) {
              final value = _session
                  .numberValue(_ownerId, control)
                  .toDouble();
              final pill = Pill(
                key: const ValueKey('pen-value-slider-pill'),
                child: PillSlider(
                  key: const ValueKey('pen-value-slider-strokeWidth'),
                  icon: Icons.line_weight,
                  label: control.label,
                  value: value,
                  min: control.min,
                  max: control.max,
                  step: control.step,
                  defaultValue: control.defaultValue,
                  valueFormatter: control.format,
                  onChanged: (v) =>
                      _session.setNumber(_ownerId, control.id, v),
                ),
              );
              if (control.id != 'strokeWidth') {
                return inSharedBackdropGroup(pill);
              }
              return inSharedBackdropGroup(
                PillSliderWithPreview(
                  preview: StrokeSizePreview(
                    key: const ValueKey('pen-stroke-width-preview'),
                    value: value,
                    min: control.min,
                    max: control.max,
                    color: previewColor,
                  ),
                  child: pill,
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
    final tool = toolById(widget.toolId) ?? _session.activeTool;
    final controls = tool.options;
    final fill = _findControl(controls, 'fill');
    final stroke = _findControl(controls, 'stroke');
    final strokeWidth = _findControl(controls, 'strokeWidth');
    return OverlayPortal(
      controller: _portal,
      overlayChildBuilder: _popup,
      child: ListenableBuilder(
        listenable: _session,
        builder: (context, _) => BottomPillLayout(
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            if (fill != null)
              SizedBox(
                width: PillButton.width,
                child: _PenColorButton(
                  session: _session,
                  ownerId: _ownerId,
                  control: fill,
                  stroke: false,
                ),
              ),
            if (stroke != null)
              SizedBox(
                width: PillButton.width,
                child: _PenColorButton(
                  session: _session,
                  ownerId: _ownerId,
                  control: stroke,
                  stroke: true,
                ),
              ),
            if (strokeWidth != null) _thicknessTrigger(strokeWidth),
          ],
        ),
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
              : (_) => const Icon(
                  Icons.done,
                  size: 18,
                  color: Pal.textFaint,
                ),
        ),
      ),
    );
  }
}

class _PenColorButton extends StatelessWidget {
  const _PenColorButton({
    required this.session,
    required this.ownerId,
    required this.control,
    required this.stroke,
  });

  final ImaginSession session;
  final String ownerId;
  final ControlSpec control;
  final bool stroke;

  @override
  Widget build(BuildContext context) {
    final argb = session.numberValue(ownerId, control).toInt();
    // Le remplissage de la Plume est transparent par défaut (aucun
    // remplissage). À l'ouverture du sélecteur, on part d'une couleur opaque
    // pour que le choix d'une teinte remplisse réellement le tracé ; sans
    // changement, la valeur transparente n'est pas réécrite.
    final pickerInitial =
        !stroke && ((argb >>> 24) & 0xFF) == 0
        ? ((argb & 0x00FFFFFF) | 0xFF000000)
        : argb;
    return PillButton(
      key: ValueKey('control-color-$ownerId-${control.id}'),
      icon: stroke ? Icons.border_color : Icons.format_color_fill,
      tooltip: control.label,
      active: false,
      iconBuilder: (_) => _PenColorSwatch(argb: argb, stroke: stroke),
      onTap: () => showColorPicker(
        context,
        title: control.label,
        initialColor: pickerInitial,
        onChanged: (value) => session.setNumber(ownerId, control.id, value),
      ),
    );
  }
}

class _PenColorSwatch extends StatelessWidget {
  const _PenColorSwatch({required this.argb, required this.stroke});

  final int argb;
  final bool stroke;

  @override
  Widget build(BuildContext context) {
    final color = Color(argb);
    if (stroke) {
      return Container(
        width: 19,
        height: 19,
        decoration: BoxDecoration(
          shape: BoxShape.circle,
          border: Border.all(
            color: color.a == 0 ? Pal.textFaint : color,
            width: 3,
          ),
        ),
      );
    }
    return Container(
      width: 19,
      height: 19,
      decoration: BoxDecoration(
        color: color,
        shape: BoxShape.circle,
        border: Border.all(color: Colors.white70, width: 1.5),
      ),
    );
  }
}
