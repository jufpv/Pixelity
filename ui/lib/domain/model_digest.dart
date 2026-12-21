import 'models.dart';

/// Empreintes compactes des données de modèle, pour les caches et sélecteurs
/// d'interface. Elles évitent de sérialiser de longues chaînes à chaque
/// notification tout en détectant les modifications de contenu.

int fillDigest(FillData? fill) {
  if (fill == null) return 0;
  return Object.hash(
    fill.kind,
    fill.colorArgb,
    fill.start?.x,
    fill.start?.y,
    fill.end?.x,
    fill.end?.y,
    fill.center?.x,
    fill.center?.y,
    fill.radius,
    Object.hashAll([
      for (final stop in fill.stops) Object.hash(stop.offset, stop.colorArgb),
    ]),
  );
}

int layerStyleDigest(LayerStyleData? style) {
  if (style == null) return 0;
  final stroke = style.stroke;
  return Object.hash(
    stroke == null
        ? null
        : Object.hash(stroke.colorArgb, stroke.width, stroke.position),
    Object.hashAll([
      for (final shadow in style.shadows)
        Object.hash(
          shadow.colorArgb,
          shadow.offsetX,
          shadow.offsetY,
          shadow.blur,
          shadow.spread,
        ),
    ]),
    fillDigest(style.fill),
  );
}

int vectorDigest(VectorData? data) {
  if (data == null) return 0;
  final shape = data.shape;
  final stroke = data.stroke;
  return Object.hash(
    shape == null
        ? null
        : Object.hash(
            shape.kind,
            shape.x,
            shape.y,
            shape.width,
            shape.height,
            shape.cornerRadius,
            shape.sides,
            shape.innerRatio,
          ),
    data.fillRule,
    fillDigest(data.fill),
    stroke == null
        ? null
        : Object.hash(
            stroke.colorArgb,
            stroke.width,
            stroke.cap,
            stroke.join,
            Object.hashAll(stroke.dash),
            fillDigest(stroke.gradient),
          ),
    Object.hashAll([
      for (final subpath in data.path.subpaths)
        Object.hash(
          subpath.closed,
          Object.hashAll([
            for (final node in subpath.nodes)
              Object.hash(
                node.point.x,
                node.point.y,
                node.inHandle?.x,
                node.inHandle?.y,
                node.outHandle?.x,
                node.outHandle?.y,
                node.smooth,
              ),
          ]),
        ),
    ]),
  );
}

int textDigest(TextData? data) {
  if (data == null) return 0;
  return Object.hash(
    data.content,
    data.fontFamily,
    data.fontSize,
    data.fontWeight,
    data.colorArgb,
    data.align,
    data.tracking,
    data.lineHeight,
    data.ligatures,
    data.x,
    data.y,
    data.maxWidth,
    data.pathLayerId,
    data.pathOffset,
    data.pathFlip,
    data.pathSpacing,
  );
}

int effectsDigest(List<EffectInstance> effects) => Object.hashAll([
  for (final fx in effects) Object.hash(fx.id, fx.effectId, fx.enabled),
]);
