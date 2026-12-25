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
  final strokes = style.effectiveStrokes;
  final outerGlow = style.outerGlow;
  final innerGlow = style.innerGlow;
  final bevel = style.bevel;
  final satin = style.satin;
  return Object.hash(
    Object.hashAll([
      for (final stroke in strokes)
        Object.hash(stroke.colorArgb, stroke.width, stroke.position),
    ]),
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
    Object.hashAll([
      for (final shadow in style.innerShadows)
        Object.hash(
          shadow.colorArgb,
          shadow.offsetX,
          shadow.offsetY,
          shadow.blur,
          shadow.spread,
        ),
    ]),
    outerGlow == null
        ? null
        : Object.hash(outerGlow.colorArgb, outerGlow.blur, outerGlow.spread),
    innerGlow == null
        ? null
        : Object.hash(innerGlow.colorArgb, innerGlow.blur, innerGlow.spread),
    bevel == null
        ? null
        : Object.hash(
            bevel.size,
            bevel.angleDegrees,
            bevel.altitude,
            bevel.soften,
            bevel.highlightColorArgb,
            bevel.shadowColorArgb,
          ),
    satin == null
        ? null
        : Object.hash(
            satin.colorArgb,
            satin.angleDegrees,
            satin.distance,
            satin.size,
            satin.blur,
          ),
  );
}

int _pathStrokeDigest(PathStrokeData? stroke) {
  if (stroke == null) return 0;
  return Object.hash(
    stroke.colorArgb,
    stroke.width,
    stroke.cap,
    stroke.join,
    Object.hashAll(stroke.dash),
    fillDigest(stroke.gradient),
    stroke.opacity,
  );
}

int vectorDigest(VectorData? data) {
  if (data == null) return 0;
  final shape = data.shape;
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
    Object.hashAll([
      for (final fill in data.effectiveFills) fillDigest(fill),
    ]),
    Object.hashAll([
      for (final stroke in data.effectiveStrokes) _pathStrokeDigest(stroke),
    ]),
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
  final base = Object.hash(
    data.content,
    data.fontFamily,
    data.fontSize,
    data.fontWeight,
    data.italic,
    data.colorArgb,
    data.align,
    data.tracking,
    data.kerning,
    data.baselineShift,
    data.horizontalScale,
    data.verticalScale,
    data.lineHeight,
    data.ligatures,
    data.underline,
    data.strikethrough,
    data.x,
    data.y,
    data.boxWidth,
    data.boxHeight,
  );
  final layout = Object.hash(
    data.overflow,
    data.spaceBefore,
    data.spaceAfter,
    data.firstLineIndent,
    data.startIndent,
    data.endIndent,
    data.hyphenation,
    data.direction,
    data.origin,
    data.pointOrigin?.x,
    data.pointOrigin?.y,
    data.pathLayerId,
    data.pathOffset,
    data.pathFlip,
    data.pathSpacing,
  );
  final characterRuns = Object.hashAll([
    for (final run in data.characterRuns)
      Object.hashAll([
        run.range.start,
        run.range.length,
        run.style.fontFamily,
        run.style.fontSize,
        run.style.fontWeight,
        run.style.italic,
        run.style.colorArgb,
        run.style.tracking,
        run.style.kerning,
        run.style.baselineShift,
        run.style.horizontalScale,
        run.style.verticalScale,
        run.style.ligatures,
        run.style.underline,
        run.style.strikethrough,
      ]),
  ]);
  final paragraphRuns = Object.hashAll([
    for (final run in data.paragraphRuns)
      Object.hashAll([
        run.range.start,
        run.range.length,
        run.style.align,
        run.style.lineHeight,
        run.style.spaceBefore,
        run.style.spaceAfter,
        run.style.firstLineIndent,
        run.style.startIndent,
        run.style.endIndent,
        run.style.hyphenation,
        run.style.direction,
      ]),
  ]);
  return Object.hash(base, layout, characterRuns, paragraphRuns);
}

int effectsDigest(List<EffectInstance> effects) => Object.hashAll([
  for (final fx in effects) Object.hash(fx.id, fx.effectId, fx.enabled),
]);
