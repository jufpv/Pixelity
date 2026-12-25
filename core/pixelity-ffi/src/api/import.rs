//! Import de documents et de calques : SVG, images décodées et transformations.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use pixelity_app::SessionArchive;
use pixelity_core::{
    Affine, ContentMap, ControlStore, Document, Fill, Layer, LayerKind, Rect, Rgba8, TileGrid,
    Vec2, VectorData,
};
use pixelity_io::DecodedImage;

use super::dto::PixelityError;

/// Vrai si les octets ressemblent à un document SVG (même sans extension).
pub(super) fn looks_like_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(4096)];
    let text = String::from_utf8_lossy(head);
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let lower = text.to_ascii_lowercase();
    (lower.starts_with("<svg") || lower.starts_with("<?xml") || lower.starts_with("<!doctype"))
        && lower.contains("<svg")
}

/// Nom de calque dérivé du nom de fichier, sans extension.
pub(super) fn imported_layer_name(file_name: &str, fallback: &str) -> String {
    Path::new(file_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(str::trim)
        .filter(|stem| !stem.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

pub(super) fn imported_point(point: Vec2, affine: Affine) -> Vec2 {
    let (x, y) = affine.apply(point.x, point.y);
    Vec2::new(x, y)
}

pub(super) fn transform_imported_fill(fill: &mut Fill, affine: Affine, scale: f32) {
    match fill {
        Fill::Solid(_) => {}
        Fill::LinearGradient { start, end, .. } => {
            *start = imported_point(*start, affine);
            *end = imported_point(*end, affine);
        }
        Fill::RadialGradient { center, radius, .. } => {
            *center = imported_point(*center, affine);
            *radius *= scale;
        }
    }
}

pub(super) fn transform_imported_vector(data: &mut VectorData, affine: Affine, scale: f32) {
    let axis_aligned_scale =
        affine.b.abs() <= 1e-6 && affine.c.abs() <= 1e-6 && affine.a > 0.0 && affine.d > 0.0;
    if let Some(shape) = data.shape.as_mut() {
        if axis_aligned_scale {
            let rect = shape.rect;
            let left = imported_point(Vec2::new(rect.x as f32, rect.y as f32), affine);
            let right =
                imported_point(Vec2::new(rect.right() as f32, rect.bottom() as f32), affine);
            shape.rect = Rect::new(
                left.x.round() as i32,
                left.y.round() as i32,
                (right.x - left.x).round().max(1.0) as i32,
                (right.y - left.y).round().max(1.0) as i32,
            );
            shape.corner_radius *= scale;
        } else {
            if data.path.subpaths.is_empty() {
                data.path = shape.to_path();
            }
            data.shape = None;
        }
    }
    data.path = data.path.clone().transformed(affine);
    if let Some(fill) = data.fill.as_mut() {
        transform_imported_fill(fill, affine, scale);
    }
    if let Some(stroke) = data.stroke.as_mut() {
        stroke.width *= scale;
        for dash in &mut stroke.dash {
            *dash *= scale;
        }
        if let Some(gradient) = stroke.gradient.as_mut() {
            transform_imported_fill(gradient, affine, scale);
        }
    }
    data.normalize_geometry();
}

/// Facteur et translation pour centrer un contenu dans le document courant.
pub(super) fn fit_transform(
    doc_width: f32,
    doc_height: f32,
    width: f32,
    height: f32,
) -> (f32, f32, f32) {
    if !doc_width.is_finite()
        || !doc_height.is_finite()
        || !width.is_finite()
        || !height.is_finite()
        || doc_width <= 0.0
        || doc_height <= 0.0
        || width <= 0.0
        || height <= 0.0
    {
        return (1.0, 0.0, 0.0);
    }
    let scale = (doc_width / width)
        .min(doc_height / height)
        .clamp(f32::EPSILON, 1.0);
    let tx = (doc_width - width * scale) * 0.5;
    let ty = (doc_height - height * scale) * 0.5;
    (scale, tx, ty)
}

/// Construit un nouveau document vectoriel depuis un SVG, avec les mêmes
/// règles d'import que l'ajout de calque (regroupement des styles multiples,
/// dégradés résolus, ordre d'empilement du fond vers le premier plan).
pub(super) fn archive_from_svg(
    bytes: &[u8],
    file_name: &str,
) -> Result<SessionArchive, PixelityError> {
    let imported = pixelity_io::parse_svg(bytes).map_err(PixelityError::from)?;
    let width = imported.width.ceil().clamp(1.0, 32768.0) as u32;
    let height = imported.height.ceil().clamp(1.0, 32768.0) as u32;
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(str::trim)
        .filter(|stem| !stem.is_empty())
        .unwrap_or("document")
        .to_string();
    let layer_base = imported_layer_name(file_name, "SVG");
    let document = Document {
        name: stem,
        width,
        height,
        resolution: 72.0,
        color_space: "sRGB".to_string(),
        bit_depth: 8,
        icc_profile: None,
        dirty: false,
        seed: 1,
    };
    let mut layers = Vec::new();
    let layer_count = imported.layers.len();
    let selected_layer = if layer_count == 1 {
        let layer = imported.layers.into_iter().next().expect("un calque SVG");
        let id = "l-1".to_string();
        layers.push(
            Layer::new(id.clone(), layer_base, LayerKind::Vector)
                .with_subtitle("Vecteur")
                .with_vector(layer.data),
        );
        Some(id)
    } else {
        let group_id = "l-1".to_string();
        layers.push(Layer::new(group_id.clone(), layer_base, LayerKind::Group));
        let mut name_counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut top_child = None;
        for (next_id, layer) in (2u32..).zip(imported.layers.into_iter().rev()) {
            let base = layer.name.trim();
            let base = if base.is_empty() { "Tracé" } else { base };
            let count = name_counts.entry(base.to_string()).or_insert(0);
            *count += 1;
            let child_name = if *count == 1 {
                base.to_string()
            } else {
                format!("{base} {count}")
            };
            let id = format!("l-{next_id}");
            if top_child.is_none() {
                top_child = Some(id.clone());
            }
            layers.push(
                Layer::new(id, child_name, LayerKind::Vector)
                    .with_subtitle("Vecteur")
                    .with_vector(layer.data)
                    .with_depth(1),
            );
        }
        top_child.or(Some(group_id))
    };
    Ok(SessionArchive {
        schema_version: 1,
        document: Some(document),
        layers,
        selected_layer,
        content: ContentMap::new(),
        applied_adjustments: Vec::new(),
        controls: ControlStore::new(),
        source_width: width,
        source_height: height,
        crop: None,
        selection: None,
        preview_bypass: false,
    })
}

/// Construit une archive de document depuis une image décodée (import M6).
pub(super) fn archive_from_decoded(
    decoded: DecodedImage,
    file_name: &str,
) -> Result<SessionArchive, PixelityError> {
    let DecodedImage {
        width,
        height,
        pixels,
        metadata,
    } = decoded;
    let mut pixels = pixels;
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels_count| pixels_count.checked_mul(4))
        .ok_or_else(|| PixelityError {
            code: "invalid_image".to_string(),
            message: "Dimensions d'image décodée invalides.".to_string(),
            detail: None,
        })?;
    if width == 0 || height == 0 || pixels.len() != expected {
        return Err(PixelityError {
            code: "invalid_image".to_string(),
            message: "Dimensions ou pixels décodés incohérents.".to_string(),
            detail: None,
        });
    }
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(str::trim)
        .filter(|stem| !stem.is_empty())
        .unwrap_or("document")
        .to_string();
    let resolution = metadata
        .resolution_dpi
        .filter(|dpi| dpi.is_finite() && *dpi > 0.0)
        .unwrap_or(72.0);
    let unknown_color_space = metadata.color_space.is_none();
    let mut color_space = metadata
        .color_space
        .filter(|profile| !profile.trim().is_empty())
        .unwrap_or_else(|| "sRGB".to_string());
    // Un ICC arbitraire non reconnu dans le catalogue est converti vers sRGB
    // via lcms2 ; le profil brut reste conservé pour les métadonnées et les
    // futurs exports PSD. Un ICC invalide laisse les pixels intacts.
    if unknown_color_space {
        if let Some(icc) = metadata.icc_profile.as_deref() {
            if let Ok(converted) =
                pixelity_color::convert_icc_rgba8(&pixels, icc, pixelity_color::ColorProfile::Srgb)
            {
                pixels = converted;
                color_space = "sRGB".to_string();
            }
        }
    }
    let document = Document {
        name: stem,
        width,
        height,
        resolution,
        color_space,
        bit_depth: 8,
        icc_profile: metadata.icc_profile,
        dirty: false,
        seed: 1,
    };
    let layer = Layer::new("l-1", "Image", LayerKind::Raster)
        .with_subtitle(format!("{width} × {height} px"));
    let grid = TileGrid::from_fn(width, height, |x, y| {
        let offset = ((y as usize) * width as usize + x as usize) * 4;
        Rgba8::new(
            pixels[offset],
            pixels[offset + 1],
            pixels[offset + 2],
            pixels[offset + 3],
        )
    });
    let mut content = ContentMap::new();
    content.set_raster("l-1", Arc::new(grid));
    Ok(SessionArchive {
        schema_version: 1,
        document: Some(document),
        layers: vec![layer],
        selected_layer: Some("l-1".to_string()),
        content,
        applied_adjustments: Vec::new(),
        controls: ControlStore::new(),
        source_width: width,
        source_height: height,
        crop: None,
        selection: None,
        preview_bypass: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelity_color::{icc_bytes, ColorProfile};
    use pixelity_io::{ImageFormat, ImageMetadata};

    fn decoded(pixels: Vec<u8>, color_space: Option<&str>, icc: Option<Vec<u8>>) -> DecodedImage {
        DecodedImage {
            width: 2,
            height: 1,
            pixels,
            metadata: ImageMetadata {
                format: ImageFormat::Png,
                width: 2,
                height: 1,
                orientation: 1,
                resolution_dpi: Some(72.0),
                color_space: color_space.map(str::to_string),
                icc_profile: icc,
                exif: Vec::new(),
            },
        }
    }

    #[test]
    fn icc_arbitraire_converti_vers_srgb_a_l_import() {
        let p3 = icc_bytes(ColorProfile::DisplayP3).expect("ICC P3");
        let source = vec![200, 40, 80, 255, 10, 20, 30, 0];
        let archive =
            archive_from_decoded(decoded(source.clone(), None, Some(p3.clone())), "p3.png")
                .expect("archive");
        let document = archive.document.expect("document");
        assert_eq!(document.color_space, "sRGB");
        assert_eq!(document.icc_profile, Some(p3.clone()));
        let expected =
            pixelity_color::convert_rgba8(&source, ColorProfile::DisplayP3, ColorProfile::Srgb)
                .expect("conversion de référence");
        let grid = archive.content.tiles("l-1").expect("grille");
        let actual = [
            grid.get(0, 0).r,
            grid.get(0, 0).g,
            grid.get(0, 0).b,
            grid.get(0, 0).a,
            grid.get(1, 0).r,
            grid.get(1, 0).g,
            grid.get(1, 0).b,
            grid.get(1, 0).a,
        ];
        assert_eq!(actual.to_vec(), expected);
        assert_eq!(actual[7], 0, "pixel transparent inchangé");
    }

    #[test]
    fn icc_invalide_laisse_les_pixels_intacts() {
        let source = vec![12, 34, 56, 255, 78, 90, 123, 128];
        let archive = archive_from_decoded(
            decoded(source.clone(), None, Some(vec![0, 1, 2, 3, 255])),
            "brut.png",
        )
        .expect("archive");
        let document = archive.document.expect("document");
        assert_eq!(document.color_space, "sRGB");
        assert_eq!(document.icc_profile, Some(vec![0, 1, 2, 3, 255]));
        let grid = archive.content.tiles("l-1").expect("grille");
        assert_eq!(
            [
                grid.get(0, 0).r,
                grid.get(0, 0).g,
                grid.get(0, 0).b,
                grid.get(0, 0).a
            ],
            [12, 34, 56, 255]
        );
    }
}
