//! Export SVG du document courant : calques vectoriels (tracés, formes,
//! remplissages et contours unis ou dégradés), calques texte et calques raster
//! incorporés en PNG base64.

use std::collections::HashMap;
use std::fmt::Write as _;

use pixelity_app::SessionArchive;
use pixelity_core::{
    layer_frame_in, Affine, Fill, FillRule, GradientStop, Layer, LayerKind, LineCap, LineJoin,
    PathStroke, Rgba8, TextAlign, TileGrid, VectorData,
};

use crate::{encode_image, EncodeOptions, ImageFormat, IoError, IoResult};

struct SvgWriter {
    defs: String,
    gradient_count: usize,
    mask_count: usize,
    clip_count: usize,
}

impl SvgWriter {
    fn new() -> Self {
        Self {
            defs: String::new(),
            gradient_count: 0,
            mask_count: 0,
            clip_count: 0,
        }
    }

    /// Ajoute un `<clipPath>` couvrant le tracé du masque vectoriel et renvoie
    /// son identifiant. Le repère est celui du calque (`userSpaceOnUse`), donc
    /// aligné sur le contenu avant transformation du calque.
    fn add_clip_path(&mut self, mask: &VectorData) -> String {
        let id = format!("clip{}", self.clip_count + 1);
        self.clip_count += 1;
        let resolved = mask.resolved_path();
        let d = vector_path_data(&resolved);
        let rule = if mask.fill_rule == FillRule::EvenOdd {
            " clip-rule=\"evenodd\""
        } else {
            ""
        };
        let _ = write!(
            self.defs,
            "<clipPath id=\"{id}\" clipPathUnits=\"userSpaceOnUse\"><path d=\"{d}\"{rule}/></clipPath>"
        );
        id
    }

    /// Ajoute un `<mask>` pour un masque vectoriel avec densité ou inversion.
    ///
    /// - Non inversé : fond gris `1 − densité`, tracé blanc (couverture brute),
    ///   ce qui donne `1 − d + d × couverture` comme le rendu.
    /// - Inversé : fond blanc, tracé noir d'opacité `densité`, soit
    ///   `1 − d × couverture`.
    fn add_vector_mask_def(
        &mut self,
        mask: &VectorData,
        density: f32,
        inverted: bool,
        width: u32,
        height: u32,
    ) -> String {
        let id = format!("mask{}", self.mask_count + 1);
        self.mask_count += 1;
        let resolved = mask.resolved_path();
        let d = vector_path_data(&resolved);
        let rule = if mask.fill_rule == FillRule::EvenOdd {
            " fill-rule=\"evenodd\""
        } else {
            ""
        };
        let _ = write!(
            self.defs,
            "<mask id=\"{id}\" maskUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\">"
        );
        if inverted {
            let _ = write!(
                self.defs,
                "<rect x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" fill=\"#ffffff\"/>"
            );
            let _ = write!(
                self.defs,
                "<path d=\"{d}\" fill=\"#000000\" fill-opacity=\"{}\"{rule}/>",
                num(density)
            );
        } else {
            let _ = write!(
                self.defs,
                "<rect x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" fill=\"{}\"/>",
                gray_hex(1.0 - density)
            );
            let _ = write!(self.defs, "<path d=\"{d}\" fill=\"#ffffff\"{rule}/>");
        }
        self.defs.push_str("</mask>");
        id
    }

    /// Ajoute un `<mask>` bitmap (image PNG base64) et renvoie son identifiant.
    ///
    /// Le PNG est un voile blanc (non inversé) ou noir (inversé) dont le canal
    /// alpha porte la couverture du masque. Un fond gris/blanc complète la
    /// formule PSD densité/inversion. `clip_id` éventuel restreint l'image au
    /// masque vectoriel (produit bitmap × vectoriel).
    #[allow(clippy::too_many_arguments)]
    fn add_bitmap_mask_def(
        &mut self,
        grid: &TileGrid,
        density: f32,
        inverted: bool,
        width: u32,
        height: u32,
        clip_id: Option<&str>,
    ) -> Option<String> {
        let png = if grid.width() > 0 && grid.height() > 0 {
            encode_mask_png(grid, density, inverted).ok()
        } else {
            None
        };
        let id = format!("mask{}", self.mask_count + 1);
        self.mask_count += 1;
        let _ = write!(
            self.defs,
            "<mask id=\"{id}\" maskUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\">"
        );
        if inverted {
            let _ = write!(
                self.defs,
                "<rect x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" fill=\"#ffffff\"/>"
            );
        } else if density < 1.0 {
            let _ = write!(
                self.defs,
                "<rect x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" fill=\"{}\"/>",
                gray_hex(1.0 - density)
            );
        }
        if let Some(clip_id) = clip_id {
            let _ = write!(self.defs, "<g clip-path=\"url(#{clip_id})\">");
        }
        if let Some(png) = png {
            let _ = write!(
                self.defs,
                "<image x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" href=\"data:image/png;base64,{}\"/>",
                grid.width(),
                grid.height(),
                base64_encode(&png)
            );
        }
        if clip_id.is_some() {
            self.defs.push_str("</g>");
        }
        self.defs.push_str("</mask>");
        Some(id)
    }

    fn add_gradient(&mut self, fill: &Fill) -> Option<String> {
        let id = format!("grad{}", self.gradient_count + 1);
        self.gradient_count += 1;
        match fill {
            Fill::Solid(_) => {
                self.gradient_count -= 1;
                None
            }
            Fill::LinearGradient { start, end, stops } => {
                let _ = write!(
                    self.defs,
                    "<linearGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">",
                    num(start.x),
                    num(start.y),
                    num(end.x),
                    num(end.y)
                );
                push_stops(&mut self.defs, stops);
                self.defs.push_str("</linearGradient>");
                Some(id)
            }
            Fill::RadialGradient {
                center,
                radius,
                stops,
            } => {
                let _ = write!(
                    self.defs,
                    "<radialGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" cx=\"{}\" cy=\"{}\" r=\"{}\" fx=\"{}\" fy=\"{}\">",
                    num(center.x),
                    num(center.y),
                    num(*radius),
                    num(center.x),
                    num(center.y)
                );
                push_stops(&mut self.defs, stops);
                self.defs.push_str("</radialGradient>");
                Some(id)
            }
        }
    }
}

fn push_stops(out: &mut String, stops: &[GradientStop]) {
    let mut sorted: Vec<GradientStop> = stops.iter().copied().map(GradientStop::clamped).collect();
    sorted.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    if sorted.is_empty() {
        sorted.push(GradientStop {
            offset: 0.0,
            color: Rgba8::BLACK,
        });
    }
    for stop in sorted {
        let _ = write!(
            out,
            "<stop offset=\"{}\" stop-color=\"{}\"",
            num(stop.offset),
            hex(stop.color)
        );
        if stop.color.a < 255 {
            let _ = write!(
                out,
                " stop-opacity=\"{}\"",
                num(stop.color.a as f32 / 255.0)
            );
        }
        out.push_str("/>");
    }
}

fn fill_attrs(writer: &mut SvgWriter, fill: Option<&Fill>) -> String {
    match fill {
        None => "fill=\"none\"".to_string(),
        Some(Fill::Solid(color)) => {
            let mut attrs = format!("fill=\"{}\"", hex(*color));
            if color.a < 255 {
                let _ = write!(attrs, " fill-opacity=\"{}\"", num(color.a as f32 / 255.0));
            }
            attrs
        }
        Some(gradient) => match writer.add_gradient(gradient) {
            Some(id) => format!("fill=\"url(#{id})\""),
            None => "fill=\"none\"".to_string(),
        },
    }
}

fn stroke_attrs(writer: &mut SvgWriter, stroke: Option<&PathStroke>) -> String {
    let Some(stroke) = stroke else {
        return String::new();
    };
    if !stroke.is_visible() {
        return String::new();
    }
    let opacity = stroke.clamped_opacity();
    let paint = if let Some(gradient) = &stroke.gradient {
        match writer.add_gradient(gradient) {
            Some(id) => format!("stroke=\"url(#{id})\""),
            None => format!("stroke=\"{}\"", hex(stroke.color)),
        }
    } else {
        let mut attrs = format!("stroke=\"{}\"", hex(stroke.color));
        let alpha = (f32::from(stroke.color.a) / 255.0 * opacity).clamp(0.0, 1.0);
        if alpha < 1.0 {
            let _ = write!(attrs, " stroke-opacity=\"{}\"", num(alpha));
        }
        attrs
    };
    let cap = match stroke.cap {
        LineCap::Butt => "butt",
        LineCap::Round => "round",
        LineCap::Square => "square",
    };
    let join = match stroke.join {
        LineJoin::Miter => "miter",
        LineJoin::Round => "round",
        LineJoin::Bevel => "bevel",
    };
    let mut attrs = format!(
        " {paint} stroke-width=\"{}\" stroke-linecap=\"{cap}\" stroke-linejoin=\"{join}\"",
        num(stroke.width)
    );
    if stroke.gradient.is_some() && opacity < 1.0 {
        let _ = write!(attrs, " stroke-opacity=\"{}\"", num(opacity));
    }
    if !stroke.dash.is_empty() {
        let _ = write!(attrs, " stroke-dasharray=\"");
        for (index, value) in stroke.dash.iter().enumerate() {
            if index > 0 {
                attrs.push(' ');
            }
            let _ = write!(attrs, "{}", num(*value));
        }
        attrs.push('"');
    }
    attrs
}

fn transform_attr(transform: Affine) -> String {
    if transform.a == 1.0
        && transform.b == 0.0
        && transform.c == 0.0
        && transform.d == 1.0
        && transform.e == 0.0
        && transform.f == 0.0
    {
        return String::new();
    }
    format!(
        " transform=\"matrix({} {} {} {} {} {})\"",
        num(transform.a),
        num(transform.b),
        num(transform.c),
        num(transform.d),
        num(transform.e),
        num(transform.f)
    )
}

fn vector_path_data(path: &pixelity_core::VectorPath) -> String {
    let mut d = String::new();
    for subpath in &path.subpaths {
        if subpath.nodes.is_empty() {
            continue;
        }
        let first = &subpath.nodes[0];
        if !d.is_empty() {
            d.push(' ');
        }
        let _ = write!(d, "M {} {}", num(first.point.x), num(first.point.y));
        let segments = if subpath.closed {
            subpath.nodes.len()
        } else {
            subpath.nodes.len().saturating_sub(1)
        };
        for index in 0..segments {
            let a = &subpath.nodes[index];
            let b = &subpath.nodes[(index + 1) % subpath.nodes.len()];
            let c1 = a
                .out_handle
                .map(|handle| (a.point.x + handle.x, a.point.y + handle.y));
            let c2 = b
                .in_handle
                .map(|handle| (b.point.x + handle.x, b.point.y + handle.y));
            if c1.is_some() || c2.is_some() {
                let c1 = c1.unwrap_or((a.point.x, a.point.y));
                let c2 = c2.unwrap_or((b.point.x, b.point.y));
                let _ = write!(
                    d,
                    " C {} {} {} {} {} {}",
                    num(c1.0),
                    num(c1.1),
                    num(c2.0),
                    num(c2.1),
                    num(b.point.x),
                    num(b.point.y)
                );
            } else {
                let _ = write!(d, " L {} {}", num(b.point.x), num(b.point.y));
            }
        }
        if subpath.closed {
            d.push_str(" Z");
        }
    }
    d
}

fn vector_element(
    writer: &mut SvgWriter,
    data: &VectorData,
    style_fill: Option<&Fill>,
    opacity: f32,
) -> String {
    let resolved = data.effective_path();
    let d = vector_path_data(resolved.as_ref());
    if d.is_empty() {
        return String::new();
    }
    let fills: Vec<&Fill> = match style_fill {
        Some(fill) => vec![fill],
        None => data.effective_fills(),
    };
    let strokes = data.effective_strokes();
    let rule = if data.fill_rule == FillRule::EvenOdd {
        " fill-rule=\"evenodd\""
    } else {
        ""
    };
    let opacity_attr = if opacity < 1.0 {
        format!(" opacity=\"{}\"", num(opacity))
    } else {
        String::new()
    };
    // Cas historique (au plus un remplissage et un contour) : un seul élément
    // `<path>` combinant les deux, sortie inchangée.
    if fills.len() <= 1 && strokes.len() <= 1 {
        let fill = fill_attrs(writer, fills.first().copied());
        let stroke = stroke_attrs(writer, strokes.first().copied());
        return format!("<path d=\"{d}\" {fill}{stroke}{rule}{opacity_attr}/>");
    }
    // Styles multiples : un `<path>` par couche dans l'ordre du rendu (tous les
    // remplissages, puis tous les contours).
    let mut out = String::new();
    for fill in fills {
        let attrs = fill_attrs(writer, Some(fill));
        let _ = write!(out, "<path d=\"{d}\" {attrs}{rule}{opacity_attr}/>");
    }
    for stroke in strokes {
        let attrs = stroke_attrs(writer, Some(stroke));
        if attrs.is_empty() {
            continue;
        }
        let _ = write!(out, "<path d=\"{d}\" fill=\"none\"{attrs}{opacity_attr}/>");
    }
    out
}

fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn num(value: f32) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let mut formatted = format!("{value:.3}");
    while formatted.contains('.') && formatted.ends_with('0') {
        formatted.pop();
    }
    if formatted.ends_with('.') {
        formatted.pop();
    }
    if formatted == "-0" {
        "0".to_string()
    } else {
        formatted
    }
}

fn hex(color: Rgba8) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let mut index = 0;
    while index < bytes.len() {
        let b0 = bytes[index];
        let b1 = bytes.get(index + 1).copied().unwrap_or(0);
        let b2 = bytes.get(index + 2).copied().unwrap_or(0);
        let triple = ((b0 as u32) << 16) | ((b1 as u32) << 8) | b2 as u32;
        out.push(TABLE[(triple >> 18) as usize & 63] as char);
        out.push(TABLE[(triple >> 12) as usize & 63] as char);
        if index + 1 < bytes.len() {
            out.push(TABLE[(triple >> 6) as usize & 63] as char);
        } else {
            out.push('=');
        }
        if index + 2 < bytes.len() {
            out.push(TABLE[triple as usize & 63] as char);
        } else {
            out.push('=');
        }
        index += 3;
    }
    out
}

/// Grille de couverture d'un masque bitmap encodée en PNG pour un `<mask>` SVG.
///
/// Le canal rouge de la grille est la couverture PSD (`0..255`). Non inversé,
/// on peint un voile blanc dont l'alpha vaut la couverture brute (le fond gris
/// `1 − densité` et la composition alpha réalisent la densité). Inversé, le
/// voile est noir avec un alpha `densité × couverture` posé sur fond blanc.
/// La plume (`mask_feather`) n'est pas reproduite (pas de flou SVG exact).
fn encode_mask_png(grid: &TileGrid, density: f32, inverted: bool) -> IoResult<Vec<u8>> {
    let width = grid.width();
    let height = grid.height();
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let coverage = grid.get(x, y).r;
            let offset = (((y as u32) * width + x as u32) * 4) as usize;
            if inverted {
                let alpha = (f32::from(coverage) * density).round().clamp(0.0, 255.0) as u8;
                pixels[offset] = 0;
                pixels[offset + 1] = 0;
                pixels[offset + 2] = 0;
                pixels[offset + 3] = alpha;
            } else {
                pixels[offset] = 255;
                pixels[offset + 1] = 255;
                pixels[offset + 2] = 255;
                pixels[offset + 3] = coverage;
            }
        }
    }
    encode_image(
        width,
        height,
        &pixels,
        &EncodeOptions {
            format: ImageFormat::Png,
            quality: 1.0,
            keep_metadata: false,
            transparent: true,
        },
    )
}

fn gray_hex(value: f32) -> String {
    let level = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{level:02x}{level:02x}{level:02x}")
}

/// Références SVG de masquage d'un calque ou d'un groupe.
#[derive(Clone, Debug, Default)]
struct MaskRefs {
    mask_id: Option<String>,
    clip_id: Option<String>,
}

impl MaskRefs {
    fn is_empty(&self) -> bool {
        self.mask_id.is_none() && self.clip_id.is_none()
    }

    /// Attributs `mask` / `clip-path` à poser sur le groupe porteur.
    fn attrs(&self) -> String {
        let mut attrs = String::new();
        if let Some(id) = &self.mask_id {
            let _ = write!(attrs, " mask=\"url(#{id})\"");
        }
        if let Some(id) = &self.clip_id {
            let _ = write!(attrs, " clip-path=\"url(#{id})\"");
        }
        attrs
    }
}

/// Construit les définitions SVG des masques effectifs d'un calque (ou groupe).
///
/// Un masque désactivé ou de densité nulle est ignoré (couverture 1 partout).
/// Pour un calque `Fill`, `vector_mask` est sa forme et n'est jamais traité
/// comme un masque séparé ; seul un éventuel masque bitmap s'applique.
fn build_mask_refs(
    writer: &mut SvgWriter,
    archive: &SessionArchive,
    layer: &Layer,
    doc_width: u32,
    doc_height: u32,
) -> MaskRefs {
    if layer.mask_disabled {
        return MaskRefs::default();
    }
    let density = if layer.mask_density.is_finite() {
        layer.mask_density.clamp(0.0, 1.0)
    } else {
        1.0
    };
    // Densité nulle : `1 − 0 + 0 × couverture = 1`, le masque est neutralisé.
    if density <= 0.0 {
        return MaskRefs::default();
    }
    let bitmap = archive.content.mask(&layer.id).map(|grid| grid.as_ref());
    let vector = if layer.kind == LayerKind::Fill {
        None
    } else {
        layer.vector_mask.as_ref()
    };
    if bitmap.is_none() && vector.is_none() {
        return MaskRefs::default();
    }
    let width = doc_width.max(1);
    let height = doc_height.max(1);
    let requires_mask = layer.mask_inverted || density < 1.0;
    match (bitmap, vector) {
        (None, Some(mask)) => {
            if requires_mask {
                let mask_id =
                    writer.add_vector_mask_def(mask, density, layer.mask_inverted, width, height);
                MaskRefs {
                    mask_id: Some(mask_id),
                    clip_id: None,
                }
            } else {
                let clip_id = writer.add_clip_path(mask);
                MaskRefs {
                    mask_id: None,
                    clip_id: Some(clip_id),
                }
            }
        }
        (Some(grid), None) => match writer.add_bitmap_mask_def(
            grid,
            density,
            layer.mask_inverted,
            width,
            height,
            None,
        ) {
            Some(mask_id) => MaskRefs {
                mask_id: Some(mask_id),
                clip_id: None,
            },
            None => MaskRefs::default(),
        },
        (Some(grid), Some(mask)) => {
            if requires_mask {
                // Produit bitmap × vectoriel dans un seul masque : le tracé
                // vectoriel écrête l'image bitmap (clipPath interne), puis la
                // densité/inversion s'applique au produit comme au rendu.
                let clip_id = writer.add_clip_path(mask);
                match writer.add_bitmap_mask_def(
                    grid,
                    density,
                    layer.mask_inverted,
                    width,
                    height,
                    Some(&clip_id),
                ) {
                    Some(mask_id) => MaskRefs {
                        mask_id: Some(mask_id),
                        clip_id: None,
                    },
                    None => MaskRefs {
                        mask_id: None,
                        clip_id: Some(clip_id),
                    },
                }
            } else {
                // Cas courant : le clipPath et le mask se multiplient sur le
                // même groupe porteur.
                let clip_id = writer.add_clip_path(mask);
                match writer.add_bitmap_mask_def(grid, density, false, width, height, None) {
                    Some(mask_id) => MaskRefs {
                        mask_id: Some(mask_id),
                        clip_id: Some(clip_id),
                    },
                    None => MaskRefs {
                        mask_id: None,
                        clip_id: Some(clip_id),
                    },
                }
            }
        }
        (None, None) => MaskRefs::default(),
    }
}

/// Groupes ancêtres d'un calque, du plus externe au plus proche.
fn ancestor_layers<'a>(layers: &'a [Layer], layer_id: &str) -> Vec<&'a Layer> {
    let Some(mut index) = layers.iter().position(|layer| layer.id == layer_id) else {
        return Vec::new();
    };
    let mut ancestors = Vec::new();
    let mut depth = layers[index].depth;
    while depth > 0 {
        let Some(parent) = layers[..index]
            .iter()
            .rposition(|candidate| candidate.depth < depth)
        else {
            break;
        };
        ancestors.push(&layers[parent]);
        depth = layers[parent].depth;
        index = parent;
    }
    ancestors.reverse();
    ancestors
}

fn raster_element(archive: &SessionArchive, layer: &Layer, opacity: f32) -> IoResult<String> {
    let Some(tiles) = archive.content.tiles(&layer.id) else {
        return Ok(String::new());
    };
    if tiles.is_empty() {
        return Ok(String::new());
    }
    let bounds = tiles.content_rect();
    if bounds.width <= 0 || bounds.height <= 0 {
        return Ok(String::new());
    }
    let width = bounds.width as u32;
    let height = bounds.height as u32;
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let color = tiles.get(bounds.x + x, bounds.y + y);
            let offset = ((y as u32 * width + x as u32) * 4) as usize;
            pixels[offset] = color.r;
            pixels[offset + 1] = color.g;
            pixels[offset + 2] = color.b;
            pixels[offset + 3] = color.a;
        }
    }
    let png = encode_image(
        width,
        height,
        &pixels,
        &EncodeOptions {
            format: ImageFormat::Png,
            quality: 1.0,
            keep_metadata: false,
            transparent: true,
        },
    )?;
    let opacity_attr = if opacity < 1.0 {
        format!(" opacity=\"{}\"", num(opacity))
    } else {
        String::new()
    };
    Ok(format!(
        "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" href=\"data:image/png;base64,{}\"{opacity_attr}/>",
        bounds.x,
        bounds.y,
        width,
        height,
        base64_encode(&png)
    ))
}

fn text_element(text: &pixelity_core::TextData, opacity: f32) -> String {
    let content = escape_xml(&text.content);
    let lines: Vec<&str> = content.split('\n').collect();
    let anchor = match text.align {
        TextAlign::Left | TextAlign::Justify => "start",
        TextAlign::Center => "middle",
        TextAlign::Right => "end",
    };
    let x = text.position.x;
    let mut body = String::new();
    let _ = write!(
        body,
        "<text x=\"{}\" y=\"{}\" font-family=\"{}\" font-size=\"{}\" font-weight=\"{}\" text-anchor=\"{anchor}\" fill=\"{}\"",
        num(x),
        num(text.position.y),
        escape_xml(&text.font_family),
        num(text.font_size),
        text.font_weight,
        hex(text.color)
    );
    if text.color.a < 255 {
        let _ = write!(
            body,
            " fill-opacity=\"{}\"",
            num(text.color.a as f32 / 255.0)
        );
    }
    if opacity < 1.0 {
        let _ = write!(body, " opacity=\"{}\"", num(opacity));
    }
    body.push('>');
    for (index, line) in lines.iter().enumerate() {
        if index == 0 {
            body.push_str(line);
        } else {
            let _ = write!(
                body,
                "<tspan x=\"{}\" dy=\"{}\">{line}</tspan>",
                num(x),
                num(text.font_size * text.line_height.max(0.1))
            );
        }
    }
    body.push_str("</text>");
    body
}

/// Encode le document de l'archive en SVG. Retourne une erreur si aucun
/// document n'est ouvert.
pub fn export_svg(archive: &SessionArchive, scale: f64) -> IoResult<Vec<u8>> {
    let Some(document) = &archive.document else {
        return Err(IoError::new("no_document", "Aucun document ouvert."));
    };
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let out_width = ((document.width as f64 * scale).round().max(1.0)) as u32;
    let out_height = ((document.height as f64 * scale).round().max(1.0)) as u32;
    let mut writer = SvgWriter::new();
    // Les groupes ne sont pas émis comme éléments propres dans l'export plat
    // actuel : leurs masques sont préparés une fois puis appliqués enveloppés
    // autour de chaque descendant, dans le repère local du groupe.
    let mut group_masks: HashMap<String, MaskRefs> = HashMap::new();
    for layer in &archive.layers {
        if layer.kind != LayerKind::Group {
            continue;
        }
        let refs = build_mask_refs(&mut writer, archive, layer, document.width, document.height);
        if !refs.is_empty() {
            group_masks.insert(layer.id.clone(), refs);
        }
    }
    let mut body = String::new();
    for layer in archive.layers.iter().rev() {
        if !layer.visible || layer.kind == LayerKind::Group || layer.kind == LayerKind::Adjustment {
            continue;
        }
        let opacity = if layer.opacity.is_finite() {
            layer.opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let content = match layer.kind {
            LayerKind::Vector => {
                let Some(vector) = &layer.vector else {
                    continue;
                };
                let style_fill = layer.styles.as_ref().and_then(|style| style.fill.as_ref());
                vector_element(&mut writer, vector, style_fill, opacity)
            }
            LayerKind::Text => match &layer.text {
                Some(text) => text_element(text, opacity),
                None => continue,
            },
            LayerKind::Raster => match raster_element(archive, layer, opacity) {
                Ok(element) => element,
                Err(_) => continue,
            },
            LayerKind::Fill => {
                let Some(vector) = layer.fill_vector_data(document.width, document.height) else {
                    continue;
                };
                let style_fill = layer.styles.as_ref().and_then(|style| style.fill.as_ref());
                vector_element(&mut writer, &vector, style_fill, opacity)
            }
            LayerKind::Group | LayerKind::Adjustment => continue,
        };
        if content.is_empty() {
            continue;
        }
        // Repère document complet : transformation propre du calque et
        // transformations des groupes ancêtres, comme le résolveur de rendu.
        let world = layer_frame_in(&archive.layers, &layer.id)
            .map(|frame| frame.to_document())
            .unwrap_or(layer.transform);
        let own_refs =
            build_mask_refs(&mut writer, archive, layer, document.width, document.height);
        let mut masked_ancestors: Vec<(String, Affine)> = Vec::new();
        for ancestor in ancestor_layers(&archive.layers, &layer.id) {
            if let Some(refs) = group_masks.get(&ancestor.id) {
                let group_world = layer_frame_in(&archive.layers, &ancestor.id)
                    .map(|frame| frame.to_document())
                    .unwrap_or(ancestor.transform);
                masked_ancestors.push((refs.attrs(), group_world));
            }
        }
        let own_transform = match masked_ancestors.last() {
            Some((_, parent_world)) => parent_world
                .inverse()
                .map(|inverse| inverse * world)
                .unwrap_or(world),
            None => world,
        };
        let mut own_attrs = transform_attr(own_transform);
        own_attrs.push_str(&own_refs.attrs());
        let mut element = if own_attrs.is_empty() {
            content
        } else {
            format!("<g{own_attrs}>{content}</g>")
        };
        for index in (0..masked_ancestors.len()).rev() {
            let (attrs, group_world) = &masked_ancestors[index];
            let transform = if index == 0 {
                *group_world
            } else {
                let parent_world = masked_ancestors[index - 1].1;
                parent_world
                    .inverse()
                    .map(|inverse| inverse * *group_world)
                    .unwrap_or(*group_world)
            };
            let mut wrapper_attrs = transform_attr(transform);
            wrapper_attrs.push_str(attrs);
            element = format!("<g{wrapper_attrs}>{element}</g>");
        }
        body.push_str(&element);
    }
    let mut svg = String::new();
    let _ = write!(
        svg,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{out_width}\" height=\"{out_height}\" viewBox=\"0 0 {} {}\">",
        document.width, document.height
    );
    if !writer.defs.is_empty() {
        svg.push_str("<defs>");
        svg.push_str(&writer.defs);
        svg.push_str("</defs>");
    }
    svg.push_str(&body);
    svg.push_str("</svg>\n");
    Ok(svg.into_bytes())
}
