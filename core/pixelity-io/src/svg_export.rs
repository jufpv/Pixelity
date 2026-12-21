//! Export SVG du document courant : calques vectoriels (tracés, formes,
//! remplissages et contours unis ou dégradés), calques texte et calques raster
//! incorporés en PNG base64.

use std::fmt::Write as _;

use pixelity_app::SessionArchive;
use pixelity_core::{
    layer_frame_in, Affine, Fill, FillRule, GradientStop, Layer, LayerKind, LineCap, LineJoin,
    PathStroke, Rgba8, TextAlign, VectorData,
};

use crate::{encode_image, EncodeOptions, ImageFormat, IoError, IoResult};

struct SvgWriter {
    defs: String,
    gradient_count: usize,
}

impl SvgWriter {
    fn new() -> Self {
        Self {
            defs: String::new(),
            gradient_count: 0,
        }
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
    let paint = if let Some(gradient) = &stroke.gradient {
        match writer.add_gradient(gradient) {
            Some(id) => format!("stroke=\"url(#{id})\""),
            None => format!("stroke=\"{}\"", hex(stroke.color)),
        }
    } else {
        let mut attrs = format!("stroke=\"{}\"", hex(stroke.color));
        if stroke.color.a < 255 {
            let _ = write!(
                attrs,
                " stroke-opacity=\"{}\"",
                num(stroke.color.a as f32 / 255.0)
            );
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
    let effective_fill = style_fill.or(data.fill.as_ref());
    let fill = fill_attrs(writer, effective_fill);
    let stroke = stroke_attrs(writer, data.stroke.as_ref());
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
    format!("<path d=\"{d}\" {fill}{stroke}{rule}{opacity_attr}/>")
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
        let transform = transform_attr(world);
        if transform.is_empty() {
            body.push_str(&content);
        } else {
            let _ = write!(body, "<g{transform}>{content}</g>");
        }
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
