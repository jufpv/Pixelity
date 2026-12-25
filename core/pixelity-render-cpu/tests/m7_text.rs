//! Tests d'intégration du moteur texte M7 : polices OFL embarquées,
//! façonnage, contours, bornes et rasterisation par tuiles.

use std::path::Path;

use pixelity_core::{
    PathNode, Rect, Rgba8, Subpath, TextAlign, TextCharacterRun, TextCharacterStyle, TextData,
    TextOverflow, TextRange, TileId, Vec2, VectorPath, TILE_SIZE,
};
use pixelity_render_cpu::{
    bundled_font_count, rasterize_text_grid, rasterize_text_tile, text_bounds, text_to_path,
    FontRegistry,
};

const EXPECTED_FAMILIES: [&str; 20] = [
    "Bebas Neue",
    "DM Sans",
    "Fira Code",
    "IBM Plex Mono",
    "Inter",
    "JetBrains Mono",
    "Lato",
    "Libre Baskerville",
    "Merriweather",
    "Montserrat",
    "Nunito",
    "Open Sans",
    "Oswald",
    "Playfair Display",
    "Poppins",
    "Raleway",
    "Roboto",
    "Source Serif 4",
    "Space Grotesk",
    "Work Sans",
];

fn line_path(from: Vec2, to: Vec2) -> VectorPath {
    let mut path = VectorPath::new();
    path.subpaths.push(Subpath {
        nodes: vec![PathNode::corner(from), PathNode::corner(to)],
        closed: false,
    });
    path
}

#[test]
fn bundled_registry_exposes_twenty_ofl_families() {
    assert_eq!(bundled_font_count(), 20);
    let fonts = FontRegistry::bundled();
    assert_eq!(fonts.count(), 20);

    let names = fonts.family_names();
    assert_eq!(names.len(), 20);
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);

    for family in EXPECTED_FAMILIES {
        assert!(
            names.iter().any(|name| name == family),
            "famille absente: {family}"
        );
        assert!(fonts.has_family(family), "has_family a échoué: {family}");
        assert_eq!(fonts.resolve_family(family), family);
    }

    // Alias sans casse/ponctuation et repli sur Inter.
    assert!(fonts.has_family("open sans"));
    assert!(fonts.has_family("OpenSans"));
    assert!(!fonts.has_family("Police Inexistante"));
    assert_eq!(fonts.resolve_family("Police Inexistante"), "Inter");
}

#[test]
fn registry_loads_fonts_from_directory() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    let fonts = FontRegistry::from_dir(&dir);
    assert_eq!(fonts.count(), 20);
    assert!(fonts.has_family("Inter"));
    assert!(fonts.has_family("Playfair Display"));
    assert!(fonts.family_names().iter().any(|name| name == "Open Sans"));

    let missing = FontRegistry::from_dir(&dir.join("does-not-exist"));
    assert_eq!(missing.count(), 0);
}

#[test]
fn text_to_path_produces_filled_glyph_outlines() {
    let fonts = FontRegistry::bundled();
    let text = TextData {
        content: "Pixelity".to_string(),
        font_family: "Inter".to_string(),
        font_size: 48.0,
        position: Vec2::new(20.0, 30.0),
        ..TextData::default()
    };

    let path = text_to_path(&text, None, fonts).expect("contour texte");
    assert!(!path.subpaths.is_empty());
    let node_count: usize = path
        .subpaths
        .iter()
        .map(|subpath| subpath.nodes.len())
        .sum();
    assert!(node_count > 40, "trop peu de nœuds: {node_count}");
    assert!(path.subpaths.iter().any(|subpath| subpath.closed));
    for subpath in &path.subpaths {
        for node in &subpath.nodes {
            assert!(node.point.is_finite());
        }
    }

    let bounds = text_bounds(&text, None, fonts);
    assert!(!bounds.is_empty());
    assert!(bounds.x > 0 && bounds.x < 40, "bounds.x = {}", bounds.x);
    assert!(bounds.y > 0 && bounds.y < 60, "bounds.y = {}", bounds.y);
    assert!(bounds.width > 80, "bounds.width = {}", bounds.width);
    assert!(bounds.height > 25, "bounds.height = {}", bounds.height);

    // Une famille inconnue retombe sur Inter sans erreur.
    let mut fallback = text.clone();
    fallback.font_family = "Famille Inexistante".to_string();
    let fallback_path = text_to_path(&fallback, None, fonts).expect("repli Inter");
    assert_eq!(path, fallback_path);
}

#[test]
fn empty_and_invalid_text_are_handled() {
    let fonts = FontRegistry::bundled();

    let mut empty = TextData::default();
    empty.content.clear();
    let path = text_to_path(&empty, None, fonts).expect("texte vide");
    assert!(path.subpaths.is_empty());
    assert_eq!(text_bounds(&empty, None, fonts), Rect::empty());
    assert!(rasterize_text_tile(&empty, None, TileId::new(0, 0), 256, 256, fonts).is_none());

    let invalid = TextData {
        font_size: 0.0,
        ..TextData::default()
    };
    let error = text_to_path(&invalid, None, fonts).expect_err("corps nul refusé");
    assert_eq!(error.code, "invalid_font_size");
    assert!(text_bounds(&invalid, None, fonts).is_empty());

    let unloaded = FontRegistry::default();
    let error = text_to_path(&TextData::default(), None, &unloaded).expect_err("sans police");
    assert_eq!(error.code, "shaping_failed");
    assert_eq!(unloaded.count(), 0);
}

#[test]
fn rasterize_text_tile_returns_ink_and_clips_to_document() {
    let fonts = FontRegistry::bundled();
    let text = TextData {
        content: "H".to_string(),
        font_size: 48.0,
        color: Rgba8::rgb(220, 40, 20),
        position: Vec2::new(32.0, 32.0),
        ..TextData::default()
    };

    let tile = rasterize_text_tile(&text, None, TileId::new(0, 0), 256, 256, fonts)
        .expect("la tuile doit contenir du texte");
    assert!(!tile.is_empty());
    let mut ink = 0usize;
    let mut opaque = 0usize;
    for y in 0..256 {
        for x in 0..256 {
            let pixel = tile.get(x, y);
            if pixel.a > 0 {
                ink += 1;
                if pixel.a == 255 {
                    opaque += 1;
                }
                assert!(pixel.r > pixel.g && pixel.g > pixel.b, "couleur droite");
            }
        }
    }
    assert!(ink > 100, "pixels encrés: {ink}");
    assert!(opaque > 0, "aucun pixel opaque");
    let bounds = text_bounds(&text, None, fonts);
    assert!(bounds.x < 40 && bounds.right() > 60);

    // Hors du document ou du texte : aucune tuile.
    assert!(rasterize_text_tile(&text, None, TileId::new(2, 2), 256, 256, fonts).is_none());
    assert!(rasterize_text_tile(&text, None, TileId::new(0, 0), 0, 256, fonts).is_none());
    let mut moved = text.clone();
    moved.position = Vec2::new(10_000.0, 10_000.0);
    assert!(rasterize_text_tile(&moved, None, TileId::new(0, 0), 256, 256, fonts).is_none());
}

#[test]
fn wrapping_and_alignment_change_layout_bounds() {
    let fonts = FontRegistry::bundled();
    let mut text = TextData {
        content: "alpha beta gamma delta epsilon zeta".to_string(),
        font_size: 20.0,
        position: Vec2::new(10.0, 10.0),
        box_width: 2000.0,
        ..TextData::default()
    };

    let unwrapped = text_bounds(&text, None, fonts);
    text.box_width = 90.0;
    let wrapped = text_bounds(&text, None, fonts);
    assert!(wrapped.width < unwrapped.width);
    assert!(wrapped.height > unwrapped.height);
    assert!(wrapped.height >= 30);

    let mut aligned = TextData {
        content: "Hi".to_string(),
        font_size: 32.0,
        position: Vec2::new(40.0, 20.0),
        box_width: 300.0,
        ..TextData::default()
    };

    aligned.align = TextAlign::Left;
    let left = text_bounds(&aligned, None, fonts).x;
    aligned.align = TextAlign::Center;
    let center = text_bounds(&aligned, None, fonts).x;
    aligned.align = TextAlign::Right;
    let right = text_bounds(&aligned, None, fonts).x;
    assert!(center > left + 60, "left={left} center={center}");
    assert!(right > center + 60, "center={center} right={right}");

    aligned.align = TextAlign::Left;
    aligned.box_width = 2000.0;
    aligned.tracking = 0.0;
    let normal = text_bounds(&aligned, None, fonts).width;
    aligned.tracking = 0.25;
    let tracked = text_bounds(&aligned, None, fonts).width;
    assert!(tracked > normal + 4, "normal={normal} tracked={tracked}");
}

#[test]
fn text_on_path_follows_trace_and_rejects_empty_path() {
    let fonts = FontRegistry::bundled();
    let trace = line_path(Vec2::new(10.0, 120.0), Vec2::new(230.0, 120.0));
    let mut text = TextData {
        content: "TEXTE".to_string(),
        font_size: 24.0,
        ..TextData::default()
    };

    let path = text_to_path(&text, Some(&trace), fonts).expect("texte sur tracé");
    assert!(!path.subpaths.is_empty());
    let bounds = text_bounds(&text, Some(&trace), fonts);
    assert!(!bounds.is_empty());
    assert!(bounds.x >= 8, "bounds.x = {}", bounds.x);
    assert!(
        bounds.y >= 80 && bounds.bottom() <= 145,
        "bounds = {bounds:?}"
    );
    assert!(bounds.width > 30);

    let tile = rasterize_text_tile(&text, Some(&trace), TileId::new(0, 0), 256, 256, fonts)
        .expect("tuile de texte sur tracé");
    assert!(!tile.is_empty());

    text.path_flip = true;
    let flipped = text_to_path(&text, Some(&trace), fonts).expect("sens inversé");
    assert_ne!(path, flipped);

    text.path_offset = 0.8;
    let shifted = text_to_path(&text, Some(&trace), fonts).expect("départ décalé");
    assert_ne!(flipped, shifted);

    let empty_trace = VectorPath::new();
    let error = text_to_path(&text, Some(&empty_trace), fonts).expect_err("tracé vide");
    assert_eq!(error.code, "invalid_path");
}

#[test]
fn box_height_clips_vertical_overflow_without_deforming_text() {
    let fonts = FontRegistry::bundled();
    let base = TextData {
        content: "Ligne une\nLigne deux\nLigne trois\nLigne quatre".to_string(),
        font_size: 32.0,
        position: Vec2::new(10.0, 10.0),
        box_width: 220.0,
        box_height: 45.0,
        overflow: TextOverflow::Clip,
        ..TextData::default()
    };

    // Le contenu dépasse verticalement la boîte.
    let bounds = text_bounds(&base, None, fonts);
    assert!(
        bounds.bottom() > 55,
        "le texte doit dépasser la boîte : {bounds:?}"
    );

    let count_pixels = |overflow: TextOverflow| {
        let mut text = base.clone();
        text.overflow = overflow;
        let tile = rasterize_text_tile(&text, None, TileId::new(0, 0), 256, 256, fonts)
            .expect("tuile texte");
        let mut inside = 0usize;
        let mut below = 0usize;
        for y in 0..256 {
            for x in 0..256 {
                if tile.get(x, y).a == 0 {
                    continue;
                }
                if y < 55 {
                    inside += 1;
                } else {
                    below += 1;
                }
            }
        }
        (inside, below)
    };

    let (clip_inside, clip_below) = count_pixels(TextOverflow::Clip);
    assert!(
        clip_inside > 100,
        "pixels visibles dans la boîte: {clip_inside}"
    );
    assert_eq!(clip_below, 0, "le débordement vertical doit être coupé");

    let (visible_inside, visible_below) = count_pixels(TextOverflow::Visible);
    assert!(visible_inside > 100);
    assert!(
        visible_below > 100,
        "TextOverflow::Visible doit laisser déborder: {visible_below}"
    );

    // La hauteur de boîte ne change ni la taille ni le façonnage des glyphes.
    let mut shorter = base.clone();
    shorter.box_height = 200.0;
    let mut clipped = base.clone();
    clipped.box_height = 45.0;
    let full_tile = rasterize_text_tile(&shorter, None, TileId::new(0, 0), 256, 256, fonts)
        .expect("tuile pleine");
    let clipped_tile = rasterize_text_tile(&clipped, None, TileId::new(0, 0), 256, 256, fonts)
        .expect("tuile coupée");
    let mut identical_inside = true;
    for y in 0..55 {
        for x in 0..256 {
            if full_tile.get(x, y) != clipped_tile.get(x, y) {
                identical_inside = false;
            }
        }
    }
    assert!(
        identical_inside,
        "les glyphes dans la boîte ne doivent pas être déformés"
    );
}

#[test]
fn character_runs_render_per_range_styles() {
    let fonts = FontRegistry::bundled();
    let text = TextData {
        content: "H H".to_string(),
        font_family: "Inter".to_string(),
        font_size: 40.0,
        color: Rgba8::rgb(220, 30, 20),
        position: Vec2::new(16.0, 16.0),
        box_width: 300.0,
        box_height: 100.0,
        character_runs: vec![TextCharacterRun {
            range: TextRange::new(0, 1),
            style: TextCharacterStyle {
                font_family: "Inter".to_string(),
                font_size: 40.0,
                font_weight: 800,
                color: Rgba8::rgb(20, 40, 220),
                baseline_shift: 0.0,
                underline: false,
                strikethrough: false,
                ..TextCharacterStyle::default()
            },
        }],
        ..TextData::default()
    };
    let tile = rasterize_text_tile(&text, None, TileId::new(0, 0), 256, 256, fonts)
        .expect("tuile texte riche");
    let mut blue = 0usize;
    let mut red = 0usize;
    for y in 0..256 {
        for x in 0..256 {
            let pixel = tile.get(x, y);
            if pixel.a < 200 {
                continue;
            }
            let r = i32::from(pixel.r);
            let b = i32::from(pixel.b);
            if b > r + 80 {
                blue += 1;
            } else if r > b + 80 {
                red += 1;
            }
        }
    }
    assert!(blue > 50, "plage bleue rendue: {blue}");
    assert!(red > 50, "fond rouge rendu: {red}");

    let geometry = text_to_path(&text, None, fonts).expect("contours texte riche");
    assert!(
        geometry.subpaths.len() >= 2,
        "les styles de couleur distincts sont conservés dans les contours"
    );
}

#[test]
fn rasterize_text_grid_partage_le_faconnage_entre_tuiles() {
    let fonts = FontRegistry::bundled();
    let text = TextData {
        content: "Pixelity\ntexte sur plusieurs tuiles".to_string(),
        font_size: 56.0,
        color: Rgba8::rgb(30, 60, 90),
        position: Vec2::new(220.0, 220.0),
        box_width: 300.0,
        box_height: 240.0,
        ..TextData::default()
    };
    let grid = rasterize_text_grid(&text, None, 512, 512, fonts);
    assert!(
        !grid.is_empty(),
        "la grille doit contenir les tuiles du texte"
    );
    let tile =
        rasterize_text_tile(&text, None, TileId::new(0, 0), 512, 512, fonts).expect("tuile (0,0)");
    let grid_tile = grid
        .tile(TileId::new(0, 0))
        .expect("tuile identique dans la grille");
    assert_eq!(grid_tile.as_bytes(), tile.as_bytes());
}

#[test]
fn les_mots_longs_ne_sont_jamais_coupes_horizontalement() {
    let fonts = FontRegistry::bundled();
    let text = TextData {
        content: "WWWWWWWWWW".to_string(),
        font_family: "Inter".to_string(),
        font_size: 40.0,
        color: Rgba8::rgb(0, 0, 0),
        position: Vec2::new(20.0, 20.0),
        box_width: 140.0,
        box_height: 300.0,
        overflow: TextOverflow::Clip,
        ..TextData::default()
    };
    let grid = rasterize_text_grid(&text, None, 512, 512, fonts);
    assert!(!grid.is_empty());
    let mut max_x = 0i32;
    for (id, tile) in grid.iter_tiles() {
        let origin_x = id.x as i32 * TILE_SIZE as i32;
        let origin_y = id.y as i32 * TILE_SIZE as i32;
        for y in 0..TILE_SIZE as i32 {
            for x in 0..TILE_SIZE as i32 {
                if tile.get(x as u32, y as u32).a > 0 {
                    max_x = max_x.max(origin_x + x);
                    let _ = origin_y;
                }
            }
        }
    }
    assert!(
        max_x <= 20 + 140 + 8,
        "le texte ne doit pas déborder/couper horizontalement : max_x={max_x}"
    );
    let bounds = text_bounds(&text, None, fonts);
    assert!(bounds.right() <= 20 + 140 + 8, "bounds={bounds:?}");
}
