use imagin_core::effects::{
    apply_effect, apply_effect_defaults, effect_owner_id, is_known_effect, EFFECT_IDS,
};
use imagin_core::{ControlStore, Rgba8, TileGrid};

fn synthetic(width: u32, height: u32) -> TileGrid {
    let dx = width.saturating_sub(1).max(1);
    let dy = height.saturating_sub(1).max(1);
    TileGrid::from_fn(width, height, |x, y| {
        let r = (x * 255 / dx) as u8;
        let g = (y * 255 / dy) as u8;
        let b = if (x / 4 + y / 4) % 2 == 0 { 30 } else { 220 };
        Rgba8::new(r, g, b, 255)
    })
}

fn uniform(color: Rgba8, width: u32, height: u32) -> TileGrid {
    TileGrid::from_fn(width, height, |_, _| color)
}

fn run_with(id: &str, store: &ControlStore, input: &TileGrid) -> TileGrid {
    apply_effect(
        id,
        store,
        &effect_owner_id(id),
        input,
        input.width(),
        input.height(),
    )
    .expect("effet valide")
}

fn run_default(id: &str, input: &TileGrid) -> TileGrid {
    run_with(id, &ControlStore::new(), input)
}

fn set_number(id: &str, control: &str, value: f64) -> ControlStore {
    let mut store = ControlStore::new();
    store.set_number(&effect_owner_id(id), control, value);
    store
}

fn luma(pixel: Rgba8) -> f32 {
    0.2126 * pixel.r as f32 + 0.7152 * pixel.g as f32 + 0.0722 * pixel.b as f32
}

#[test]
fn identifiants_du_catalogue() {
    assert_eq!(EFFECT_IDS.len(), 31);
    let mut unique = EFFECT_IDS.to_vec();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), EFFECT_IDS.len());
    for id in EFFECT_IDS {
        assert!(is_known_effect(id), "{id}");
        assert_eq!(effect_owner_id(id), format!("effect:{id}"));
        assert!(apply_effect_defaults(id, &synthetic(8, 8), 8, 8).is_ok());
    }
    assert!(!is_known_effect("inconnu"));
    assert_eq!(effect_owner_id("sepia"), "effect:sepia");
    assert!(is_known_effect("lens"));
    assert!(is_known_effect("oil"));
}

#[test]
fn effet_inconnu_renvoie_une_erreur() {
    let store = ControlStore::new();
    let input = synthetic(8, 8);
    assert!(apply_effect("inconnu", &store, "effect:inconnu", &input, 8, 8).is_err());
    assert!(apply_effect_defaults("inconnu2", &input, 8, 8).is_err());
}

#[test]
fn determinisme_dimensions_et_alpha_opaque_pour_tous_les_effets() {
    let input = synthetic(32, 32);
    for id in EFFECT_IDS {
        let a = run_default(id, &input);
        let b = run_default(id, &input);
        assert_eq!(a, b, "{id} doit être déterministe");
        assert_eq!((a.width(), a.height()), (32, 32), "{id}");
        for y in 0..32 {
            for x in 0..32 {
                assert_eq!(a.get(x, y).a, 255, "{id} doit préserver l'alpha opaque");
            }
        }
    }
}

#[test]
fn dimensions_nulles_et_controles_invalides_surs() {
    for id in EFFECT_IDS {
        for (w, h) in [(0, 0), (0, 8), (8, 0)] {
            let out = apply_effect_defaults(id, &TileGrid::new(w, h), w, h).expect("vide");
            assert_eq!((out.width(), out.height()), (w, h), "{id}");
            assert!(out.is_empty(), "{id}");
        }
    }

    let input = synthetic(16, 16);
    let default = run_default("gaussian", &input);
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let out = run_with("gaussian", &set_number("gaussian", "radius", bad), &input);
        assert_eq!(out, default, "rayon non fini -> défaut");
    }
    let negative = run_with("gaussian", &set_number("gaussian", "radius", -50.0), &input);
    assert_eq!(negative, input, "rayon borné à zéro");

    // Contrôles absurdes bornés par le catalogue, sans panique.
    let posterize_low = run_with(
        "posterize",
        &set_number("posterize", "levels", -1000.0),
        &input,
    );
    for y in 0..16 {
        for x in 0..16 {
            let p = posterize_low.get(x, y);
            assert!(p.r == 0 || p.r == 255);
            assert!(p.g == 0 || p.g == 255);
            assert!(p.b == 0 || p.b == 255);
        }
    }
    let noise_zero = run_with("noise", &set_number("noise", "amount", -4.0), &input);
    assert_eq!(noise_zero, input);
    let posterize_nan = run_with(
        "posterize",
        &set_number("posterize", "levels", f64::NAN),
        &input,
    );
    assert_eq!(posterize_nan, run_default("posterize", &input));
}

#[test]
fn gaussian_floute_et_rayon_nul_est_identite() {
    let checker = TileGrid::from_fn(32, 32, |x, y| {
        if (x + y) % 2 == 0 {
            Rgba8::BLACK
        } else {
            Rgba8::WHITE
        }
    });
    let mean_diff = |grid: &TileGrid| -> f64 {
        let mut total = 0.0;
        for y in 0..32 {
            for x in 0..31 {
                total += (luma(grid.get(x, y)) - luma(grid.get(x + 1, y))).abs() as f64;
            }
        }
        total / (32.0 * 31.0)
    };
    let blurred = run_default("gaussian", &checker);
    assert!(
        mean_diff(&blurred) < mean_diff(&checker) * 0.25,
        "le flou doit réduire les variations locales"
    );
    let identity = run_with("gaussian", &set_number("gaussian", "radius", 0.0), &checker);
    assert_eq!(identity, checker);
}

#[test]
fn sepia_teinte_chaude_et_alpha_preserve() {
    let input = uniform(Rgba8::new(120, 120, 120, 255), 8, 8);
    let out = run_with("sepia", &set_number("sepia", "intensity", 1.0), &input);
    let p = out.get(3, 3);
    assert!(p.r > p.g && p.g > p.b, "sépia doit réchauffer un gris");
    assert_eq!(p.a, 255);

    let transparent = TileGrid::from_fn(4, 4, |x, _| {
        if x == 0 {
            Rgba8::new(50, 60, 70, 0)
        } else {
            Rgba8::new(120, 120, 120, 128)
        }
    });
    let out = run_default("sepia", &transparent);
    assert_eq!(out.get(0, 2).a, 0);
    assert_eq!(out.get(2, 2).a, 128);
    assert_eq!(out.get(0, 2), Rgba8::TRANSPARENT);
}

#[test]
fn posterize_quantifie_les_canaux() {
    let input = synthetic(16, 16);
    let out = run_with("posterize", &set_number("posterize", "levels", 4.0), &input);
    let mut saw_different = false;
    for y in 0..16 {
        for x in 0..16 {
            let p = out.get(x, y);
            for channel in [p.r, p.g, p.b] {
                assert!(
                    channel == 0 || channel == 85 || channel == 170 || channel == 255,
                    "canal {channel} non quantifié"
                );
            }
            if p != input.get(x, y) {
                saw_different = true;
            }
        }
        assert_eq!(out.get(0, 0).a, 255);
    }
    assert!(saw_different);
}

#[test]
fn vignette_assombrit_les_coins_et_eclaircit_si_negative() {
    let input = uniform(Rgba8::new(200, 200, 200, 255), 32, 32);
    let out = run_default("vignette", &input);
    let center = out.get(16, 16);
    let corner = out.get(0, 0);
    assert_eq!(center.r, 200, "le centre reste intact");
    assert!(corner.r < center.r, "les coins doivent s'assombrir");
    assert_eq!(corner.a, 255);

    let negative = run_with("vignette", &set_number("vignette", "amount", -0.4), &input);
    assert!(negative.get(0, 0).r > negative.get(16, 16).r);

    let zero = run_with("vignette", &set_number("vignette", "amount", 0.0), &input);
    assert_eq!(zero, input);
}

#[test]
fn offset_decale_et_boucle() {
    let input = synthetic(32, 32);
    let store = {
        let owner = effect_owner_id("offset");
        let mut store = ControlStore::new();
        store.set_number(&owner, "x", 0.25);
        store.set_number(&owner, "y", 0.0);
        store
    };
    let out = run_with("offset", &store, &input);
    for y in 0..32 {
        for src_x in 0..24 {
            assert_eq!(
                out.get(src_x + 8, y),
                input.get(src_x, y),
                "décalage entier"
            );
        }
    }
    let center = {
        let owner = effect_owner_id("offset");
        let mut store = ControlStore::new();
        store.set_number(&owner, "x", 0.0);
        store.set_number(&owner, "y", 0.0);
        store
    };
    assert_eq!(run_with("offset", &center, &input), input);
}

#[test]
fn tile_identite_et_periodicite() {
    let input = synthetic(32, 32);
    let owner = effect_owner_id("tile");
    let mut identity = ControlStore::new();
    identity.set_number(&owner, "tileSize", 32.0);
    identity.set_number(&owner, "offset", 0.0);
    identity.set_number(&owner, "mirror", 0.0);
    assert_eq!(run_with("tile", &identity, &input), input);

    let mut periodic = ControlStore::new();
    periodic.set_number(&owner, "tileSize", 16.0);
    periodic.set_number(&owner, "offset", 0.0);
    periodic.set_number(&owner, "mirror", 0.0);
    let tiled = run_with("tile", &periodic, &input);
    for y in 0..32 {
        for x in 0..16 {
            assert_eq!(
                tiled.get(x, y),
                tiled.get(x + 16, y),
                "tuilage sans miroir doit être périodique"
            );
        }
    }
    assert_ne!(tiled, input);
}

#[test]
fn kaleidoscope_centre_et_symetrie() {
    let input = synthetic(31, 31);
    let out = run_default("kaleidoscope", &input);
    assert_ne!(out, input);
    // Le centre est un point fixe de la symétrie radiale.
    assert_eq!(out.get(15, 15), input.get(15, 15));
}

#[test]
fn unsharp_et_edges_accentuent_sans_toucher_un_aplat() {
    // Dégradé doux : le masque de netteté augmente la pente locale.
    let soft = TileGrid::from_fn(32, 32, |x, _| {
        let value = (80 + x * 3).min(200) as u8;
        Rgba8::new(value, value, value, 255)
    });
    let sharpened = run_with("unsharp", &set_number("unsharp", "amount", 1.5), &soft);
    let max_adjacent = |grid: &TileGrid| -> i32 {
        let mut best = 0;
        for x in 1..31 {
            let a = grid.get(x - 1, 10).r as i32;
            let b = grid.get(x, 10).r as i32;
            best = best.max((a - b).abs());
        }
        best
    };
    assert!(max_adjacent(&sharpened) >= max_adjacent(&soft));
    assert_ne!(sharpened, soft);

    let uniform_grid = uniform(Rgba8::new(90, 120, 150, 255), 16, 16);
    assert_eq!(run_default("unsharp", &uniform_grid), uniform_grid);
    assert_eq!(run_default("edges", &uniform_grid), uniform_grid);
    let edges = run_default("edges", &synthetic(16, 16));
    assert_ne!(edges, synthetic(16, 16));
}

#[test]
fn couleurs_neutres_et_vintage() {
    let input = synthetic(16, 16);
    let neutral_cases = [
        ("sepia", set_number("sepia", "intensity", 0.0)),
        ("crossProcess", set_number("crossProcess", "strength", 0.0)),
        ("bleach", set_number("bleach", "strength", 0.0)),
        ("vignette", set_number("vignette", "amount", 0.0)),
        ("noise", set_number("noise", "amount", 0.0)),
        ("unsharp", set_number("unsharp", "amount", 0.0)),
        ("edges", set_number("edges", "amount", 0.0)),
    ];
    for (id, store) in neutral_cases {
        assert_eq!(run_with(id, &store, &input), input, "{id} neutre");
    }
    let mut vintage_neutral = ControlStore::new();
    let owner = effect_owner_id("vintage");
    vintage_neutral.set_number(&owner, "fade", 0.0);
    vintage_neutral.set_number(&owner, "grain", 0.0);
    assert_eq!(run_with("vintage", &vintage_neutral, &input), input);

    for id in ["vintage", "crossProcess", "bleach", "sepia", "noise"] {
        assert_ne!(run_default(id, &input), input, "{id} par défaut agit");
    }
    let bleach_color = run_with(
        "bleach",
        &{
            let owner = effect_owner_id("bleach");
            let mut store = ControlStore::new();
            store.set_number(&owner, "preserveColor", 1.0);
            store
        },
        &input,
    );
    assert_ne!(bleach_color, input);
}

#[test]
fn bruit_deterministe_monochrome_et_couleur() {
    let input = uniform(Rgba8::new(128, 128, 128, 255), 24, 24);
    let mono = run_default("noise", &input);
    let mut changed = false;
    let mut colored_difference = false;
    for y in 0..24 {
        for x in 0..24 {
            let p = mono.get(x, y);
            assert_eq!(p.r, p.g);
            assert_eq!(p.g, p.b);
            assert_eq!(p.a, 255);
            if (p.r, p.g, p.b) != (128, 128, 128) {
                changed = true;
            }
        }
    }
    assert!(changed);

    let color = run_with("noise", &set_number("noise", "monochrome", 0.0), &input);
    for y in 0..24 {
        for x in 0..24 {
            let p = color.get(x, y);
            if !(p.r == p.g && p.g == p.b) {
                colored_difference = true;
            }
        }
    }
    assert!(colored_difference);
    let gaussian = run_with("noise", &set_number("noise", "gaussian", 1.0), &input);
    assert_ne!(gaussian, mono);
    assert_eq!(
        gaussian,
        run_with("noise", &set_number("noise", "gaussian", 1.0), &input)
    );
}

#[test]
fn nuages_deterministes_opaques_et_sensibles_a_la_graine() {
    let empty = TileGrid::new(32, 32);
    let a = apply_effect_defaults("clouds", &empty, 32, 32).expect("nuages");
    let b = apply_effect_defaults("clouds", &empty, 32, 32).expect("nuages");
    assert_eq!(a, b);
    for y in 0..32 {
        for x in 0..32 {
            assert_eq!(a.get(x, y).a, 255);
        }
    }
    let other = run_with("clouds", &set_number("clouds", "seed", 7.0), &empty);
    assert_ne!(a, other);
    let scale = run_with("clouds", &set_number("clouds", "scale", 12.0), &empty);
    assert_ne!(a, scale);
}

#[test]
fn demi_teintes_produisent_des_creneaux() {
    let input = uniform(Rgba8::new(128, 128, 128, 255), 64, 64);
    let dots = run_with(
        "halftoneDots",
        &{
            let owner = effect_owner_id("halftoneDots");
            let mut store = ControlStore::new();
            store.set_number(&owner, "dotSize", 8.0);
            store
        },
        &input,
    );
    let lines = run_with(
        "halftoneLines",
        &{
            let owner = effect_owner_id("halftoneLines");
            let mut store = ControlStore::new();
            store.set_number(&owner, "spacing", 8.0);
            store
        },
        &input,
    );
    let mut dots_black = false;
    let mut dots_white = false;
    let mut lines_black = false;
    let mut lines_white = false;
    for y in 0..64 {
        for x in 0..64 {
            let d = dots.get(x, y);
            assert_eq!(d.r, d.g);
            assert_eq!(d.g, d.b);
            assert_eq!(d.a, 255);
            dots_black |= d.r == 0;
            dots_white |= d.r == 255;
            let l = lines.get(x, y);
            assert_eq!(l.r, l.g);
            assert_eq!(l.g, l.b);
            lines_black |= l.r == 0;
            lines_white |= l.r == 255;
        }
    }
    assert!(dots_black && dots_white);
    assert!(lines_black && lines_white);
    assert_ne!(dots, lines);
}

#[test]
fn comic_sans_contours_quantifie_et_crystallize_change() {
    let input = synthetic(32, 32);
    let flat = run_with(
        "comic",
        &{
            let owner = effect_owner_id("comic");
            let mut store = ControlStore::new();
            store.set_number(&owner, "edges", 0.0);
            store.set_number(&owner, "colors", 2.0);
            store
        },
        &input,
    );
    for y in 0..32 {
        for x in 0..32 {
            let p = flat.get(x, y);
            assert!(p.r == 0 || p.r == 255);
            assert!(p.g == 0 || p.g == 255);
            assert!(p.b == 0 || p.b == 255);
        }
    }
    let default_comic = run_default("comic", &input);
    assert_ne!(default_comic, flat);
    let crystals = run_default("crystallize", &input);
    assert_ne!(crystals, input);
    for y in 0..32 {
        for x in 0..32 {
            assert_eq!(crystals.get(x, y).a, 255);
        }
    }
}

#[test]
fn lens_floute_et_renforce_les_hautes_lumieres() {
    let checker = TileGrid::from_fn(32, 32, |x, y| {
        if (x + y) % 2 == 0 {
            Rgba8::BLACK
        } else {
            Rgba8::WHITE
        }
    });
    let mean_diff = |grid: &TileGrid| -> f64 {
        let mut total = 0.0;
        for y in 0..32 {
            for x in 0..31 {
                total += (luma(grid.get(x, y)) - luma(grid.get(x + 1, y))).abs() as f64;
            }
        }
        total / (32.0 * 31.0)
    };
    let blurred = run_default("lens", &checker);
    assert!(mean_diff(&blurred) < mean_diff(&checker) * 0.5);
    let identity = run_with("lens", &set_number("lens", "radius", 0.0), &checker);
    assert_eq!(identity, checker);

    let spot = TileGrid::from_fn(32, 32, |x, y| {
        if x == 16 && y == 16 {
            Rgba8::WHITE
        } else {
            Rgba8::new(10, 10, 10, 255)
        }
    });
    let low = run_with("lens", &set_number("lens", "highlights", 1.0), &spot);
    let high = run_with("lens", &set_number("lens", "highlights", 4.0), &spot);
    assert_ne!(low, high, "le contrôle hautes lumières doit agir");
    assert_eq!(spot.get(17, 16).a, 255);
    assert!(
        high.get(16, 16).r >= low.get(16, 16).r,
        "les hautes lumières doivent préserver/renforcer le point brillant"
    );
    assert!(high.get(17, 16).r >= low.get(17, 16).r);
}

#[test]
fn oil_style_peinture_et_controles() {
    let input = synthetic(32, 32);
    let oil = run_default("oil", &input);
    assert_ne!(oil, input);
    for y in 0..32 {
        for x in 0..32 {
            assert_eq!(oil.get(x, y).a, 255);
        }
    }
    let soft = run_with("oil", &set_number("oil", "sharpness", 0.0), &input);
    let sharp = run_with("oil", &set_number("oil", "sharpness", 1.0), &input);
    assert_ne!(soft, sharp, "la netteté doit moduler le rendu");
    let small = run_with("oil", &set_number("oil", "radius", 1.0), &input);
    let large = run_with("oil", &set_number("oil", "radius", 4.0), &input);
    assert_ne!(small, large, "le rayon doit agir");

    let uniform_grid = uniform(Rgba8::new(90, 120, 150, 255), 16, 16);
    assert_eq!(run_default("oil", &uniform_grid), uniform_grid);
}

#[test]
fn flou_d_un_pixel_sur_transparent_etale_l_alpha() {
    let mut single = TileGrid::new(32, 32);
    single.set(16, 16, Rgba8::new(255, 255, 255, 255));
    let blurred = run_with("gaussian", &set_number("gaussian", "radius", 4.0), &single);
    let center = blurred.get(16, 16);
    assert!(center.a > 0 && center.a < 255, "l'alpha doit se diffuser");
    let mut spread = false;
    for y in 15..=17 {
        for x in 15..=17 {
            if (x, y) != (16, 16) && blurred.get(x, y).a > 0 {
                spread = true;
            }
        }
    }
    assert!(spread, "les voisins doivent recevoir de l'alpha");
    // Les distorsions et générateurs restent déterministes sur une grille vide.
    let _ = run_default("radial", &single);
    let _ = run_default("motion", &single);
    let _ = run_default("zoom", &single);
    let _ = run_default("bokeh", &single);
    let _ = run_default("bump", &single);
    let _ = run_default("pinch", &single);
    let _ = run_default("twirl", &single);
    let _ = run_default("glass", &single);
    let _ = run_default("ripple", &single);
    let _ = run_default("displace", &single);
    let _ = run_default("glow", &single);
}
