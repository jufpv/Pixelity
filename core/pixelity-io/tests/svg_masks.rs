//! Export SVG des masques de calques (vectoriels et bitmap).

use std::collections::HashSet;
use std::sync::Arc;

use pixelity_app::SessionArchive;
use pixelity_core::{
    Affine, ContentMap, Document, Fill, FillRule, GradientStop, Layer, LayerKind, LineCap,
    LineJoin, PathNode, PathStroke, Rgba8, Subpath, TileGrid, Vec2, VectorData, VectorPath,
};
use pixelity_io::{decode_image, export_svg};

fn archive_with(layers: Vec<Layer>, content: ContentMap) -> SessionArchive {
    SessionArchive {
        document: Some(Document::new("Masques SVG", 64, 64)),
        layers,
        content,
        source_width: 64,
        source_height: 64,
        ..SessionArchive::default()
    }
}

fn solid_grid(width: u32, height: u32, color: Rgba8) -> Arc<TileGrid> {
    Arc::new(TileGrid::from_fn(width, height, |_, _| color))
}

fn rect_vector(x: f32, y: f32, width: f32, height: f32) -> VectorData {
    VectorData {
        shape: None,
        path: VectorPath {
            subpaths: vec![Subpath {
                nodes: vec![
                    PathNode::corner(Vec2::new(x, y)),
                    PathNode::corner(Vec2::new(x + width, y)),
                    PathNode::corner(Vec2::new(x + width, y + height)),
                    PathNode::corner(Vec2::new(x, y + height)),
                ],
                closed: true,
            }],
        },
        fill: None,
        stroke: None,
        fill_rule: FillRule::NonZero,
        fills: Vec::new(),
        strokes: Vec::new(),
    }
}

fn elements<'a, 'input>(
    doc: &'a roxmltree::Document<'input>,
    tag: &str,
) -> Vec<roxmltree::Node<'a, 'input>> {
    doc.descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == tag)
        .collect()
}

fn decode_data_uri(uri: &str) -> Vec<u8> {
    let payload = uri
        .strip_prefix("data:image/png;base64,")
        .expect("data URI PNG");
    base64_decode(payload)
}

fn base64_decode(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    out
}

fn assert_urls_resolve(doc: &roxmltree::Document<'_>) {
    let ids: HashSet<String> = doc
        .descendants()
        .filter(|node| node.is_element())
        .filter_map(|node| node.attribute("id").map(str::to_string))
        .collect();
    for node in doc.descendants().filter(|node| node.is_element()) {
        for attr in node.attributes() {
            let value = attr.value();
            if let Some(start) = value.find("url(#") {
                let rest = &value[start + 5..];
                let end = rest.find(')').expect("url(#id) fermé");
                let id = &rest[..end];
                assert!(ids.contains(id), "référence SVG non résolue : {id}");
            }
        }
    }
}

fn export(archive: &SessionArchive) -> String {
    let bytes = export_svg(archive, 1.0).expect("export SVG");
    String::from_utf8(bytes).expect("SVG UTF-8")
}

#[test]
fn vecteurs_enrichis_exportent_remplissages_et_contours_multiples() {
    let first_fill = Fill::Solid(Rgba8::rgb(220, 40, 30));
    let second_fill = Fill::LinearGradient {
        start: Vec2::new(8.0, 8.0),
        end: Vec2::new(56.0, 56.0),
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Rgba8::new(255, 200, 40, 180),
            },
            GradientStop {
                offset: 1.0,
                color: Rgba8::rgb(30, 180, 120),
            },
        ],
    };
    let first_stroke = PathStroke {
        color: Rgba8::rgb(10, 20, 30),
        width: 4.0,
        cap: LineCap::Round,
        join: LineJoin::Round,
        dash: Vec::new(),
        gradient: None,
        opacity: 0.6,
    };
    let second_stroke = PathStroke {
        color: Rgba8::rgb(250, 250, 250),
        width: 2.0,
        cap: LineCap::Butt,
        join: LineJoin::Miter,
        dash: vec![4.0, 2.0],
        gradient: None,
        opacity: 0.5,
    };
    let vector = VectorData {
        shape: None,
        path: rect_vector(8.0, 8.0, 48.0, 48.0).path,
        fill: Some(first_fill.clone()),
        stroke: Some(first_stroke.clone()),
        fills: vec![first_fill, second_fill],
        strokes: vec![first_stroke, second_stroke],
        fill_rule: FillRule::NonZero,
    };
    let layer = Layer::new("v", "Vecteur enrichi", LayerKind::Vector).with_vector(vector);
    let svg = export(&archive_with(vec![layer], ContentMap::new()));
    let doc = roxmltree::Document::parse(&svg).expect("SVG bien formé");
    assert_urls_resolve(&doc);
    let paths = elements(&doc, "path");
    assert_eq!(paths.len(), 4, "2 remplissages + 2 contours attendus");
    assert!(paths[0].attribute("fill").is_some());
    assert!(paths[1].attribute("fill").is_some());
    assert_eq!(paths[2].attribute("fill"), Some("none"));
    assert_eq!(paths[3].attribute("fill"), Some("none"));
    assert_eq!(paths[2].attribute("stroke-opacity"), Some("0.6"));
    assert_eq!(paths[3].attribute("stroke-opacity"), Some("0.5"));
    assert_eq!(paths[3].attribute("stroke-dasharray"), Some("4 2"));
}

#[test]
fn masque_vectoriel_emet_clip_path_et_reference() {
    let mut content = ContentMap::new();
    content.set_raster("l", solid_grid(64, 64, Rgba8::rgb(30, 120, 200)));
    let layer = Layer::new("l", "Raster", LayerKind::Raster)
        .with_vector_mask(rect_vector(8.0, 8.0, 32.0, 32.0))
        .with_transform(Affine::translation(4.0, 0.0));
    let svg = export(&archive_with(vec![layer], content));
    let doc = roxmltree::Document::parse(&svg).expect("SVG bien formé");
    assert_eq!(doc.root_element().tag_name().name(), "svg");
    assert_urls_resolve(&doc);

    let clips = elements(&doc, "clipPath");
    assert_eq!(clips.len(), 1, "un seul clipPath attendu");
    let clip_id = clips[0].attribute("id").expect("id du clipPath");
    let path = elements(&doc, "path").pop().expect("path du clipPath");
    assert!(path.attribute("d").is_some_and(|d| d.starts_with('M')));
    assert!(elements(&doc, "mask").is_empty());

    let expected = format!("url(#{clip_id})");
    assert!(
        doc.descendants().any(|node| {
            node.is_element() && node.attribute("clip-path") == Some(expected.as_str())
        }),
        "le calque doit référencer son clipPath"
    );
}

#[test]
fn masque_bitmap_emet_mask_image_base64() {
    let mut content = ContentMap::new();
    content.set_raster("l", solid_grid(64, 64, Rgba8::WHITE));
    let mask = Arc::new(TileGrid::from_fn(64, 64, |x, _| {
        if x < 32 {
            Rgba8::WHITE
        } else {
            Rgba8::BLACK
        }
    }));
    content.set_mask("l", mask);
    let mut layer = Layer::new("l", "Raster", LayerKind::Raster);
    layer.has_mask = true;
    let svg = export(&archive_with(vec![layer], content));
    let doc = roxmltree::Document::parse(&svg).expect("SVG bien formé");
    assert_urls_resolve(&doc);

    let masks = elements(&doc, "mask");
    assert_eq!(masks.len(), 1);
    let mask_id = masks[0].attribute("id").expect("id du mask");
    let images = elements(&doc, "image");
    assert!(!images.is_empty(), "image PNG du masque attendue");
    let mask_image = images
        .iter()
        .find(|node| {
            node.ancestors()
                .any(|ancestor| ancestor.is_element() && ancestor.tag_name().name() == "mask")
        })
        .expect("image dans le mask");
    let href = mask_image.attribute("href").expect("href");
    let png = decode_data_uri(href);
    let decoded = decode_image(&png).expect("PNG de masque décodable");
    assert_eq!((decoded.width, decoded.height), (64, 64));
    // Couverture brute dans le canal alpha : blanc à gauche, transparent à droite.
    assert_eq!(decoded.pixels[(10 * 64 + 10) * 4 + 3], 255);
    assert_eq!(decoded.pixels[(10 * 64 + 50) * 4 + 3], 0);

    let expected = format!("url(#{mask_id})");
    assert!(doc
        .descendants()
        .any(|node| { node.is_element() && node.attribute("mask") == Some(expected.as_str()) }));
}

#[test]
fn masque_desactive_n_emet_ni_mask_ni_clip_path() {
    let mut content = ContentMap::new();
    content.set_raster("l", solid_grid(64, 64, Rgba8::WHITE));
    content.set_mask("l", solid_grid(64, 64, Rgba8::WHITE));
    let mut layer = Layer::new("l", "Raster", LayerKind::Raster)
        .with_vector_mask(rect_vector(8.0, 8.0, 32.0, 32.0));
    layer.has_mask = true;
    layer.mask_disabled = true;
    let svg = export(&archive_with(vec![layer], content));
    let doc = roxmltree::Document::parse(&svg).expect("SVG bien formé");
    assert!(elements(&doc, "mask").is_empty());
    assert!(elements(&doc, "clipPath").is_empty());
    assert!(
        doc.descendants().all(|node| !node.is_element()
            || (node.attribute("mask").is_none() && node.attribute("clip-path").is_none())),
        "aucun attribut de masque ne doit être émis :\n{svg}"
    );
}

#[test]
fn masque_inverse_et_densite() {
    // Masque vectoriel inversé : fond blanc et tracé noir.
    let mut content = ContentMap::new();
    content.set_raster("l", solid_grid(64, 64, Rgba8::WHITE));
    let mut layer = Layer::new("l", "Raster", LayerKind::Raster)
        .with_vector_mask(rect_vector(8.0, 8.0, 32.0, 32.0))
        .with_mask_settings(1.0, 0.0, true);
    let svg = export(&archive_with(vec![layer.clone()], content.clone()));
    let doc = roxmltree::Document::parse(&svg).expect("SVG bien formé");
    let masks = elements(&doc, "mask");
    assert_eq!(masks.len(), 1);
    assert!(elements(&doc, "clipPath").is_empty());
    let rect = elements(&doc, "rect")
        .into_iter()
        .find(|node| {
            node.ancestors()
                .any(|ancestor| ancestor.is_element() && ancestor.tag_name().name() == "mask")
        })
        .expect("fond du masque");
    assert_eq!(rect.attribute("fill"), Some("#ffffff"));
    let path = elements(&doc, "path")
        .into_iter()
        .find(|node| {
            node.ancestors()
                .any(|ancestor| ancestor.is_element() && ancestor.tag_name().name() == "mask")
        })
        .expect("tracé du masque");
    assert_eq!(path.attribute("fill"), Some("#000000"));

    // Masque bitmap inversé à densité 0,5 : alpha = 0,5 × couverture.
    content.set_mask("l", solid_grid(64, 64, Rgba8::WHITE));
    layer.vector_mask = None;
    layer.mask_density = 0.5;
    layer.mask_inverted = true;
    let svg = export(&archive_with(vec![layer], content));
    let doc = roxmltree::Document::parse(&svg).expect("SVG bien formé");
    let image = elements(&doc, "image")
        .into_iter()
        .find(|node| {
            node.ancestors()
                .any(|ancestor| ancestor.is_element() && ancestor.tag_name().name() == "mask")
        })
        .expect("image du masque");
    let png = decode_data_uri(image.attribute("href").expect("href"));
    let decoded = decode_image(&png).expect("PNG décodable");
    let alpha = decoded.pixels[(10 * 64 + 10) * 4 + 3];
    assert!(
        (127..=128).contains(&alpha),
        "alpha inversé à densité 0,5 attendu ~128, obtenu {alpha}"
    );
}

#[test]
fn fill_vector_mask_reste_une_forme_et_masque_bitmap_s_applique() {
    let fill_layer = Layer::new("f", "Remplissage", LayerKind::Fill)
        .with_fill(Fill::Solid(Rgba8::rgb(255, 0, 0)))
        .with_vector_mask(rect_vector(0.0, 0.0, 32.0, 32.0));

    let svg = export(&archive_with(vec![fill_layer.clone()], ContentMap::new()));
    let doc = roxmltree::Document::parse(&svg).expect("SVG bien formé");
    assert!(elements(&doc, "clipPath").is_empty());
    assert!(elements(&doc, "mask").is_empty());
    let path = elements(&doc, "path").pop().expect("forme du fill");
    assert_eq!(path.attribute("fill"), Some("#ff0000"));
    assert!(path.attribute("d").is_some_and(|d| d.contains("32")));

    let mut content = ContentMap::new();
    content.set_mask("f", solid_grid(64, 64, Rgba8::WHITE));
    let mut fill_with_mask = fill_layer;
    fill_with_mask.has_mask = true;
    let svg = export(&archive_with(vec![fill_with_mask], content));
    let doc = roxmltree::Document::parse(&svg).expect("SVG bien formé");
    assert_eq!(elements(&doc, "mask").len(), 1);
    assert!(elements(&doc, "clipPath").is_empty());
    assert!(doc.descendants().any(|node| {
        node.is_element()
            && node
                .attribute("mask")
                .is_some_and(|value| value.starts_with("url(#mask"))
    }));
    assert_urls_resolve(&doc);
}

#[test]
fn raster_bitmap_et_vectoriel_combines() {
    let mut content = ContentMap::new();
    content.set_raster("l", solid_grid(64, 64, Rgba8::WHITE));
    content.set_mask("l", solid_grid(64, 64, Rgba8::WHITE));
    let layer = Layer::new("l", "Raster", LayerKind::Raster)
        .with_vector_mask(rect_vector(8.0, 8.0, 32.0, 32.0))
        .with_mask_settings(0.5, 0.0, true);
    let mut layer = layer;
    layer.has_mask = true;
    let svg = export(&archive_with(vec![layer], content));
    let doc = roxmltree::Document::parse(&svg).expect("SVG bien formé");
    assert_urls_resolve(&doc);
    assert_eq!(elements(&doc, "mask").len(), 1);
    assert!(!elements(&doc, "clipPath").is_empty());
    // Le clipPath vectoriel est utilisé dans le mask combiné.
    let clip_id = elements(&doc, "clipPath")[0]
        .attribute("id")
        .expect("id clip");
    let expected = format!("url(#{clip_id})");
    assert!(doc.descendants().any(|node| {
        node.is_element()
            && node.attribute("clip-path") == Some(expected.as_str())
            && node
                .ancestors()
                .any(|ancestor| ancestor.is_element() && ancestor.tag_name().name() == "mask")
    }));
}

#[test]
fn masque_de_groupe_applique_aux_enfants() {
    let mut content = ContentMap::new();
    content.set_raster("c", solid_grid(64, 64, Rgba8::WHITE));
    content.set_mask("g", solid_grid(64, 64, Rgba8::WHITE));
    let mut group =
        Layer::new("g", "Groupe", LayerKind::Group).with_transform(Affine::translation(10.0, 5.0));
    group.has_mask = true;
    group.expanded = true;
    let child = Layer::new("c", "Enfant", LayerKind::Raster).with_depth(1);
    let svg = export(&archive_with(vec![group, child], content));
    let doc = roxmltree::Document::parse(&svg).expect("SVG bien formé");
    assert_urls_resolve(&doc);
    assert_eq!(elements(&doc, "mask").len(), 1);
    let mask_id = elements(&doc, "mask")[0]
        .attribute("id")
        .expect("id du masque de groupe");
    let expected = format!("url(#{mask_id})");
    let group_wrapper = doc
        .descendants()
        .find(|node| {
            node.is_element()
                && node.attribute("mask") == Some(expected.as_str())
                && node.descendants().any(|descendant| {
                    descendant.is_element() && descendant.tag_name().name() == "image"
                })
        })
        .expect("groupe porteur du masque avec l'image enfant");
    assert_eq!(
        group_wrapper.attribute("transform"),
        Some("matrix(1 0 0 1 10 5)")
    );
}
