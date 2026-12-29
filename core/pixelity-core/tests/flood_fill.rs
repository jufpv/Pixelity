//! Remplissage par diffusion : contiguïté, tolérance, échantillonnage,
//! opacité, sélection et bornage au canevas.

use std::sync::Arc;

use pixelity_core::raster::blend_pixel;
use pixelity_core::{Affine, FloodFillRequest, PixelResolver, Rgba8, TileGrid};

fn mask_pixel(value: u8) -> Rgba8 {
    if value == 0 {
        Rgba8::TRANSPARENT
    } else {
        Rgba8::new(value, value, value, 255)
    }
}

fn request(seed: (i32, i32), color: Rgba8, tolerance: f32) -> FloodFillRequest {
    FloodFillRequest {
        seed,
        color,
        opacity: 1.0,
        tolerance,
        contiguous: true,
        sample_source: None,
        sample_dense: None,
        selection: None,
        source_width: 8,
        source_height: 8,
        transform: Affine::IDENTITY,
    }
}

#[test]
fn contiguite_respecte_une_barriere_et_remplit_globalement_si_desactive() {
    let grid = TileGrid::from_fn(
        8,
        8,
        |x, _| {
            if x == 4 {
                Rgba8::BLACK
            } else {
                Rgba8::WHITE
            }
        },
    );
    let red = Rgba8::rgb(255, 0, 0);

    let contiguous = request((1, 1), red, 0.0);
    let (filled, dirty) =
        PixelResolver::flood_fill(Some(&grid), &contiguous).expect("remplissage contigu");
    assert_eq!(dirty, pixelity_core::Rect::new(0, 0, 4, 8));
    for y in 0..8 {
        for x in 0..8 {
            let expected = if x < 4 {
                red
            } else if x == 4 {
                Rgba8::BLACK
            } else {
                Rgba8::WHITE
            };
            assert_eq!(filled.get(x, y), expected, "contigu ({x},{y})");
        }
    }

    let mut global = request((1, 1), red, 0.0);
    global.contiguous = false;
    let (filled, dirty) =
        PixelResolver::flood_fill(Some(&grid), &global).expect("remplissage global");
    assert_eq!(dirty, pixelity_core::Rect::new(0, 0, 8, 8));
    for y in 0..8 {
        for x in 0..8 {
            let expected = if x == 4 { Rgba8::BLACK } else { red };
            assert_eq!(filled.get(x, y), expected, "global ({x},{y})");
        }
    }
}

#[test]
fn tolerance_filtre_les_couleurs_proches_et_100_prend_tout() {
    let grid = TileGrid::from_fn(6, 3, |x, _| match x {
        0 => Rgba8::new(100, 100, 100, 255),
        1 => Rgba8::new(104, 100, 100, 255), // distance ≈ 0,78 %
        2 => Rgba8::new(100, 110, 100, 255), // distance ≈ 1,96 %
        _ => Rgba8::new(255, 255, 255, 255),
    });
    let blue = Rgba8::rgb(0, 0, 255);

    let mut low = request((0, 0), blue, 1.0);
    low.contiguous = false;
    low.source_width = 6;
    low.source_height = 3;
    let (filled, _) = PixelResolver::flood_fill(Some(&grid), &low).expect("tolérance 1");
    assert_eq!(filled.get(0, 0), blue);
    assert_eq!(filled.get(1, 0), blue);
    assert_eq!(filled.get(2, 0), grid.get(2, 0));
    assert_eq!(filled.get(3, 0), grid.get(3, 0));

    let mut high = request((0, 0), blue, 2.0);
    high.contiguous = false;
    high.source_width = 6;
    high.source_height = 3;
    let (filled, _) = PixelResolver::flood_fill(Some(&grid), &high).expect("tolérance 2");
    assert_eq!(filled.get(2, 0), blue);
    assert_eq!(filled.get(3, 0), grid.get(3, 0));

    let mut all = request((0, 0), blue, 100.0);
    all.source_width = 6;
    all.source_height = 3;
    let (filled, _) = PixelResolver::flood_fill(Some(&grid), &all).expect("tolérance 100");
    for y in 0..3 {
        for x in 0..6 {
            assert_eq!(filled.get(x, y), blue, "tolérance 100 ({x},{y})");
        }
    }
}

#[test]
fn sample_all_utilise_le_composite_comme_source_mais_ecrit_dans_le_calque() {
    let target = TileGrid::from_fn(4, 4, |_, _| Rgba8::WHITE);
    let composite = TileGrid::from_fn(4, 4, |x, _| {
        if x < 2 {
            Rgba8::rgb(0, 0, 255)
        } else {
            Rgba8::rgb(0, 255, 0)
        }
    });
    let red = Rgba8::rgb(255, 0, 0);
    let mut req = request((0, 0), red, 0.0);
    req.source_width = 4;
    req.source_height = 4;
    req.sample_source = Some(Arc::new(composite));
    let (filled, _) = PixelResolver::flood_fill(Some(&target), &req).expect("sample all");
    for y in 0..4 {
        for x in 0..4 {
            let expected = if x < 2 { red } else { Rgba8::WHITE };
            assert_eq!(filled.get(x, y), expected, "sample all ({x},{y})");
        }
    }
}

#[test]
fn opacite_compose_en_source_over_et_zero_est_un_noop() {
    let grid = TileGrid::from_fn(2, 2, |_, _| Rgba8::WHITE);
    let mut req = request((0, 0), Rgba8::rgb(255, 0, 0), 100.0);
    req.source_width = 2;
    req.source_height = 2;
    req.opacity = 0.5;
    let (filled, _) = PixelResolver::flood_fill(Some(&grid), &req).expect("demi-opacité");
    let expected = blend_pixel(Rgba8::WHITE, Rgba8::new(255, 0, 0, 128));
    for y in 0..2 {
        for x in 0..2 {
            assert_eq!(filled.get(x, y), expected, "opacité ({x},{y})");
            assert_eq!(filled.get(x, y).a, 255);
        }
    }

    req.opacity = 0.0;
    assert!(PixelResolver::flood_fill(Some(&grid), &req).is_none());
}

#[test]
fn selection_restreint_le_remplissage_et_module_la_couverture() {
    let grid = TileGrid::from_fn(4, 4, |_, _| Rgba8::WHITE);
    let selection = TileGrid::from_fn(4, 4, |x, _| {
        mask_pixel(match x {
            0 | 1 => 255,
            2 => 128,
            _ => 0,
        })
    });
    let red = Rgba8::rgb(255, 0, 0);
    let mut req = request((0, 0), red, 0.0);
    req.source_width = 4;
    req.source_height = 4;
    req.selection = Some(Arc::new(selection));
    let (filled, _) = PixelResolver::flood_fill(Some(&grid), &req).expect("sélection");
    for y in 0..4 {
        assert_eq!(filled.get(0, y), red);
        assert_eq!(filled.get(1, y), red);
        assert_eq!(
            filled.get(2, y),
            blend_pixel(Rgba8::WHITE, Rgba8::new(255, 0, 0, 128))
        );
        assert_eq!(filled.get(3, y), Rgba8::WHITE);
    }
}

#[test]
fn remplissage_borne_au_canevas_source() {
    let grid = TileGrid::from_fn(8, 8, |_, _| Rgba8::WHITE);
    let red = Rgba8::rgb(255, 0, 0);
    let mut req = request((0, 0), red, 0.0);
    req.source_width = 4;
    req.source_height = 4;
    let (filled, dirty) = PixelResolver::flood_fill(Some(&grid), &req).expect("canevas");
    assert_eq!(dirty, pixelity_core::Rect::new(0, 0, 4, 4));
    for y in 0..8 {
        for x in 0..8 {
            let expected = if x < 4 && y < 4 { red } else { Rgba8::WHITE };
            assert_eq!(filled.get(x, y), expected, "canevas ({x},{y})");
        }
    }
}
