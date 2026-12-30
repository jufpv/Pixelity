import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'panels/color_picker.dart';
import 'vector_tools.dart';

/// Convertit le dégradé du sélecteur de couleur en spécification de
/// remplissage de l'outil Forme. Le cœur vectoriel rastérise les dégradés
/// linéaires et radiaux : le mode angulaire est approximé en radial.
ShapeFillGradientData? _shapeFillGradientFromPicker(
  ColorPickerGradient? gradient,
) {
  if (gradient == null ||
      gradient.mode == ColorPickerMode.solid ||
      gradient.stops.length < 2) {
    return null;
  }
  final kind = gradient.mode == ColorPickerMode.linear ? 'linear' : 'radial';
  return ShapeFillGradientData(
    kind: kind,
    angleDegrees: gradient.angleDegrees,
    stops: [
      for (final stop in gradient.stops)
        GradientStopData(
          stop.offset.clamp(0.0, 1.0),
          stop.colorArgb & 0xFFFFFFFF,
        ),
    ],
  );
}

/// Convertit un remplissage de forme en dégradé compréhensible par le
/// sélecteur de couleur.
ColorPickerGradient? _pickerGradientFromShapeFill(ShapeFillGradientData? spec) {
  if (spec == null || spec.stops.length < 2) return null;
  final sorted = [...spec.stops]..sort((a, b) => a.offset.compareTo(b.offset));
  return ColorPickerGradient(
    mode: spec.kind == 'radial'
        ? ColorPickerMode.radial
        : ColorPickerMode.linear,
    stops: [
      for (final stop in sorted)
        ColorPickerGradientStop(
          offset: stop.offset.clamp(0.0, 1.0),
          colorArgb: stop.colorArgb,
        ),
    ],
    angleDegrees: spec.angleDegrees,
  );
}

/// Aperçu de dégradé pour la pastille de remplissage de l'outil Forme.
Gradient? shapeFillPreviewGradient(ShapeFillGradientData? spec) {
  if (spec == null || spec.stops.isEmpty) return null;
  final sorted = [...spec.stops]..sort((a, b) => a.offset.compareTo(b.offset));
  final colors = sorted.map((s) => Color(s.colorArgb)).toList();
  final stops = sorted.map((s) => s.offset.clamp(0.0, 1.0)).toList();
  if (colors.length == 1) return null;
  if (spec.kind == 'radial') {
    return RadialGradient(colors: colors, stops: stops);
  }
  return LinearGradient(
    begin: Alignment.centerLeft,
    end: Alignment.centerRight,
    colors: colors,
    stops: stops,
  );
}

int _vectorControlFallbackColor(
  PixelitySession session,
  String ownerId,
  String controlId,
) {
  final toolId = ownerId.startsWith('tool:') ? ownerId.substring(5) : '';
  final control =
      controlById(toolById(toolId)?.options ?? const [], controlId) ??
      shapeControlById(controlId);
  return control == null
      ? defaultToolColor
      : session.numberValue(ownerId, control).toInt();
}

void _showShapeGradientPicker(
  BuildContext context, {
  required PixelitySession session,
  required String title,
  required String overlayTarget,
  required ShapeFillGradientData? spec,
  required int initialColor,
  required ValueChanged<int> onSolid,
  required ValueChanged<ShapeFillGradientData> onGradient,
}) {
  final gradient = _pickerGradientFromShapeFill(spec);
  var popupOpen = true;
  var sampling = false;
  var gradientActive = gradient != null;
  void syncOverlay() {
    session.setShapeGradientOverlayVisible(
      popupOpen && !sampling && gradientActive,
    );
  }

  session.setShapeGradientOverlayTarget(overlayTarget);
  session.setShapeGradientSelectedStop(0);
  syncOverlay();
  unawaited(
    showColorPicker(
      context,
      title: title,
      initialColor: initialColor,
      allowGradient: true,
      initialGradient: gradient,
      onSelectedGradientStopChanged: (index) =>
          session.setShapeGradientSelectedStop(index),
      onEyedropperSamplingChanged: (value) {
        sampling = value;
        syncOverlay();
      },
      onChanged: (picked) {
        gradientActive = false;
        syncOverlay();
        onSolid(picked);
      },
      onGradientChanged: (picked) {
        gradientActive = picked.mode != ColorPickerMode.solid;
        syncOverlay();
        final next = _shapeFillGradientFromPicker(picked);
        if (next != null) onGradient(next);
      },
    ).whenComplete(() {
      popupOpen = false;
      syncOverlay();
    }),
  );
}

/// Ouvre le sélecteur de couleur du remplissage ou du contour d'un outil
/// vectoriel (Forme ou Plume), compatible couleur fixe et dégradés, en
/// reflétant le style du calque vecteur actif lorsqu'il existe.
void _showShapePaintPicker(
  BuildContext context, {
  required PixelitySession session,
  required String title,
  required bool stroke,
  required bool penMode,
}) {
  final layer = session.selectedLayer;
  final isVector = layer != null && layer.kind == LayerKind.vector;
  final activeFill = isVector ? layer.vector?.fill : null;
  final activeStroke = isVector ? layer.vector?.stroke : null;
  final ownerId = penMode ? 'tool:pen' : 'tool:shape';
  final sessionGradient = stroke
      ? (penMode ? session.penStrokeGradient : session.shapeStrokeGradient)
      : (penMode ? session.penFillGradient : session.shapeFillGradient);
  final ShapeFillGradientData? spec;
  int initialColor;
  final target = stroke ? 'stroke' : 'fill';
  if (stroke && activeStroke != null) {
    spec = ShapeFillGradientData.fromFill(activeStroke.gradient);
    initialColor = spec != null && spec.stops.isNotEmpty
        ? spec.stops.first.colorArgb
        : activeStroke.colorArgb;
  } else if (!stroke && activeFill != null) {
    spec = ShapeFillGradientData.fromFill(activeFill);
    initialColor = spec != null && spec.stops.isNotEmpty
        ? spec.stops.first.colorArgb
        : activeFill.colorArgb;
  } else {
    spec = sessionGradient;
    initialColor = spec != null && spec.stops.isNotEmpty
        ? spec.stops.first.colorArgb
        : _vectorControlFallbackColor(session, ownerId, target);
  }
  // Le remplissage par défaut de la Plume est transparent (0x00000000) :
  // sans normalisation, choisir une teinte dans le nuancier conservait
  // l'alpha à 0 et le remplissage restait invisible. On ouvre toujours le
  // sélecteur de remplissage sur une couleur opaque.
  if (!stroke && ((initialColor >>> 24) & 0xFF) == 0) {
    final rgb = initialColor & 0x00FFFFFF;
    initialColor = rgb == 0 ? defaultToolColor : (0xFF000000 | rgb);
  }
  _showShapeGradientPicker(
    context,
    session: session,
    title: title,
    overlayTarget: target,
    spec: spec,
    initialColor: initialColor,
    onSolid: (picked) {
      if (stroke) {
        if (penMode) {
          session.clearPenStrokeGradient();
        } else {
          session.clearShapeStrokeGradient();
        }
      } else {
        if (penMode) {
          session.clearPenFillGradient();
        } else {
          session.clearShapeFillGradient();
        }
      }
      session.setNumber(ownerId, target, picked);
    },
    onGradient: stroke
        ? (penMode
              ? session.setPenStrokeGradient
              : session.setShapeStrokeGradient)
        : (penMode ? session.setPenFillGradient : session.setShapeFillGradient),
  );
}

/// Ouvre le sélecteur de couleur du remplissage de l'outil Forme ou Plume.
void showShapeFillPicker(
  BuildContext context, {
  required PixelitySession session,
  required String title,
  bool penMode = false,
}) => _showShapePaintPicker(
  context,
  session: session,
  title: title,
  stroke: false,
  penMode: penMode,
);

/// Ouvre le sélecteur de couleur du contour de l'outil Forme ou Plume.
void showShapeStrokePicker(
  BuildContext context, {
  required PixelitySession session,
  required String title,
  bool penMode = false,
}) => _showShapePaintPicker(
  context,
  session: session,
  title: title,
  stroke: true,
  penMode: penMode,
);
