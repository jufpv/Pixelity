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
    AdjustmentInfo, AppliedAdjustment, ContentMap, ControlStore, Document, Fill, Layer, LayerKind,
    Rect, Rgba8, TileGrid,
};

use crate::IoResult;

use super::reader::read_psd;
use super::{
    PsdFile, PsdImportIssue, PsdImportOptions, PsdImportPolicy, PsdImportReport, PsdImportResult,
    PsdLayer, PsdSectionDivider,
};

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
                || is_invert_adjustment(layer)
                || is_levels_adjustment(layer)
                || is_color_balance_adjustment(layer))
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
            && !(feature == "réglage Inversion" && is_invert_adjustment(layer))
            && !(feature == "réglage Niveaux" && is_levels_adjustment(layer))
            && !(feature == "réglage Balance couleur" && is_color_balance_adjustment(layer))
    });
    has_native_feature
        && !layer_has_pixels(layer)
        && layer.solid_fill.is_none()
        && !is_invert_adjustment(layer)
        && !is_levels_adjustment(layer)
        && !is_color_balance_adjustment(layer)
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
            if feature == "réglage Inversion" && is_invert_adjustment(layer) {
                continue;
            }
            if feature == "réglage Niveaux" && is_levels_adjustment(layer) {
                continue;
            }
            if feature == "réglage Balance couleur" && is_color_balance_adjustment(layer) {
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
