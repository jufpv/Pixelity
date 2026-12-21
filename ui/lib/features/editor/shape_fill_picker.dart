import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'panels/color_picker.dart';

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

int _shapeControlFallbackColor(PixelitySession session, String controlId) {
  final control = controlById(toolById('shape')?.options ?? const [], controlId);
  return control == null
      ? defaultToolColor
      : session.numberValue('tool:shape', control).toInt();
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

/// Ouvre le sélecteur de couleur du remplissage de l'outil Forme, compatible
/// couleur fixe et dégradés, en reflétant le remplissage du calque vecteur
/// actif lorsqu'il existe.
void showShapeFillPicker(
  BuildContext context, {
  required PixelitySession session,
  required String title,
}) {
  final layer = session.selectedLayer;
  final activeFill = layer != null && layer.kind == LayerKind.vector
      ? layer.vector?.fill
      : null;
  final ShapeFillGradientData? spec;
  final int initialColor;
  if (layer != null && layer.kind == LayerKind.vector && activeFill != null) {
    spec = ShapeFillGradientData.fromFill(activeFill);
    initialColor = spec != null && spec.stops.isNotEmpty
        ? spec.stops.first.colorArgb
        : activeFill.colorArgb;
  } else {
    spec = session.shapeFillGradient;
    initialColor = spec != null && spec.stops.isNotEmpty
        ? spec.stops.first.colorArgb
        : _shapeControlFallbackColor(session, 'fill');
  }
  _showShapeGradientPicker(
    context,
    session: session,
    title: title,
    overlayTarget: 'fill',
    spec: spec,
    initialColor: initialColor,
    onSolid: (picked) {
      session.clearShapeFillGradient();
      session.setNumber('tool:shape', 'fill', picked);
    },
    onGradient: session.setShapeFillGradient,
  );
}

/// Ouvre le sélecteur de couleur du contour de l'outil Forme, compatible
/// couleur fixe et dégradés, en reflétant le contour du calque actif.
void showShapeStrokePicker(
  BuildContext context, {
  required PixelitySession session,
  required String title,
}) {
  final layer = session.selectedLayer;
  final activeStroke = layer != null && layer.kind == LayerKind.vector
      ? layer.vector?.stroke
      : null;
  final ShapeFillGradientData? spec;
  final int initialColor;
  if (layer != null && layer.kind == LayerKind.vector && activeStroke != null) {
    spec = ShapeFillGradientData.fromFill(activeStroke.gradient);
    initialColor = spec != null && spec.stops.isNotEmpty
        ? spec.stops.first.colorArgb
        : activeStroke.colorArgb;
  } else {
    spec = session.shapeStrokeGradient;
    initialColor = spec != null && spec.stops.isNotEmpty
        ? spec.stops.first.colorArgb
        : _shapeControlFallbackColor(session, 'stroke');
  }
  _showShapeGradientPicker(
    context,
    session: session,
    title: title,
    overlayTarget: 'stroke',
    spec: spec,
    initialColor: initialColor,
    onSolid: (picked) {
      session.clearShapeStrokeGradient();
      session.setNumber('tool:shape', 'stroke', picked);
    },
    onGradient: session.setShapeStrokeGradient,
  );
}
