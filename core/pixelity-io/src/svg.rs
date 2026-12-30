//! Import SVG autonome : analyse XML, formes usuelles et chemins en données
//! vectorielles Pixelity.
//!
//! Le parseur couvre le sous-ensemble utile à l'import de logos et
//! d'illustrations : `path` (commandes M/L/H/V/C/S/Q/T/A/Z), `rect` (avec
//! coins arrondis), `circle`, `ellipse`, `line`, `polyline`, `polygon`,
//! groupes, transformations, `viewBox`, couleurs unies, dégradés linéaires et
//! radiaux, contours, tirets et opacités. Les textes, images et `<use>` ne
//! sont pas résolus.

use std::collections::BTreeMap;
use std::f32::consts::PI;

use i_overlay::core::fill_rule::FillRule as OverlayFillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::overlay::FloatOverlay;
use pixelity_core::{
    Affine, Fill, FillRule, GradientStop, LineCap, LineJoin, PathNode, PathStroke, Rgba8, Subpath,
    Vec2, VectorData, VectorPath,
};
use roxmltree::{Document, Node};

use crate::{IoError, IoResult};

/// Calque vectoriel importé : un style (remplissage/contour) et ses tracés.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgLayer {
    /// Nom suggéré (identifiant SVG ou nature de la forme).
    pub name: String,
    /// Données vectorielles du calque dans le repère du viewport SVG.
    pub data: VectorData,
}

/// Résultat de l'analyse d'un SVG : dimensions intrinsèques et calques.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgImport {
    /// Largeur intrinsèque du viewport SVG en pixels.
    pub width: f32,
    /// Hauteur intrinsèque du viewport SVG en pixels.
    pub height: f32,
    /// Calques vectoriels dans l'ordre de peinture SVG (du fond vers le
    /// premier plan). Les formes partageant exactement le même style sont
    /// regroupées dans un même calque.
    pub layers: Vec<SvgLayer>,
}

/// Analyse un SVG et produit les calques vectoriels correspondants.
///
/// Les coordonnées retournées sont exprimées dans le viewport intrinsèque
/// (`width` × `height`) : le viewBox, les transformations et les dégradés des
/// éléments sont déjà appliqués.
pub fn parse_svg(bytes: &[u8]) -> IoResult<SvgImport> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| invalid_svg("Le fichier SVG n'est pas un texte UTF-8 valide."))?;
    let text = text.trim_start_matches('\u{feff}');
    let document = Document::parse(text)
        .map_err(|error| invalid_svg(&format!("SVG XML illisible : {error}")))?;
    let root = document.root_element();
    if root.tag_name().name() != "svg" {
        return Err(invalid_svg("L'élément racine du fichier n'est pas <svg>."));
    }

    let view_box = root.attribute("viewBox").and_then(parse_view_box);
    let width_attr = root
        .attribute("width")
        .and_then(parse_length)
        .filter(|value| value.is_finite() && *value > 0.0);
    let height_attr = root
        .attribute("height")
        .and_then(parse_length)
        .filter(|value| value.is_finite() && *value > 0.0);
    let width = width_attr.or(view_box.map(|vb| vb.2)).unwrap_or(300.0);
    let height = height_attr.or(view_box.map(|vb| vb.3)).unwrap_or(150.0);
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err(invalid_svg("Dimensions SVG invalides."));
    }

    let view_transform = view_box
        .map(|(x, y, w, h)| {
            view_box_transform(
                x,
                y,
                w,
                h,
                width,
                height,
                root.attribute("preserveAspectRatio"),
            )
        })
        .unwrap_or(Affine::IDENTITY);
    let root_style = resolve_style(root, &Style::default());
    let root_transform =
        view_transform * parse_transform_list(root.attribute("transform").unwrap_or(""));
    let defs = collect_defs(root, width, height);
    let mut shapes = Vec::new();
    for child in root.children().filter(|node| node.is_element()) {
        walk(
            child,
            &root_style,
            root_transform,
            &[],
            &defs,
            &mut shapes,
            0,
        );
    }

    if shapes.is_empty() {
        return Err(invalid_svg(
            "Le SVG ne contient aucune forme vectorielle importable.",
        ));
    }

    // Regroupe les formes qui partagent exactement le même style (même
    // remplissage, contour et règle) afin de préserver les couleurs et
    // dégradés multiples sans multiplier inutilement les calques.
    let mut layers: Vec<SvgLayer> = Vec::new();
    for shape in shapes {
        if let Some(existing) = layers.iter_mut().find(|layer| {
            layer.data.fill == shape.fill
                && layer.data.stroke == shape.stroke
                && layer.data.fill_rule == shape.fill_rule
        }) {
            existing.data.path.subpaths.extend(shape.path.subpaths);
            continue;
        }
        let fill = if shape.fill.is_none() && shape.stroke.is_none() {
            Some(Fill::Solid(Rgba8::BLACK))
        } else {
            shape.fill
        };
        layers.push(SvgLayer {
            name: shape.name,
            data: VectorData {
                shape: None,
                path: shape.path,
                fill,
                stroke: shape.stroke,
                fill_rule: shape.fill_rule,

                fills: Vec::new(),
                strokes: Vec::new(),
            },
        });
    }
    Ok(SvgImport {
        width,
        height,
        layers,
    })
}

fn invalid_svg(message: &str) -> IoError {
    IoError::new("invalid_svg", message)
}

// ---------------------------------------------------------------------------
// Styles et couleurs
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
enum Paint {
    None,
    Color(Rgba8),
    Reference(String),
}

#[derive(Clone, Debug)]
struct Style {
    fill: Paint,
    stroke: Paint,
    stroke_width: f32,
    fill_opacity: f32,
    stroke_opacity: f32,
    fill_rule: FillRule,
    cap: LineCap,
    join: LineJoin,
    dash: Vec<f32>,
    opacity: f32,
    color: Rgba8,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            fill: Paint::Color(Rgba8::BLACK),
            stroke: Paint::None,
            stroke_width: 1.0,
            fill_opacity: 1.0,
            stroke_opacity: 1.0,
            fill_rule: FillRule::NonZero,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            dash: Vec::new(),
            opacity: 1.0,
            color: Rgba8::BLACK,
        }
    }
}

const PRESENTATION_PROPERTIES: [&str; 15] = [
    "color",
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-dasharray",
    "opacity",
    "display",
    "visibility",
    "stop-color",
    "stop-opacity",
];

fn resolve_style(node: Node, parent: &Style) -> Style {
    let mut style = parent.clone();
    style.opacity = parent.opacity;
    let mut local_opacity = 1.0f32;
    for name in PRESENTATION_PROPERTIES {
        if let Some(value) = node.attribute(name) {
            apply_property(&mut style, &mut local_opacity, name, value);
        }
    }
    if let Some(declarations) = node.attribute("style") {
        for declaration in declarations.split(';') {
            let Some((name, value)) = declaration.split_once(':') else {
                continue;
            };
            apply_property(&mut style, &mut local_opacity, name.trim(), value.trim());
        }
    }
    style.opacity = (parent.opacity * local_opacity).clamp(0.0, 1.0);
    style
}

fn apply_property(style: &mut Style, local_opacity: &mut f32, name: &str, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    match name.to_ascii_lowercase().as_str() {
        "color" => {
            if let Some(color) = parse_color(value, style.color) {
                style.color = color;
            }
        }
        "fill" => {
            if let Some(paint) = parse_paint(value, style.color) {
                style.fill = paint;
            }
        }
        "stroke" => {
            if let Some(paint) = parse_paint(value, style.color) {
                style.stroke = paint;
            }
        }
        "fill-opacity" => {
            if let Some(value) = parse_opacity(value) {
                style.fill_opacity = value;
            }
        }
        "stroke-opacity" => {
            if let Some(value) = parse_opacity(value) {
                style.stroke_opacity = value;
            }
        }
        "opacity" => {
            if let Some(value) = parse_opacity(value) {
                *local_opacity = value;
            }
        }
        "stroke-width" => {
            if let Some(width) = parse_length(value) {
                style.stroke_width = width.max(0.0);
            }
        }
        "fill-rule" => {
            style.fill_rule = if value.eq_ignore_ascii_case("evenodd") {
                FillRule::EvenOdd
            } else {
                FillRule::NonZero
            };
        }
        "stroke-linecap" => {
            style.cap = match value.to_ascii_lowercase().as_str() {
                "round" => LineCap::Round,
                "square" => LineCap::Square,
                _ => LineCap::Butt,
            };
        }
        "stroke-linejoin" => {
            style.join = match value.to_ascii_lowercase().as_str() {
                "round" => LineJoin::Round,
                "bevel" => LineJoin::Bevel,
                _ => LineJoin::Miter,
            };
        }
        "stroke-dasharray" => {
            if value.eq_ignore_ascii_case("none") {
                style.dash.clear();
            } else {
                style.dash = parse_number_list(value)
                    .into_iter()
                    .filter(|value| value.is_finite())
                    .map(|value| value.max(0.0))
                    .collect();
            }
        }
        _ => {}
    }
}

fn parse_paint(value: &str, current: Rgba8) -> Option<Paint> {
    let value = value.trim();
    let lower = value.to_ascii_lowercase();
    if lower == "none" {
        return Some(Paint::None);
    }
    if lower == "transparent" {
        return Some(Paint::Color(Rgba8::TRANSPARENT));
    }
    if lower == "currentcolor" {
        return Some(Paint::Color(current));
    }
    if lower.starts_with("url(") {
        if let Some(open) = value.find('(') {
            if let Some(close) = value.rfind(')') {
                let target = value[open + 1..close]
                    .trim()
                    .trim_matches(|ch| ch == '"' || ch == '\'');
                if let Some(id) = target.strip_prefix('#') {
                    if !id.trim().is_empty() {
                        return Some(Paint::Reference(id.trim().to_string()));
                    }
                }
                let fallback = value[close + 1..].trim();
                if !fallback.is_empty() {
                    if let Some(color) = parse_color(fallback, current) {
                        return Some(Paint::Color(color));
                    }
                }
            }
        }
        return Some(Paint::Color(current));
    }
    parse_color(value, current).map(Paint::Color)
}

fn parse_color(value: &str, current: Rgba8) -> Option<Rgba8> {
    let value = value.trim();
    let lower = value.to_ascii_lowercase();
    if lower == "currentcolor" {
        return Some(current);
    }
    if lower == "transparent" {
        return Some(Rgba8::TRANSPARENT);
    }
    if let Some(hex) = value.strip_prefix('#') {
        return parse_hex_color(hex);
    }
    if lower.starts_with("rgb(") || lower.starts_with("rgba(") {
        if let Some(open) = value.find('(') {
            if let Some(close) = value.rfind(')') {
                return parse_rgb_function(&value[open + 1..close]);
            }
        }
        return None;
    }
    named_color(&lower)
}

fn parse_hex_color(hex: &str) -> Option<Rgba8> {
    let hex = hex.trim();
    if !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        3 | 4 => {
            let mut channels = Vec::with_capacity(4);
            for ch in hex.chars() {
                let value = ch.to_digit(16)? as u8;
                channels.push(value * 17);
            }
            let alpha = channels.get(3).copied().unwrap_or(255);
            Some(Rgba8::new(channels[0], channels[1], channels[2], alpha))
        }
        6 | 8 => {
            let parse = |start: usize| u8::from_str_radix(&hex[start..start + 2], 16).ok();
            let r = parse(0)?;
            let g = parse(2)?;
            let b = parse(4)?;
            let a = if hex.len() == 8 { parse(6)? } else { 255 };
            Some(Rgba8::new(r, g, b, a))
        }
        _ => None,
    }
}

fn parse_rgb_function(body: &str) -> Option<Rgba8> {
    let normalized = body.replace('/', " ");
    let parts: Vec<&str> = normalized
        .split(|ch: char| ch == ',' || ch.is_whitespace())
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() < 3 {
        return None;
    }
    let channel = |part: &str| -> Option<u8> {
        let part = part.trim();
        if let Some(percent) = part.strip_suffix('%') {
            let value = percent.trim().parse::<f32>().ok()?;
            Some((value.clamp(0.0, 100.0) * 2.55).round() as u8)
        } else {
            let value = part.parse::<f32>().ok()?;
            Some(value.clamp(0.0, 255.0).round() as u8)
        }
    };
    let r = channel(parts[0])?;
    let g = channel(parts[1])?;
    let b = channel(parts[2])?;
    let a = if parts.len() >= 4 {
        let part = parts[3].trim();
        let value = if let Some(percent) = part.strip_suffix('%') {
            percent.trim().parse::<f32>().ok()? / 100.0
        } else {
            part.parse::<f32>().ok()?
        };
        (value.clamp(0.0, 1.0) * 255.0).round() as u8
    } else {
        255
    };
    Some(Rgba8::new(r, g, b, a))
}

fn named_color(name: &str) -> Option<Rgba8> {
    let rgb = match name {
        "black" => (0, 0, 0),
        "white" => (255, 255, 255),
        "red" => (255, 0, 0),
        "green" => (0, 128, 0),
        "lime" => (0, 255, 0),
        "blue" => (0, 0, 255),
        "yellow" => (255, 255, 0),
        "cyan" | "aqua" => (0, 255, 255),
        "magenta" | "fuchsia" => (255, 0, 255),
        "gray" | "grey" => (128, 128, 128),
        "silver" => (192, 192, 192),
        "maroon" => (128, 0, 0),
        "olive" => (128, 128, 0),
        "purple" => (128, 0, 128),
        "teal" => (0, 128, 128),
        "navy" => (0, 0, 128),
        "orange" => (255, 165, 0),
        "pink" => (255, 192, 203),
        "brown" => (165, 42, 42),
        "gold" => (255, 215, 0),
        "violet" => (238, 130, 238),
        "indigo" => (75, 0, 130),
        "coral" => (255, 127, 80),
        "salmon" => (250, 128, 114),
        "turquoise" => (64, 224, 208),
        "beige" => (245, 245, 220),
        "ivory" => (255, 255, 240),
        "khaki" => (240, 230, 140),
        "orchid" => (218, 112, 214),
        "plum" => (221, 160, 221),
        "tan" => (210, 180, 140),
        "chocolate" => (210, 105, 30),
        "darkgray" | "darkgrey" => (169, 169, 169),
        "lightgray" | "lightgrey" => (211, 211, 211),
        "darkblue" => (0, 0, 139),
        "lightblue" => (173, 216, 230),
        "darkgreen" => (0, 100, 0),
        "lightgreen" => (144, 238, 144),
        "darkred" => (139, 0, 0),
        "darkorange" => (255, 140, 0),
        "darkcyan" => (0, 139, 139),
        "darkmagenta" => (139, 0, 139),
        "lightyellow" => (255, 255, 224),
        "lightcyan" => (224, 255, 255),
        "lightpink" => (255, 182, 193),
        "steelblue" => (70, 130, 180),
        "royalblue" => (65, 105, 225),
        _ => return None,
    };
    Some(Rgba8::rgb(rgb.0, rgb.1, rgb.2))
}

// ---------------------------------------------------------------------------
// Nombres, longueurs, transformations
// ---------------------------------------------------------------------------

struct Scanner<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Scanner<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_separators(&mut self) {
        while let Some(byte) = self.peek() {
            if byte.is_ascii_whitespace() || byte == b',' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_number(&mut self) -> Option<f32> {
        self.skip_separators();
        let start = self.pos;
        if matches!(self.peek(), Some(b'+') | Some(b'-')) {
            self.pos += 1;
        }
        let mut digits = 0;
        while matches!(self.peek(), Some(byte) if byte.is_ascii_digit()) {
            self.pos += 1;
            digits += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while matches!(self.peek(), Some(byte) if byte.is_ascii_digit()) {
                self.pos += 1;
                digits += 1;
            }
        }
        if digits == 0 {
            self.pos = start;
            return None;
        }
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            let exponent_start = self.pos;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.pos += 1;
            }
            let mut exponent_digits = 0;
            while matches!(self.peek(), Some(byte) if byte.is_ascii_digit()) {
                self.pos += 1;
                exponent_digits += 1;
            }
            if exponent_digits == 0 {
                self.pos = exponent_start;
            }
        }
        self.text[start..self.pos].parse::<f32>().ok()
    }

    fn parse_flag(&mut self) -> Option<bool> {
        self.skip_separators();
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                Some(false)
            }
            Some(b'1') => {
                self.pos += 1;
                Some(true)
            }
            _ => None,
        }
    }
}

fn parse_number_list(value: &str) -> Vec<f32> {
    let mut scanner = Scanner::new(value);
    let mut numbers = Vec::new();
    loop {
        scanner.skip_separators();
        if scanner.is_eof() {
            break;
        }
        let before = scanner.pos;
        if let Some(number) = scanner.parse_number() {
            numbers.push(number);
        } else if scanner.pos == before {
            scanner.pos += 1;
        }
    }
    numbers
}

fn parse_length(value: &str) -> Option<f32> {
    let value = value.trim();
    if value.is_empty() || value.ends_with('%') {
        return None;
    }
    let mut scanner = Scanner::new(value);
    let number = scanner.parse_number()?;
    let suffix = value[scanner.pos..].trim().to_ascii_lowercase();
    let factor = match suffix.as_str() {
        "" | "px" => 1.0,
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        "in" => 96.0,
        "mm" => 96.0 / 25.4,
        "cm" => 96.0 / 2.54,
        _ => 1.0,
    };
    Some(number * factor)
}

fn parse_opacity(value: &str) -> Option<f32> {
    let value = value.trim();
    let parsed = if let Some(percent) = value.strip_suffix('%') {
        percent.trim().parse::<f32>().ok()? / 100.0
    } else {
        value.parse::<f32>().ok()?
    };
    Some(parsed.clamp(0.0, 1.0))
}

fn parse_view_box(value: &str) -> Option<(f32, f32, f32, f32)> {
    let numbers = parse_number_list(value);
    if numbers.len() != 4 || numbers.iter().any(|value| !value.is_finite()) {
        return None;
    }
    if numbers[2] <= 0.0 || numbers[3] <= 0.0 {
        return None;
    }
    Some((numbers[0], numbers[1], numbers[2], numbers[3]))
}

fn view_box_transform(
    min_x: f32,
    min_y: f32,
    vb_width: f32,
    vb_height: f32,
    width: f32,
    height: f32,
    preserve_aspect_ratio: Option<&str>,
) -> Affine {
    let preserve = preserve_aspect_ratio.unwrap_or("xMidYMid meet");
    if preserve.trim() == "none" {
        let sx = width / vb_width;
        let sy = height / vb_height;
        return Affine::translation(-min_x * sx, -min_y * sy) * Affine::scale_xy(sx, sy);
    }
    let align_x = if preserve.contains("xMin") {
        0.0
    } else if preserve.contains("xMax") {
        1.0
    } else {
        0.5
    };
    let align_y = if preserve.contains("YMin") {
        0.0
    } else if preserve.contains("YMax") {
        1.0
    } else {
        0.5
    };
    if preserve.contains("slice") {
        // Sans viewport découpé, on retombe sur un ajustement « meet » pour
        // conserver toute la géométrie du SVG importé.
    }
    let scale = (width / vb_width).min(height / vb_height);
    let tx = (width - vb_width * scale) * align_x - min_x * scale;
    let ty = (height - vb_height * scale) * align_y - min_y * scale;
    Affine::translation(tx, ty) * Affine::scale(scale)
}

fn parse_transform_list(value: &str) -> Affine {
    let mut result = Affine::IDENTITY;
    let mut rest = value;
    while let Some(open) = rest.find('(') {
        let name = rest[..open]
            .split_whitespace()
            .last()
            .unwrap_or("")
            .to_ascii_lowercase();
        let Some(close_rel) = rest[open + 1..].find(')') else {
            break;
        };
        let inner = &rest[open + 1..open + 1 + close_rel];
        let numbers = parse_number_list(inner);
        let operation = match name.as_str() {
            "matrix" if numbers.len() >= 6 => Affine {
                a: numbers[0],
                b: numbers[1],
                c: numbers[2],
                d: numbers[3],
                e: numbers[4],
                f: numbers[5],
            },
            "translate" if !numbers.is_empty() => {
                Affine::translation(numbers[0], numbers.get(1).copied().unwrap_or(0.0))
            }
            "scale" if !numbers.is_empty() => {
                Affine::scale_xy(numbers[0], numbers.get(1).copied().unwrap_or(numbers[0]))
            }
            "rotate" if !numbers.is_empty() => {
                let rotation = Affine::rotation(numbers[0].to_radians());
                if numbers.len() >= 3 {
                    Affine::around(numbers[1], numbers[2], rotation)
                } else {
                    rotation
                }
            }
            "skewx" if !numbers.is_empty() => Affine {
                a: 1.0,
                b: 0.0,
                c: numbers[0].to_radians().tan(),
                d: 1.0,
                e: 0.0,
                f: 0.0,
            },
            "skewy" if !numbers.is_empty() => Affine {
                a: 1.0,
                b: numbers[0].to_radians().tan(),
                c: 0.0,
                d: 1.0,
                e: 0.0,
                f: 0.0,
            },
            _ => Affine::IDENTITY,
        };
        result = result * operation;
        rest = &rest[open + 1 + close_rel + 1..];
    }
    result
}

// ---------------------------------------------------------------------------
// Dégradés SVG
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GradientUnits {
    UserSpaceOnUse,
    ObjectBoundingBox,
}

#[derive(Clone, Debug, PartialEq)]
enum GradientKind {
    Linear { x1: f32, y1: f32, x2: f32, y2: f32 },
    Radial { cx: f32, cy: f32, r: f32 },
}

#[derive(Clone, Debug, PartialEq)]
struct GradientDef {
    kind: GradientKind,
    units: GradientUnits,
    transform: Affine,
    stops: Vec<GradientStop>,
}

fn collect_gradients(root: Node, width: f32, height: f32) -> BTreeMap<String, GradientDef> {
    let mut gradients = BTreeMap::new();
    for node in root.descendants().filter(|node| node.is_element()) {
        let tag = node.tag_name().name().to_ascii_lowercase();
        if tag != "lineargradient" && tag != "radialgradient" {
            continue;
        }
        let Some(id) = node
            .attribute("id")
            .map(str::trim)
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        if let Some(def) = parse_gradient_def(node, root, width, height, 0) {
            gradients.insert(id.to_string(), def);
        }
    }
    gradients
}

#[derive(Clone, Debug)]
struct ClipDef {
    path: VectorPath,
    rule: FillRule,
}

#[derive(Clone, Debug)]
struct ActiveClip {
    path: VectorPath,
    rule: FillRule,
}

struct SvgDefs<'a, 'input> {
    gradients: BTreeMap<String, GradientDef>,
    patterns: BTreeMap<String, Rgba8>,
    clips: BTreeMap<String, ClipDef>,
    ids: BTreeMap<String, Node<'a, 'input>>,
}

fn collect_defs<'a, 'input>(
    root: Node<'a, 'input>,
    width: f32,
    height: f32,
) -> SvgDefs<'a, 'input> {
    let mut ids = BTreeMap::new();
    for node in root.descendants().filter(|node| node.is_element()) {
        if let Some(id) = node
            .attribute("id")
            .map(str::trim)
            .filter(|id| !id.is_empty())
        {
            ids.entry(id.to_string()).or_insert(node);
        }
    }
    let gradients = collect_gradients(root, width, height);
    let patterns = collect_patterns(root, &ids);
    let mut clips = BTreeMap::new();
    for node in root.descendants().filter(|node| node.is_element()) {
        if !node.tag_name().name().eq_ignore_ascii_case("clipPath") {
            continue;
        }
        let Some(id) = node
            .attribute("id")
            .map(str::trim)
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        if let Some(def) = parse_clip_def(node, &ids) {
            clips.insert(id.to_string(), def);
        }
    }
    SvgDefs {
        gradients,
        patterns,
        clips,
        ids,
    }
}

fn parse_clip_def(node: Node, ids: &BTreeMap<String, Node<'_, '_>>) -> Option<ClipDef> {
    let mut path = VectorPath::new();
    let mut rule = FillRule::NonZero;
    let mut any = false;
    let base_transform = parse_transform_list(node.attribute("transform").unwrap_or(""));
    for child in node.children().filter(|child| child.is_element()) {
        if collect_clip_node(
            child,
            ids,
            base_transform,
            &mut path,
            &mut rule,
            &mut any,
            0,
        ) {
            any = true;
        }
    }
    if !any || path.subpaths.is_empty() {
        return None;
    }
    Some(ClipDef { path, rule })
}

fn collect_clip_node(
    node: Node,
    ids: &BTreeMap<String, Node<'_, '_>>,
    parent_transform: Affine,
    path: &mut VectorPath,
    rule: &mut FillRule,
    any: &mut bool,
    depth: usize,
) -> bool {
    if depth > 16 || is_hidden(node) {
        return false;
    }
    let tag = node.tag_name().name().to_ascii_lowercase();
    if matches!(
        tag.as_str(),
        "defs"
            | "clipPath"
            | "mask"
            | "pattern"
            | "lineargradient"
            | "radialgradient"
            | "filter"
            | "style"
            | "title"
            | "desc"
    ) {
        return false;
    }
    if node_rule_is_evenodd(node) {
        *rule = FillRule::EvenOdd;
    }
    let local = parse_transform_list(node.attribute("transform").unwrap_or(""));
    let world = parent_transform * local;
    if tag == "use" {
        let Some(target) = resolve_use_target(node, ids) else {
            return false;
        };
        let x = node.attribute("x").and_then(parse_length).unwrap_or(0.0);
        let y = node.attribute("y").and_then(parse_length).unwrap_or(0.0);
        let offset = Affine {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: x,
            f: y,
        };
        return collect_clip_node(target, ids, world * offset, path, rule, any, depth + 1);
    }
    if matches!(tag.as_str(), "g" | "a" | "switch" | "svg") {
        let mut used = false;
        for child in node.children().filter(|child| child.is_element()) {
            used |= collect_clip_node(child, ids, world, path, rule, any, depth + 1);
        }
        return used;
    }
    let Some(geometry) = shape_local_path(node, &tag) else {
        return false;
    };
    let transformed = geometry.transformed(world);
    if !transformed.subpaths.is_empty() {
        path.subpaths.extend(transformed.subpaths);
        *any = true;
        return true;
    }
    false
}

fn node_rule_is_evenodd(node: Node) -> bool {
    if node
        .attribute("fill-rule")
        .or_else(|| node.attribute("clip-rule"))
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("evenodd"))
    {
        return true;
    }
    if let Some(declarations) = node.attribute("style") {
        for declaration in declarations.split(';') {
            let Some((name, value)) = declaration.split_once(':') else {
                continue;
            };
            let name = name.trim();
            let value = value.trim();
            if (name.eq_ignore_ascii_case("fill-rule") || name.eq_ignore_ascii_case("clip-rule"))
                && value.eq_ignore_ascii_case("evenodd")
            {
                return true;
            }
        }
    }
    false
}

fn resolve_use_target<'a, 'input>(
    node: Node<'a, 'input>,
    ids: &BTreeMap<String, Node<'a, 'input>>,
) -> Option<Node<'a, 'input>> {
    let href = node
        .attribute("href")
        .or_else(|| node.attribute("xlink:href"))
        .map(str::trim)?;
    let id = href.strip_prefix('#')?;
    ids.get(id).copied()
}

fn clip_path_id(node: Node) -> Option<String> {
    let raw = node
        .attribute("clip-path")
        .map(str::to_string)
        .or_else(|| {
            node.attribute("style").and_then(|declarations| {
                declarations.split(';').find_map(|declaration| {
                    let (name, value) = declaration.split_once(':')?;
                    name.trim()
                        .eq_ignore_ascii_case("clip-path")
                        .then(|| value.trim().to_string())
                })
            })
        })?;
    let raw = raw.trim();
    let open = raw.find("url(")?;
    let close = raw[open..].find(')')? + open;
    let target = raw[open + 4..close]
        .trim()
        .trim_matches(|ch| ch == '"' || ch == '\'');
    target
        .strip_prefix('#')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

fn clips_with_node(
    node: Node,
    world: Affine,
    clips: &[ActiveClip],
    defs: &SvgDefs<'_, '_>,
) -> Vec<ActiveClip> {
    let mut next = clips.to_vec();
    if let Some(id) = clip_path_id(node) {
        if let Some(def) = defs.clips.get(&id) {
            next.push(ActiveClip {
                path: def.path.transformed(world),
                rule: def.rule,
            });
        }
    }
    next
}

fn collect_patterns(root: Node, ids: &BTreeMap<String, Node<'_, '_>>) -> BTreeMap<String, Rgba8> {
    let mut patterns = BTreeMap::new();
    for node in root.descendants().filter(|node| node.is_element()) {
        if !node.tag_name().name().eq_ignore_ascii_case("pattern") {
            continue;
        }
        let Some(id) = node
            .attribute("id")
            .map(str::trim)
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        let width = node
            .attribute("width")
            .and_then(parse_length)
            .unwrap_or(0.0);
        let height = node
            .attribute("height")
            .and_then(parse_length)
            .unwrap_or(0.0);
        let tile_area = (width * height).max(1.0);
        let mut weighted = [0.0f64; 4];
        let mut weight_sum = 0.0f64;
        for child in node.children().filter(|child| child.is_element()) {
            let tag = child.tag_name().name().to_ascii_lowercase();
            if tag != "rect" {
                continue;
            }
            let w = child
                .attribute("width")
                .and_then(parse_length)
                .unwrap_or(0.0);
            let h = child
                .attribute("height")
                .and_then(parse_length)
                .unwrap_or(0.0);
            let coverage = ((w * h) as f64 / tile_area as f64).clamp(0.0, 1.0);
            let fill = child.attribute("fill").map(str::to_string).or_else(|| {
                child.attribute("style").and_then(|declarations| {
                    declarations.split(';').find_map(|declaration| {
                        let (name, value) = declaration.split_once(':')?;
                        name.trim()
                            .eq_ignore_ascii_case("fill")
                            .then(|| value.trim().to_string())
                    })
                })
            });
            let Some(color) = parse_color(fill.as_deref().unwrap_or("#000000"), Rgba8::BLACK)
            else {
                continue;
            };
            let opacity = child
                .attribute("fill-opacity")
                .and_then(parse_opacity)
                .or_else(|| {
                    child.attribute("style").and_then(|declarations| {
                        declarations.split(';').find_map(|declaration| {
                            let (name, value) = declaration.split_once(':')?;
                            name.trim()
                                .eq_ignore_ascii_case("fill-opacity")
                                .then(|| parse_opacity(value.trim()))
                                .flatten()
                        })
                    })
                })
                .unwrap_or(1.0);
            let alpha = f64::from(color.a) / 255.0 * f64::from(opacity.clamp(0.0, 1.0));
            let w_alpha = coverage * alpha;
            if w_alpha <= 0.0 {
                continue;
            }
            weighted[0] += f64::from(color.r) * w_alpha;
            weighted[1] += f64::from(color.g) * w_alpha;
            weighted[2] += f64::from(color.b) * w_alpha;
            weighted[3] += w_alpha;
            weight_sum += w_alpha;
        }
        if weight_sum > 0.0 {
            let color = Rgba8::new(
                (weighted[0] / weight_sum).round().clamp(0.0, 255.0) as u8,
                (weighted[1] / weight_sum).round().clamp(0.0, 255.0) as u8,
                (weighted[2] / weight_sum).round().clamp(0.0, 255.0) as u8,
                (weighted[3] * 255.0).round().clamp(0.0, 255.0) as u8,
            );
            patterns.insert(id.to_string(), color);
        } else if ids.contains_key(id) {
            // Motif non approchable : mieux vaut ne rien peindre qu'un aplat noir.
            patterns.insert(id.to_string(), Rgba8::TRANSPARENT);
        }
    }
    patterns
}

fn gradient_attr(node: Node, root: Node, name: &str, depth: usize) -> Option<String> {
    if let Some(value) = node.attribute(name) {
        return Some(value.to_string());
    }
    if depth >= 8 {
        return None;
    }
    let href = node
        .attribute("href")
        .or_else(|| node.attribute("xlink:href"))?;
    let id = href.trim().strip_prefix('#')?;
    let source = root
        .descendants()
        .find(|candidate| candidate.is_element() && candidate.attribute("id") == Some(id))?;
    gradient_attr(source, root, name, depth + 1)
}

fn parse_gradient_number(value: &str, percent_base: f32) -> Option<f32> {
    let value = value.trim();
    if let Some(percent) = value.strip_suffix('%') {
        let number = percent.trim().parse::<f32>().ok()?;
        return Some(number * 0.01 * percent_base);
    }
    parse_length(value)
}

fn parse_gradient_def(
    node: Node,
    root: Node,
    width: f32,
    height: f32,
    depth: usize,
) -> Option<GradientDef> {
    let tag = node.tag_name().name().to_ascii_lowercase();
    let units = match gradient_attr(node, root, "gradientUnits", depth)
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "userspaceonuse" => GradientUnits::UserSpaceOnUse,
        _ => GradientUnits::ObjectBoundingBox,
    };
    let transform = parse_transform_list(
        &gradient_attr(node, root, "gradientTransform", depth).unwrap_or_default(),
    );
    let stops = parse_gradient_stops(node, root, depth);
    if stops.is_empty() {
        return None;
    }
    let (base_x, base_y, base_r) = match units {
        GradientUnits::UserSpaceOnUse => (
            width,
            height,
            (width * width + height * height).sqrt() / std::f32::consts::SQRT_2,
        ),
        GradientUnits::ObjectBoundingBox => (1.0, 1.0, 1.0),
    };
    let kind = if tag == "radialgradient" {
        let attr = |name: &str, default: f32, base: f32| {
            gradient_attr(node, root, name, depth)
                .and_then(|value| parse_gradient_number(&value, base))
                .unwrap_or(default)
        };
        GradientKind::Radial {
            cx: attr("cx", 0.5 * base_x, base_x),
            cy: attr("cy", 0.5 * base_y, base_y),
            r: attr("r", 0.5 * base_r, base_r),
        }
    } else {
        let attr = |name: &str, default: f32, base: f32| {
            gradient_attr(node, root, name, depth)
                .and_then(|value| parse_gradient_number(&value, base))
                .unwrap_or(default)
        };
        GradientKind::Linear {
            x1: attr("x1", 0.0, base_x),
            y1: attr("y1", 0.0, base_y),
            x2: attr("x2", base_x, base_x),
            y2: attr("y2", 0.0, base_y),
        }
    };
    Some(GradientDef {
        kind,
        units,
        transform,
        stops,
    })
}

fn parse_gradient_stops(node: Node, root: Node, depth: usize) -> Vec<GradientStop> {
    let mut stops: Vec<GradientStop> = node
        .children()
        .filter(|child| child.is_element() && child.tag_name().name().eq_ignore_ascii_case("stop"))
        .map(|stop| {
            let offset = gradient_attr(stop, root, "offset", depth)
                .as_deref()
                .and_then(parse_offset)
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);
            let property = |name: &str| -> Option<String> {
                if let Some(declarations) = stop.attribute("style") {
                    for declaration in declarations.split(';') {
                        let Some((key, value)) = declaration.split_once(':') else {
                            continue;
                        };
                        if key.trim().eq_ignore_ascii_case(name) {
                            return Some(value.trim().to_string());
                        }
                    }
                }
                gradient_attr(stop, root, name, depth)
            };
            let color = property("stop-color")
                .and_then(|value| parse_color(&value, Rgba8::BLACK))
                .unwrap_or(Rgba8::BLACK);
            let opacity = property("stop-opacity")
                .and_then(|value| parse_opacity(&value))
                .unwrap_or(1.0);
            let alpha = (color.a as f32 * opacity).round().clamp(0.0, 255.0) as u8;
            GradientStop {
                offset,
                color: Rgba8::new(color.r, color.g, color.b, alpha),
            }
        })
        .collect();
    if stops.is_empty() && depth < 8 {
        let href = node
            .attribute("href")
            .or_else(|| node.attribute("xlink:href"));
        if let Some(id) = href.and_then(|value| value.trim().strip_prefix('#')) {
            if let Some(source) = root
                .descendants()
                .find(|candidate| candidate.is_element() && candidate.attribute("id") == Some(id))
            {
                stops = parse_gradient_stops(source, root, depth + 1);
            }
        }
    }
    stops.sort_by(|a, b| {
        a.offset
            .partial_cmp(&b.offset)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    stops
}

fn parse_offset(value: &str) -> Option<f32> {
    let value = value.trim();
    if let Some(percent) = value.strip_suffix('%') {
        return percent
            .trim()
            .parse::<f32>()
            .ok()
            .map(|number| number * 0.01);
    }
    value.parse::<f32>().ok()
}

fn path_local_bounds(path: &VectorPath) -> Option<(f32, f32, f32, f32)> {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for subpath in &path.subpaths {
        for node in &subpath.nodes {
            if !node.point.is_finite() {
                continue;
            }
            min_x = min_x.min(node.point.x);
            min_y = min_y.min(node.point.y);
            max_x = max_x.max(node.point.x);
            max_y = max_y.max(node.point.y);
        }
    }
    if !min_x.is_finite() || !min_y.is_finite() {
        return None;
    }
    Some((min_x, min_y, max_x, max_y))
}

fn resolve_gradient_fill(
    def: &GradientDef,
    factor: f32,
    local_bounds: Option<(f32, f32, f32, f32)>,
    world: Affine,
) -> Option<Fill> {
    let factor = factor.clamp(0.0, 1.0);
    let stops: Vec<GradientStop> = def
        .stops
        .iter()
        .map(|stop| {
            let alpha = (stop.color.a as f32 * factor).round().clamp(0.0, 255.0) as u8;
            GradientStop {
                offset: stop.offset,
                color: Rgba8::new(stop.color.r, stop.color.g, stop.color.b, alpha),
            }
        })
        .collect();
    if stops.is_empty() || stops.iter().all(|stop| stop.color.a == 0) {
        return None;
    }
    let map_point = |x: f32, y: f32| -> Option<Vec2> {
        match def.units {
            GradientUnits::UserSpaceOnUse => {
                let (gx, gy) = def.transform.apply(x, y);
                let (wx, wy) = world.apply(gx, gy);
                (wx.is_finite() && wy.is_finite()).then_some(Vec2::new(wx, wy))
            }
            GradientUnits::ObjectBoundingBox => {
                let (bx, by, right, bottom) = local_bounds?;
                let width = right - bx;
                let height = bottom - by;
                if width <= 0.0 || height <= 0.0 {
                    return None;
                }
                let (fx, fy) = def.transform.apply(x, y);
                let lx = bx + fx * width;
                let ly = by + fy * height;
                let (wx, wy) = world.apply(lx, ly);
                (wx.is_finite() && wy.is_finite()).then_some(Vec2::new(wx, wy))
            }
        }
    };
    let world_scale = (world.a * world.d - world.b * world.c).abs().sqrt();
    let gradient_scale = (def.transform.a * def.transform.d - def.transform.b * def.transform.c)
        .abs()
        .sqrt();
    match def.kind {
        GradientKind::Linear { x1, y1, x2, y2 } => {
            let start = map_point(x1, y1)?;
            let end = map_point(x2, y2)?;
            Some(Fill::LinearGradient { start, end, stops })
        }
        GradientKind::Radial { cx, cy, r } => {
            let center = map_point(cx, cy)?;
            let radius = match def.units {
                GradientUnits::UserSpaceOnUse => r * gradient_scale * world_scale,
                GradientUnits::ObjectBoundingBox => {
                    let (bx, by, right, bottom) = local_bounds?;
                    let width = (right - bx).max(0.0);
                    let height = (bottom - by).max(0.0);
                    let diagonal = ((width * width + height * height) * 0.5).sqrt();
                    r * gradient_scale * diagonal * world_scale
                }
            };
            if !radius.is_finite() || radius <= 0.0 {
                return None;
            }
            Some(Fill::RadialGradient {
                center,
                radius,
                stops,
            })
        }
    }
}

// ---------------------------------------------------------------------------
// Chemins et formes
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
enum LastCurve {
    None,
    Cubic(Vec2),
    Quadratic(Vec2),
}

struct PathBuilder {
    subpaths: Vec<Subpath>,
    nodes: Vec<PathNode>,
    current: Vec2,
    start: Vec2,
    last_curve: LastCurve,
}

impl PathBuilder {
    fn new() -> Self {
        Self {
            subpaths: Vec::new(),
            nodes: Vec::new(),
            current: Vec2::new(0.0, 0.0),
            start: Vec2::new(0.0, 0.0),
            last_curve: LastCurve::None,
        }
    }

    fn flush_open(&mut self) {
        if !self.nodes.is_empty() {
            self.subpaths.push(Subpath {
                nodes: std::mem::take(&mut self.nodes),
                closed: false,
            });
        }
    }

    fn move_to(&mut self, point: Vec2) {
        self.flush_open();
        self.nodes.push(PathNode::corner(point));
        self.current = point;
        self.start = point;
        self.last_curve = LastCurve::None;
    }

    fn ensure_subpath(&mut self) {
        if self.nodes.is_empty() {
            self.nodes.push(PathNode::corner(self.current));
            self.start = self.current;
        }
    }

    fn line_to(&mut self, point: Vec2) {
        self.ensure_subpath();
        self.nodes.push(PathNode::corner(point));
        self.current = point;
        self.last_curve = LastCurve::None;
    }

    fn cubic_to(&mut self, control1: Vec2, control2: Vec2, point: Vec2) {
        self.ensure_subpath();
        let previous = self.nodes.last_mut().expect("sous-tracé amorcé");
        previous.out_handle = Some(Vec2::new(
            control1.x - previous.point.x,
            control1.y - previous.point.y,
        ));
        let smooth = handles_are_smooth(
            previous.in_handle,
            Some(Vec2::new(
                control1.x - previous.point.x,
                control1.y - previous.point.y,
            )),
        );
        previous.smooth = smooth && previous.in_handle.is_some();
        self.nodes.push(PathNode {
            point,
            in_handle: Some(Vec2::new(control2.x - point.x, control2.y - point.y)),
            out_handle: None,
            smooth: false,
        });
        self.current = point;
        self.last_curve = LastCurve::Cubic(control2);
    }

    fn quadratic_to(&mut self, control: Vec2, point: Vec2) {
        let start = self.current;
        let control1 = Vec2::new(
            start.x + (control.x - start.x) * 2.0 / 3.0,
            start.y + (control.y - start.y) * 2.0 / 3.0,
        );
        let control2 = Vec2::new(
            point.x + (control.x - point.x) * 2.0 / 3.0,
            point.y + (control.y - point.y) * 2.0 / 3.0,
        );
        self.cubic_to(control1, control2, point);
        self.last_curve = LastCurve::Quadratic(control);
    }

    fn close(&mut self) {
        if self.nodes.is_empty() {
            return;
        }
        if self.nodes.len() > 1 && points_close(self.nodes.last().unwrap().point, self.start) {
            let last = self.nodes.pop().unwrap();
            if let Some(in_handle) = last.in_handle {
                if let Some(first) = self.nodes.first_mut() {
                    first.in_handle = Some(in_handle);
                }
            }
        }
        self.subpaths.push(Subpath {
            nodes: std::mem::take(&mut self.nodes),
            closed: true,
        });
        self.current = self.start;
        self.last_curve = LastCurve::None;
    }

    fn finish(mut self) -> VectorPath {
        self.flush_open();
        VectorPath {
            subpaths: self.subpaths,
        }
    }
}

fn points_close(a: Vec2, b: Vec2) -> bool {
    (a.x - b.x).abs() <= 1e-4 && (a.y - b.y).abs() <= 1e-4
}

fn handles_are_smooth(in_handle: Option<Vec2>, out_handle: Option<Vec2>) -> bool {
    let (Some(in_handle), Some(out_handle)) = (in_handle, out_handle) else {
        return false;
    };
    let cross = in_handle.x * out_handle.y - in_handle.y * out_handle.x;
    let dot = in_handle.x * out_handle.x + in_handle.y * out_handle.y;
    cross.abs() <= 1e-3 * (in_handle.length() * out_handle.length()).max(1.0) && dot < 0.0
}

fn parse_path_data(data: &str) -> VectorPath {
    let mut scanner = Scanner::new(data);
    let mut builder = PathBuilder::new();
    let mut command: Option<u8> = None;
    let mut move_command: Option<u8> = None;
    loop {
        scanner.skip_separators();
        if scanner.is_eof() {
            break;
        }
        let byte = scanner.peek().unwrap_or(0);
        if byte.is_ascii_alphabetic() {
            scanner.pos += 1;
            command = Some(byte);
            if matches!(byte, b'M' | b'm') {
                move_command = Some(byte);
            }
        }
        let Some(cmd) = command else {
            break;
        };
        let relative = cmd.is_ascii_lowercase();
        let upper = cmd.to_ascii_uppercase();
        let origin = builder.current;
        let read_point = |scanner: &mut Scanner, builder: &PathBuilder| -> Option<Vec2> {
            let x = scanner.parse_number()?;
            let y = scanner.parse_number()?;
            let point = if relative {
                Vec2::new(builder.current.x + x, builder.current.y + y)
            } else {
                Vec2::new(x, y)
            };
            Some(point)
        };
        match upper {
            b'M' => {
                let Some(point) = read_point(&mut scanner, &builder) else {
                    break;
                };
                builder.move_to(point);
                command = Some(if relative { b'l' } else { b'L' });
            }
            b'L' => {
                let Some(point) = read_point(&mut scanner, &builder) else {
                    break;
                };
                builder.line_to(point);
            }
            b'H' => {
                let Some(x) = scanner.parse_number() else {
                    break;
                };
                let point = Vec2::new(
                    if relative { builder.current.x + x } else { x },
                    builder.current.y,
                );
                builder.line_to(point);
            }
            b'V' => {
                let Some(y) = scanner.parse_number() else {
                    break;
                };
                let point = Vec2::new(
                    builder.current.x,
                    if relative { builder.current.y + y } else { y },
                );
                builder.line_to(point);
            }
            b'C' => {
                let Some(c1) = read_point(&mut scanner, &builder) else {
                    break;
                };
                let Some(c2) = read_point(&mut scanner, &builder) else {
                    break;
                };
                let Some(end) = read_point(&mut scanner, &builder) else {
                    break;
                };
                builder.cubic_to(c1, c2, end);
            }
            b'S' => {
                let c1 = match builder.last_curve {
                    LastCurve::Cubic(previous) => {
                        Vec2::new(origin.x * 2.0 - previous.x, origin.y * 2.0 - previous.y)
                    }
                    _ => origin,
                };
                let Some(c2) = read_point(&mut scanner, &builder) else {
                    break;
                };
                let Some(end) = read_point(&mut scanner, &builder) else {
                    break;
                };
                builder.cubic_to(c1, c2, end);
            }
            b'Q' => {
                let Some(control) = read_point(&mut scanner, &builder) else {
                    break;
                };
                let Some(end) = read_point(&mut scanner, &builder) else {
                    break;
                };
                builder.quadratic_to(control, end);
            }
            b'T' => {
                let control = match builder.last_curve {
                    LastCurve::Quadratic(previous) => {
                        Vec2::new(origin.x * 2.0 - previous.x, origin.y * 2.0 - previous.y)
                    }
                    _ => origin,
                };
                let Some(end) = read_point(&mut scanner, &builder) else {
                    break;
                };
                builder.quadratic_to(control, end);
            }
            b'A' => {
                let Some(rx) = scanner.parse_number() else {
                    break;
                };
                let Some(ry) = scanner.parse_number() else {
                    break;
                };
                let Some(rotation) = scanner.parse_number() else {
                    break;
                };
                let Some(large_arc) = scanner.parse_flag() else {
                    break;
                };
                let Some(sweep) = scanner.parse_flag() else {
                    break;
                };
                let Some(end) = read_point(&mut scanner, &builder) else {
                    break;
                };
                append_arc(
                    &mut builder,
                    rx.abs(),
                    ry.abs(),
                    rotation,
                    large_arc,
                    sweep,
                    end,
                );
                builder.last_curve = LastCurve::None;
            }
            b'Z' => {
                builder.close();
                command = move_command;
            }
            _ => break,
        }
    }
    builder.finish()
}

#[allow(clippy::too_many_arguments)]
fn append_arc(
    builder: &mut PathBuilder,
    rx: f32,
    ry: f32,
    x_axis_rotation: f32,
    large_arc: bool,
    sweep: bool,
    end: Vec2,
) {
    let start = builder.current;
    if points_close(start, end) {
        return;
    }
    if rx <= 1e-6 || ry <= 1e-6 {
        builder.line_to(end);
        return;
    }
    let phi = x_axis_rotation.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let dx = (start.x - end.x) * 0.5;
    let dy = (start.y - end.y) * 0.5;
    let x1 = cos_phi * dx + sin_phi * dy;
    let y1 = -sin_phi * dx + cos_phi * dy;
    let mut rx = rx;
    let mut ry = ry;
    let lambda = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if lambda > 1.0 {
        let factor = lambda.sqrt();
        rx *= factor;
        ry *= factor;
    }
    let numerator = (rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1).max(0.0);
    let denominator = (rx * rx * y1 * y1 + ry * ry * x1 * x1).max(f32::EPSILON);
    let sign = if large_arc != sweep { 1.0 } else { -1.0 };
    let coefficient = sign * (numerator / denominator).sqrt();
    let cx_prime = coefficient * (rx * y1 / ry);
    let cy_prime = coefficient * (-ry * x1 / rx);
    let cx = cos_phi * cx_prime - sin_phi * cy_prime + (start.x + end.x) * 0.5;
    let cy = sin_phi * cx_prime + cos_phi * cy_prime + (start.y + end.y) * 0.5;
    let ux = (x1 - cx_prime) / rx;
    let uy = (y1 - cy_prime) / ry;
    let vx = (-x1 - cx_prime) / rx;
    let vy = (-y1 - cy_prime) / ry;
    let theta1 = uy.atan2(ux);
    let mut delta = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    if !sweep && delta > 0.0 {
        delta -= 2.0 * PI;
    } else if sweep && delta < 0.0 {
        delta += 2.0 * PI;
    }
    let segments = ((delta.abs() / (PI * 0.5)).ceil() as usize).max(1);
    let step = delta / segments as f32;
    let k = 4.0 / 3.0 * (step * 0.25).tan();
    let point_at = |angle: f32| -> Vec2 {
        let (sin, cos) = angle.sin_cos();
        Vec2::new(
            cx + rx * cos * cos_phi - ry * sin * sin_phi,
            cy + rx * cos * sin_phi + ry * sin * cos_phi,
        )
    };
    let derivative_at = |angle: f32| -> Vec2 {
        let (sin, cos) = angle.sin_cos();
        Vec2::new(
            -rx * sin * cos_phi - ry * cos * sin_phi,
            -rx * sin * sin_phi + ry * cos * cos_phi,
        )
    };
    for index in 0..segments {
        let angle1 = theta1 + step * index as f32;
        let angle2 = angle1 + step;
        let point1 = point_at(angle1);
        let point2 = if index + 1 == segments {
            end
        } else {
            point_at(angle2)
        };
        let d1 = derivative_at(angle1);
        let d2 = derivative_at(angle2);
        let control1 = Vec2::new(point1.x + k * d1.x, point1.y + k * d1.y);
        let control2 = Vec2::new(point2.x - k * d2.x, point2.y - k * d2.y);
        builder.cubic_to(control1, control2, point2);
    }
}

fn ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32) -> VectorPath {
    let mut builder = PathBuilder::new();
    if !cx.is_finite()
        || !cy.is_finite()
        || !rx.is_finite()
        || !ry.is_finite()
        || rx <= 0.0
        || ry <= 0.0
    {
        return builder.finish();
    }
    const KAPPA: f32 = 0.552_284_8;
    let kx = rx * KAPPA;
    let ky = ry * KAPPA;
    builder.move_to(Vec2::new(cx + rx, cy));
    builder.cubic_to(
        Vec2::new(cx + rx, cy + ky),
        Vec2::new(cx + kx, cy + ry),
        Vec2::new(cx, cy + ry),
    );
    builder.cubic_to(
        Vec2::new(cx - kx, cy + ry),
        Vec2::new(cx - rx, cy + ky),
        Vec2::new(cx - rx, cy),
    );
    builder.cubic_to(
        Vec2::new(cx - rx, cy - ky),
        Vec2::new(cx - kx, cy - ry),
        Vec2::new(cx, cy - ry),
    );
    builder.cubic_to(
        Vec2::new(cx + kx, cy - ry),
        Vec2::new(cx + rx, cy - ky),
        Vec2::new(cx + rx, cy),
    );
    builder.close();
    builder.finish()
}

fn rect_path(x: f32, y: f32, width: f32, height: f32, rx: f32, ry: f32) -> VectorPath {
    let mut builder = PathBuilder::new();
    if !x.is_finite()
        || !y.is_finite()
        || !width.is_finite()
        || !height.is_finite()
        || width <= 0.0
        || height <= 0.0
    {
        return builder.finish();
    }
    let rx = rx.clamp(0.0, width * 0.5);
    let ry = ry.clamp(0.0, height * 0.5);
    if rx <= 0.0 || ry <= 0.0 {
        builder.move_to(Vec2::new(x, y));
        builder.line_to(Vec2::new(x + width, y));
        builder.line_to(Vec2::new(x + width, y + height));
        builder.line_to(Vec2::new(x, y + height));
        builder.close();
        return builder.finish();
    }
    const KAPPA: f32 = 0.552_284_8;
    let kx = rx * KAPPA;
    let ky = ry * KAPPA;
    builder.move_to(Vec2::new(x + rx, y));
    builder.line_to(Vec2::new(x + width - rx, y));
    builder.cubic_to(
        Vec2::new(x + width - rx + kx, y),
        Vec2::new(x + width, y + ry - ky),
        Vec2::new(x + width, y + ry),
    );
    builder.line_to(Vec2::new(x + width, y + height - ry));
    builder.cubic_to(
        Vec2::new(x + width, y + height - ry + ky),
        Vec2::new(x + width - rx + kx, y + height),
        Vec2::new(x + width - rx, y + height),
    );
    builder.line_to(Vec2::new(x + rx, y + height));
    builder.cubic_to(
        Vec2::new(x + rx - kx, y + height),
        Vec2::new(x, y + height - ry + ky),
        Vec2::new(x, y + height - ry),
    );
    builder.line_to(Vec2::new(x, y + ry));
    builder.cubic_to(
        Vec2::new(x, y + ry - ky),
        Vec2::new(x + rx - kx, y),
        Vec2::new(x + rx, y),
    );
    builder.close();
    builder.finish()
}

fn poly_path(points: &[Vec2], closed: bool) -> VectorPath {
    let mut builder = PathBuilder::new();
    let Some(first) = points.first().copied() else {
        return builder.finish();
    };
    builder.move_to(first);
    for point in points.iter().skip(1) {
        builder.line_to(*point);
    }
    if closed {
        builder.close();
    }
    builder.finish()
}

// ---------------------------------------------------------------------------
// Parcours du document SVG
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct RawShape {
    path: VectorPath,
    fill: Option<Fill>,
    stroke: Option<PathStroke>,
    fill_rule: FillRule,
    name: String,
}

fn is_hidden(node: Node) -> bool {
    if node
        .attribute("display")
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("none"))
    {
        return true;
    }
    if node
        .attribute("visibility")
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("hidden"))
    {
        return true;
    }
    if let Some(declarations) = node.attribute("style") {
        for declaration in declarations.split(';') {
            let Some((name, value)) = declaration.split_once(':') else {
                continue;
            };
            let name = name.trim();
            let value = value.trim();
            if name.eq_ignore_ascii_case("display") && value.eq_ignore_ascii_case("none") {
                return true;
            }
            if name.eq_ignore_ascii_case("visibility") && value.eq_ignore_ascii_case("hidden") {
                return true;
            }
        }
    }
    false
}

fn shape_name(node: Node, tag: &str) -> String {
    if let Some(id) = node
        .attribute("id")
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        return id.to_string();
    }
    match tag {
        "rect" => "Rectangle",
        "circle" => "Cercle",
        "ellipse" => "Ellipse",
        "line" => "Ligne",
        "polygon" => "Polygone",
        "polyline" => "Polyligne",
        _ => "Tracé",
    }
    .to_string()
}

fn shape_local_path(node: Node, tag: &str) -> Option<VectorPath> {
    match tag {
        "path" => node.attribute("d").map(parse_path_data),
        "rect" => {
            let x = node.attribute("x").and_then(parse_length).unwrap_or(0.0);
            let y = node.attribute("y").and_then(parse_length).unwrap_or(0.0);
            let width = node
                .attribute("width")
                .and_then(parse_length)
                .unwrap_or(0.0);
            let height = node
                .attribute("height")
                .and_then(parse_length)
                .unwrap_or(0.0);
            let rx_attr = node.attribute("rx").and_then(parse_length);
            let ry_attr = node.attribute("ry").and_then(parse_length);
            let rx = rx_attr.or(ry_attr).unwrap_or(0.0);
            let ry = ry_attr.or(rx_attr).unwrap_or(0.0);
            Some(rect_path(x, y, width, height, rx, ry))
        }
        "circle" => {
            let cx = node.attribute("cx").and_then(parse_length).unwrap_or(0.0);
            let cy = node.attribute("cy").and_then(parse_length).unwrap_or(0.0);
            let r = node.attribute("r").and_then(parse_length).unwrap_or(0.0);
            Some(ellipse_path(cx, cy, r, r))
        }
        "ellipse" => {
            let cx = node.attribute("cx").and_then(parse_length).unwrap_or(0.0);
            let cy = node.attribute("cy").and_then(parse_length).unwrap_or(0.0);
            let rx = node.attribute("rx").and_then(parse_length).unwrap_or(0.0);
            let ry = node.attribute("ry").and_then(parse_length).unwrap_or(0.0);
            Some(ellipse_path(cx, cy, rx, ry))
        }
        "line" => {
            let x1 = node.attribute("x1").and_then(parse_length).unwrap_or(0.0);
            let y1 = node.attribute("y1").and_then(parse_length).unwrap_or(0.0);
            let x2 = node.attribute("x2").and_then(parse_length).unwrap_or(0.0);
            let y2 = node.attribute("y2").and_then(parse_length).unwrap_or(0.0);
            Some(poly_path(&[Vec2::new(x1, y1), Vec2::new(x2, y2)], false))
        }
        "polyline" | "polygon" => node.attribute("points").map(|points| {
            let values = parse_number_list(points);
            let points: Vec<Vec2> = values
                .chunks_exact(2)
                .map(|pair| Vec2::new(pair[0], pair[1]))
                .collect();
            poly_path(&points, tag == "polygon")
        }),
        _ => None,
    }
}

fn walk(
    node: Node,
    parent_style: &Style,
    parent_transform: Affine,
    clips: &[ActiveClip],
    defs: &SvgDefs<'_, '_>,
    out: &mut Vec<RawShape>,
    depth: usize,
) {
    if depth > 32 {
        return;
    }
    let tag = node.tag_name().name().to_ascii_lowercase();
    if matches!(
        tag.as_str(),
        "defs"
            | "clippath"
            | "mask"
            | "symbol"
            | "pattern"
            | "lineargradient"
            | "radialgradient"
            | "stop"
            | "filter"
            | "style"
            | "script"
            | "metadata"
            | "title"
            | "desc"
            | "text"
            | "tspan"
            | "image"
    ) {
        return;
    }
    if is_hidden(node) {
        return;
    }
    let style = resolve_style(node, parent_style);
    let local_transform = parse_transform_list(node.attribute("transform").unwrap_or(""));
    let world = parent_transform * local_transform;
    if tag == "use" {
        let Some(target) = resolve_use_target(node, &defs.ids) else {
            return;
        };
        let x = node.attribute("x").and_then(parse_length).unwrap_or(0.0);
        let y = node.attribute("y").and_then(parse_length).unwrap_or(0.0);
        let offset = Affine {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: x,
            f: y,
        };
        let next_clips = clips_with_node(node, world, clips, defs);
        walk(
            target,
            &style,
            world * offset,
            &next_clips,
            defs,
            out,
            depth + 1,
        );
        return;
    }
    match tag.as_str() {
        "g" | "a" | "switch" | "svg" => {
            let next_clips = clips_with_node(node, world, clips, defs);
            for child in node.children().filter(|child| child.is_element()) {
                walk(child, &style, world, &next_clips, defs, out, depth + 1);
            }
        }
        "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" => {
            if let Some(path) = shape_local_path(node, &tag) {
                let shape_clips = clips_with_node(node, world, clips, defs);
                let name = shape_name(node, &tag);
                push_shape(path, &style, world, &shape_clips, defs, &name, out);
            }
        }
        _ => {}
    }
}

fn solid_fill(color: Rgba8, factor: f32) -> Option<Fill> {
    let alpha = (color.a as f32 * factor).round().clamp(0.0, 255.0);
    if alpha <= 0.0 {
        return None;
    }
    Some(Fill::Solid(Rgba8::new(
        color.r,
        color.g,
        color.b,
        alpha as u8,
    )))
}

fn push_shape(
    path: VectorPath,
    style: &Style,
    world: Affine,
    clips: &[ActiveClip],
    defs: &SvgDefs<'_, '_>,
    name: &str,
    out: &mut Vec<RawShape>,
) {
    if path.subpaths.is_empty() {
        return;
    }
    let local_bounds = path_local_bounds(&path);
    let transformed = path.transformed(world);
    let scale = ((world.a * world.d - world.b * world.c).abs()).sqrt();
    if !scale.is_finite() || scale <= 1e-6 {
        return;
    }
    let opacity = style.opacity.clamp(0.0, 1.0);
    let fill_factor = style.fill_opacity.clamp(0.0, 1.0) * opacity;
    let fill = match &style.fill {
        Paint::None => None,
        Paint::Color(color) => solid_fill(*color, fill_factor),
        Paint::Reference(id) => {
            if let Some(def) = defs.gradients.get(id) {
                resolve_gradient_fill(def, fill_factor, local_bounds, world)
                    .or_else(|| solid_fill(style.color, fill_factor))
            } else if let Some(color) = defs.patterns.get(id) {
                solid_fill(*color, fill_factor)
            } else {
                solid_fill(style.color, fill_factor)
            }
        }
    };
    let clipped_fill_path = if fill.is_some() && !clips.is_empty() {
        Some(clip_path_to_fill(&transformed, style.fill_rule, clips))
    } else {
        None
    };
    let fill = match (&fill, &clipped_fill_path) {
        (Some(_), Some(path)) if path.subpaths.is_empty() => None,
        _ => fill,
    };
    let stroke_factor = style.stroke_opacity.clamp(0.0, 1.0) * opacity;
    let (stroke_color, stroke_gradient) = match &style.stroke {
        Paint::None => (None, None),
        Paint::Color(color) => (Some(*color), None),
        Paint::Reference(id) => {
            if let Some(def) = defs.gradients.get(id) {
                let gradient = resolve_gradient_fill(def, stroke_factor, local_bounds, world);
                let color = gradient
                    .as_ref()
                    .and_then(fill_first_stop_color)
                    .or_else(|| def.stops.first().map(|stop| stop.color))
                    .unwrap_or(style.color);
                (Some(color), gradient)
            } else if let Some(color) = defs.patterns.get(id) {
                (Some(*color), None)
            } else {
                (Some(Rgba8::BLACK), None)
            }
        }
    };
    let stroke = stroke_color.and_then(|color| {
        let alpha = (color.a as f32 * style.stroke_opacity.clamp(0.0, 1.0) * opacity)
            .round()
            .clamp(0.0, 255.0);
        let width = style.stroke_width * scale;
        if (alpha <= 0.0 && stroke_gradient.is_none()) || !width.is_finite() || width <= 0.0 {
            None
        } else {
            Some(PathStroke {
                color: Rgba8::new(color.r, color.g, color.b, alpha as u8),
                width,
                cap: style.cap,
                join: style.join,
                dash: style
                    .dash
                    .iter()
                    .map(|value| value * scale)
                    .filter(|value| value.is_finite() && *value >= 0.0)
                    .collect(),

                gradient: stroke_gradient,

                opacity: 1.0,
            })
        }
    });
    if fill.is_none() && stroke.is_none() {
        return;
    }
    let final_path = clipped_fill_path
        .filter(|path| !path.subpaths.is_empty())
        .unwrap_or(transformed);
    let fill_rule = if fill.is_some() && !clips.is_empty() {
        FillRule::NonZero
    } else {
        style.fill_rule
    };
    out.push(RawShape {
        path: final_path,
        fill,
        stroke,
        fill_rule,
        name: name.to_string(),
    });
}

fn fill_first_stop_color(fill: &Fill) -> Option<Rgba8> {
    match fill {
        Fill::Solid(color) => Some(*color),
        Fill::LinearGradient { stops, .. } | Fill::RadialGradient { stops, .. } => {
            stops.first().map(|stop| stop.color)
        }
    }
}

fn flatten_fill_contours(path: &VectorPath) -> Vec<Vec<[f32; 2]>> {
    let mut contours = Vec::new();
    for points in path.flatten(0.3) {
        let mut cleaned: Vec<[f32; 2]> = Vec::with_capacity(points.len());
        for point in points {
            if !point.x.is_finite() || !point.y.is_finite() {
                continue;
            }
            let next = [point.x, point.y];
            if cleaned.last().is_some_and(|last| {
                (last[0] - next[0]).abs() <= 1e-5 && (last[1] - next[1]).abs() <= 1e-5
            }) {
                continue;
            }
            cleaned.push(next);
        }
        if cleaned.len() >= 2 {
            let first = cleaned[0];
            let last = cleaned[cleaned.len() - 1];
            if (first[0] - last[0]).abs() <= 1e-5 && (first[1] - last[1]).abs() <= 1e-5 {
                cleaned.pop();
            }
        }
        if cleaned.len() >= 3 {
            contours.push(cleaned);
        }
    }
    contours
}

fn contours_from_shapes(shapes: Vec<Vec<Vec<[f32; 2]>>>) -> Vec<Vec<[f32; 2]>> {
    let mut contours = Vec::new();
    for shape in shapes {
        for contour in shape {
            let points: Vec<[f32; 2]> = contour
                .into_iter()
                .filter(|point| point[0].is_finite() && point[1].is_finite())
                .collect();
            if points.len() >= 3 {
                contours.push(points);
            }
        }
    }
    contours
}

fn normalized_clip_contours(contours: Vec<Vec<[f32; 2]>>, rule: FillRule) -> Vec<Vec<[f32; 2]>> {
    if rule == FillRule::NonZero || contours.is_empty() {
        return contours;
    }
    let empty: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut overlay = FloatOverlay::<[f32; 2]>::from_subj_and_clip(&contours, &empty);
    contours_from_shapes(overlay.overlay(OverlayRule::Subject, OverlayFillRule::EvenOdd))
}

fn intersect_paths(
    subject: &VectorPath,
    subject_rule: FillRule,
    clip: &VectorPath,
    clip_rule: FillRule,
) -> VectorPath {
    let subject_contours = normalized_clip_contours(flatten_fill_contours(subject), subject_rule);
    let clip_contours = normalized_clip_contours(flatten_fill_contours(clip), clip_rule);
    if subject_contours.is_empty() || clip_contours.is_empty() {
        return VectorPath::new();
    }
    let mut overlay =
        FloatOverlay::<[f32; 2]>::from_subj_and_clip(&subject_contours, &clip_contours);
    let contours =
        contours_from_shapes(overlay.overlay(OverlayRule::Intersect, OverlayFillRule::NonZero));
    VectorPath {
        subpaths: contours
            .into_iter()
            .filter(|contour| contour.len() >= 3)
            .map(|contour| Subpath {
                nodes: contour
                    .into_iter()
                    .map(|point| PathNode::corner(Vec2::new(point[0], point[1])))
                    .collect(),
                closed: true,
            })
            .collect(),
    }
}

fn clip_path_to_fill(path: &VectorPath, rule: FillRule, clips: &[ActiveClip]) -> VectorPath {
    let mut clipped = path.clone();
    let mut current_rule = rule;
    for clip in clips {
        clipped = intersect_paths(&clipped, current_rule, &clip.path, clip.rule);
        if clipped.subpaths.is_empty() {
            return clipped;
        }
        current_rule = FillRule::NonZero;
    }
    clipped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(xml: &str) -> SvgImport {
        parse_svg(xml.as_bytes()).expect("SVG valide")
    }

    #[test]
    fn parse_un_path_avec_viewbox_et_couleur() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 100 50">
            <path d="M10 10 L90 10 L90 40 Z" fill="#ff0000"/>
        </svg>"##;
        let imported = parse(svg);
        assert_eq!(imported.width, 200.0);
        assert_eq!(imported.height, 100.0);
        assert_eq!(imported.layers.len(), 1);
        let data = &imported.layers[0].data;
        assert_eq!(data.path.subpaths.len(), 1);
        let subpath = &data.path.subpaths[0];
        assert!(subpath.closed);
        assert_eq!(subpath.nodes.len(), 3);
        // Le viewBox 100×50 est mis à l'échelle ×2 dans le viewport 200×100.
        assert_eq!(subpath.nodes[0].point, Vec2::new(20.0, 20.0));
        assert_eq!(subpath.nodes[2].point, Vec2::new(180.0, 80.0));
        assert_eq!(data.fill, Some(Fill::Solid(Rgba8::rgb(255, 0, 0))));
        assert!(data.stroke.is_none());
    }

    #[test]
    fn parse_formes_de_base_et_transformations() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
            <g transform="translate(10 20)" fill="rgb(0, 128, 255)">
                <rect x="0" y="0" width="20" height="10"/>
                <circle cx="50" cy="50" r="5" stroke="black" stroke-width="2"/>
            </g>
        </svg>"##;
        let imported = parse(svg);
        assert_eq!(imported.width, 100.0);
        assert_eq!(imported.height, 100.0);
        // Le cercle a un contour, le rectangle non : deux styles, deux calques.
        assert_eq!(imported.layers.len(), 2);
        let rect_data = &imported.layers[0].data;
        assert_eq!(rect_data.path.subpaths.len(), 1);
        let rect = &rect_data.path.subpaths[0];
        assert!(rect.closed);
        assert_eq!(rect.nodes.len(), 4);
        assert_eq!(rect.nodes[0].point, Vec2::new(10.0, 20.0));
        assert_eq!(rect.nodes[2].point, Vec2::new(30.0, 30.0));
        assert_eq!(rect_data.fill, Some(Fill::Solid(Rgba8::rgb(0, 128, 255))));
        assert!(rect_data.stroke.is_none());

        let circle_data = &imported.layers[1].data;
        assert_eq!(circle_data.path.subpaths.len(), 1);
        let circle = &circle_data.path.subpaths[0];
        assert!(circle.closed);
        assert_eq!(circle.nodes.len(), 4);
        assert_eq!(circle.nodes[0].point, Vec2::new(65.0, 70.0));
        let stroke = circle_data.stroke.clone().expect("contour");
        assert_eq!(stroke.width, 2.0);
        assert_eq!(stroke.color, Rgba8::BLACK);
    }

    #[test]
    fn parse_commandes_relatives_quadratiques_arcs_et_style() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <path d="m 10 10 h 20 v 20 h -20 z M 40 10 Q 50 0 60 10 T 80 10 A 10 10 0 0 1 70 30"
                fill="none" stroke="#0f08" stroke-width="4" stroke-linecap="round"
                stroke-linejoin="bevel" stroke-dasharray="4 2" style="opacity:0.5"/>
        </svg>"##;
        let imported = parse(svg);
        assert_eq!(imported.layers.len(), 1);
        let data = &imported.layers[0].data;
        assert_eq!(data.path.subpaths.len(), 2);
        let first = &data.path.subpaths[0];
        assert!(first.closed);
        assert_eq!(first.nodes.len(), 4);
        let second = &data.path.subpaths[1];
        assert!(!second.closed);
        assert!(second.nodes.len() >= 4);
        assert_eq!(second.nodes[0].point, Vec2::new(40.0, 10.0));
        assert!(data.fill.is_none());
        let stroke = data.stroke.clone().expect("contour");
        assert_eq!(stroke.width, 4.0);
        assert_eq!(stroke.cap, LineCap::Round);
        assert_eq!(stroke.join, LineJoin::Bevel);
        assert_eq!(stroke.dash, vec![4.0, 2.0]);
        // #0f08 = vert 0xFF, alpha 0x88, multiplié par l'opacité 0,5.
        assert_eq!(stroke.color.r, 0);
        assert_eq!(stroke.color.g, 255);
        assert_eq!(stroke.color.b, 0);
        assert!(stroke.color.a > 60 && stroke.color.a < 75);
    }

    #[test]
    fn parse_degrades_lineaires_et_conserve_les_couleurs() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 362 362">
            <defs>
                <linearGradient id="fond" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="0" y2="362">
                    <stop offset="0" stop-color="#009100"/>
                    <stop offset="0.06" stop-color="#009700"/>
                    <stop offset="1" stop-color="#92F200"/>
                </linearGradient>
                <linearGradient id="plume" gradientUnits="userSpaceOnUse" x1="0" y1="85" x2="0" y2="306">
                    <stop offset="0" stop-color="#F2F9F2"/>
                    <stop offset="1" stop-color="#D5F5D4"/>
                </linearGradient>
            </defs>
            <rect width="362" height="362" fill="url(#fond)"/>
            <path fill="url(#plume)" d="M298 54 L66 312 Z"/>
        </svg>"##;
        let imported = parse(svg);
        assert_eq!(imported.layers.len(), 2);
        assert_eq!(imported.layers[0].name, "Rectangle");
        assert_eq!(imported.layers[1].name, "Tracé");
        let scale = 512.0 / 362.0;

        let Some(Fill::LinearGradient { start, end, stops }) =
            imported.layers[0].data.fill.as_ref()
        else {
            panic!("le fond doit porter un dégradé linéaire");
        };
        assert!((start.x).abs() < 1e-3 && (start.y).abs() < 1e-3);
        assert!((end.x).abs() < 1e-3 && (end.y - 512.0).abs() < 1e-2);
        assert_eq!(stops.len(), 3);
        assert_eq!(stops[0].color, Rgba8::rgb(0x00, 0x91, 0x00));
        assert_eq!(stops[1].color, Rgba8::rgb(0x00, 0x97, 0x00));
        assert_eq!(stops[2].color, Rgba8::rgb(0x92, 0xF2, 0x00));

        let Some(Fill::LinearGradient { start, end, stops }) =
            imported.layers[1].data.fill.as_ref()
        else {
            panic!("la plume doit porter un dégradé linéaire");
        };
        assert!((start.x).abs() < 1e-3 && (start.y - 85.0 * scale).abs() < 1e-2);
        assert!((end.x).abs() < 1e-3 && (end.y - 306.0 * scale).abs() < 1e-2);
        assert_eq!(stops.len(), 2);
        assert_eq!(stops[0].color, Rgba8::rgb(0xF2, 0xF9, 0xF2));
        assert_eq!(stops[1].color, Rgba8::rgb(0xD5, 0xF5, 0xD4));
        let path = &imported.layers[1].data.path.subpaths[0];
        assert!((path.nodes[0].point.x - 298.0 * scale).abs() < 1e-2);
        assert!((path.nodes[0].point.y - 54.0 * scale).abs() < 1e-2);
    }

    #[test]
    fn resout_use_clippath_degrade_de_contour_et_motif() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">
            <defs>
                <path id="sq" d="M10 10H90V90H10Z"/>
                <clipPath id="clip"><use href="#sq"/></clipPath>
                <linearGradient id="g">
                    <stop offset="0" stop-color="#ff0000"/>
                    <stop offset="1" stop-color="#0000ff"/>
                </linearGradient>
                <pattern id="pat" width="10" height="10">
                    <rect width="5" height="5" fill="#00ff00" fill-opacity="0.5"/>
                </pattern>
            </defs>
            <use href="#sq" fill="#ff0000"/>
            <g clip-path="url(#clip)">
                <rect width="100" height="100" fill="url(#pat)"/>
            </g>
            <path d="M0 0L10 10" fill="none" stroke="url(#g)" stroke-width="2"/>
        </svg>"##;
        let imported = parse(svg);
        assert!(imported.layers.len() >= 3);

        let use_layer = imported
            .layers
            .iter()
            .find(|layer| layer.data.fill == Some(Fill::Solid(Rgba8::rgb(255, 0, 0))))
            .expect("la forme <use> doit être résolue avec son remplissage");
        let use_bounds = use_layer.data.path.bounds();
        assert!((use_bounds.x as f32 - 10.0).abs() < 0.01);
        assert!((use_bounds.width as f32 - 80.0).abs() < 0.01);

        let clipped = imported
            .layers
            .iter()
            .find(|layer| layer.name == "Rectangle")
            .expect("le rectangle clippé doit être présent");
        let clipped_bounds = clipped.data.path.bounds();
        assert!((clipped_bounds.x as f32 - 10.0).abs() < 0.01);
        assert!((clipped_bounds.y as f32 - 10.0).abs() < 0.01);
        assert!((clipped_bounds.width as f32 - 80.0).abs() < 0.01);
        assert!((clipped_bounds.height as f32 - 80.0).abs() < 0.01);
        let pattern_fill = clipped.data.fill.as_ref().expect("remplissage motif");
        assert!(pattern_fill.has_visible_color());

        let stroke_layer = imported
            .layers
            .iter()
            .find(|layer| layer.data.stroke.is_some())
            .expect("le tracé avec contour dégradé");
        let stroke = stroke_layer.data.stroke.as_ref().unwrap();
        assert!(stroke.gradient.is_some());
    }

    #[test]
    fn refuse_un_xml_invalide_ou_sans_forme() {
        assert!(parse_svg(b"<svg><path d='M0 0'").is_err());
        assert!(parse_svg(b"<html/>").is_err());
        assert!(parse_svg(b"<svg xmlns='http://www.w3.org/2000/svg'></svg>").is_err());
    }
}
