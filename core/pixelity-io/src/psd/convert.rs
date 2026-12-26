//! Conversion d'un fichier PSD lu vers une archive native `.pixelity`.
//!
//! Implémente le mapping minimum de P3.3 : calques raster (position et pixels),
//! groupes `lsct`, opacité, modes de fusion, visibilité, écrêtage, verrouillage
//! de transparence, masques bitmap et fallback sur l'image fusionnée lorsqu'un
//! PSD ne contient aucun calque.

use std::path::Path;
use std::sync::Arc;

use pixelity_app::SessionArchive;
use pixelity_core::{
    AdjustmentInfo, AppliedAdjustment, ContentMap, ControlStore, Document, Fill, GradientStop,
    Layer, LayerKind, Rect, Rgba8, TileGrid, Vec2,
};

use crate::IoResult;

use super::reader::read_psd;
use super::{
    PsdFile, PsdGradientColorStop, PsdGradientFillData, PsdGradientInterpolation, PsdGradientKind,
    PsdGradientOpacityStop, PsdImportIssue, PsdImportOptions, PsdImportPolicy, PsdImportReport,
    PsdImportResult, PsdLayer, PsdSectionDivider,
};

const MAX_NATIVE_GRADIENT_STOPS: usize = 512;

fn stem_from_name(file_name: &str) -> String {
    Path::new(file_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(str::trim)
        .filter(|stem| !stem.is_empty())
        .unwrap_or("document")
        .to_string()
}

fn layers_have_content(psd: &PsdFile) -> bool {
    psd.layers.iter().any(|layer| {
        layer.section_divider != Some(PsdSectionDivider::BoundingDivider)
            && (layer_has_pixels(layer)
                || layer.solid_fill.is_some()
                || is_gradient_fill(layer)
                || is_invert_adjustment(layer)
                || is_levels_adjustment(layer)
                || is_color_balance_adjustment(layer)
                || is_hsl_adjustment(layer)
                || is_curves_adjustment(layer)
                || is_vibrance_adjustment(layer)
                || is_black_white_adjustment(layer)
                || is_mixer_adjustment(layer)
                || is_exposure_adjustment(layer)
                || layer.psd_posterize.is_some()
                || layer.psd_threshold.is_some())
    })
}

fn composite_has_content(composite: &[u8]) -> bool {
    composite.chunks_exact(4).any(|pixel| pixel[3] != 0)
}

fn layer_has_pixels(layer: &PsdLayer) -> bool {
    layer.pixels.chunks_exact(4).any(|pixel| pixel[3] != 0)
}

fn is_invert_adjustment(layer: &PsdLayer) -> bool {
    layer
        .features
        .iter()
        .any(|feature| feature == "réglage Inversion")
}

fn is_levels_adjustment(layer: &PsdLayer) -> bool {
    layer.psd_levels.is_some()
}

fn is_color_balance_adjustment(layer: &PsdLayer) -> bool {
    layer.psd_color_balance.is_some()
}

fn is_hsl_adjustment(layer: &PsdLayer) -> bool {
    layer.psd_hsl.as_ref().is_some_and(|hsl| !hsl.colorize)
}

fn is_curves_adjustment(layer: &PsdLayer) -> bool {
    layer.psd_curves.is_some()
}

fn is_vibrance_adjustment(layer: &PsdLayer) -> bool {
    layer.psd_vibrance.is_some()
}

fn is_black_white_adjustment(layer: &PsdLayer) -> bool {
    layer
        .psd_black_white
        .as_ref()
        .is_some_and(|bw| !bw.use_tint)
}

fn is_mixer_adjustment(layer: &PsdLayer) -> bool {
    layer.psd_channel_mixer.is_some()
}

fn is_exposure_adjustment(layer: &PsdLayer) -> bool {
    layer
        .psd_exposure
        .as_ref()
        .is_some_and(|exposure| (exposure.gamma - 1.0).abs() < 0.01)
}

fn is_native_gradient(gradient: &PsdGradientFillData) -> bool {
    if !gradient.custom_stops
        || !matches!(
            gradient.kind,
            PsdGradientKind::Linear | PsdGradientKind::Radial
        )
        || gradient.interpolation != PsdGradientInterpolation::Classic
        || !gradient.angle.is_finite()
        || !gradient.scale.is_finite()
        || gradient.scale <= 0.0
        || !gradient.offset_x.is_finite()
        || !gradient.offset_y.is_finite()
        || gradient.color_stops.is_empty()
        || gradient.color_stops.len() > MAX_NATIVE_GRADIENT_STOPS
        || gradient.opacity_stops.len() > MAX_NATIVE_GRADIENT_STOPS
    {
        return false;
    }
    let simple_midpoints = gradient
        .color_stops
        .iter()
        .all(|stop| stop.user_stop && (stop.midpoint - 0.5).abs() < 1e-4)
        && gradient
            .opacity_stops
            .iter()
            .all(|stop| (stop.midpoint - 0.5).abs() < 1e-4);
    simple_midpoints
}

fn is_gradient_fill(layer: &PsdLayer) -> bool {
    layer
        .psd_gradient_fill
        .as_ref()
        .is_some_and(is_native_gradient)
}

fn gradient_stop_ramp<T: Copy>(stops: &[(f32, T)], default: T, single: bool) -> (Vec<f32>, Vec<T>) {
    if stops.is_empty() {
        return (vec![0.0, 1.0], vec![default, default]);
    }
    let mut sorted = stops.to_vec();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    if sorted.len() == 1 || single {
        let value = sorted.first().map(|stop| stop.1).unwrap_or(default);
        return (vec![0.0, 1.0], vec![value, value]);
    }
    let xs = sorted.iter().map(|stop| stop.0).collect();
    let ys = sorted.iter().map(|stop| stop.1).collect();
    (xs, ys)
}

fn ramp_segment_index(xs: &[f32], z: f32, left: bool) -> usize {
    if left {
        let pos = xs.partition_point(|&x| x < z);
        if pos == 0 {
            0
        } else {
            (pos - 1).min(xs.len().saturating_sub(2))
        }
    } else {
        let pos = xs.partition_point(|&x| x <= z);
        pos.saturating_sub(1).min(xs.len().saturating_sub(2))
    }
}

fn ramp_local_u(xs: &[f32], index: usize, z: f32, bend: f32) -> f32 {
    let span = xs[index + 1] - xs[index];
    let u = if span > 0.0 {
        ((z - xs[index]) / span).clamp(0.0, 1.0)
    } else if z >= xs[index] {
        1.0
    } else {
        0.0
    };
    (1.0 - bend) * u + bend * u * u * (3.0 - 2.0 * u)
}

fn color_ramp_value(xs: &[f32], ys: &[[f32; 3]], z: f32, bend: f32, left: bool) -> [u8; 3] {
    let index = ramp_segment_index(xs, z, left);
    let u = ramp_local_u(xs, index, z, bend);
    let from = ys[index];
    let to = ys[index + 1];
    let mut out = [0u8; 3];
    for (channel, value) in out.iter_mut().enumerate() {
        let mixed = from[channel] + u * (to[channel] - from[channel]);
        *value = mixed.round().clamp(0.0, 255.0) as u8;
    }
    out
}

fn opacity_ramp_value(xs: &[f32], ys: &[f32], z: f32, bend: f32, left: bool) -> f32 {
    let index = ramp_segment_index(xs, z, left);
    let u = ramp_local_u(xs, index, z, bend);
    (ys[index] + u * (ys[index + 1] - ys[index])).clamp(0.0, 1.0)
}

fn sorted_color_ramp(stops: &[PsdGradientColorStop]) -> (Vec<f32>, Vec<[f32; 3]>) {
    let values: Vec<(f32, [f32; 3])> = stops
        .iter()
        .map(|stop| {
            (
                stop.location.clamp(0.0, 1.0),
                [
                    stop.color[0] as f32,
                    stop.color[1] as f32,
                    stop.color[2] as f32,
                ],
            )
        })
        .collect();
    gradient_stop_ramp(&values, [0.0, 0.0, 0.0], false)
}

fn sorted_opacity_ramp(stops: &[PsdGradientOpacityStop]) -> (Vec<f32>, Vec<f32>) {
    let values: Vec<(f32, f32)> = stops
        .iter()
        .map(|stop| (stop.location.clamp(0.0, 1.0), stop.opacity.clamp(0.0, 1.0)))
        .collect();
    gradient_stop_ramp(&values, 1.0, false)
}

fn gradient_position_duplicated(
    color_stops: &[PsdGradientColorStop],
    opacity_stops: &[PsdGradientOpacityStop],
    position: f32,
) -> bool {
    let color_count = color_stops
        .iter()
        .filter(|stop| (stop.location - position).abs() < 1e-6)
        .count();
    let opacity_count = opacity_stops
        .iter()
        .filter(|stop| (stop.location - position).abs() < 1e-6)
        .count();
    color_count > 1 || opacity_count > 1
}

fn psd_gradient_stops(gradient: &PsdGradientFillData) -> Option<Vec<GradientStop>> {
    if gradient.color_stops.is_empty() || !is_native_gradient(gradient) {
        return None;
    }
    let (color_xs, color_ys) = sorted_color_ramp(&gradient.color_stops);
    let (opacity_xs, opacity_ys) = sorted_opacity_ramp(&gradient.opacity_stops);
    let bend = gradient.smoothness.clamp(0.0, 1.0) * 0.5;

    let mut positions: Vec<f32> = vec![0.0, 1.0];
    positions.extend(
        gradient
            .color_stops
            .iter()
            .map(|stop| stop.location.clamp(0.0, 1.0)),
    );
    positions.extend(
        gradient
            .opacity_stops
            .iter()
            .map(|stop| stop.location.clamp(0.0, 1.0)),
    );
    positions.sort_by(f32::total_cmp);
    positions.dedup_by(|a, b| (*a - *b).abs() < 1e-6);

    let duplicate_count = positions
        .iter()
        .filter(|position| {
            gradient_position_duplicated(&gradient.color_stops, &gradient.opacity_stops, **position)
        })
        .count();
    let base_count = positions.len() + duplicate_count;
    if base_count > MAX_NATIVE_GRADIENT_STOPS {
        return None;
    }
    let intervals = positions.len().saturating_sub(1);
    let available = MAX_NATIVE_GRADIENT_STOPS.saturating_sub(base_count);
    let subdivisions = if bend > 0.001 && intervals > 0 {
        (available / intervals).min(16)
    } else {
        0
    };

    let make_stop = |z: f32, left: bool| -> GradientStop {
        let rgb = color_ramp_value(&color_xs, &color_ys, z, bend, left);
        let alpha = (opacity_ramp_value(&opacity_xs, &opacity_ys, z, bend, left) * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        GradientStop {
            offset: z.clamp(0.0, 1.0),
            color: Rgba8::new(rgb[0], rgb[1], rgb[2], alpha),
        }
    };

    let mut stops = Vec::with_capacity(base_count + subdivisions * intervals);
    for (index, position) in positions.iter().copied().enumerate() {
        if gradient_position_duplicated(&gradient.color_stops, &gradient.opacity_stops, position) {
            stops.push(make_stop(position, true));
            stops.push(make_stop(position, false));
        } else {
            stops.push(make_stop(position, false));
        }
        if let Some(next) = positions.get(index + 1).copied() {
            if subdivisions > 0 && next > position {
                let span = next - position;
                for step in 1..=subdivisions {
                    let z = position + span * step as f32 / (subdivisions + 1) as f32;
                    if z > position && z < next {
                        stops.push(make_stop(z, false));
                    }
                }
            }
        }
    }
    (!stops.is_empty()).then_some(stops)
}

fn reverse_gradient_stops(stops: Vec<GradientStop>) -> Vec<GradientStop> {
    stops
        .into_iter()
        .rev()
        .map(|stop| GradientStop {
            offset: 1.0 - stop.offset,
            color: stop.color,
        })
        .collect()
}

fn psd_gradient_fill_value(
    gradient: &PsdGradientFillData,
    psd: &PsdFile,
    layer: &PsdLayer,
) -> Option<Fill> {
    let stops = psd_gradient_stops(gradient)?;
    let (left, top, width, height) = if layer.width > 0 && layer.height > 0 {
        (
            layer.left as f32,
            layer.top as f32,
            layer.width as f32,
            layer.height as f32,
        )
    } else {
        (0.0, 0.0, psd.width as f32, psd.height as f32)
    };
    let width = width.max(1.0);
    let height = height.max(1.0);
    let center_x = left + width * (0.5 + gradient.offset_x);
    let center_y = top + height * (0.5 + gradient.offset_y);
    let angle = gradient.angle.to_radians();
    let dx = angle.cos();
    let dy = -angle.sin();
    let half = 0.5 / (dx.abs() / width).max(dy.abs() / height);
    let half = half * gradient.scale;
    if !half.is_finite() || half <= 1e-6 {
        return None;
    }
    let delta_x = dx * half;
    let delta_y = dy * half;
    match gradient.kind {
        PsdGradientKind::Linear => {
            let (start, end) = if gradient.reverse {
                (
                    Vec2::new(center_x + delta_x, center_y + delta_y),
                    Vec2::new(center_x - delta_x, center_y - delta_y),
                )
            } else {
                (
                    Vec2::new(center_x - delta_x, center_y - delta_y),
                    Vec2::new(center_x + delta_x, center_y + delta_y),
                )
            };
            Some(Fill::LinearGradient { start, end, stops })
        }
        PsdGradientKind::Radial => {
            let stops = if gradient.reverse {
                reverse_gradient_stops(stops)
            } else {
                stops
            };
            Some(Fill::RadialGradient {
                center: Vec2::new(center_x, center_y),
                radius: half,
                stops,
            })
        }
        _ => None,
    }
}

/// Vrai si le calque porte une fonctionnalité PSD non représentable (texte,
/// vecteur, réglage, effets, smart object…) sans aucun pixel exploitable :
/// le conserver comme calque vide ferait perdre son rendu, il faut donc se
/// rabattre sur l'image fusionnée.
fn layer_is_unrepresentable_without_pixels(layer: &PsdLayer) -> bool {
    if layer.section_divider == Some(PsdSectionDivider::BoundingDivider) || !layer.visible {
        return false;
    }
    let has_native_feature = layer.features.iter().any(|feature| {
        feature != "mode Dissolve"
            && !(feature == "remplissage couleur" && layer.solid_fill.is_some())
            && !(feature == "remplissage dégradé" && is_gradient_fill(layer))
            && !(feature == "réglage Inversion" && is_invert_adjustment(layer))
            && !(feature == "réglage Niveaux" && is_levels_adjustment(layer))
            && !(feature == "réglage Balance couleur" && is_color_balance_adjustment(layer))
            && !(feature == "réglage Teinte/Saturation" && is_hsl_adjustment(layer))
            && !(feature == "réglage Courbes" && is_curves_adjustment(layer))
            && !(feature == "réglage Vibrance" && is_vibrance_adjustment(layer))
            && !(feature == "réglage Noir et blanc" && is_black_white_adjustment(layer))
            && !(feature == "réglage Mélangeur de canaux" && is_mixer_adjustment(layer))
            && !(feature == "réglage Exposition" && is_exposure_adjustment(layer))
            && !(feature == "réglage Postérisation" && layer.psd_posterize.is_some())
            && !(feature == "réglage Seuil" && layer.psd_threshold.is_some())
    });
    has_native_feature
        && !layer_has_pixels(layer)
        && layer.solid_fill.is_none()
        && !is_gradient_fill(layer)
        && !is_invert_adjustment(layer)
        && !is_levels_adjustment(layer)
        && !is_color_balance_adjustment(layer)
        && !is_hsl_adjustment(layer)
        && !is_curves_adjustment(layer)
        && !is_vibrance_adjustment(layer)
        && !is_black_white_adjustment(layer)
        && !is_mixer_adjustment(layer)
        && !is_exposure_adjustment(layer)
        && layer.psd_posterize.is_none()
        && layer.psd_threshold.is_none()
}

fn should_use_composite(psd: &PsdFile) -> bool {
    if psd.layers.is_empty() {
        return true;
    }
    if !composite_has_content(&psd.composite) {
        return false;
    }
    !layers_have_content(psd)
        || psd
            .layers
            .iter()
            .any(layer_is_unrepresentable_without_pixels)
}

fn tile_grid_from_rgba(left: i32, top: i32, width: u32, height: u32, pixels: &[u8]) -> TileGrid {
    let mut grid = TileGrid::new_unbounded();
    if width == 0 || height == 0 || pixels.len() != width as usize * height as usize * 4 {
        return grid;
    }
    for y in 0..height {
        for x in 0..width {
            let offset = ((y * width + x) * 4) as usize;
            let pixel = Rgba8::new(
                pixels[offset],
                pixels[offset + 1],
                pixels[offset + 2],
                pixels[offset + 3],
            );
            if pixel.a != 0 {
                grid.set(left + x as i32, top + y as i32, pixel);
            }
        }
    }
    grid.include_content_bounds(Rect::new(left, top, width as i32, height as i32));
    grid
}

fn tile_grid_from_mask(left: i32, top: i32, width: u32, height: u32, pixels: &[u8]) -> TileGrid {
    let mut grid = TileGrid::new_unbounded();
    if width == 0 || height == 0 || pixels.len() != width as usize * height as usize {
        return grid;
    }
    for y in 0..height {
        for x in 0..width {
            let value = pixels[(y * width + x) as usize];
            grid.set(
                left + x as i32,
                top + y as i32,
                Rgba8::new(value, value, value, 255),
            );
        }
    }
    grid.include_content_bounds(Rect::new(left, top, width as i32, height as i32));
    grid
}

fn raster_layer_from_psd(
    id: String,
    layer: &PsdLayer,
    depth: u32,
) -> (Layer, TileGrid, Option<TileGrid>) {
    let mut out = Layer::new(id, layer.name.clone(), LayerKind::Raster).with_depth(depth);
    out.visible = layer.visible;
    out.opacity = layer.opacity.clamp(0.0, 1.0);
    out.blend = layer.blend.clone();
    out.clipping = layer.clipping;
    out.lock_transparency = layer.lock_transparency;
    let grid = tile_grid_from_rgba(
        layer.left,
        layer.top,
        layer.width,
        layer.height,
        &layer.pixels,
    );
    let mask = layer.mask.as_ref().map(|mask| {
        out.has_mask = true;
        out.mask_disabled = mask.disabled;
        out.mask_inverted = mask.inverted;
        tile_grid_from_mask(mask.left, mask.top, mask.width, mask.height, &mask.pixels)
    });
    (out, grid, mask)
}

/// Convertit des octets PSD en archive native `.pixelity` en appliquant la
/// politique de conversion demandée et produit un rapport d'import structuré.
///
/// - `Strict` : renvoie `psd_conversion_required` dès qu'un élément nécessite
///   une conversion destructive ou n'est pas pris en charge ;
/// - `VisualCompatibility` : même refus tant que `allow_destructive` est faux
///   (confirmation explicite de l'utilisateur) ;
/// - `Automatic` : autorise les conversions destructives et produit toujours
///   le rapport.
///
/// Le nom du document est dérivé de `file_name` (sans extension). Le PSD
/// source n'est jamais modifié. Les calques raster, groupes et masques bitmap
/// sont importés nativement ; l'image fusionnée sert de repli quand le PSD n'a
/// aucun calque. Les calques texte/vecteur/remplissage/réglage/effets sont
/// signalés dans le rapport (les pixels disponibles sont conservés en raster).
pub fn import_psd(
    bytes: &[u8],
    file_name: &str,
    options: PsdImportOptions,
) -> IoResult<PsdImportResult> {
    let psd = read_psd(bytes)?;
    let mut report = build_report(&psd, file_name, options.policy, false);
    let blocking = report.issues.iter().any(|issue| {
        matches!(
            issue.action.as_str(),
            "converted_destructive" | "unsupported" | "ignored"
        )
    });
    if blocking {
        match options.policy {
            PsdImportPolicy::Strict => {
                return Err(crate::IoError::new(
                    "psd_conversion_required",
                    format!(
                        "Import PSD strict bloqué : {} élément(s) nécessitent une conversion destructive ou ne sont pas pris en charge.",
                        report.issues.len()
                    ),
                ));
            }
            PsdImportPolicy::VisualCompatibility if !options.allow_destructive => {
                return Err(crate::IoError::new(
                    "psd_conversion_required",
                    format!(
                        "Import PSD : {} conversion(s) destructive(s) à confirmer explicitement avant de continuer.",
                        report.issues.len()
                    ),
                ));
            }
            _ => {}
        }
    }
    report.destructive_allowed = match options.policy {
        PsdImportPolicy::Strict => false,
        PsdImportPolicy::VisualCompatibility => options.allow_destructive,
        PsdImportPolicy::Automatic => true,
    };
    let archive = build_archive(&psd, file_name);
    Ok(PsdImportResult { archive, report })
}

/// Analyse un PSD sans appliquer de conversion et produit le rapport d'import
/// pour la politique demandée. Permet à l'UI d'afficher les conversions
/// destructives et de demander confirmation avant `import_psd`.
pub fn inspect_psd(
    bytes: &[u8],
    file_name: &str,
    policy: PsdImportPolicy,
) -> IoResult<PsdImportReport> {
    let psd = read_psd(bytes)?;
    Ok(build_report(&psd, file_name, policy, false))
}

fn build_report(
    psd: &PsdFile,
    file_name: &str,
    policy: PsdImportPolicy,
    destructive_allowed: bool,
) -> PsdImportReport {
    let composite_used = should_use_composite(psd);
    let mut issues = Vec::new();
    if psd.bit_depth != 8 {
        issues.push(PsdImportIssue {
            feature: format!("profondeur {} bits", psd.bit_depth),
            layer_name: String::new(),
            action: "converted_destructive".to_string(),
            message: format!(
                "PSD {} bits converti en 8 bits par canal (troncature des octets de poids faible).",
                psd.bit_depth
            ),
            severity: "warning".to_string(),
        });
    }
    if psd.color_mode != 3 {
        let (feature, message) = match psd.color_mode {
            1 => (
                "mode couleur Niveaux de gris",
                "PSD en niveaux de gris converti en RVB 8 bits (valeur de gris répliquée sur R, V et B).".to_string(),
            ),
            2 => (
                "mode couleur Indexé",
                "PSD indexé converti en RVB 8 bits via sa palette (édition de palette perdue).".to_string(),
            ),
            4 => (
                "mode couleur CMJN",
                "PSD CMJN converti en RVB 8 bits par formule approximative (profil ICC CMJN non appliqué).".to_string(),
            ),
            other => (
                "mode couleur PSD",
                format!("Mode couleur PSD {other} converti en RVB 8 bits."),
            ),
        };
        issues.push(PsdImportIssue {
            feature: feature.to_string(),
            layer_name: String::new(),
            action: "converted_destructive".to_string(),
            message,
            severity: "warning".to_string(),
        });
    }
    if composite_used {
        let message = if psd.layers.is_empty() {
            "Aucun calque lisible : l'image fusionnée du PSD est utilisée comme calque unique (calques perdus).".to_string()
        } else if psd
            .layers
            .iter()
            .any(layer_is_unrepresentable_without_pixels)
        {
            "Calques PSD texte/vecteur/réglage/effets sans pixels exploitables : l'image fusionnée est utilisée comme calque unique pour préserver le rendu (calques perdus).".to_string()
        } else {
            "Aucun calque PSD ne contient de pixels exploitables : l'image fusionnée est utilisée comme calque unique (calques perdus).".to_string()
        };
        issues.push(PsdImportIssue {
            feature: "image_fusionnée".to_string(),
            layer_name: String::new(),
            action: "converted_destructive".to_string(),
            message,
            severity: "warning".to_string(),
        });
    }
    for layer in &psd.layers {
        if layer.section_divider == Some(PsdSectionDivider::BoundingDivider) {
            continue;
        }
        for feature in &layer.features {
            if feature == "remplissage couleur" && layer.solid_fill.is_some() {
                continue;
            }
            if feature == "remplissage dégradé" && is_gradient_fill(layer) {
                continue;
            }
            if feature == "réglage Inversion" && is_invert_adjustment(layer) {
                continue;
            }
            if feature == "réglage Niveaux" && is_levels_adjustment(layer) {
                continue;
            }
            if feature == "réglage Balance couleur" && is_color_balance_adjustment(layer) {
                continue;
            }
            if feature == "réglage Teinte/Saturation" && is_hsl_adjustment(layer) {
                continue;
            }
            if feature == "réglage Courbes" && is_curves_adjustment(layer) {
                continue;
            }
            if feature == "réglage Vibrance" && is_vibrance_adjustment(layer) {
                continue;
            }
            if feature == "réglage Noir et blanc" && is_black_white_adjustment(layer) {
                continue;
            }
            if feature == "réglage Mélangeur de canaux" && is_mixer_adjustment(layer) {
                continue;
            }
            if feature == "réglage Exposition" && is_exposure_adjustment(layer) {
                continue;
            }
            if feature == "réglage Postérisation" && layer.psd_posterize.is_some() {
                continue;
            }
            if feature == "réglage Seuil" && layer.psd_threshold.is_some() {
                continue;
            }
            let (action, severity, message) = classify_psd_feature(feature, &layer.name);
            issues.push(PsdImportIssue {
                feature: feature.clone(),
                layer_name: layer.name.clone(),
                action: action.to_string(),
                message,
                severity: severity.to_string(),
            });
        }
    }
    let layers_read = psd
        .layers
        .iter()
        .filter(|layer| layer.section_divider != Some(PsdSectionDivider::BoundingDivider))
        .count();
    let groups_read = psd
        .layers
        .iter()
        .filter(|layer| {
            matches!(
                layer.section_divider,
                Some(PsdSectionDivider::OpenFolder | PsdSectionDivider::ClosedFolder)
            )
        })
        .count();
    PsdImportReport {
        file_name: file_name.to_string(),
        version: psd.version,
        width: psd.width,
        height: psd.height,
        bit_depth: psd.bit_depth,
        color_mode: psd.color_mode,
        layers_read,
        groups_read,
        composite_used,
        issues,
        policy,
        destructive_allowed,
        source_intact: true,
    }
}

fn classify_psd_feature(feature: &str, layer_name: &str) -> (&'static str, &'static str, String) {
    let layer = if layer_name.is_empty() {
        String::new()
    } else {
        format!("« {layer_name} » : ")
    };
    match feature {
        "mode Dissolve" => (
            "approximated",
            "warning",
            format!("{layer}mode Dissolve ramené à Normal."),
        ),
        "texte" => (
            "converted_destructive",
            "warning",
            format!("{layer}calque texte PSD conservé en raster si des pixels existent ; édition texte perdue (bake PSD non encore implémenté)."),
        ),
        "vecteur" | "masque vectoriel" => (
            "converted_destructive",
            "warning",
            format!("{layer}données vectorielles PSD non converties en tracé natif ; pixels raster conservés si présents."),
        ),
        "remplissage couleur" | "remplissage dégradé" | "remplissage motif" => (
            "converted_destructive",
            "warning",
            format!("{layer}calque de remplissage PSD non recréé en calque Fill ; pixels raster conservés si présents."),
        ),
        "effets de calque" => (
            "converted_destructive",
            "warning",
            format!("{layer}effets de calque PSD non recréés en styles ; rendu aplati si des pixels existent."),
        ),
        "objet intelligent" => (
            "unsupported",
            "warning",
            format!("{layer}objet intelligent PSD non pris en charge ; seul le raster disponible est conservé."),
        ),
        feature if feature.starts_with("réglage") => (
            "unsupported",
            "warning",
            format!("{layer}{feature} PSD non interprété ; le réglage n'est pas recréé dans Pixelity."),
        ),
        other => (
            "unsupported",
            "warning",
            format!("{layer}fonctionnalité PSD « {other} » non prise en charge."),
        ),
    }
}

/// Convertit des octets PSD en archive native `.pixelity` avec la politique
/// `Automatic` (toutes les conversions destructives autorisées). Point d'entrée
/// de compatibilité ; `import_psd` permet de choisir la politique et d'obtenir
/// le rapport.
pub fn psd_to_pixelity(bytes: &[u8], file_name: &str) -> IoResult<SessionArchive> {
    import_psd(
        bytes,
        file_name,
        PsdImportOptions {
            policy: PsdImportPolicy::Automatic,
            allow_destructive: true,
        },
    )
    .map(|result| result.archive)
}

fn build_archive(psd: &PsdFile, file_name: &str) -> SessionArchive {
    let document = Document {
        name: stem_from_name(file_name),
        width: psd.width,
        height: psd.height,
        resolution: psd.resolution,
        color_space: "sRGB".to_string(),
        bit_depth: 8,
        icc_profile: psd.icc_profile.clone(),
        dirty: false,
        seed: 1,
    };
    let mut layers = Vec::new();
    let mut content = ContentMap::new();
    let mut applied_adjustments = Vec::new();
    let mut controls = ControlStore::new();
    let mut next_id = 1u32;
    let mut next_adjustment = 1u32;
    let mut depth = 0u32;

    if should_use_composite(psd) {
        let id = "l-1".to_string();
        let mut layer = Layer::new(id.clone(), "Image fusionnée", LayerKind::Raster)
            .with_subtitle(format!("{} × {} px", psd.width, psd.height));
        layer.bounds = Rect::new(0, 0, psd.width as i32, psd.height as i32);
        let grid = tile_grid_from_rgba(0, 0, psd.width, psd.height, &psd.composite);
        content.set_raster(id, Arc::new(grid));
        layers.push(layer);
    } else {
        // Les enregistrements PSD sont stockés bas → haut. Le panneau Pixelity
        // attend haut → bas ; on parcourt donc à l'envers. Dans cet ordre, un
        // en-tête de groupe (lsct 1/2) ouvre le groupe et le marqueur 3 le
        // referme.
        for source in psd.layers.iter().rev() {
            match source.section_divider {
                Some(PsdSectionDivider::BoundingDivider) => {
                    depth = depth.saturating_sub(1);
                    continue;
                }
                Some(
                    divider @ (PsdSectionDivider::OpenFolder | PsdSectionDivider::ClosedFolder),
                ) => {
                    let id = format!("l-{}", next_id);
                    next_id += 1;
                    let mut group =
                        Layer::new(id, source.name.clone(), LayerKind::Group).with_depth(depth);
                    group.visible = source.visible;
                    group.opacity = source.opacity.clamp(0.0, 1.0);
                    group.blend = source.blend.clone();
                    group.expanded = divider == PsdSectionDivider::OpenFolder;
                    layers.push(group);
                    depth += 1;
                    continue;
                }
                _ => {}
            }
            if let Some(levels) = source.psd_posterize {
                let id = format!("l-{}", next_id);
                next_id += 1;
                let instance_id = format!("adj-{}", next_adjustment);
                next_adjustment += 1;
                applied_adjustments.push(AppliedAdjustment::new(
                    instance_id.clone(),
                    AdjustmentInfo::new(
                        "posterize",
                        "Postérisation",
                        "Couleur",
                        "Postérisation PSD",
                    ),
                ));
                let owner = format!("adj:{instance_id}");
                controls.set_number(&owner, "levels", levels.clamp(2, 255) as f64);
                let mut adjustment =
                    Layer::new(id.clone(), source.name.clone(), LayerKind::Adjustment)
                        .with_depth(depth)
                        .with_adjustment_instance(instance_id);
                adjustment.visible = source.visible;
                adjustment.opacity = source.opacity.clamp(0.0, 1.0);
                adjustment.blend = source.blend.clone();
                adjustment.clipping = source.clipping;
                adjustment.lock_transparency = source.lock_transparency;
                if let Some(mask) = source.mask.as_ref() {
                    adjustment.has_mask = true;
                    adjustment.mask_disabled = mask.disabled;
                    adjustment.mask_inverted = mask.inverted;
                    let grid = tile_grid_from_mask(
                        mask.left,
                        mask.top,
                        mask.width,
                        mask.height,
                        &mask.pixels,
                    );
                    content.set_mask(id, Arc::new(grid));
                }
                layers.push(adjustment);
                continue;
            }
            if let Some(threshold) = source.psd_threshold {
                let id = format!("l-{}", next_id);
                next_id += 1;
                let instance_id = format!("adj-{}", next_adjustment);
                next_adjustment += 1;
                applied_adjustments.push(AppliedAdjustment::new(
                    instance_id.clone(),
                    AdjustmentInfo::new("threshold", "Seuil", "Lumière et couleur", "Seuil PSD"),
                ));
                let owner = format!("adj:{instance_id}");
                controls.set_number(&owner, "threshold", threshold.clamp(1, 255) as f64);
                let mut adjustment =
                    Layer::new(id.clone(), source.name.clone(), LayerKind::Adjustment)
                        .with_depth(depth)
                        .with_adjustment_instance(instance_id);
                adjustment.visible = source.visible;
                adjustment.opacity = source.opacity.clamp(0.0, 1.0);
                adjustment.blend = source.blend.clone();
                adjustment.clipping = source.clipping;
                adjustment.lock_transparency = source.lock_transparency;
                if let Some(mask) = source.mask.as_ref() {
                    adjustment.has_mask = true;
                    adjustment.mask_disabled = mask.disabled;
                    adjustment.mask_inverted = mask.inverted;
                    let grid = tile_grid_from_mask(
                        mask.left,
                        mask.top,
                        mask.width,
                        mask.height,
                        &mask.pixels,
                    );
                    content.set_mask(id, Arc::new(grid));
                }
                layers.push(adjustment);
                continue;
            }
            if let Some(exposure) = source
                .psd_exposure
                .as_ref()
                .filter(|exposure| (exposure.gamma - 1.0).abs() < 0.01)
            {
                let id = format!("l-{}", next_id);
                next_id += 1;
                let instance_id = format!("adj-{}", next_adjustment);
                next_adjustment += 1;
                applied_adjustments.push(AppliedAdjustment::new(
                    instance_id.clone(),
                    AdjustmentInfo::new(
                        "exposure",
                        "Exposition",
                        "Lumière et couleur",
                        "Exposition PSD",
                    ),
                ));
                let owner = format!("adj:{instance_id}");
                controls.set_number(
                    &owner,
                    "exposure",
                    exposure.exposure.clamp(-4.0, 4.0) as f64,
                );
                controls.set_number(&owner, "brightness", 0.0);
                controls.set_number(&owner, "contrast", 0.0);
                controls.set_number(
                    &owner,
                    "blackPoint",
                    (-exposure.offset).clamp(-0.5, 0.5) as f64,
                );
                controls.set_number(&owner, "recovery", 0.0);
                controls.set_number(&owner, "preserveLuminance", 0.0);
                let mut adjustment =
                    Layer::new(id.clone(), source.name.clone(), LayerKind::Adjustment)
                        .with_depth(depth)
                        .with_adjustment_instance(instance_id);
                adjustment.visible = source.visible;
                adjustment.opacity = source.opacity.clamp(0.0, 1.0);
                adjustment.blend = source.blend.clone();
                adjustment.clipping = source.clipping;
                adjustment.lock_transparency = source.lock_transparency;
                if let Some(mask) = source.mask.as_ref() {
                    adjustment.has_mask = true;
                    adjustment.mask_disabled = mask.disabled;
                    adjustment.mask_inverted = mask.inverted;
                    let grid = tile_grid_from_mask(
                        mask.left,
                        mask.top,
                        mask.width,
                        mask.height,
                        &mask.pixels,
                    );
                    content.set_mask(id, Arc::new(grid));
                }
                layers.push(adjustment);
                continue;
            }
            if let Some(mixer) = source.psd_channel_mixer.as_ref() {
                let id = format!("l-{}", next_id);
                next_id += 1;
                let instance_id = format!("adj-{}", next_adjustment);
                next_adjustment += 1;
                applied_adjustments.push(AppliedAdjustment::new(
                    instance_id.clone(),
                    AdjustmentInfo::new(
                        "channelMixer",
                        "Mélangeur de canaux",
                        "Couleur",
                        "Mélangeur de canaux PSD",
                    ),
                ));
                let owner = format!("adj:{instance_id}");
                if mixer.monochrome {
                    controls.set_number(&owner, "psd.mixer.monochrome", 1.0);
                    let inputs = ["red", "green", "blue"];
                    for (index, input) in inputs.iter().enumerate() {
                        controls.set_number(
                            &owner,
                            &format!("psd.mixer.gray.{input}"),
                            mixer.rows[0][index] as f64,
                        );
                    }
                } else {
                    controls.set_number(&owner, "psd.mixer.monochrome", 0.0);
                    let outputs = ["red", "green", "blue"];
                    let inputs = ["red", "green", "blue"];
                    for (row_index, output) in outputs.iter().enumerate() {
                        for (column_index, input) in inputs.iter().enumerate() {
                            controls.set_number(
                                &owner,
                                &format!("psd.mixer.{output}.{input}"),
                                mixer.rows[row_index][column_index] as f64,
                            );
                        }
                    }
                }
                let mut adjustment =
                    Layer::new(id.clone(), source.name.clone(), LayerKind::Adjustment)
                        .with_depth(depth)
                        .with_adjustment_instance(instance_id);
                adjustment.visible = source.visible;
                adjustment.opacity = source.opacity.clamp(0.0, 1.0);
                adjustment.blend = source.blend.clone();
                adjustment.clipping = source.clipping;
                adjustment.lock_transparency = source.lock_transparency;
                if let Some(mask) = source.mask.as_ref() {
                    adjustment.has_mask = true;
                    adjustment.mask_disabled = mask.disabled;
                    adjustment.mask_inverted = mask.inverted;
                    let grid = tile_grid_from_mask(
                        mask.left,
                        mask.top,
                        mask.width,
                        mask.height,
                        &mask.pixels,
                    );
                    content.set_mask(id, Arc::new(grid));
                }
                layers.push(adjustment);
                continue;
            }
            if let Some(bw) = source.psd_black_white.as_ref().filter(|bw| !bw.use_tint) {
                let id = format!("l-{}", next_id);
                next_id += 1;
                let instance_id = format!("adj-{}", next_adjustment);
                next_adjustment += 1;
                applied_adjustments.push(AppliedAdjustment::new(
                    instance_id.clone(),
                    AdjustmentInfo::new(
                        "monochrome",
                        "Noir et blanc",
                        "Couleur",
                        "Noir et blanc PSD",
                    ),
                ));
                let owner = format!("adj:{instance_id}");
                let ranges = ["red", "yellow", "green", "cyan", "blue", "magenta"];
                for (index, range) in ranges.iter().enumerate() {
                    controls.set_number(
                        &owner,
                        &format!("psd.bw.{range}"),
                        bw.ranges[index] as f64,
                    );
                }
                let mut adjustment =
                    Layer::new(id.clone(), source.name.clone(), LayerKind::Adjustment)
                        .with_depth(depth)
                        .with_adjustment_instance(instance_id);
                adjustment.visible = source.visible;
                adjustment.opacity = source.opacity.clamp(0.0, 1.0);
                adjustment.blend = source.blend.clone();
                adjustment.clipping = source.clipping;
                adjustment.lock_transparency = source.lock_transparency;
                if let Some(mask) = source.mask.as_ref() {
                    adjustment.has_mask = true;
                    adjustment.mask_disabled = mask.disabled;
                    adjustment.mask_inverted = mask.inverted;
                    let grid = tile_grid_from_mask(
                        mask.left,
                        mask.top,
                        mask.width,
                        mask.height,
                        &mask.pixels,
                    );
                    content.set_mask(id, Arc::new(grid));
                }
                layers.push(adjustment);
                continue;
            }
            if let Some(vibrance) = source.psd_vibrance {
                let id = format!("l-{}", next_id);
                next_id += 1;
                let instance_id = format!("adj-{}", next_adjustment);
                next_adjustment += 1;
                applied_adjustments.push(AppliedAdjustment::new(
                    instance_id.clone(),
                    AdjustmentInfo::new("vibrance", "Vibrance", "Couleur", "Vibrance PSD"),
                ));
                let owner = format!("adj:{instance_id}");
                controls.set_number(&owner, "vibrance", vibrance.vibrance as f64);
                controls.set_number(&owner, "saturation", vibrance.saturation as f64);
                let mut adjustment =
                    Layer::new(id.clone(), source.name.clone(), LayerKind::Adjustment)
                        .with_depth(depth)
                        .with_adjustment_instance(instance_id);
                adjustment.visible = source.visible;
                adjustment.opacity = source.opacity.clamp(0.0, 1.0);
                adjustment.blend = source.blend.clone();
                adjustment.clipping = source.clipping;
                adjustment.lock_transparency = source.lock_transparency;
                if let Some(mask) = source.mask.as_ref() {
                    adjustment.has_mask = true;
                    adjustment.mask_disabled = mask.disabled;
                    adjustment.mask_inverted = mask.inverted;
                    let grid = tile_grid_from_mask(
                        mask.left,
                        mask.top,
                        mask.width,
                        mask.height,
                        &mask.pixels,
                    );
                    content.set_mask(id, Arc::new(grid));
                }
                layers.push(adjustment);
                continue;
            }
            if let Some(hsl) = source.psd_hsl.as_ref().filter(|hsl| !hsl.colorize) {
                let id = format!("l-{}", next_id);
                next_id += 1;
                let instance_id = format!("adj-{}", next_adjustment);
                next_adjustment += 1;
                applied_adjustments.push(AppliedAdjustment::new(
                    instance_id.clone(),
                    AdjustmentInfo::new(
                        "hsl",
                        "Teinte, saturation, luminance",
                        "Couleur",
                        "Teinte/Saturation PSD",
                    ),
                ));
                let owner = format!("adj:{instance_id}");
                let components = ["hue", "saturation", "luminance"];
                for (index, component) in components.iter().enumerate() {
                    controls.set_number(
                        &owner,
                        &format!("psd.hsl.master.{component}"),
                        hsl.master[index] as f64,
                    );
                }
                let bands = ["reds", "yellows", "greens", "cyans", "blues", "magentas"];
                for (band_index, band) in bands.iter().enumerate() {
                    for (index, component) in components.iter().enumerate() {
                        controls.set_number(
                            &owner,
                            &format!("psd.hsl.{band}.{component}"),
                            hsl.ranges[band_index][index] as f64,
                        );
                    }
                }
                let mut adjustment =
                    Layer::new(id.clone(), source.name.clone(), LayerKind::Adjustment)
                        .with_depth(depth)
                        .with_adjustment_instance(instance_id);
                adjustment.visible = source.visible;
                adjustment.opacity = source.opacity.clamp(0.0, 1.0);
                adjustment.blend = source.blend.clone();
                adjustment.clipping = source.clipping;
                adjustment.lock_transparency = source.lock_transparency;
                if let Some(mask) = source.mask.as_ref() {
                    adjustment.has_mask = true;
                    adjustment.mask_disabled = mask.disabled;
                    adjustment.mask_inverted = mask.inverted;
                    let grid = tile_grid_from_mask(
                        mask.left,
                        mask.top,
                        mask.width,
                        mask.height,
                        &mask.pixels,
                    );
                    content.set_mask(id, Arc::new(grid));
                }
                layers.push(adjustment);
                continue;
            }
            if let Some(curves) = source.psd_curves.as_ref() {
                let id = format!("l-{}", next_id);
                next_id += 1;
                let instance_id = format!("adj-{}", next_adjustment);
                next_adjustment += 1;
                applied_adjustments.push(AppliedAdjustment::new(
                    instance_id.clone(),
                    AdjustmentInfo::new("curves", "Courbes", "Lumière et couleur", "Courbes PSD"),
                ));
                let owner = format!("adj:{instance_id}");
                let channels = ["rgb", "red", "green", "blue"];
                for (channel_index, channel) in channels.iter().enumerate() {
                    for (point_index, (x, y)) in curves.channels[channel_index].iter().enumerate() {
                        controls.set_number(
                            &owner,
                            &format!("psd.curves.{channel}.{point_index}.x"),
                            *x as f64,
                        );
                        controls.set_number(
                            &owner,
                            &format!("psd.curves.{channel}.{point_index}.y"),
                            *y as f64,
                        );
                    }
                }
                let mut adjustment =
                    Layer::new(id.clone(), source.name.clone(), LayerKind::Adjustment)
                        .with_depth(depth)
                        .with_adjustment_instance(instance_id);
                adjustment.visible = source.visible;
                adjustment.opacity = source.opacity.clamp(0.0, 1.0);
                adjustment.blend = source.blend.clone();
                adjustment.clipping = source.clipping;
                adjustment.lock_transparency = source.lock_transparency;
                if let Some(mask) = source.mask.as_ref() {
                    adjustment.has_mask = true;
                    adjustment.mask_disabled = mask.disabled;
                    adjustment.mask_inverted = mask.inverted;
                    let grid = tile_grid_from_mask(
                        mask.left,
                        mask.top,
                        mask.width,
                        mask.height,
                        &mask.pixels,
                    );
                    content.set_mask(id, Arc::new(grid));
                }
                layers.push(adjustment);
                continue;
            }
            if let Some(balance) = source.psd_color_balance.as_ref() {
                let id = format!("l-{}", next_id);
                next_id += 1;
                let instance_id = format!("adj-{}", next_adjustment);
                next_adjustment += 1;
                applied_adjustments.push(AppliedAdjustment::new(
                    instance_id.clone(),
                    AdjustmentInfo::new(
                        "colorBalance",
                        "Étalonnage",
                        "Couleur",
                        "Balance couleur PSD",
                    ),
                ));
                let owner = format!("adj:{instance_id}");
                let range_names = ["shadows", "midtones", "highlights"];
                let component_names = ["cyanRed", "magentaGreen", "yellowBlue"];
                for (range_index, range_name) in range_names.iter().enumerate() {
                    for (component_index, component_name) in component_names.iter().enumerate() {
                        controls.set_number(
                            &owner,
                            &format!("psd.colorBalance.{range_name}.{component_name}"),
                            balance.ranges[range_index][component_index] as f64,
                        );
                    }
                }
                controls.set_number(
                    &owner,
                    "psd.colorBalance.preserveLuminosity",
                    if balance.preserve_luminosity {
                        1.0
                    } else {
                        0.0
                    },
                );
                let mut adjustment =
                    Layer::new(id.clone(), source.name.clone(), LayerKind::Adjustment)
                        .with_depth(depth)
                        .with_adjustment_instance(instance_id);
                adjustment.visible = source.visible;
                adjustment.opacity = source.opacity.clamp(0.0, 1.0);
                adjustment.blend = source.blend.clone();
                adjustment.clipping = source.clipping;
                adjustment.lock_transparency = source.lock_transparency;
                if let Some(mask) = source.mask.as_ref() {
                    adjustment.has_mask = true;
                    adjustment.mask_disabled = mask.disabled;
                    adjustment.mask_inverted = mask.inverted;
                    let grid = tile_grid_from_mask(
                        mask.left,
                        mask.top,
                        mask.width,
                        mask.height,
                        &mask.pixels,
                    );
                    content.set_mask(id, Arc::new(grid));
                }
                layers.push(adjustment);
                continue;
            }
            if let Some(levels) = source.psd_levels {
                let id = format!("l-{}", next_id);
                next_id += 1;
                let instance_id = format!("adj-{}", next_adjustment);
                next_adjustment += 1;
                applied_adjustments.push(AppliedAdjustment::new(
                    instance_id.clone(),
                    AdjustmentInfo::new(
                        "levels",
                        "Niveaux",
                        "Lumière et couleur",
                        "Niveaux PSD par canal",
                    ),
                ));
                let owner = format!("adj:{instance_id}");
                for (channel_index, channel_name) in
                    ["rgb", "red", "green", "blue"].iter().enumerate()
                {
                    let params = [
                        ("inBlack", levels[channel_index][0]),
                        ("inWhite", levels[channel_index][1]),
                        ("gamma", levels[channel_index][2]),
                        ("outBlack", levels[channel_index][3]),
                        ("outWhite", levels[channel_index][4]),
                    ];
                    for (param_name, value) in params {
                        controls.set_number(
                            &owner,
                            &format!("psd.levels.{channel_name}.{param_name}"),
                            value as f64,
                        );
                    }
                }
                let mut adjustment =
                    Layer::new(id.clone(), source.name.clone(), LayerKind::Adjustment)
                        .with_depth(depth)
                        .with_adjustment_instance(instance_id);
                adjustment.visible = source.visible;
                adjustment.opacity = source.opacity.clamp(0.0, 1.0);
                adjustment.blend = source.blend.clone();
                adjustment.clipping = source.clipping;
                adjustment.lock_transparency = source.lock_transparency;
                if let Some(mask) = source.mask.as_ref() {
                    adjustment.has_mask = true;
                    adjustment.mask_disabled = mask.disabled;
                    adjustment.mask_inverted = mask.inverted;
                    let grid = tile_grid_from_mask(
                        mask.left,
                        mask.top,
                        mask.width,
                        mask.height,
                        &mask.pixels,
                    );
                    content.set_mask(id, Arc::new(grid));
                }
                layers.push(adjustment);
                continue;
            }
            if is_invert_adjustment(source) {
                let id = format!("l-{}", next_id);
                next_id += 1;
                let instance_id = format!("adj-{}", next_adjustment);
                next_adjustment += 1;
                applied_adjustments.push(AppliedAdjustment::new(
                    instance_id.clone(),
                    AdjustmentInfo::new("invert", "Inversion", "Couleur", "Inversion RVB"),
                ));
                let mut adjustment =
                    Layer::new(id.clone(), source.name.clone(), LayerKind::Adjustment)
                        .with_depth(depth)
                        .with_adjustment_instance(instance_id);
                adjustment.visible = source.visible;
                adjustment.opacity = source.opacity.clamp(0.0, 1.0);
                adjustment.blend = source.blend.clone();
                adjustment.clipping = source.clipping;
                adjustment.lock_transparency = source.lock_transparency;
                if let Some(mask) = source.mask.as_ref() {
                    adjustment.has_mask = true;
                    adjustment.mask_disabled = mask.disabled;
                    adjustment.mask_inverted = mask.inverted;
                    let grid = tile_grid_from_mask(
                        mask.left,
                        mask.top,
                        mask.width,
                        mask.height,
                        &mask.pixels,
                    );
                    content.set_mask(id, Arc::new(grid));
                }
                layers.push(adjustment);
                continue;
            }
            if let Some(fill) = source
                .psd_gradient_fill
                .as_ref()
                .and_then(|gradient| psd_gradient_fill_value(gradient, psd, source))
            {
                let id = format!("l-{}", next_id);
                next_id += 1;
                let mut fill_layer = Layer::new(id.clone(), source.name.clone(), LayerKind::Fill)
                    .with_depth(depth)
                    .with_fill(fill);
                fill_layer.visible = source.visible;
                fill_layer.opacity = source.opacity.clamp(0.0, 1.0);
                fill_layer.blend = source.blend.clone();
                fill_layer.clipping = source.clipping;
                fill_layer.lock_transparency = source.lock_transparency;
                if let Some(mask) = source.mask.as_ref() {
                    fill_layer.has_mask = true;
                    fill_layer.mask_disabled = mask.disabled;
                    fill_layer.mask_inverted = mask.inverted;
                    let grid = tile_grid_from_mask(
                        mask.left,
                        mask.top,
                        mask.width,
                        mask.height,
                        &mask.pixels,
                    );
                    content.set_mask(id, Arc::new(grid));
                }
                layers.push(fill_layer);
                continue;
            }
            if let Some([red, green, blue, alpha]) = source.solid_fill {
                let id = format!("l-{}", next_id);
                next_id += 1;
                let mut fill_layer = Layer::new(id.clone(), source.name.clone(), LayerKind::Fill)
                    .with_depth(depth)
                    .with_fill(Fill::Solid(Rgba8::new(red, green, blue, alpha)));
                fill_layer.visible = source.visible;
                fill_layer.opacity = source.opacity.clamp(0.0, 1.0);
                fill_layer.blend = source.blend.clone();
                fill_layer.clipping = source.clipping;
                fill_layer.lock_transparency = source.lock_transparency;
                if let Some(mask) = source.mask.as_ref() {
                    fill_layer.has_mask = true;
                    fill_layer.mask_disabled = mask.disabled;
                    fill_layer.mask_inverted = mask.inverted;
                    let grid = tile_grid_from_mask(
                        mask.left,
                        mask.top,
                        mask.width,
                        mask.height,
                        &mask.pixels,
                    );
                    content.set_mask(id, Arc::new(grid));
                }
                layers.push(fill_layer);
                continue;
            }
            let id = format!("l-{}", next_id);
            next_id += 1;
            let (layer, grid, mask) = raster_layer_from_psd(id.clone(), source, depth);
            content.set_raster(id.clone(), Arc::new(grid));
            if let Some(mask) = mask {
                content.set_mask(id, Arc::new(mask));
            }
            layers.push(layer);
        }
    }

    let selected_layer = layers
        .iter()
        .find(|layer| layer.kind != LayerKind::Group)
        .or_else(|| layers.first())
        .map(|layer| layer.id.clone());

    SessionArchive {
        schema_version: 1,
        document: Some(document),
        layers,
        selected_layer,
        content,
        applied_adjustments,
        controls,
        source_width: psd.width,
        source_height: psd.height,
        crop: None,
        selection: None,
        preview_bypass: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_psd(layers: Vec<PsdLayer>, composite: Vec<u8>) -> PsdFile {
        PsdFile {
            version: 1,
            channels: 3,
            color_mode: 3,
            bit_depth: 8,
            width: 2,
            height: 1,
            layers,
            composite,
            icc_profile: None,
            resolution: 72.0,
            resources: Vec::new(),
        }
    }

    #[test]
    fn calque_texte_sans_pixels_declenche_le_fallback_composite() {
        let mut text = PsdLayer::new("Titre", 2, 1, vec![0u8; 8]);
        text.features.push("texte".to_string());
        let opaque = PsdLayer::new("Fond", 2, 1, vec![200, 10, 20, 255, 30, 40, 50, 255]);
        let composite = vec![200, 10, 20, 255, 30, 40, 50, 255];
        let psd = base_psd(vec![text, opaque], composite);
        assert!(should_use_composite(&psd));
        let report = build_report(&psd, "texte.psd", PsdImportPolicy::Automatic, true);
        assert!(report.composite_used);
        assert!(report.issues.iter().any(|issue| {
            issue.feature == "image_fusionnée"
                && issue.message.contains("texte/vecteur/réglage/effets")
        }));
        let archive = build_archive(&psd, "texte.psd");
        assert_eq!(archive.layers.len(), 1);
        assert_eq!(archive.layers[0].name, "Image fusionnée");
    }

    #[test]
    fn calque_texte_avec_pixels_reste_en_calques_et_signale() {
        let mut text = PsdLayer::new("Titre", 2, 1, vec![220, 100, 50, 255, 0, 0, 0, 0]);
        text.features.push("texte".to_string());
        let composite = vec![220, 100, 50, 255, 0, 0, 0, 255];
        let psd = base_psd(vec![text], composite);
        assert!(!should_use_composite(&psd));
        let report = build_report(&psd, "texte.psd", PsdImportPolicy::Automatic, true);
        assert!(!report.composite_used);
        assert!(report
            .issues
            .iter()
            .any(|issue| issue.feature == "texte" && issue.action == "converted_destructive"));
        let archive = build_archive(&psd, "texte.psd");
        assert_eq!(archive.layers.len(), 1);
        assert_eq!(archive.layers[0].name, "Titre");
    }

    #[test]
    fn calque_texte_masque_sans_pixels_ne_force_pas_le_fallback() {
        let mut text = PsdLayer::new("Titre masqué", 2, 1, vec![0u8; 8]);
        text.features.push("texte".to_string());
        text.visible = false;
        let opaque = PsdLayer::new("Fond", 2, 1, vec![200, 10, 20, 255, 30, 40, 50, 255]);
        let psd = base_psd(vec![text, opaque], vec![200, 10, 20, 255, 30, 40, 50, 255]);
        assert!(!should_use_composite(&psd));
    }

    #[test]
    fn composite_noir_opaque_compte_comme_contenu() {
        let mut text = PsdLayer::new("Titre", 2, 1, vec![0u8; 8]);
        text.features.push("texte".to_string());
        let psd = base_psd(vec![text], vec![0, 0, 0, 255, 0, 0, 0, 255]);
        assert!(should_use_composite(&psd));
    }
}
