//! Conversions entre le domaine (`pixelity-core` / `pixelity-app`) et les DTO.
//!
//! Le mapping est volontairement exhaustif et sans effet de bord : il est testé
//! champ par champ dans ce module.

use pixelity_app::ports::{Frame, RendererDiagnostics};
use pixelity_app::{
    ControlChoice, ControlEntry, ControlNumber, CropInfo, PointF, Preferences, SelectionInfo,
    SessionError, SessionEvent, SessionSnapshot,
};
use pixelity_core::{
    AdjustmentInfo, Affine, AppliedAdjustment, Bevel, ControlValue, Document, DropShadow,
    EffectInstance, ExportSettings, Fill, FillRule, Glow, GradientStop, Histogram, HistoryEntry,
    InnerShadow, Layer, LayerKind, LayerStyle, LineCap, LineJoin, NewDocumentSpec, PathNode,
    PathStroke, Preview, RecentDocument, Rect, Rgba8, Satin, ShapeGeometry, ShapeKind,
    StrokePosition, StyleStroke, Subpath, TextAlign, TextCharacterRun, TextCharacterStyle,
    TextData, TextDirection, TextOrigin, TextOverflow, TextParagraphRun, TextParagraphStyle,
    TextRange, Vec2, VectorData, VectorPath, Viewport,
};

use super::dto::{
    AdjustmentInfoDto, AppliedAdjustmentDto, BevelDto, ControlChoiceDto, ControlEntryDto,
    ControlNumberDto, CropInfoDto, DocumentDto, DropShadowDto, EffectInstanceDto, EventKindDto,
    ExportSettingsDto, FillDto, FrameDto, GlowDto, GradientStopDto, HistogramDto, HistoryEntryDto,
    InnerShadowDto, LayerDto, LayerKindDto, LayerStyleDto, NewDocumentSpecDto, PathNodeDto,
    PathStrokeDto, PixelityError, PointDto, PreferencesDto, PreviewDto, RecentDocumentDto, RectDto,
    RendererDiagnosticsDto, SatinDto, SelectionInfoDto, SessionEventDto, SessionSnapshotDto,
    ShapeGeometryDto, StyleStrokeDto, SubpathDto, TextCharacterStyleDto, TextCharacterStyleRunDto,
    TextDataDto, TextParagraphStyleDto, TextParagraphStyleRunDto, TextRangeDto, TransformDto,
    Vec2Dto, VectorDataDto, VectorPathDto, ViewportRequestDto,
};

/// Construit le DTO de diagnostic renderer à partir du diagnostic vivant et de
/// la configuration de sélection résolue.
pub(crate) fn renderer_diagnostics_dto(
    diagnostics: &RendererDiagnostics,
    config: &crate::renderer::RendererConfig,
) -> RendererDiagnosticsDto {
    RendererDiagnosticsDto {
        active_backend: diagnostics.active_backend.as_str().to_string(),
        preference: config.preference.as_str().to_string(),
        gpu_feature_enabled: config.gpu_feature_enabled,
        gpu_platform_supported: config.gpu_platform_supported,
        gpu_available: diagnostics.gpu_available,
        gpu_attempted: diagnostics.gpu_attempted,
        fallback_active: diagnostics.fallback_active,
        fallback_reason: diagnostics.fallback_reason.clone(),
        adapter_name: diagnostics.adapter_name.clone(),
        device_backend: diagnostics.device_backend.clone(),
        max_texture_dimension_2d: diagnostics.capabilities.max_texture_dimension_2d,
        supports_compute: diagnostics.capabilities.supports_compute,
        supports_external_surface: diagnostics.capabilities.supports_external_surface,
        zero_copy_available: cfg!(target_os = "android")
            && diagnostics.capabilities.supports_external_surface,
    }
}

impl From<LayerKind> for LayerKindDto {
    fn from(kind: LayerKind) -> Self {
        match kind {
            LayerKind::Raster => Self::Raster,
            LayerKind::Group => Self::Group,
            LayerKind::Text => Self::Text,
            LayerKind::Vector => Self::Vector,
            LayerKind::Adjustment => Self::Adjustment,
            LayerKind::Fill => Self::Fill,
        }
    }
}

impl From<LayerKindDto> for LayerKind {
    fn from(kind: LayerKindDto) -> Self {
        match kind {
            LayerKindDto::Raster => Self::Raster,
            LayerKindDto::Group => Self::Group,
            LayerKindDto::Text => Self::Text,
            LayerKindDto::Vector => Self::Vector,
            LayerKindDto::Adjustment => Self::Adjustment,
            LayerKindDto::Fill => Self::Fill,
        }
    }
}

impl From<pixelity_app::EventKind> for EventKindDto {
    fn from(kind: pixelity_app::EventKind) -> Self {
        use pixelity_app::EventKind as K;
        match kind {
            K::Document => Self::Document,
            K::Layers => Self::Layers,
            K::History => Self::History,
            K::View => Self::View,
            K::Tool => Self::Tool,
            K::Preferences => Self::Preferences,
            K::Controls => Self::Controls,
            K::Adjustments => Self::Adjustments,
            K::Content => Self::Content,
            K::Selection => Self::Selection,
        }
    }
}

impl From<Affine> for TransformDto {
    fn from(affine: Affine) -> Self {
        Self {
            a: affine.a,
            b: affine.b,
            c: affine.c,
            d: affine.d,
            e: affine.e,
            f: affine.f,
        }
    }
}

impl From<TransformDto> for Affine {
    fn from(transform: TransformDto) -> Self {
        Self {
            a: transform.a,
            b: transform.b,
            c: transform.c,
            d: transform.d,
            e: transform.e,
            f: transform.f,
        }
    }
}

impl From<PointDto> for PointF {
    fn from(point: PointDto) -> Self {
        Self {
            x: point.x,
            y: point.y,
        }
    }
}

impl From<SelectionInfo> for SelectionInfoDto {
    fn from(selection: SelectionInfo) -> Self {
        Self {
            bounds: selection.bounds.into(),
            coverage: selection.coverage,
            outline: selection
                .outline
                .into_iter()
                .map(|contour| {
                    contour
                        .into_iter()
                        .map(|point| PointDto {
                            x: point.x,
                            y: point.y,
                        })
                        .collect()
                })
                .collect(),
        }
    }
}

impl From<CropInfo> for CropInfoDto {
    fn from(crop: CropInfo) -> Self {
        Self {
            x: crop.x,
            y: crop.y,
            width: crop.width,
            height: crop.height,
            angle_degrees: crop.angle_degrees,
        }
    }
}

impl From<Document> for DocumentDto {
    fn from(document: Document) -> Self {
        Self {
            name: document.name,
            width: document.width,
            height: document.height,
            resolution: document.resolution,
            color_space: document.color_space,
            bit_depth: document.bit_depth,
            dirty: document.dirty,
            seed: document.seed,
        }
    }
}

impl From<EffectInstance> for EffectInstanceDto {
    fn from(effect: EffectInstance) -> Self {
        Self {
            id: effect.id,
            effect_id: effect.effect_id,
            enabled: effect.enabled,
        }
    }
}

impl From<EffectInstanceDto> for EffectInstance {
    fn from(effect: EffectInstanceDto) -> Self {
        Self {
            id: effect.id,
            effect_id: effect.effect_id,
            enabled: effect.enabled,
        }
    }
}

impl From<Layer> for LayerDto {
    fn from(layer: Layer) -> Self {
        let bounds_x = layer.bounds.x;
        let bounds_y = layer.bounds.y;
        let width = layer.width();
        let height = layer.height();
        Self {
            id: layer.id,
            name: layer.name,
            kind: layer.kind.into(),
            opacity: layer.opacity,
            fill_opacity: layer.fill_opacity,
            blend: layer.blend,
            visible: layer.visible,
            locked: layer.locked,
            lock_transparency: layer.lock_transparency,
            lock_position: layer.lock_position,
            has_mask: layer.has_mask,
            clipping: layer.clipping,
            mask_density: layer.mask_density,
            mask_feather: layer.mask_feather,
            mask_inverted: layer.mask_inverted,
            mask_linked: layer.mask_linked,
            mask_disabled: layer.mask_disabled,
            depth: layer.depth,
            subtitle: layer.subtitle,
            expanded: layer.expanded,
            transform: layer.transform.into(),
            vector: layer.vector.map(Into::into),
            text: layer.text.map(Into::into),
            styles: layer.styles.map(Into::into),
            fill: layer.fill.map(Into::into),
            vector_mask: layer.vector_mask.map(Into::into),
            effects: layer.effects.into_iter().map(Into::into).collect(),
            bounds_x,
            bounds_y,
            width,
            height,
        }
    }
}

// --- modèle vectoriel, texte et styles (M7) --------------------------------

/// Convertit une couleur domaine en ARGB `0xAARRGGBB`.
fn rgba_to_argb(color: Rgba8) -> u32 {
    ((color.a as u32) << 24) | ((color.r as u32) << 16) | ((color.g as u32) << 8) | color.b as u32
}

/// Convertit un ARGB `0xAARRGGBB` en couleur domaine (alpha inclus).
fn argb_to_rgba(argb: u32) -> Rgba8 {
    Rgba8::new(
        ((argb >> 16) & 0xFF) as u8,
        ((argb >> 8) & 0xFF) as u8,
        (argb & 0xFF) as u8,
        ((argb >> 24) & 0xFF) as u8,
    )
}

fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

impl From<Vec2> for Vec2Dto {
    fn from(point: Vec2) -> Self {
        Self {
            x: point.x,
            y: point.y,
        }
    }
}

impl From<Vec2Dto> for Vec2 {
    fn from(point: Vec2Dto) -> Self {
        Self {
            x: finite_or(point.x, 0.0),
            y: finite_or(point.y, 0.0),
        }
    }
}

impl From<PathNode> for PathNodeDto {
    fn from(node: PathNode) -> Self {
        Self {
            point: node.point.into(),
            in_handle: node.in_handle.map(Into::into),
            out_handle: node.out_handle.map(Into::into),
            smooth: node.smooth,
        }
    }
}

impl From<PathNodeDto> for PathNode {
    fn from(node: PathNodeDto) -> Self {
        Self {
            point: node.point.into(),
            in_handle: node.in_handle.map(Into::into),
            out_handle: node.out_handle.map(Into::into),
            smooth: node.smooth,
        }
    }
}

impl From<Subpath> for SubpathDto {
    fn from(subpath: Subpath) -> Self {
        Self {
            nodes: subpath.nodes.into_iter().map(Into::into).collect(),
            closed: subpath.closed,
        }
    }
}

impl From<SubpathDto> for Subpath {
    fn from(subpath: SubpathDto) -> Self {
        Self {
            nodes: subpath.nodes.into_iter().map(Into::into).collect(),
            closed: subpath.closed,
        }
    }
}

impl From<VectorPath> for VectorPathDto {
    fn from(path: VectorPath) -> Self {
        Self {
            subpaths: path.subpaths.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<VectorPathDto> for VectorPath {
    fn from(path: VectorPathDto) -> Self {
        Self {
            subpaths: path.subpaths.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<ShapeGeometry> for ShapeGeometryDto {
    fn from(shape: ShapeGeometry) -> Self {
        Self {
            kind: shape.kind.as_str().to_string(),
            x: shape.rect.x as f32,
            y: shape.rect.y as f32,
            width: shape.rect.width as f32,
            height: shape.rect.height as f32,
            corner_radius: shape.corner_radius,
            sides: shape.sides,
            inner_ratio: shape.inner_ratio,
        }
    }
}

impl From<ShapeGeometryDto> for ShapeGeometry {
    /// Les coordonnées flottantes sont arrondies à l'entier le plus proche
    /// (le rectangle domaine est entier) ; une nature inconnue retombe sur
    /// `rectangle`.
    fn from(shape: ShapeGeometryDto) -> Self {
        let kind = ShapeKind::parse(&shape.kind).unwrap_or(ShapeKind::Rectangle);
        let rect = Rect::new(
            finite_or(shape.x, 0.0).round() as i32,
            finite_or(shape.y, 0.0).round() as i32,
            finite_or(shape.width, 0.0).round() as i32,
            finite_or(shape.height, 0.0).round() as i32,
        );
        Self {
            kind,
            rect,
            corner_radius: finite_or(shape.corner_radius, 0.0),
            sides: shape.sides,
            inner_ratio: finite_or(shape.inner_ratio, 0.5),
        }
    }
}

impl From<GradientStop> for GradientStopDto {
    fn from(stop: GradientStop) -> Self {
        Self {
            offset: stop.offset,
            color_argb: rgba_to_argb(stop.color),
        }
    }
}

impl From<GradientStopDto> for GradientStop {
    fn from(stop: GradientStopDto) -> Self {
        Self {
            offset: finite_or(stop.offset, 0.0),
            color: argb_to_rgba(stop.color_argb),
        }
    }
}

impl From<Fill> for FillDto {
    fn from(fill: Fill) -> Self {
        match fill {
            Fill::Solid(color) => Self {
                kind: "solid".to_string(),
                color_argb: Some(rgba_to_argb(color)),
                start: None,
                end: None,
                center: None,
                radius: 0.0,
                stops: Vec::new(),
            },
            Fill::LinearGradient { start, end, stops } => Self {
                kind: "linear".to_string(),
                color_argb: None,
                start: Some(start.into()),
                end: Some(end.into()),
                center: None,
                radius: 0.0,
                stops: stops.into_iter().map(Into::into).collect(),
            },
            Fill::RadialGradient {
                center,
                radius,
                stops,
            } => Self {
                kind: "radial".to_string(),
                color_argb: None,
                start: None,
                end: None,
                center: Some(center.into()),
                radius,
                stops: stops.into_iter().map(Into::into).collect(),
            },
        }
    }
}

impl From<FillDto> for Fill {
    /// `kind` accepte `solid` (défaut pour toute valeur inconnue), `linear`
    /// (ou `linearGradient`) et `radial` (ou `radialGradient`). Un remplissage
    /// uni sans `color_argb` retombe sur un noir opaque ; un dégradé linéaire
    /// sans bornes retombe sur `(0, 0) → (1, 0)` ; un rayon radial absent ou
    /// non fini retombe sur `0`.
    fn from(fill: FillDto) -> Self {
        let stops: Vec<GradientStop> = fill.stops.into_iter().map(Into::into).collect();
        let kind = fill.kind.to_ascii_lowercase();
        match kind.as_str() {
            "linear" | "linear_gradient" | "lineargradient" => Fill::LinearGradient {
                start: fill.start.map(Into::into).unwrap_or(Vec2::new(0.0, 0.0)),
                end: fill.end.map(Into::into).unwrap_or(Vec2::new(1.0, 0.0)),
                stops,
            },
            "radial" | "radial_gradient" | "radialgradient" => Fill::RadialGradient {
                center: fill.center.map(Into::into).unwrap_or_default(),
                radius: finite_or(fill.radius, 0.0).max(0.0),
                stops,
            },
            _ => Fill::Solid(fill.color_argb.map(argb_to_rgba).unwrap_or(Rgba8::BLACK)),
        }
    }
}

impl From<PathStroke> for PathStrokeDto {
    fn from(stroke: PathStroke) -> Self {
        let opacity = stroke.clamped_opacity();
        Self {
            color_argb: rgba_to_argb(stroke.color),
            width: stroke.width,
            cap: stroke.cap.as_str().to_string(),
            join: stroke.join.as_str().to_string(),
            dash: stroke.dash,
            gradient: stroke.gradient.map(Into::into),
            opacity,
        }
    }
}

impl From<PathStrokeDto> for PathStroke {
    /// Les extrémités et jonctions inconnues retombent respectivement sur
    /// `butt` et `miter` (valeurs par défaut du domaine).
    fn from(stroke: PathStrokeDto) -> Self {
        Self {
            color: argb_to_rgba(stroke.color_argb),
            width: finite_or(stroke.width, 1.0).max(0.0),
            cap: LineCap::parse(&stroke.cap).unwrap_or_default(),
            join: LineJoin::parse(&stroke.join).unwrap_or_default(),
            dash: stroke
                .dash
                .into_iter()
                .map(|value| finite_or(value, 0.0).max(0.0))
                .collect(),
            gradient: stroke.gradient.map(Into::into),
            opacity: finite_or(stroke.opacity, 1.0).clamp(0.0, 1.0),
        }
    }
}

fn fill_rule_to_str(rule: FillRule) -> &'static str {
    match rule {
        FillRule::NonZero => "nonzero",
        FillRule::EvenOdd => "evenodd",
    }
}

fn parse_fill_rule(value: &str) -> FillRule {
    match value.to_ascii_lowercase().as_str() {
        "evenodd" | "even_odd" | "even-odd" => FillRule::EvenOdd,
        _ => FillRule::NonZero,
    }
}

impl From<VectorData> for VectorDataDto {
    fn from(mut data: VectorData) -> Self {
        data.normalize_fills_strokes();
        Self {
            shape: data.shape.map(Into::into),
            path: data.path.into(),
            fill: data.fill.map(Into::into),
            stroke: data.stroke.map(Into::into),
            fills: data.fills.into_iter().map(Into::into).collect(),
            strokes: data.strokes.into_iter().map(Into::into).collect(),
            fill_rule: fill_rule_to_str(data.fill_rule).to_string(),
        }
    }
}

impl From<VectorDataDto> for VectorData {
    /// Une règle de remplissage inconnue retombe sur `nonzero`.
    fn from(data: VectorDataDto) -> Self {
        let mut converted = Self {
            shape: data.shape.map(Into::into),
            path: data.path.into(),
            fill: data.fill.map(Into::into),
            stroke: data.stroke.map(Into::into),
            fills: data.fills.into_iter().map(Into::into).collect(),
            strokes: data.strokes.into_iter().map(Into::into).collect(),
            fill_rule: parse_fill_rule(&data.fill_rule),
        };
        converted.normalize_fills_strokes();
        converted
    }
}

impl From<DropShadow> for DropShadowDto {
    fn from(shadow: DropShadow) -> Self {
        Self {
            color_argb: rgba_to_argb(shadow.color),
            offset_x: shadow.offset_x,
            offset_y: shadow.offset_y,
            blur: shadow.blur,
            spread: shadow.spread,
        }
    }
}

impl From<DropShadowDto> for DropShadow {
    fn from(shadow: DropShadowDto) -> Self {
        Self {
            color: argb_to_rgba(shadow.color_argb),
            offset_x: finite_or(shadow.offset_x, 0.0),
            offset_y: finite_or(shadow.offset_y, 0.0),
            blur: finite_or(shadow.blur, 0.0).max(0.0),
            spread: finite_or(shadow.spread, 0.0),
        }
    }
}

impl From<StyleStroke> for StyleStrokeDto {
    fn from(stroke: StyleStroke) -> Self {
        Self {
            color_argb: rgba_to_argb(stroke.color),
            width: stroke.width,
            position: stroke.position.as_str().to_string(),
        }
    }
}

impl From<StyleStrokeDto> for StyleStroke {
    /// Une position inconnue retombe sur `center` (défaut du domaine).
    fn from(stroke: StyleStrokeDto) -> Self {
        Self {
            color: argb_to_rgba(stroke.color_argb),
            width: finite_or(stroke.width, 1.0).max(0.0),
            position: StrokePosition::parse(&stroke.position).unwrap_or_default(),
        }
    }
}

impl From<InnerShadow> for InnerShadowDto {
    fn from(shadow: InnerShadow) -> Self {
        Self {
            color_argb: rgba_to_argb(shadow.color),
            offset_x: shadow.offset_x,
            offset_y: shadow.offset_y,
            blur: shadow.blur,
            spread: shadow.spread,
        }
    }
}

impl From<InnerShadowDto> for InnerShadow {
    fn from(shadow: InnerShadowDto) -> Self {
        Self {
            color: argb_to_rgba(shadow.color_argb),
            offset_x: finite_or(shadow.offset_x, 0.0),
            offset_y: finite_or(shadow.offset_y, 0.0),
            blur: finite_or(shadow.blur, 0.0).max(0.0),
            spread: finite_or(shadow.spread, 0.0).max(0.0),
        }
    }
}

impl From<Glow> for GlowDto {
    fn from(glow: Glow) -> Self {
        Self {
            color_argb: rgba_to_argb(glow.color),
            blur: glow.blur,
            spread: glow.spread,
        }
    }
}

impl From<GlowDto> for Glow {
    fn from(glow: GlowDto) -> Self {
        Self {
            color: argb_to_rgba(glow.color_argb),
            blur: finite_or(glow.blur, 0.0).max(0.0),
            spread: finite_or(glow.spread, 0.0),
        }
    }
}

impl From<Bevel> for BevelDto {
    fn from(bevel: Bevel) -> Self {
        Self {
            size: bevel.size,
            angle_degrees: bevel.angle_degrees,
            altitude: bevel.altitude,
            soften: bevel.soften,
            highlight_color_argb: rgba_to_argb(bevel.highlight_color),
            shadow_color_argb: rgba_to_argb(bevel.shadow_color),
        }
    }
}

impl From<BevelDto> for Bevel {
    fn from(bevel: BevelDto) -> Self {
        Self {
            size: finite_or(bevel.size, 1.0).max(0.0),
            angle_degrees: finite_or(bevel.angle_degrees, 135.0),
            altitude: finite_or(bevel.altitude, 45.0).clamp(0.0, 90.0),
            soften: finite_or(bevel.soften, 0.0).max(0.0),
            highlight_color: argb_to_rgba(bevel.highlight_color_argb),
            shadow_color: argb_to_rgba(bevel.shadow_color_argb),
        }
    }
}

impl From<Satin> for SatinDto {
    fn from(satin: Satin) -> Self {
        Self {
            color_argb: rgba_to_argb(satin.color),
            angle_degrees: satin.angle_degrees,
            distance: satin.distance,
            size: satin.size,
            blur: satin.blur,
        }
    }
}

impl From<SatinDto> for Satin {
    fn from(satin: SatinDto) -> Self {
        Self {
            color: argb_to_rgba(satin.color_argb),
            angle_degrees: finite_or(satin.angle_degrees, 45.0),
            distance: finite_or(satin.distance, 0.0).max(0.0),
            size: finite_or(satin.size, 1.0).max(0.0),
            blur: finite_or(satin.blur, 0.0).max(0.0),
        }
    }
}

impl From<LayerStyle> for LayerStyleDto {
    fn from(mut style: LayerStyle) -> Self {
        style.normalize_strokes();
        Self {
            stroke: style.stroke.map(Into::into),
            strokes: style.strokes.into_iter().map(Into::into).collect(),
            shadows: style.shadows.into_iter().map(Into::into).collect(),
            fill: style.fill.map(Into::into),
            inner_shadows: style.inner_shadows.into_iter().map(Into::into).collect(),
            outer_glow: style.outer_glow.map(Into::into),
            inner_glow: style.inner_glow.map(Into::into),
            bevel: style.bevel.map(Into::into),
            satin: style.satin.map(Into::into),
        }
    }
}

impl From<LayerStyleDto> for LayerStyle {
    fn from(style: LayerStyleDto) -> Self {
        let mut converted = Self {
            stroke: style.stroke.map(Into::into),
            strokes: style.strokes.into_iter().map(Into::into).collect(),
            shadows: style.shadows.into_iter().map(Into::into).collect(),
            fill: style.fill.map(Into::into),
            inner_shadows: style.inner_shadows.into_iter().map(Into::into).collect(),
            outer_glow: style.outer_glow.map(Into::into),
            inner_glow: style.inner_glow.map(Into::into),
            bevel: style.bevel.map(Into::into),
            satin: style.satin.map(Into::into),
        };
        converted.normalize_strokes();
        converted
    }
}

impl From<TextData> for TextDataDto {
    fn from(text: TextData) -> Self {
        Self {
            content: text.content,
            font_family: text.font_family,
            font_size: text.font_size,
            font_weight: text.font_weight,
            color_argb: rgba_to_argb(text.color),
            align: text.align.as_str().to_string(),
            tracking: text.tracking,
            line_height: text.line_height,
            ligatures: text.ligatures,
            x: text.position.x,
            y: text.position.y,
            box_width: text.box_width,
            box_height: text.box_height,
            overflow: text.overflow.as_str().to_string(),
            italic: text.italic,
            kerning: text.kerning,
            baseline_shift: text.baseline_shift,
            horizontal_scale: text.horizontal_scale,
            vertical_scale: text.vertical_scale,
            underline: text.underline,
            strikethrough: text.strikethrough,
            space_before: text.space_before,
            space_after: text.space_after,
            first_line_indent: text.first_line_indent,
            start_indent: text.start_indent,
            end_indent: text.end_indent,
            hyphenation: text.hyphenation,
            direction: text.direction.as_str().to_string(),
            origin: text.origin.as_str().to_string(),
            point_origin: text.point_origin.map(|point| Vec2Dto {
                x: point.x,
                y: point.y,
            }),
            character_runs: text
                .character_runs
                .into_iter()
                .map(|run| TextCharacterStyleRunDto {
                    range: TextRangeDto {
                        start: run.range.start,
                        length: run.range.length,
                    },
                    style: TextCharacterStyleDto {
                        font_family: run.style.font_family,
                        font_size: run.style.font_size,
                        font_weight: run.style.font_weight,
                        italic: run.style.italic,
                        color_argb: rgba_to_argb(run.style.color),
                        tracking: run.style.tracking,
                        kerning: run.style.kerning,
                        baseline_shift: run.style.baseline_shift,
                        horizontal_scale: run.style.horizontal_scale,
                        vertical_scale: run.style.vertical_scale,
                        ligatures: run.style.ligatures,
                        underline: run.style.underline,
                        strikethrough: run.style.strikethrough,
                    },
                })
                .collect(),
            paragraph_runs: text
                .paragraph_runs
                .into_iter()
                .map(|run| TextParagraphStyleRunDto {
                    range: TextRangeDto {
                        start: run.range.start,
                        length: run.range.length,
                    },
                    style: TextParagraphStyleDto {
                        align: run.style.align.as_str().to_string(),
                        line_height: run.style.line_height,
                        space_before: run.style.space_before,
                        space_after: run.style.space_after,
                        first_line_indent: run.style.first_line_indent,
                        start_indent: run.style.start_indent,
                        end_indent: run.style.end_indent,
                        hyphenation: run.style.hyphenation,
                        direction: run.style.direction.as_str().to_string(),
                    },
                })
                .collect(),
            path_layer_id: text.path_layer_id,
            path_offset: text.path_offset,
            path_flip: text.path_flip,
            path_spacing: text.path_spacing,
        }
    }
}

impl From<TextDataDto> for TextData {
    /// Un alignement, une origine ou un débordement inconnu retombe sur le
    /// défaut du domaine.
    fn from(text: TextDataDto) -> Self {
        Self {
            content: text.content,
            font_family: text.font_family,
            font_size: finite_or(text.font_size, 48.0),
            font_weight: text.font_weight,
            italic: text.italic,
            color: argb_to_rgba(text.color_argb),
            align: TextAlign::parse(&text.align).unwrap_or_default(),
            tracking: finite_or(text.tracking, 0.0),
            kerning: finite_or(text.kerning, 0.0),
            baseline_shift: finite_or(text.baseline_shift, 0.0),
            horizontal_scale: finite_or(text.horizontal_scale, 1.0),
            vertical_scale: finite_or(text.vertical_scale, 1.0),
            line_height: finite_or(text.line_height, 1.2),
            ligatures: text.ligatures,
            underline: text.underline,
            strikethrough: text.strikethrough,
            position: Vec2::new(finite_or(text.x, 0.0), finite_or(text.y, 0.0)),
            box_width: finite_or(text.box_width, pixelity_core::text::DEFAULT_TEXT_BOX_WIDTH),
            box_height: finite_or(
                text.box_height,
                pixelity_core::text::DEFAULT_TEXT_BOX_HEIGHT,
            ),
            overflow: TextOverflow::parse(&text.overflow).unwrap_or_default(),
            space_before: finite_or(text.space_before, 0.0),
            space_after: finite_or(text.space_after, 0.0),
            first_line_indent: finite_or(text.first_line_indent, 0.0),
            start_indent: finite_or(text.start_indent, 0.0),
            end_indent: finite_or(text.end_indent, 0.0),
            hyphenation: text.hyphenation,
            direction: TextDirection::parse(&text.direction).unwrap_or_default(),
            origin: TextOrigin::parse(&text.origin).unwrap_or_default(),
            point_origin: text
                .point_origin
                .map(|point| Vec2::new(finite_or(point.x, 0.0), finite_or(point.y, 0.0))),
            character_runs: text
                .character_runs
                .into_iter()
                .map(|run| TextCharacterRun {
                    range: TextRange::new(run.range.start, run.range.length),
                    style: TextCharacterStyle {
                        font_family: run.style.font_family,
                        font_size: finite_or(run.style.font_size, 48.0),
                        font_weight: run.style.font_weight,
                        italic: run.style.italic,
                        color: argb_to_rgba(run.style.color_argb),
                        tracking: finite_or(run.style.tracking, 0.0),
                        kerning: finite_or(run.style.kerning, 0.0),
                        baseline_shift: finite_or(run.style.baseline_shift, 0.0),
                        horizontal_scale: finite_or(run.style.horizontal_scale, 1.0),
                        vertical_scale: finite_or(run.style.vertical_scale, 1.0),
                        ligatures: run.style.ligatures,
                        underline: run.style.underline,
                        strikethrough: run.style.strikethrough,
                    },
                })
                .collect(),
            paragraph_runs: text
                .paragraph_runs
                .into_iter()
                .map(|run| TextParagraphRun {
                    range: TextRange::new(run.range.start, run.range.length),
                    style: TextParagraphStyle {
                        align: TextAlign::parse(&run.style.align).unwrap_or_default(),
                        line_height: finite_or(run.style.line_height, 1.2),
                        space_before: finite_or(run.style.space_before, 0.0),
                        space_after: finite_or(run.style.space_after, 0.0),
                        first_line_indent: finite_or(run.style.first_line_indent, 0.0),
                        start_indent: finite_or(run.style.start_indent, 0.0),
                        end_indent: finite_or(run.style.end_indent, 0.0),
                        hyphenation: run.style.hyphenation,
                        direction: TextDirection::parse(&run.style.direction).unwrap_or_default(),
                    },
                })
                .collect(),
            path_layer_id: text.path_layer_id,
            path_offset: finite_or(text.path_offset, 0.0),
            path_flip: text.path_flip,
            path_spacing: finite_or(text.path_spacing, 0.0),
        }
    }
}

impl From<RecentDocument> for RecentDocumentDto {
    fn from(recent: RecentDocument) -> Self {
        Self {
            name: recent.name,
            size: recent.size,
            age: recent.age,
            seed: recent.seed,
            location: recent.location,
            temporary: recent.temporary,
        }
    }
}

impl From<RecentDocumentDto> for RecentDocument {
    fn from(recent: RecentDocumentDto) -> Self {
        let mut value = Self::new(recent.name, recent.size, recent.age, recent.seed);
        if !recent.temporary || recent.location.is_some() {
            value = value.with_location(recent.location);
        }
        value
    }
}

impl From<HistoryEntry> for HistoryEntryDto {
    fn from(entry: HistoryEntry) -> Self {
        Self {
            label: entry.label,
            icon: entry.icon,
        }
    }
}

impl From<AdjustmentInfo> for AdjustmentInfoDto {
    fn from(info: AdjustmentInfo) -> Self {
        Self {
            id: info.id,
            name: info.name,
            category: info.category,
            summary: info.summary,
        }
    }
}

impl From<AdjustmentInfoDto> for AdjustmentInfo {
    fn from(info: AdjustmentInfoDto) -> Self {
        Self::new(info.id, info.name, info.category, info.summary)
    }
}

impl From<AppliedAdjustment> for AppliedAdjustmentDto {
    fn from(applied: AppliedAdjustment) -> Self {
        Self {
            instance_id: applied.instance_id,
            info: applied.info.into(),
            enabled: applied.enabled,
        }
    }
}

impl From<Preview> for PreviewDto {
    fn from(preview: Preview) -> Self {
        Self {
            exposure: preview.exposure,
            contrast: preview.contrast,
            saturation: preview.saturation,
            temperature: preview.temperature,
        }
    }
}

impl From<Preferences> for PreferencesDto {
    fn from(preferences: Preferences) -> Self {
        Self {
            autosave: preferences.autosave,
            autosave_seconds: preferences.autosave_seconds,
            language: preferences.language,
            theme_name: preferences.theme_name,
            interpolation: preferences.interpolation,
            brush_cursor: preferences.brush_cursor,
            tool_rail_side: preferences.tool_rail_side,
            compact_panels: preferences.compact_panels,
        }
    }
}

impl From<ControlNumberDto> for ControlNumber {
    fn from(number: ControlNumberDto) -> Self {
        Self {
            control_id: number.control_id,
            value: number.value,
        }
    }
}

impl From<ControlChoiceDto> for ControlChoice {
    fn from(choice: ControlChoiceDto) -> Self {
        Self {
            control_id: choice.control_id,
            value: choice.value,
        }
    }
}

impl From<Histogram> for HistogramDto {
    fn from(histogram: Histogram) -> Self {
        Self {
            red: histogram.red.to_vec(),
            green: histogram.green.to_vec(),
            blue: histogram.blue.to_vec(),
            luma: histogram.luma.to_vec(),
        }
    }
}

impl From<ControlEntry> for ControlEntryDto {
    fn from(entry: ControlEntry) -> Self {
        let (number, choice) = match entry.value {
            ControlValue::Number(value) => (Some(value), None),
            ControlValue::Choice(value) => (None, Some(value)),
        };
        Self {
            owner_id: entry.owner_id,
            control_id: entry.control_id,
            number,
            choice,
        }
    }
}

impl From<SessionSnapshot> for SessionSnapshotDto {
    fn from(snapshot: SessionSnapshot) -> Self {
        Self {
            generation: snapshot.generation,
            document: snapshot.document.map(Into::into),
            layers: snapshot.layers.into_iter().map(Into::into).collect(),
            selected_layer: snapshot.selected_layer,
            document_location: snapshot.document_location,
            recents: snapshot.recents.into_iter().map(Into::into).collect(),
            active_tool: snapshot.active_tool,
            show_rulers: snapshot.show_rulers,
            show_grid: snapshot.show_grid,
            show_guides: snapshot.show_guides,
            snap_enabled: snapshot.snap_enabled,
            workspace: snapshot.workspace,
            applied_adjustments: snapshot
                .applied_adjustments
                .into_iter()
                .map(Into::into)
                .collect(),
            history: snapshot.history.into_iter().map(Into::into).collect(),
            history_index: snapshot.history_index,
            can_undo: snapshot.can_undo,
            can_redo: snapshot.can_redo,
            preview: snapshot.preview.into(),
            preferences: snapshot.preferences.into(),
            undo_depth: snapshot.undo_depth,
            controls: snapshot.controls.into_iter().map(Into::into).collect(),
            render_revision: snapshot.render_revision,
            selection: snapshot.selection.map(Into::into),
            crop: snapshot.crop.map(Into::into),
            preview_bypass: snapshot.preview_bypass,
            renderer: RendererDiagnosticsDto::default(),
        }
    }
}

impl From<SessionEvent> for SessionEventDto {
    fn from(event: SessionEvent) -> Self {
        Self {
            generation: event.generation,
            kind: event.kind.into(),
            snapshot: event.snapshot.into(),
        }
    }
}

impl From<SessionError> for PixelityError {
    fn from(error: SessionError) -> Self {
        Self {
            code: error.code,
            message: error.message,
            detail: error.detail,
        }
    }
}

impl From<NewDocumentSpecDto> for NewDocumentSpec {
    fn from(spec: NewDocumentSpecDto) -> Self {
        Self {
            name: spec.name,
            width: spec.width,
            height: spec.height,
            resolution: spec.resolution,
            color_space: spec.color_space,
            bit_depth: spec.bit_depth,
            background: spec.background,
        }
    }
}

impl From<ExportSettingsDto> for ExportSettings {
    fn from(settings: ExportSettingsDto) -> Self {
        Self {
            format: settings.format,
            quality: settings.quality,
            scale: settings.scale,
            profile: settings.profile,
            keep_metadata: settings.keep_metadata,
            transparent: settings.transparent,
        }
    }
}

impl From<pixelity_io::IoError> for PixelityError {
    fn from(error: pixelity_io::IoError) -> Self {
        Self {
            code: error.code,
            message: error.message,
            detail: None,
        }
    }
}

impl From<pixelity_color::ColorError> for PixelityError {
    fn from(error: pixelity_color::ColorError) -> Self {
        Self {
            code: error.code().to_string(),
            message: error.message,
            detail: None,
        }
    }
}

impl From<Rect> for RectDto {
    fn from(rect: Rect) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }
}

impl From<RectDto> for Rect {
    fn from(rect: RectDto) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }
}

impl From<ViewportRequestDto> for Viewport {
    fn from(request: ViewportRequestDto) -> Self {
        Self {
            x: request.x,
            y: request.y,
            width: request.width,
            height: request.height,
            out_width: request.out_width,
            out_height: request.out_height,
        }
    }
}

impl From<Frame> for FrameDto {
    /// Convertit une frame du port de rendu.
    ///
    /// `generation` n'appartient pas à la frame : elle est renseignée par le
    /// pont (`SessionHandle::request_viewport`) à partir de l'instantané de
    /// session. La conversion la laisse donc à zéro.
    fn from(frame: Frame) -> Self {
        Self {
            width: frame.width,
            height: frame.height,
            pixels: frame.pixels,
            revision: frame.revision,
            generation: 0,
            dirty: frame.dirty.into_iter().map(Into::into).collect(),
            region: None,
            premultiplied: frame.premultiplied,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelity_app::SessionState;

    #[test]
    fn nature_de_calque_va_et_vient() {
        for kind in [
            LayerKind::Raster,
            LayerKind::Group,
            LayerKind::Text,
            LayerKind::Vector,
            LayerKind::Adjustment,
            LayerKind::Fill,
        ] {
            let dto: LayerKindDto = kind.into();
            assert_eq!(LayerKind::from(dto), kind);
        }
    }

    #[test]
    fn nature_evenement_est_exhaustive() {
        use pixelity_app::EventKind as K;
        let cases = [
            (K::Document, EventKindDto::Document),
            (K::Layers, EventKindDto::Layers),
            (K::History, EventKindDto::History),
            (K::View, EventKindDto::View),
            (K::Tool, EventKindDto::Tool),
            (K::Preferences, EventKindDto::Preferences),
            (K::Controls, EventKindDto::Controls),
            (K::Adjustments, EventKindDto::Adjustments),
            (K::Content, EventKindDto::Content),
            (K::Selection, EventKindDto::Selection),
        ];
        for (kind, expected) in cases {
            assert_eq!(EventKindDto::from(kind), expected);
        }
    }

    #[test]
    fn instantane_seed_est_complet() {
        let snapshot: SessionSnapshotDto = SessionState::seeded().snapshot().into();
        assert_eq!(snapshot.generation, 0);
        let document = snapshot.document.expect("document");
        assert_eq!(document.name, "Painted Hills");
        assert_eq!((document.width, document.height), (5472, 2736));
        assert_eq!(snapshot.layers.len(), 5);
        assert_eq!(snapshot.layers[0].kind, LayerKindDto::Text);
        assert!(snapshot.layers[4].has_mask);
        assert_eq!(snapshot.layers[3].kind, LayerKindDto::Adjustment);
        assert!((snapshot.layers[3].opacity - 0.85).abs() < f32::EPSILON);
        assert_eq!(snapshot.history.len(), 5);
        assert_eq!(snapshot.history[0].icon, "folder_open");
        assert_eq!(snapshot.history_index, 4);
        assert_eq!(snapshot.applied_adjustments.len(), 1);
        assert_eq!(snapshot.applied_adjustments[0].info.id, "colorBalance");
        assert_eq!(snapshot.recents.len(), 0);
        assert_eq!(snapshot.active_tool, "draw");
        assert_eq!(snapshot.workspace, "Édition photo");
        assert_eq!(snapshot.preferences.language, "Français");
        assert!(snapshot.controls.is_empty());
    }

    #[test]
    fn controles_numeriques_et_choix() {
        let mut state = SessionState::seeded();
        state
            .apply(pixelity_app::SessionCommand::SetNumber {
                owner_id: "adj:adj-1".into(),
                control_id: "exposure".into(),
                value: 0.5,
            })
            .unwrap();
        state
            .apply(pixelity_app::SessionCommand::SetChoice {
                owner_id: "adj:adj-1".into(),
                control_id: "mode".into(),
                value: "Doux".into(),
            })
            .unwrap();
        let snapshot: SessionSnapshotDto = state.snapshot().into();
        assert_eq!(snapshot.controls.len(), 2);
        let number = snapshot
            .controls
            .iter()
            .find(|entry| entry.control_id == "exposure")
            .expect("exposure");
        assert_eq!(number.number, Some(0.5));
        assert_eq!(number.choice, None);
        let choice = snapshot
            .controls
            .iter()
            .find(|entry| entry.control_id == "mode")
            .expect("mode");
        assert_eq!(choice.choice.as_deref(), Some("Doux"));
        assert_eq!(choice.number, None);
        assert!((snapshot.preview.exposure - 0.5).abs() < 1e-9);
    }

    #[test]
    fn controles_et_histogramme_vers_dto() {
        let number: ControlNumber = ControlNumberDto {
            control_id: "exposure".into(),
            value: 0.75,
        }
        .into();
        assert_eq!(number.control_id, "exposure");
        assert_eq!(number.value, 0.75);
        let choice: ControlChoice = ControlChoiceDto {
            control_id: "mode".into(),
            value: "Doux".into(),
        }
        .into();
        assert_eq!(choice.control_id, "mode");
        assert_eq!(choice.value, "Doux");

        let histogram = Histogram {
            red: core::array::from_fn(|index| index as u32),
            green: [0; 256],
            blue: [0; 256],
            luma: [0; 256],
        };
        let dto: HistogramDto = histogram.into();
        assert_eq!(dto.red.len(), 256);
        assert_eq!(dto.red[255], 255);
        assert_eq!(dto.green.len(), 256);
        assert_eq!(dto.blue.len(), 256);
        assert_eq!(dto.luma.len(), 256);

        let snapshot: SessionSnapshotDto = SessionState::seeded().snapshot().into();
        assert!(!snapshot.preview_bypass);
    }

    #[test]
    fn erreur_typee_conserve_le_code() {
        let error: PixelityError = SessionError::new("no_document", "Aucun document.").into();
        assert_eq!(error.code, "no_document");
        assert_eq!(error.message, "Aucun document.");
        assert_eq!(error.detail, None);
    }

    #[test]
    fn rectangle_va_et_vient() {
        let rect = Rect::new(3, -4, 12, 8);
        let dto: RectDto = rect.into();
        assert_eq!((dto.x, dto.y, dto.width, dto.height), (3, -4, 12, 8));
        assert_eq!(Rect::from(dto), rect);
    }

    #[test]
    fn viewport_demande_devient_fenetre() {
        let dto = ViewportRequestDto {
            x: 10.5,
            y: 20.25,
            width: 512.0,
            height: 256.0,
            out_width: 32,
            out_height: 16,
        };
        let viewport: Viewport = dto.into();
        assert_eq!(viewport.x, 10.5);
        assert_eq!(viewport.y, 20.25);
        assert_eq!(viewport.width, 512.0);
        assert_eq!(viewport.height, 256.0);
        assert_eq!(viewport.output_size(), (32, 16));
    }

    #[test]
    fn frame_conserve_pixels_et_zones_sales() {
        let frame = Frame {
            width: 2,
            height: 1,
            pixels: vec![1, 2, 3, 4, 5, 6, 7, 8],
            revision: 42,
            dirty: vec![Rect::new(0, 0, 2, 1)],
            premultiplied: false,
        };
        let dto: FrameDto = frame.into();
        assert_eq!((dto.width, dto.height), (2, 1));
        assert_eq!(dto.pixels, vec![1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(dto.revision, 42);
        assert_eq!(dto.generation, 0);
        assert_eq!(dto.region, None);
        assert!(!dto.premultiplied);
        assert_eq!(
            dto.dirty,
            vec![RectDto {
                x: 0,
                y: 0,
                width: 2,
                height: 1
            }]
        );
    }

    #[test]
    fn spec_et_export_va_et_vient() {
        let spec = NewDocumentSpecDto {
            name: "Test".into(),
            width: 640,
            height: 480,
            resolution: 72.0,
            color_space: "sRGB".into(),
            bit_depth: 8,
            background: "Blanc".into(),
        };
        let core: NewDocumentSpec = spec.into();
        assert_eq!(core.name, "Test");
        assert_eq!((core.width, core.height), (640, 480));
        assert_eq!(core.background, "Blanc");

        let settings = ExportSettingsDto {
            format: "jpeg".into(),
            quality: 0.8,
            scale: 0.5,
            profile: "sRGB".into(),
            keep_metadata: false,
            transparent: false,
        };
        let core: ExportSettings = settings.into();
        assert_eq!(core.format, "jpeg");
        assert_eq!(core.scale, 0.5);
    }

    #[test]
    fn erreurs_io_et_couleur_conservent_le_code() {
        let io: PixelityError =
            pixelity_io::IoError::new("unsupported_format", "Codec absent").into();
        assert_eq!(io.code, "unsupported_format");
        assert_eq!(io.message, "Codec absent");
        use pixelity_color::ColorProfile;
        let color =
            pixelity_color::convert_rgba8(&[0, 0, 0, 255], ColorProfile::Srgb, ColorProfile::Srgb)
                .err();
        assert!(color.is_none());
        let too_short =
            pixelity_color::convert_rgba8(&[0, 0, 0], ColorProfile::Srgb, ColorProfile::DisplayP3)
                .expect_err("longueur invalide");
        let mapped: PixelityError = too_short.into();
        assert_eq!(mapped.code, "invalid_length");
    }

    fn sample_vector() -> VectorData {
        VectorData {
            shape: Some(ShapeGeometry {
                kind: ShapeKind::RoundedRectangle,
                rect: Rect::new(10, 20, 120, 80),
                corner_radius: 12.5,
                sides: 6,
                inner_ratio: 0.4,
            }),
            path: VectorPath {
                subpaths: vec![Subpath {
                    nodes: vec![
                        PathNode {
                            point: Vec2::new(1.5, 2.5),
                            in_handle: Some(Vec2::new(-3.0, 4.0)),
                            out_handle: Some(Vec2::new(5.0, -6.0)),
                            smooth: true,
                        },
                        PathNode::corner(Vec2::new(40.0, 50.0)),
                    ],
                    closed: true,
                }],
            },
            fill: Some(Fill::LinearGradient {
                start: Vec2::new(0.0, 0.0),
                end: Vec2::new(120.0, 80.0),
                stops: vec![
                    GradientStop {
                        offset: 0.0,
                        color: Rgba8::new(0x11, 0x22, 0x33, 0x44),
                    },
                    GradientStop {
                        offset: 1.0,
                        color: Rgba8::new(0xAA, 0xBB, 0xCC, 0xDD),
                    },
                ],
            }),
            stroke: Some(PathStroke {
                color: Rgba8::new(0x10, 0x20, 0x30, 0x40),
                width: 2.25,
                cap: LineCap::Square,
                join: LineJoin::Round,
                dash: vec![4.0, 2.0],

                gradient: None,

                opacity: 1.0,
            }),
            fill_rule: FillRule::EvenOdd,
            fills: Vec::new(),
            strokes: Vec::new(),
        }
    }

    fn sample_text() -> TextData {
        TextData {
            content: "Bonjour\nle monde".to_string(),
            font_family: "Archivo".to_string(),
            font_size: 48.5,
            font_weight: 700,
            color: Rgba8::new(0xF2, 0xE6, 0xD8, 0xFF),
            align: TextAlign::Center,
            tracking: 0.05,
            line_height: 1.3,
            ligatures: false,
            position: Vec2::new(12.5, 24.75),
            box_width: 300.0,
            box_height: 160.0,
            overflow: TextOverflow::Clip,
            italic: true,
            kerning: 0.01,
            baseline_shift: 2.0,
            horizontal_scale: 1.1,
            vertical_scale: 0.9,
            underline: true,
            strikethrough: false,
            space_before: 4.0,
            space_after: 6.0,
            first_line_indent: 8.0,
            start_indent: 2.0,
            end_indent: 3.0,
            hyphenation: true,
            direction: TextDirection::Ltr,
            origin: TextOrigin::Point,
            point_origin: Some(Vec2::new(14.0, 26.0)),
            character_runs: vec![TextCharacterRun {
                range: TextRange::new(0, 4),
                style: TextCharacterStyle {
                    font_family: "Inter".to_string(),
                    font_size: 32.0,
                    font_weight: 600,
                    italic: false,
                    color: Rgba8::rgb(255, 0, 0),
                    tracking: 0.02,
                    kerning: 0.0,
                    baseline_shift: 0.0,
                    horizontal_scale: 1.0,
                    vertical_scale: 1.0,
                    ligatures: true,
                    underline: false,
                    strikethrough: true,
                },
            }],
            paragraph_runs: vec![TextParagraphRun {
                range: TextRange::new(0, 4),
                style: TextParagraphStyle {
                    align: TextAlign::Right,
                    line_height: 1.5,
                    space_before: 1.0,
                    space_after: 2.0,
                    first_line_indent: 0.0,
                    start_indent: 0.0,
                    end_indent: 0.0,
                    hyphenation: false,
                    direction: TextDirection::Rtl,
                },
            }],
            path_layer_id: Some("l-vector".to_string()),
            path_offset: 0.35,
            path_flip: true,
            path_spacing: 0.1,
        }
    }

    fn sample_style() -> LayerStyle {
        LayerStyle {
            stroke: Some(StyleStroke {
                color: Rgba8::new(0x80, 0x40, 0x20, 0xFF),
                width: 3.0,
                position: StrokePosition::Inside,
            }),
            strokes: vec![
                StyleStroke {
                    color: Rgba8::new(0x80, 0x40, 0x20, 0xFF),
                    width: 3.0,
                    position: StrokePosition::Inside,
                },
                StyleStroke {
                    color: Rgba8::new(10, 200, 30, 0xEE),
                    width: 1.5,
                    position: StrokePosition::Outside,
                },
            ],
            shadows: vec![DropShadow {
                color: Rgba8::new(0, 0, 0, 0x80),
                offset_x: 2.0,
                offset_y: 4.0,
                blur: 8.0,
                spread: 1.0,
            }],
            fill: Some(Fill::RadialGradient {
                center: Vec2::new(64.0, 32.0),
                radius: 42.0,
                stops: vec![GradientStop {
                    offset: 0.5,
                    color: Rgba8::new(9, 8, 7, 6),
                }],
            }),
            inner_shadows: vec![InnerShadow {
                color: Rgba8::new(0, 0, 0, 0x99),
                offset_x: 1.0,
                offset_y: -2.0,
                blur: 3.0,
                spread: 0.5,
            }],
            outer_glow: Some(Glow {
                color: Rgba8::new(255, 200, 10, 0xC0),
                blur: 12.0,
                spread: 2.0,
            }),
            inner_glow: Some(Glow {
                color: Rgba8::new(10, 200, 255, 0xB0),
                blur: 6.0,
                spread: -1.0,
            }),
            bevel: Some(Bevel {
                size: 5.0,
                angle_degrees: 120.0,
                altitude: 35.0,
                soften: 1.5,
                highlight_color: Rgba8::new(255, 255, 255, 200),
                shadow_color: Rgba8::new(0, 0, 0, 180),
            }),
            satin: Some(Satin {
                color: Rgba8::new(180, 120, 255, 150),
                angle_degrees: 45.0,
                distance: 4.0,
                size: 9.0,
                blur: 3.0,
            }),
        }
    }

    #[test]
    fn calque_complet_vector_text_styles_vers_dto_et_retour() {
        let mut layer = Layer::new("l-m7", "Calque M7", LayerKind::Vector)
            .with_subtitle("Vecteur")
            .with_depth(2)
            .with_vector(sample_vector())
            .with_text(sample_text())
            .with_styles(sample_style())
            .with_fill(pixelity_core::Fill::Solid(pixelity_core::Rgba8::rgb(
                12, 34, 56,
            )))
            .with_vector_mask(sample_vector());
        layer.opacity = 0.75;
        layer.blend = "Produit".to_string();
        layer.locked = true;
        layer.has_mask = true;
        layer.fill_opacity = 0.6;
        layer.clipping = true;
        layer.lock_transparency = true;
        layer.lock_position = true;
        layer.mask_density = 0.75;
        layer.mask_feather = 2.5;
        layer.mask_inverted = true;
        layer.mask_linked = false;
        layer.mask_disabled = true;
        let dto: LayerDto = layer.clone().into();
        assert_eq!(dto.fill_opacity, 0.6);
        assert!(dto.clipping);
        assert!(dto.lock_transparency);
        assert!(dto.lock_position);
        assert_eq!(dto.mask_density, 0.75);
        assert_eq!(dto.mask_feather, 2.5);
        assert!(dto.mask_inverted);
        assert!(!dto.mask_linked);
        assert!(dto.mask_disabled);
        assert_eq!(dto.kind, LayerKindDto::Vector);
        assert_eq!(dto.vector, Some(sample_vector().into()));
        assert_eq!(dto.text, Some(sample_text().into()));
        assert_eq!(dto.styles, Some(sample_style().into()));
        let fill_dto = dto.fill.clone().expect("fill dto");
        assert_eq!(fill_dto.kind, "solid");
        assert_eq!(fill_dto.color_argb, Some(0xFF0C2238));
        assert_eq!(dto.vector_mask, Some(sample_vector().into()));

        let vector_dto = dto.vector.clone().expect("vector dto");
        assert_eq!(vector_dto.shape.as_ref().unwrap().kind, "roundedRectangle");
        assert_eq!(vector_dto.shape.as_ref().unwrap().x, 10.0);
        assert_eq!(vector_dto.path.subpaths[0].nodes[0].point.x, 1.5);
        assert_eq!(
            vector_dto.path.subpaths[0].nodes[0].in_handle.unwrap().x,
            -3.0
        );
        assert_eq!(vector_dto.fill.as_ref().unwrap().kind, "linear");
        assert_eq!(
            vector_dto.fill.as_ref().unwrap().stops[0].color_argb,
            0x44112233
        );
        assert_eq!(vector_dto.stroke.as_ref().unwrap().cap, "square");
        assert_eq!(vector_dto.stroke.as_ref().unwrap().join, "round");
        assert_eq!(vector_dto.fill_rule, "evenodd");
        let text_dto = dto.text.clone().expect("text dto");
        assert_eq!(text_dto.color_argb, 0xFFF2E6D8);
        assert_eq!(text_dto.align, "center");
        assert_eq!(text_dto.x, 12.5);
        assert_eq!(text_dto.y, 24.75);
        assert_eq!(text_dto.path_layer_id.as_deref(), Some("l-vector"));
        let style_dto = dto.styles.clone().expect("style dto");
        assert_eq!(style_dto.stroke.as_ref().unwrap().position, "inside");
        assert_eq!(style_dto.shadows[0].color_argb, 0x80000000);
        assert_eq!(style_dto.fill.as_ref().unwrap().kind, "radial");
        assert_eq!(style_dto.fill.as_ref().unwrap().radius, 42.0);
        assert_eq!(style_dto.strokes.len(), 2);
        assert_eq!(style_dto.strokes[1].width, 1.5);
        assert_eq!(style_dto.inner_shadows.len(), 1);
        assert_eq!(style_dto.inner_shadows[0].color_argb, 0x99000000);
        let outer = style_dto.outer_glow.as_ref().unwrap();
        assert_eq!(outer.color_argb, 0xC0FFC80A);
        assert_eq!(outer.blur, 12.0);
        let inner = style_dto.inner_glow.as_ref().unwrap();
        assert_eq!(inner.spread, -1.0);
        let bevel = style_dto.bevel.as_ref().unwrap();
        assert_eq!(bevel.shadow_color_argb, 0xB4000000);
        assert_eq!(bevel.altitude, 35.0);
        let satin = style_dto.satin.as_ref().unwrap();
        assert_eq!(satin.color_argb, 0x96B478FF);
        assert_eq!(satin.size, 9.0);

        // Retour DTO → domaine : égalité exacte.
        let vector: VectorData = vector_dto.into();
        assert_eq!(vector, sample_vector());
        let text: TextData = text_dto.into();
        assert_eq!(text, sample_text());
        let style: LayerStyle = style_dto.into();
        assert_eq!(style, sample_style());
    }

    #[test]
    fn remplissages_et_couleurs_argb_robustes() {
        let solid: Fill = FillDto {
            kind: "solid".to_string(),
            color_argb: Some(0x80123456),
            start: None,
            end: None,
            center: None,
            radius: 0.0,
            stops: Vec::new(),
        }
        .into();
        assert_eq!(solid, Fill::Solid(Rgba8::new(0x12, 0x34, 0x56, 0x80)));
        let dto: FillDto = solid.into();
        assert_eq!(dto.color_argb, Some(0x80123456));

        // Nature inconnue → remplissage uni (noir opaque par défaut).
        let unknown: Fill = FillDto {
            kind: "mystere".to_string(),
            color_argb: None,
            start: None,
            end: None,
            center: None,
            radius: 0.0,
            stops: Vec::new(),
        }
        .into();
        assert_eq!(unknown, Fill::Solid(Rgba8::BLACK));

        // Bornes manquantes et rayon non fini → valeurs par défaut documentées.
        let linear: Fill = FillDto {
            kind: "linearGradient".to_string(),
            color_argb: None,
            start: None,
            end: None,
            center: None,
            radius: 0.0,
            stops: Vec::new(),
        }
        .into();
        assert_eq!(
            linear,
            Fill::LinearGradient {
                start: Vec2::new(0.0, 0.0),
                end: Vec2::new(1.0, 0.0),
                stops: Vec::new(),
            }
        );
        let radial: Fill = FillDto {
            kind: "radial".to_string(),
            color_argb: None,
            start: None,
            end: None,
            center: None,
            radius: f32::NAN,
            stops: Vec::new(),
        }
        .into();
        assert_eq!(
            radial,
            Fill::RadialGradient {
                center: Vec2::default(),
                radius: 0.0,
                stops: Vec::new(),
            }
        );
    }

    #[test]
    fn chaines_inconnues_retombent_sur_les_defauts_documentes() {
        let shape: ShapeGeometry = ShapeGeometryDto {
            kind: "inconnue".to_string(),
            x: 1.4,
            y: -2.6,
            width: 30.2,
            height: 40.8,
            corner_radius: 3.0,
            sides: 5,
            inner_ratio: 0.5,
        }
        .into();
        assert_eq!(shape.kind, ShapeKind::Rectangle);
        assert_eq!(shape.rect, Rect::new(1, -3, 30, 41));

        let stroke: PathStroke = PathStrokeDto {
            color_argb: 0x11223344,
            width: -4.0,
            cap: "inconnu".to_string(),
            join: "inconnu".to_string(),
            dash: vec![2.0, -1.0],
            gradient: None,
            opacity: 1.0,
        }
        .into();
        assert_eq!(stroke.cap, LineCap::Butt);
        assert_eq!(stroke.join, LineJoin::Miter);
        assert_eq!(stroke.width, 0.0);
        assert_eq!(stroke.dash, vec![2.0, 0.0]);
        assert_eq!(stroke.color, Rgba8::new(0x22, 0x33, 0x44, 0x11));

        let style_stroke: StyleStroke = StyleStrokeDto {
            color_argb: 0xFF000000,
            width: 2.0,
            position: "inconnue".to_string(),
        }
        .into();
        assert_eq!(style_stroke.position, StrokePosition::Center);

        let vector: VectorData = VectorDataDto {
            shape: None,
            path: VectorPathDto {
                subpaths: Vec::new(),
            },
            fill: None,
            stroke: None,
            fill_rule: "inconnue".to_string(),
            fills: Vec::new(),
            strokes: Vec::new(),
        }
        .into();
        assert_eq!(vector.fill_rule, FillRule::NonZero);

        let text: TextData = TextDataDto {
            content: "Test".to_string(),
            font_family: "Inter".to_string(),
            font_size: f32::INFINITY,
            font_weight: 400,
            color_argb: 0xFF010203,
            align: "inconnu".to_string(),
            tracking: 0.0,
            line_height: 1.2,
            ligatures: true,
            x: 0.0,
            y: 0.0,
            box_width: 200.0,
            box_height: 100.0,
            overflow: "inconnu".to_string(),
            italic: false,
            kerning: 0.0,
            baseline_shift: 0.0,
            horizontal_scale: 1.0,
            vertical_scale: 1.0,
            underline: false,
            strikethrough: false,
            space_before: 0.0,
            space_after: 0.0,
            first_line_indent: 0.0,
            start_indent: 0.0,
            end_indent: 0.0,
            hyphenation: false,
            direction: "ltr".to_string(),
            origin: "inconnu".to_string(),
            point_origin: None,
            character_runs: Vec::new(),
            paragraph_runs: Vec::new(),
            path_layer_id: None,
            path_offset: 0.0,
            path_flip: false,
            path_spacing: 0.0,
        }
        .into();
        assert_eq!(text.align, TextAlign::Left);
        assert_eq!(text.font_size, 48.0);
        assert_eq!(text.color, Rgba8::new(1, 2, 3, 255));
        assert_eq!(text.box_width, 200.0);
        assert_eq!(text.box_height, 100.0);
        assert_eq!(text.overflow, TextOverflow::Clip);
        assert_eq!(text.origin, TextOrigin::Paragraph);
    }

    #[test]
    fn vecteurs_enrichis_multi_listes_et_opacite_roundtrip() {
        let solid = |argb: u32| FillDto {
            kind: "solid".to_string(),
            color_argb: Some(argb),
            start: None,
            end: None,
            center: None,
            radius: 0.0,
            stops: Vec::new(),
        };
        let stroke_dto = |color: u32, width: f32, opacity: f32| PathStrokeDto {
            color_argb: color,
            width,
            cap: "round".to_string(),
            join: "bevel".to_string(),
            dash: vec![4.0, 2.0],
            gradient: None,
            opacity,
        };
        let vector_dto = VectorDataDto {
            shape: None,
            path: VectorPathDto {
                subpaths: Vec::new(),
            },
            fill: Some(solid(0xFFFF0000)),
            stroke: Some(stroke_dto(0xFF112233, 3.0, 0.4)),
            fills: vec![solid(0xFFFF0000), solid(0xFF00FF00)],
            strokes: vec![
                stroke_dto(0xFF112233, 3.0, 0.4),
                stroke_dto(0xFF445566, 1.5, 1.0),
            ],
            fill_rule: "evenodd".to_string(),
        };
        let domain: VectorData = vector_dto.into();
        assert_eq!(domain.fills.len(), 2);
        assert_eq!(domain.strokes.len(), 2);
        assert_eq!(domain.stroke, Some(stroke_dto(0xFF112233, 3.0, 0.4).into()));
        assert_eq!(domain.strokes[0].opacity, 0.4);
        assert_eq!(domain.strokes[1].opacity, 1.0);
        assert_eq!(domain.effective_fills().len(), 2);
        assert_eq!(domain.effective_strokes().len(), 2);
        assert!(domain.is_valid());

        let back: VectorDataDto = domain.into();
        assert_eq!(back.fills.len(), 2);
        assert_eq!(back.strokes.len(), 2);
        assert_eq!(back.strokes[0].opacity, 0.4);
        assert_eq!(back.stroke.as_ref().unwrap().opacity, 0.4);
        assert_eq!(back.fill.as_ref().unwrap().color_argb, Some(0xFFFF0000));

        // Opacité non bornée / non finie : clampée côté mapping.
        let clamped: PathStroke = stroke_dto(0xFF000000, 2.0, 3.0).into();
        assert_eq!(clamped.opacity, 1.0);
        let nan_stroke: PathStroke = PathStrokeDto {
            opacity: f32::NAN,
            ..stroke_dto(0xFF000000, 2.0, 1.0)
        }
        .into();
        assert_eq!(nan_stroke.opacity, 1.0);
    }
}
