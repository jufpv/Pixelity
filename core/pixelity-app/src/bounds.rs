//! Bornes et couleurs dérivées des modèles de calque (marges, texte, fonds).
//!
//! Fonctions pures partagées par les commandes de session pour calculer les
//! régions sales et matérialiser les fonds de nouveau document.

use pixelity_core::{Layer, LayerStyle, Rect, Rgba8, TextData};

/// Marge visuelle ajoutée par les contours et ombres d'un style de calque.
pub(crate) fn layer_style_extent(style: Option<&LayerStyle>) -> i32 {
    let Some(style) = style else {
        return 0;
    };
    let mut margin = 0.0f32;
    if let Some(stroke) = &style.stroke {
        margin = margin.max(stroke.width.abs());
    }
    for shadow in &style.shadows {
        let reach = shadow.offset_x.abs().max(shadow.offset_y.abs())
            + shadow.spread.abs()
            + shadow.blur.abs() * 2.0;
        margin = margin.max(reach);
    }
    if margin.is_finite() {
        margin.ceil() as i32
    } else {
        0
    }
}

/// Étend une région source d'une marge (effets à halo, ombres de style).
/// Marge visuelle (en pixels locaux) d'un calque pour la dirty-rect : contour
/// du tracé, contour de style, ombres et effets débordent de la géométrie nue.
pub(crate) fn layer_visual_margin(layer: &Layer) -> i32 {
    let mut margin = 0.0f32;
    if let Some(vector) = layer.vector.as_ref() {
        if let Some(stroke) = vector.stroke.as_ref() {
            if stroke.width.is_finite() && stroke.width > 0.0 {
                margin = margin.max(stroke.width * 0.5 + 1.0);
            }
        }
    }
    if let Some(style) = layer.styles.as_ref() {
        if let Some(stroke) = style.stroke.as_ref() {
            if stroke.width.is_finite() && stroke.width > 0.0 {
                margin = margin.max(stroke.width + 1.0);
            }
        }
        for shadow in &style.shadows {
            let offset = shadow.offset_x.abs().max(shadow.offset_y.abs());
            margin = margin.max(offset + shadow.blur + shadow.spread + 1.0);
        }
    }
    if !margin.is_finite() || margin <= 0.0 {
        0
    } else {
        margin.ceil() as i32
    }
}

pub(crate) fn expand_source_rect(rect: Rect, margin: i32) -> Rect {
    if rect.is_empty() || margin <= 0 {
        rect
    } else {
        Rect::new(
            rect.x - margin,
            rect.y - margin,
            rect.width + margin * 2,
            rect.height + margin * 2,
        )
    }
}

/// Estimation déterministe de la boîte d'un bloc texte, sans dépendre du
/// moteur de rendu (les métriques exactes restent fournies par
/// `pixelity-render-cpu`). Un texte vide a une taille nulle.
pub(crate) fn text_approx_bounds(text: &TextData) -> Rect {
    if text.content.is_empty() {
        return Rect::empty();
    }
    let lines: Vec<&str> = text.content.lines().collect();
    let line_count = lines.len().max(1) as f32;
    let max_chars = lines
        .iter()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0)
        .max(1) as f32;
    let font_size = if text.font_size.is_finite() {
        text.font_size.max(0.0)
    } else {
        0.0
    };
    if font_size <= 0.0 {
        return Rect::empty();
    }
    let tracking = if text.tracking.is_finite() {
        text.tracking
    } else {
        0.0
    };
    let line_height = if text.line_height.is_finite() {
        text.line_height.max(0.1)
    } else {
        1.2
    };
    let estimated_width = text
        .max_width
        .filter(|width| width.is_finite() && *width > 0.0)
        .unwrap_or(max_chars * font_size * 0.55 + (max_chars - 1.0) * tracking * font_size);
    let estimated_height = line_count * font_size * line_height;
    let x = if text.position.x.is_finite() {
        text.position.x.floor() as i32
    } else {
        0
    };
    let y = if text.position.y.is_finite() {
        text.position.y.floor() as i32
    } else {
        0
    };
    Rect::new(
        x,
        y,
        estimated_width.ceil().max(0.0) as i32,
        estimated_height.ceil().max(0.0) as i32,
    )
}

/// Convertit une couleur ARGB numérique (`0xAARRGGBB`) en pixel domaine.
pub(crate) fn argb_to_rgba(value: f64) -> Rgba8 {
    let argb = if value.is_finite() && value >= 0.0 {
        (value.round() as u64 & 0xFFFF_FFFF) as u32
    } else {
        0xFF00_0000
    };
    Rgba8::new(
        ((argb >> 16) & 0xFF) as u8,
        ((argb >> 8) & 0xFF) as u8,
        (argb & 0xFF) as u8,
        ((argb >> 24) & 0xFF) as u8,
    )
}

/// Couleur de remplissage initiale du calque unique d'un nouveau document.
///
/// `Transparent` laisse le calque vide (le canevas affiche le damier) ; les
/// fonds opaques sont matérialisés dans les pixels du calque pour être
/// immédiatement visibles, exportables et déplaçables avec Disposition.
pub(crate) fn background_fill_color(label: &str) -> Option<Rgba8> {
    let normalized = label.trim().to_lowercase();
    match normalized.as_str() {
        "" | "transparent" => None,
        "blanc" | "white" => Some(Rgba8::new(255, 255, 255, 255)),
        "noir" | "black" => Some(Rgba8::new(0, 0, 0, 255)),
        "couleur personnalisée" | "couleur personnalisee" | "custom" => {
            Some(Rgba8::new(255, 255, 255, 255))
        }
        value if value.starts_with('#') => {
            let hex = value.trim_start_matches('#');
            if hex.len() == 6 {
                let rgb = u32::from_str_radix(hex, 16).ok()?;
                Some(Rgba8::new(
                    ((rgb >> 16) & 0xFF) as u8,
                    ((rgb >> 8) & 0xFF) as u8,
                    (rgb & 0xFF) as u8,
                    255,
                ))
            } else if hex.len() == 8 {
                let rgba = u32::from_str_radix(hex, 16).ok()?;
                Some(Rgba8::new(
                    ((rgba >> 24) & 0xFF) as u8,
                    ((rgba >> 16) & 0xFF) as u8,
                    ((rgba >> 8) & 0xFF) as u8,
                    (rgba & 0xFF) as u8,
                ))
            } else {
                None
            }
        }
        _ => Some(Rgba8::new(255, 255, 255, 255)),
    }
}
