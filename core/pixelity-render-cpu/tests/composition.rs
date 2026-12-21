//! Tests de comportement de la composition CPU — jalon M3, lot C.
//!
//! Ces tests n'utilisent **aucun golden** : ils vérifient les propriétés
//! attendues du compositeur pur (`pixelity_core::compose_document`,
//! `pixelity_core::compose_tile`) et du renderer de référence
//! (`CpuRenderer::new` + `render_viewport`).
//!
//! 1. **27 modes de fusion** : pour un fond et une source connus (dégradés
//!    déterministes), la composition doit reproduire la formule publique
//!    `co = Cs·(1−ab) + Cb·(1−as) + as·ab·B(Cb/as, Cs/as)` calculée à partir
//!    de `BlendMode::blend`. La source est transparente pour x < 16 (chemin
//!    « pas de source ») et partiellement transparente ailleurs (chemin alpha).
//! 2. **Source-over à alpha partiel** : formule explicite, fond opaque puis
//!    fond translucide, et source seule sur canevas vide.
//! 3. **Absence de couture** : document 600 × 300 (frontières x = 256 et
//!    y = 256) rempli d'un dégradé continu de pente ≤ 1 ; aucun saut entre
//!    pixels adjacents de part et d'autre des frontières, et le viewport 1:1
//!    du renderer est identique au rendu séquentiel de référence.
//! 4. **Déterminisme** : deux compositions identiques donnent des frames
//!    égales, y compris à travers deux rendus successifs du même renderer.
//! 5. **`compose_tile`** : `None` pour un document sans contenu raster,
//!    `Some(Tile)` pour une tuile couverte, `None` hors du canevas.
//! 6. **Révision** : `DocModel::revision` est propagée dans `Frame.revision`
//!    (compositeur et renderer).
//!
//! Les comparaisons de couleurs tolèrent un écart de 1 niveau par canal :
//! le renderer et la formule de test partagent les mêmes entrées mais pas
//! exactement le même ordre d'opérations `f32` sur le chemin `Normal`.

mod support;

use std::sync::Arc;

use pixelity_app::ports::{RenderRequest, Renderer};
use pixelity_core::{
    compose_document, compose_tile, BlendMode, ContentMap, DocModel, Frame, Layer, LayerKind,
    LinRgba, Rgba8, TileGrid, Viewport,
};
use pixelity_render_cpu::CpuRenderer;

use support::frame_pixel;

/// Pixels de contrôle (abscisses) du test des modes de fusion.
const CONTROL_X: [u32; 5] = [0, 61, 128, 199, 255];
/// Pixels de contrôle (ordonnées) du test des modes de fusion.
const CONTROL_Y: [u32; 3] = [0, 128, 255];

// --- formules de référence -------------------------------------------------

/// Fond connu, variant en douceur : sombre à gauche, clair en haut, froid en
/// bas à droite.
fn backdrop_color(x: u32, y: u32) -> Rgba8 {
    let r = 24 + (x * 200 / 255) as u8;
    let g = 200 - (y * 160 / 255) as u8;
    let b = 40 + ((x + y) * 150 / 510) as u8;
    Rgba8::rgb(r, g, b)
}

/// Source connue : transparente pour `x < 16`, puis translucide et colorée.
fn source_color(x: u32, y: u32) -> Rgba8 {
    let alpha = if x < 16 {
        0
    } else {
        96 + (x * 150 / 255) as u8
    };
    let r = 230 - (y * 120 / 255) as u8;
    let g = 60 + (x * 170 / 255) as u8;
    let b = 220 - ((x + y) * 120 / 510) as u8;
    Rgba8::new(r, g, b, alpha)
}

/// Implémentation indépendante de la formule de composition W3C.
///
/// `BlendMode::blend` fournit `B(Cb, Cs)` ; la formule générale est appliquée
/// ici sans passer par `pixelity_core::composite`, afin que le test détecte une
/// régression dans le chemin de composition.
fn expected_composite(backdrop: Rgba8, source: Rgba8, mode: BlendMode) -> Rgba8 {
    // Sur un calque, « Traversant » se comporte comme « Normal ».
    let mode = if mode.is_pass_through() {
        BlendMode::Normal
    } else {
        mode
    };
    let back = backdrop.to_linear_premultiplied();
    let front = source.to_linear_premultiplied();
    if front.a <= 0.0 {
        return backdrop;
    }
    if back.a <= 0.0 {
        return source;
    }
    let blended = mode.blend(back.straight(), front.straight());
    let weight_back = 1.0 - front.a;
    let weight_front = 1.0 - back.a;
    let weight_blend = front.a * back.a;
    let mut out = LinRgba {
        r: front.r * weight_front + back.r * weight_back + blended[0] * weight_blend,
        g: front.g * weight_front + back.g * weight_back + blended[1] * weight_blend,
        b: front.b * weight_front + back.b * weight_back + blended[2] * weight_blend,
        a: front.a + back.a * (1.0 - front.a),
    };
    out.r = out.r.clamp(0.0, out.a);
    out.g = out.g.clamp(0.0, out.a);
    out.b = out.b.clamp(0.0, out.a);
    Rgba8::from_linear_premultiplied(out)
}

/// Écart maximal admis par canal entre deux pixels composés.
const CHANNEL_TOLERANCE: i32 = 1;

fn assert_color(expected: Rgba8, actual: Rgba8, context: &str) {
    let channels = [
        ("r", expected.r, actual.r),
        ("g", expected.g, actual.g),
        ("b", expected.b, actual.b),
        ("a", expected.a, actual.a),
    ];
    for (name, expected, actual) in channels {
        let delta = expected as i32 - actual as i32;
        assert!(
            delta.abs() <= CHANNEL_TOLERANCE,
            "{context} : canal {name} attendu {expected}, obtenu {actual} (Δ {delta})"
        );
    }
}

// --- 1. les 27 modes de fusion --------------------------------------------

#[test]
fn les_27_modes_suivent_la_formule_de_fusion() {
    let (width, height) = (256, 256);
    let fond = support::grid(width, height, backdrop_color);
    let source = support::grid(width, height, source_color);

    for mode in BlendMode::ALL {
        let mut content = ContentMap::new();
        content.set_raster("fond", Arc::clone(&fond));
        content.set_raster("source", Arc::clone(&source));
        let mut calque = support::raster("source");
        calque.blend = mode.label().to_string();
        let layers = [calque, support::raster("fond")];
        let doc = support::document(width, height, &layers, &content, 1);
        let frame = compose_document(&doc);

        for y in CONTROL_Y {
            for x in CONTROL_X {
                let attendu = expected_composite(backdrop_color(x, y), source_color(x, y), mode);
                let obtenu = frame_pixel(&frame, x, y);
                let context = format!("mode {} en ({x}, {y})", mode.id());
                assert_color(attendu, obtenu, &context);
            }
        }
    }
}

// --- 2. source-over à alpha partiel --------------------------------------

#[test]
fn source_over_alpha_partiel() {
    let (width, height) = (64, 64);
    let fond = Rgba8::rgb(40, 80, 160);
    let source = Rgba8::new(220, 60, 30, 128);

    let mut content = ContentMap::new();
    content.set_raster("fond", support::solid(width, height, fond));
    content.set_raster("source", support::solid(width, height, source));
    let layers = [support::raster("source"), support::raster("fond")];
    let doc = support::document(width, height, &layers, &content, 1);
    let frame = compose_document(&doc);

    let attendu = expected_composite(fond, source, BlendMode::Normal);
    assert_color(
        attendu,
        frame_pixel(&frame, 7, 9),
        "source-over, fond opaque",
    );
    assert_eq!(
        frame_pixel(&frame, 7, 9).a,
        255,
        "un fond opaque conserve un alpha de sortie opaque"
    );

    // Fond translucide : la couverture se cumule, la couleur se mélange.
    let fond_translucide = Rgba8::new(30, 140, 90, 100);
    let mut content = ContentMap::new();
    content.set_raster("fond", support::solid(width, height, fond_translucide));
    content.set_raster("source", support::solid(width, height, source));
    let layers = [support::raster("source"), support::raster("fond")];
    let doc = support::document(width, height, &layers, &content, 2);
    let frame = compose_document(&doc);
    assert_color(
        expected_composite(fond_translucide, source, BlendMode::Normal),
        frame_pixel(&frame, 31, 47),
        "source-over, fond translucide",
    );

    // Canevas vide : la source translucide est restituée telle quelle.
    let mut content = ContentMap::new();
    content.set_raster("source", support::solid(width, height, source));
    let layers = [support::raster("source")];
    let doc = support::document(width, height, &layers, &content, 3);
    let frame = compose_document(&doc);
    let seule = frame_pixel(&frame, 12, 20);
    assert_color(source, seule, "source seule sur canevas vide");
    assert_color(
        Rgba8::new(source.r, source.g, source.b, 128),
        seule,
        "alpha de la source conservé",
    );
}

// --- 3. absence de couture aux frontières de tuiles -----------------------

/// Écart maximal entre deux pixels adjacents d'une même ligne (canaux RGB).
fn row_gap(frame: &Frame, x0: u32, x1: u32, y: u32) -> i32 {
    let a = frame_pixel(frame, x0, y);
    let b = frame_pixel(frame, x1, y);
    (a.r as i32 - b.r as i32)
        .abs()
        .max((a.g as i32 - b.g as i32).abs())
        .max((a.b as i32 - b.b as i32).abs())
}

fn column_gap(frame: &Frame, x: u32, y0: u32, y1: u32) -> i32 {
    let a = frame_pixel(frame, x, y0);
    let b = frame_pixel(frame, x, y1);
    (a.r as i32 - b.r as i32)
        .abs()
        .max((a.g as i32 - b.g as i32).abs())
        .max((a.b as i32 - b.b as i32).abs())
}

#[test]
fn pas_de_couture_aux_frontieres_de_tuiles() {
    let (width, height) = (600, 300);
    let mut content = ContentMap::new();
    content.set_raster(
        "degrade",
        support::grid(width, height, |x, y| {
            let r = (x * 255 / (width - 1)) as u8;
            let g = (y * 255 / (height - 1)) as u8;
            let b = ((x + y) * 255 / (width + height - 2)) as u8;
            Rgba8::rgb(r, g, b)
        }),
    );
    let layers = [support::raster("degrade")];
    let doc = support::document(width, height, &layers, &content, 5);
    let frame = compose_document(&doc);

    // La pente du dégradé est ≤ 1 niveau par pixel : un saut plus grand autour
    // de x = 256 ou y = 256 signalerait une couture de tuile.
    for y in [0, 37, 150, 299] {
        let boundary = row_gap(&frame, 255, 256, y);
        assert!(
            boundary <= 2,
            "couture horizontale en x = 256, y = {y} : saut de {boundary} niveaux"
        );
        let after = row_gap(&frame, 256, 257, y);
        assert!(
            after <= 2,
            "discontinuité en x = 257, y = {y} : saut de {after} niveaux"
        );
        let mut largest = 0;
        for x in 1..width {
            largest = largest.max(row_gap(&frame, x - 1, x, y));
        }
        assert!(
            largest <= 2,
            "la ligne y = {y} contient un saut de {largest} niveaux"
        );
    }
    for x in [0, 91, 300, 599] {
        let boundary = column_gap(&frame, x, 255, 256);
        assert!(
            boundary <= 2,
            "couture verticale en y = 256, x = {x} : saut de {boundary} niveaux"
        );
        let mut largest = 0;
        for y in 1..height {
            largest = largest.max(column_gap(&frame, x, y - 1, y));
        }
        assert!(
            largest <= 2,
            "la colonne x = {x} contient un saut de {largest} niveaux"
        );
    }

    // Le viewport 1:1 du renderer doit reproduire exactement le rendu de
    // référence, frontières de tuiles comprises.
    let mut renderer = CpuRenderer::new();
    let request = RenderRequest {
        viewport: Viewport::fit(width, height, width, height),
        dirty: Vec::new(),
    };
    let viewport = renderer
        .render_viewport(&doc, &request)
        .expect("rendu du viewport 1:1");
    assert_eq!((viewport.width, viewport.height), (width, height));
    assert_eq!(
        viewport.pixels, frame.pixels,
        "le viewport 1:1 doit être identique à compose_document"
    );
}

// --- 4. déterminisme -------------------------------------------------------

#[test]
fn composition_deterministe() {
    let (width, height) = (320, 256);
    let mut content = ContentMap::new();
    content.set_raster(
        "fond",
        support::grid(width, height, |x, y| {
            Rgba8::lerp(
                Rgba8::rgb(10, 30, 60),
                Rgba8::rgb(240, 190, 80),
                x as f32 / (width - 1) as f32,
            )
            .lerp(
                Rgba8::rgb(40, 160, 120),
                (y as f32 / (height - 1) as f32) * 0.25,
            )
        }),
    );
    content.set_raster(
        "forme",
        support::paint(
            width,
            height,
            Rgba8::TRANSPARENT,
            &[(
                pixelity_core::Rect::new(40, 32, 220, 180),
                Rgba8::new(220, 70, 90, 190),
            )],
        ),
    );
    let mut forme = support::with_blend(support::raster("forme"), BlendMode::SoftLight);
    forme.opacity = 0.8;
    let layers = [forme, support::raster("fond")];
    let doc = support::document(width, height, &layers, &content, 21);

    let first = compose_document(&doc);
    let second = compose_document(&doc);
    assert_eq!(first, second, "compose_document doit être pur");

    let mut renderer = CpuRenderer::new();
    let request = RenderRequest {
        viewport: Viewport::fit(width, height, width, height),
        dirty: Vec::new(),
    };
    let a = renderer
        .render_viewport(&doc, &request)
        .expect("premier rendu");
    let b = renderer
        .render_viewport(&doc, &request)
        .expect("deuxième rendu");
    assert_eq!(a, b, "deux rendus successifs doivent être identiques");
    assert_eq!(a.pixels, first.pixels, "renderer et compositeur coïncident");
}

// --- 5. compose_tile -------------------------------------------------------

#[test]
fn compose_tile_vide_et_pleine() {
    // Document vide : aucune tuile n'est matérialisée.
    let empty = DocModel::empty(512, 512, 0);
    assert!(compose_tile(&empty, pixelity_core::TileId::new(0, 0)).is_none());
    assert!(compose_tile(&empty, pixelity_core::TileId::new(1, 1)).is_none());

    // Calque raster sans aucune tuile présente : même résultat.
    let mut content = ContentMap::new();
    content.set_raster("vide", Arc::new(TileGrid::new(512, 512)));
    let layers = [support::raster("vide")];
    let doc = support::document(512, 512, &layers, &content, 1);
    assert!(compose_tile(&doc, pixelity_core::TileId::new(0, 0)).is_none());

    // Document plein : chaque tuile du canevas est matérialisée.
    let couleur = Rgba8::rgb(10, 200, 90);
    let mut content = ContentMap::new();
    content.set_raster("plein", support::solid(512, 512, couleur));
    let layers = [support::raster("plein")];
    let doc = support::document(512, 512, &layers, &content, 2);
    for (column, row) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let tile = compose_tile(&doc, pixelity_core::TileId::new(column, row))
            .unwrap_or_else(|| panic!("tuile ({column}, {row}) attendue pleine"));
        assert_eq!(tile.get(0, 0), couleur);
        assert_eq!(tile.get(255, 255), couleur);
        assert!(!tile.is_empty());
    }

    // Hors du canevas : pas de tuile, même si le document a du contenu.
    assert!(compose_tile(&doc, pixelity_core::TileId::new(2, 0)).is_none());
    assert!(compose_tile(&doc, pixelity_core::TileId::new(0, 2)).is_none());
}

// --- 6. révision -----------------------------------------------------------

#[test]
fn revision_propagee_dans_la_frame() {
    let mut content = ContentMap::new();
    content.set_raster("l", support::solid(128, 128, Rgba8::WHITE));
    let layers = [Layer::new("l", "L", LayerKind::Raster)];
    let doc = support::document(128, 128, &layers, &content, 4242);

    assert_eq!(compose_document(&doc).revision, 4242);

    let mut renderer = CpuRenderer::new();
    let request = RenderRequest {
        viewport: Viewport::fit(128, 128, 64, 64),
        dirty: Vec::new(),
    };
    let frame = renderer
        .render_viewport(&doc, &request)
        .expect("rendu du viewport");
    assert_eq!(frame.revision, 4242);

    assert_eq!(compose_document(&DocModel::empty(64, 64, 7)).revision, 7);
}

#[test]
fn calque_non_borne_deplace_rend_le_contenu_hors_document() {
    let mut content = ContentMap::new();
    let mut grid = TileGrid::new_unbounded();
    grid.set(300, 300, Rgba8::rgb(200, 40, 60));
    content.set_raster("libre", Arc::new(grid));
    let mut layer = support::raster("libre");
    layer.transform = pixelity_core::Affine::translation(-290.0, -290.0);
    let layers = [layer];
    let doc = support::document(64, 64, &layers, &content, 1);
    let frame = compose_document(&doc);
    assert_eq!(frame_pixel(&frame, 10, 10), Rgba8::rgb(200, 40, 60));
    assert_eq!(frame_pixel(&frame, 9, 10).a, 0);
}
