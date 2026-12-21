use std::fs;
use std::path::Path;

use pixelity_core::color::srgb_u8_to_linear;
use pixelity_core::effects::{
    apply_effect, apply_effect_defaults, apply_effect_tile, apply_effect_tiled, effect_halo,
    effect_owner_id, is_known_effect, EFFECT_IDS,
};
use pixelity_core::{ControlStore, Rgba8, TileGrid};

#[derive(Debug, Clone)]
struct CatalogControl {
    id: String,
    kind: String,
    min: f64,
    max: f64,
    default: f64,
    options: Vec<String>,
}

#[derive(Debug, Clone)]
struct CatalogEffect {
    id: String,
    controls: Vec<CatalogControl>,
}

fn dart_number(token: &str) -> f64 {
    let token = token.trim();
    if let Some(hex) = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).unwrap_or_else(|e| panic!("hex Dart {token}: {e}")) as f64
    } else {
        token
            .parse::<f64>()
            .unwrap_or_else(|e| panic!("nombre Dart {token}: {e}"))
    }
}

fn number_after(body: &str, key: &str) -> Option<f64> {
    let start = body.find(key)? + key.len();
    let rest = body[start..].trim_start();
    let token: String = rest
        .chars()
        .take_while(|c| !matches!(c, ',' | ')' | '}' | ']' | ' ' | '\t' | '\n' | '\r'))
        .collect();
    if token.is_empty() {
        None
    } else {
        Some(dart_number(&token))
    }
}

fn quoted_after(body: &str, key: &str) -> String {
    let start = body
        .find(key)
        .unwrap_or_else(|| panic!("clé absente: {key}"))
        + key.len();
    body[start..]
        .split('\'')
        .next()
        .expect("chaîne Dart terminée")
        .to_string()
}

/// Lit le bloc `effects` de `ui/lib/domain/catalog.dart` pour vérifier la
/// parité réelle des identifiants, contrôles, plages et défauts.
fn parse_catalog_effects() -> Vec<CatalogEffect> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/lib/domain/catalog.dart");
    let text =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("lecture de {}: {e}", path.display()));
    let start = text
        .find("const List<EffectSpec> effects = [")
        .expect("bloc effects du catalogue");
    let block_start = &text[start..];
    let end = block_start
        .find("\n];")
        .expect("fin du bloc effects du catalogue");
    let block = &block_start[..end];

    let mut effects: Vec<CatalogEffect> = Vec::new();
    let mut cursor = 0usize;
    while let Some(relative) = block[cursor..].find("EffectSpec(") {
        let start = cursor + relative + "EffectSpec(".len();
        let next = block[start..]
            .find("EffectSpec(")
            .map(|index| start + index)
            .unwrap_or(block.len());
        let body = &block[start..next];
        let id = quoted_after(body, "id: '");
        let mut controls = Vec::new();
        let mut control_cursor = 0usize;
        while let Some(control_relative) = body[control_cursor..].find("ControlSpec(") {
            let control_start = control_cursor + control_relative + "ControlSpec(".len();
            let control_next = body[control_start..]
                .find("ControlSpec(")
                .map(|index| control_start + index)
                .unwrap_or(body.len());
            let control_body = &body[control_start..control_next];
            let control_id = quoted_after(control_body, "id: '");
            let kind_start = control_body
                .find("kind: ControlKind.")
                .unwrap_or_else(|| panic!("kind absent pour {control_id}"))
                + "kind: ControlKind.".len();
            let kind: String = control_body[kind_start..]
                .chars()
                .take_while(|c| c.is_ascii_alphabetic())
                .collect();
            let min = number_after(control_body, "min: ").unwrap_or(0.0);
            let max = number_after(control_body, "max: ").unwrap_or(1.0);
            let default = number_after(control_body, "defaultValue: ").unwrap_or(0.0);
            let options = if let Some(index) = control_body.find("options: [") {
                let rest = &control_body[index + "options: [".len()..];
                let end = rest.find(']').expect("options Dart");
                rest[..end]
                    .split(',')
                    .filter_map(|part| {
                        let part = part.trim().strip_prefix('\'')?;
                        part.split('\'').next().map(str::to_string)
                    })
                    .collect()
            } else {
                Vec::new()
            };
            controls.push(CatalogControl {
                id: control_id,
                kind,
                min,
                max,
                default,
                options,
            });
            control_cursor = control_next;
        }
        effects.push(CatalogEffect { id, controls });
        cursor = next;
    }
    effects
}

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

fn alpha_pattern(width: u32, height: u32) -> TileGrid {
    TileGrid::from_fn(width, height, |x, y| {
        let a = match (x + 2 * y) % 5 {
            0 => 0,
            1 => 64,
            2 => 128,
            3 => 200,
            _ => 255,
        };
        if a == 0 {
            Rgba8::TRANSPARENT
        } else {
            Rgba8::new(
                (40 + x * 13) as u8,
                (70 + y * 11) as u8,
                (110 + (x ^ y) * 9) as u8,
                a,
            )
        }
    })
}

fn fnv1a_grid(grid: &TileGrid) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in grid
        .width()
        .to_le_bytes()
        .into_iter()
        .chain(grid.height().to_le_bytes())
        .chain((0..grid.height()).flat_map(|y| {
            (0..grid.width()).flat_map(move |x| {
                let p = grid.get(x as i32, y as i32);
                [p.r, p.g, p.b, p.a]
            })
        }))
    {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn expected_catalog_defaults(effect: &CatalogEffect, owner: &str) -> ControlStore {
    let mut store = ControlStore::new();
    for control in &effect.controls {
        match control.kind.as_str() {
            "slider" | "toggle" | "color" => store.set_number(owner, &control.id, control.default),
            "choice" | "action" => {}
            other => panic!("type de contrôle inattendu: {other}"),
        }
    }
    store
}

#[test]
fn alignement_catalogue_des_31_effets_et_bornes() {
    let catalog = parse_catalog_effects();
    let ids: Vec<&str> = catalog.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(
        ids, EFFECT_IDS,
        "identifiants/ordre alignés sur catalog.dart"
    );
    assert_eq!(catalog.iter().map(|e| e.controls.len()).sum::<usize>(), 69);
    assert!(catalog.iter().all(|e| !e.controls.is_empty()));

    let gaussian = catalog.iter().find(|e| e.id == "gaussian").unwrap();
    let quality = gaussian
        .controls
        .iter()
        .find(|c| c.id == "quality")
        .unwrap();
    assert_eq!(
        quality.options,
        ["Brouillon", "Normale", "Haute"],
        "options de qualité gaussienne"
    );

    let input = synthetic(12, 12);
    for effect in &catalog {
        let owner = effect_owner_id(&effect.id);
        let default_out = run_default(&effect.id, &input);
        let defaults = expected_catalog_defaults(effect, &owner);
        assert_eq!(
            run_with(&effect.id, &defaults, &input),
            default_out,
            "{} : les défauts du catalogue doivent correspondre au moteur",
            effect.id
        );

        for control in &effect.controls {
            if control.kind != "slider" {
                continue;
            }
            let run_case = |value: f64| {
                let mut store = defaults.clone();
                store.set_number(&owner, &control.id, value);
                run_with(&effect.id, &store, &input)
            };
            let at_min = run_case(control.min);
            let at_max = run_case(control.max);
            assert_eq!(
                run_case(control.min - 1000.0),
                at_min,
                "{} : {} borné au minimum {}",
                effect.id,
                control.id,
                control.min
            );
            assert_eq!(
                run_case(control.max + 1000.0),
                at_max,
                "{} : {} borné au maximum {}",
                effect.id,
                control.id,
                control.max
            );
            assert_eq!(
                run_case(f64::NAN),
                default_out,
                "{} : {} non fini retombe sur le défaut {}",
                effect.id,
                control.id,
                control.default
            );
            assert_eq!(
                run_case(f64::INFINITY),
                default_out,
                "{} : {} infini retombe sur le défaut",
                effect.id,
                control.id
            );
        }
    }
}

#[test]
fn choix_qualite_et_couleurs_de_controle() {
    let input = synthetic(16, 16);
    let owner = effect_owner_id("gaussian");
    let default_out = run_default("gaussian", &input);
    let mut draft = ControlStore::new();
    draft.set_choice(&owner, "quality", "Brouillon");
    let mut normal = ControlStore::new();
    normal.set_choice(&owner, "quality", "Normale");
    let mut high = ControlStore::new();
    high.set_choice(&owner, "quality", "Haute");
    let mut unknown = ControlStore::new();
    unknown.set_choice(&owner, "quality", "Inconnue");
    let draft = run_with("gaussian", &draft, &input);
    let normal = run_with("gaussian", &normal, &input);
    let high = run_with("gaussian", &high, &input);
    let unknown = run_with("gaussian", &unknown, &input);
    assert_eq!(normal, default_out, "Normale est la qualité par défaut");
    assert_eq!(unknown, default_out, "choix inconnu -> qualité par défaut");
    assert_ne!(draft, normal);
    assert_ne!(normal, high);
    assert_ne!(draft, high);

    // Couleur `vintage.tint` : défaut explicite du catalogue et effet réel.
    let owner = effect_owner_id("vintage");
    let mut explicit = ControlStore::new();
    explicit.set_number(&owner, "tint", 0xFFB98A5Au32 as f64);
    assert_eq!(
        run_with("vintage", &explicit, &input),
        run_default("vintage", &input)
    );
    let mut red = ControlStore::new();
    red.set_number(&owner, "fade", 1.0);
    red.set_number(&owner, "grain", 0.0);
    red.set_number(&owner, "tint", 0xFFFF0000u32 as f64);
    let mut blue = ControlStore::new();
    blue.set_number(&owner, "fade", 1.0);
    blue.set_number(&owner, "grain", 0.0);
    blue.set_number(&owner, "tint", 0xFF0000FFu32 as f64);
    let red = run_with("vintage", &red, &input);
    let blue = run_with("vintage", &blue, &input);
    assert_ne!(red, blue, "la teinte de virage doit agir");
    let p = red.get(8, 8);
    assert!(p.r > p.b, "virage rouge");
}

#[test]
fn identite_pixel_exacte_aux_valeurs_neutres() {
    let inputs = [synthetic(16, 16), alpha_pattern(16, 16)];
    let mut cases: Vec<(&str, ControlStore)> = vec![
        ("gaussian", set_number("gaussian", "radius", 0.0)),
        ("motion", set_number("motion", "distance", 0.0)),
        ("radial", set_number("radial", "amount", 0.0)),
        ("zoom", set_number("zoom", "amount", 0.0)),
        ("bokeh", set_number("bokeh", "radius", 0.0)),
        ("lens", set_number("lens", "radius", 0.0)),
        ("bump", set_number("bump", "amount", 0.0)),
        ("pinch", set_number("pinch", "amount", 0.0)),
        ("twirl", set_number("twirl", "angle", 0.0)),
        ("glass", set_number("glass", "refraction", 0.0)),
        ("ripple", set_number("ripple", "amplitude", 0.0)),
        ("displace", set_number("displace", "scale", 0.0)),
        ("displace", ControlStore::new()),
        ("unsharp", set_number("unsharp", "amount", 0.0)),
        ("edges", set_number("edges", "amount", 0.0)),
        ("crossProcess", set_number("crossProcess", "strength", 0.0)),
        ("bleach", set_number("bleach", "strength", 0.0)),
        ("sepia", set_number("sepia", "intensity", 0.0)),
        ("offset", {
            let owner = effect_owner_id("offset");
            let mut store = ControlStore::new();
            store.set_number(&owner, "x", 0.0);
            store.set_number(&owner, "y", 0.0);
            store
        }),
        ("noise", set_number("noise", "amount", 0.0)),
        ("vignette", set_number("vignette", "amount", 0.0)),
        ("glow", set_number("glow", "intensity", 0.0)),
        ("glow", set_number("glow", "radius", 0.0)),
    ];
    let mut vintage = ControlStore::new();
    let owner = effect_owner_id("vintage");
    vintage.set_number(&owner, "fade", 0.0);
    vintage.set_number(&owner, "grain", 0.0);
    cases.push(("vintage", vintage));

    for input in &inputs {
        let original = input.clone();
        for (id, store) in &cases {
            let out = run_with(id, store, input);
            assert_eq!(&out, input, "{id} doit être une identité exacte");
            assert_eq!(input, &original, "l'entrée ne doit jamais être mutée");
        }
    }
}

#[test]
fn displace_sans_carte_est_une_identite_documentee() {
    let inputs = [synthetic(16, 16), alpha_pattern(16, 16)];
    for input in &inputs {
        let original = input.clone();
        for scale in [0.0, 1.0, 32.0, 200.0, f64::NAN, f64::INFINITY] {
            let store = set_number("displace", "scale", scale);
            let out = run_with("displace", &store, input);
            assert_eq!(&out, input, "displace sans carte, scale={scale}");
        }
        assert_eq!(run_with("displace", &ControlStore::new(), input), *input);
        assert_eq!(input, &original);
    }
}

#[test]
fn alpha_preserve_pour_effets_ponctuels_et_sortie_transparente() {
    let pattern = alpha_pattern(16, 16);
    let pointwise = [
        "displace",
        "unsharp",
        "edges",
        "vintage",
        "crossProcess",
        "bleach",
        "sepia",
        "posterize",
        "comic",
        "oil",
        "halftoneDots",
        "halftoneLines",
        "noise",
        "vignette",
        "glow",
    ];
    let original = pattern.clone();
    for id in pointwise {
        let out = run_default(id, &pattern);
        for y in 0..16 {
            for x in 0..16 {
                let src = pattern.get(x, y);
                let dst = out.get(x, y);
                assert_eq!(dst.a, src.a, "{id} doit préserver l'alpha en ({x},{y})");
                if src.a == 0 {
                    assert_eq!(dst, Rgba8::TRANSPARENT, "{id} laisse le transparent");
                }
            }
        }
    }
    assert_eq!(pattern, original);

    // Tous les effets non générateurs préservent l'alpha uniforme, y compris
    // les effets spatiaux, et ne créent rien sur une entrée entièrement vide.
    let partial = TileGrid::from_fn(16, 16, |x, y| {
        Rgba8::new((x * 15) as u8, (y * 15) as u8, 120, 128)
    });
    let empty = TileGrid::new(16, 16);
    for id in EFFECT_IDS {
        if *id == "clouds" {
            continue;
        }
        let out = run_default(id, &partial);
        for y in 0..16 {
            for x in 0..16 {
                assert_eq!(out.get(x, y).a, 128, "{id} préserve l'alpha partiel");
            }
        }
        let out_empty = run_default(id, &empty);
        assert!(
            out_empty.is_empty(),
            "{id} sur entrée vide reste transparent"
        );
        for y in 0..16 {
            for x in 0..16 {
                assert_eq!(out_empty.get(x, y), Rgba8::TRANSPARENT, "{id}");
            }
        }
    }
}

#[test]
fn dimensions_degenerees_deterministes_sans_panique() {
    for (w, h) in [(1, 1), (1, 17), (17, 1), (2, 3), (5, 2)] {
        let input = synthetic(w, h);
        let original = input.clone();
        for id in EFFECT_IDS {
            let a = run_default(id, &input);
            let b = run_default(id, &input);
            assert_eq!(a, b, "{id} {w}x{h} déterministe");
            assert_eq!((a.width(), a.height()), (w, h), "{id}");
            for y in 0..h {
                for x in 0..w {
                    assert_eq!(a.get(x as i32, y as i32).a, 255, "{id} opaque {w}x{h}");
                }
            }
        }
        assert_eq!(input, original);
    }
}

#[test]
fn controles_extremes_et_couleurs_bornees_sans_panique() {
    let catalog = parse_catalog_effects();
    let input = synthetic(12, 12);
    let original = input.clone();
    for effect in &catalog {
        let owner = effect_owner_id(&effect.id);
        for high in [false, true] {
            let mut store = ControlStore::new();
            for control in &effect.controls {
                match control.kind.as_str() {
                    "slider" => store.set_number(
                        &owner,
                        &control.id,
                        if high { control.max } else { control.min },
                    ),
                    "toggle" => store.set_number(&owner, &control.id, if high { 1.0 } else { 0.0 }),
                    "color" => store.set_number(
                        &owner,
                        &control.id,
                        if high { 0xFFFF_FFFFu32 as f64 } else { 0.0 },
                    ),
                    "choice" | "action" => {}
                    other => panic!("type inattendu {other}"),
                }
            }
            let a = run_with(&effect.id, &store, &input);
            let b = run_with(&effect.id, &store, &input);
            assert_eq!(a, b, "{} extrêmes déterministes", effect.id);
            assert_eq!((a.width(), a.height()), (12, 12));
            for y in 0..12 {
                for x in 0..12 {
                    assert_eq!(a.get(x, y).a, 255, "{} alpha opaque extrême", effect.id);
                }
            }
        }
    }
    assert_eq!(input, original);
}

#[test]
fn generateurs_graines_bornees_et_couleurs() {
    let empty = TileGrid::new(16, 16);
    let base = apply_effect_defaults("clouds", &empty, 16, 16).unwrap();
    assert_eq!(
        base,
        run_with("clouds", &set_number("clouds", "seed", 42.0), &empty)
    );

    // Graine bornée 0..999 et non finie -> défaut 42.
    assert_eq!(
        run_with("clouds", &set_number("clouds", "seed", 0.0), &empty),
        run_with("clouds", &set_number("clouds", "seed", -50.0), &empty)
    );
    assert_eq!(
        run_with("clouds", &set_number("clouds", "seed", 999.0), &empty),
        run_with("clouds", &set_number("clouds", "seed", 5000.0), &empty)
    );
    assert_eq!(
        run_with("clouds", &set_number("clouds", "seed", f64::NAN), &empty),
        base
    );
    assert_ne!(
        run_with("clouds", &set_number("clouds", "seed", 0.0), &empty),
        base
    );

    // Échelle bornée 1..16.
    assert_eq!(
        run_with("clouds", &set_number("clouds", "scale", 0.0), &empty),
        run_with("clouds", &set_number("clouds", "scale", -10.0), &empty)
    );
    assert_eq!(
        run_with("clouds", &set_number("clouds", "scale", 100.0), &empty),
        run_with("clouds", &set_number("clouds", "scale", 16.0), &empty)
    );
    assert_ne!(
        run_with("clouds", &set_number("clouds", "scale", 1.0), &empty),
        run_with("clouds", &set_number("clouds", "scale", 16.0), &empty)
    );

    // Couleurs du catalogue explicites == défauts, couleurs personnalisées agissent.
    let owner = effect_owner_id("clouds");
    let mut colors = ControlStore::new();
    colors.set_number(&owner, "colorA", 0xFF2B3040u32 as f64);
    colors.set_number(&owner, "colorB", 0xFF7C5CFFu32 as f64);
    assert_eq!(run_with("clouds", &colors, &empty), base);

    let mut custom = ControlStore::new();
    custom.set_number(&owner, "colorA", 0xFFFF0000u32 as f64);
    custom.set_number(&owner, "colorB", 0xFF0000FFu32 as f64);
    let custom = run_with("clouds", &custom, &empty);
    assert_ne!(custom, base);
    let mut saw_red = false;
    let mut saw_blue = false;
    for y in 0..16 {
        for x in 0..16 {
            let p = custom.get(x, y);
            assert_eq!(p.a, 255);
            assert_eq!(p.g, 0, "mélange rouge/bleu sans vert");
            saw_red |= p.r > 0;
            saw_blue |= p.b > 0;
        }
    }
    assert!(saw_red && saw_blue);

    // `noise` : pas de contrôle de graine, graine fixe dérivée de l'instance
    // (`owner_id`), stable entre appels et distincte entre instances.
    let input = uniform(Rgba8::new(128, 128, 128, 255), 16, 16);
    let a = apply_effect(
        "noise",
        &ControlStore::new(),
        "effect:noise",
        &input,
        16,
        16,
    )
    .unwrap();
    let a2 = apply_effect(
        "noise",
        &ControlStore::new(),
        "effect:noise",
        &input,
        16,
        16,
    )
    .unwrap();
    assert_eq!(a, a2);
    assert_eq!(a, run_default("noise", &input));
    let b = apply_effect(
        "noise",
        &ControlStore::new(),
        "effect:noise:instance-2",
        &input,
        16,
        16,
    )
    .unwrap();
    assert_ne!(a, b, "deux instances de bruit ont des graines distinctes");
    assert_eq!(
        b,
        apply_effect(
            "noise",
            &ControlStore::new(),
            "effect:noise:instance-2",
            &input,
            16,
            16,
        )
        .unwrap()
    );
}

#[test]
fn sortie_bornee_au_canevas_et_lecture_input() {
    let input = uniform(Rgba8::new(100, 100, 100, 255), 4, 4);
    let out = apply_effect_defaults("sepia", &input, 8, 8).unwrap();
    assert_eq!((out.width(), out.height()), (8, 8));
    for y in 0..8 {
        for x in 0..8 {
            let p = out.get(x, y);
            if x < 4 && y < 4 {
                assert_eq!(p.a, 255);
            } else {
                assert_eq!(p, Rgba8::TRANSPARENT, "hors de l'entrée : transparent");
            }
        }
    }
}

/// Empreintes FNV-1a 64 bits des sorties par défaut sur la mire
/// `synthetic(16, 16)` (goldens synthétiques générés par ce moteur).
const GOLDENS_16X16: &[(&str, u64)] = &[
    ("gaussian", 0x6f41204df54bd419),
    ("motion", 0x92b50aa9736fdfb5),
    ("radial", 0x5ed9cc77a4f73ecd),
    ("zoom", 0x36733d7bc765c700),
    ("bokeh", 0x6ddf01479915b3b1),
    ("lens", 0x7f1b22807336c4e5),
    ("bump", 0xae412526e62ed146),
    ("pinch", 0x4d98c063ca19be50),
    ("twirl", 0xfda09fb18faf985d),
    ("glass", 0xf744ab2fdce914f4),
    ("ripple", 0x447fdf96051cb9fe),
    ("displace", 0x5be5d60dd98195e5),
    ("unsharp", 0xfded6e1b72719656),
    ("edges", 0xbfdc2f60fa63286b),
    ("vintage", 0x66bf9d60fd8a0852),
    ("crossProcess", 0x532f660dba2d8925),
    ("bleach", 0x85cd3ef6bb3ff8ea),
    ("sepia", 0x5d15e5150201f448),
    ("tile", 0x3dc9bfb5b6cae700),
    ("kaleidoscope", 0x885a82bffa4bb58d),
    ("offset", 0x2c228d580f893fa5),
    ("posterize", 0x21bf7baa55323245),
    ("comic", 0x840e8ff21c16ce4d),
    ("oil", 0xe921cee911771c23),
    ("crystallize", 0xc16b4720bbaddc7d),
    ("halftoneDots", 0xa0b91c7916b1457d),
    ("halftoneLines", 0x1079a0f4683998d4),
    ("clouds", 0x7003133fe7b809d4),
    ("noise", 0x47e539c1806acfdd),
    ("vignette", 0xd498294084000c05),
    ("glow", 0x3485f74f559d3607),
];

#[test]
fn goldens_synthetiques_des_31_effets() {
    let input = synthetic(16, 16);
    assert_eq!(GOLDENS_16X16.len(), EFFECT_IDS.len());
    for (id, expected) in GOLDENS_16X16 {
        let out = run_default(id, &input);
        let actual = fnv1a_grid(&out);
        assert_eq!(
            actual, *expected,
            "golden synthétique de {id} (obtenu 0x{actual:016x})"
        );
    }
}

#[test]
fn flou_en_lineaire_premultiplie_et_alpha_correct() {
    // Front vertical noir/blanc : le mélange linéaire 0,5 s'encode vers ~188
    // en sRGB (et non ~128 comme un mélange sRGB droit).
    let half = TileGrid::from_fn(
        32,
        8,
        |x, _| {
            if x < 16 {
                Rgba8::BLACK
            } else {
                Rgba8::WHITE
            }
        },
    );
    let blurred = run_with("gaussian", &set_number("gaussian", "radius", 4.0), &half);
    let left = blurred.get(15, 4).r;
    let right = blurred.get(16, 4).r;
    let avg_linear = 0.5 * (srgb_u8_to_linear(left) + srgb_u8_to_linear(right));
    assert!(
        (avg_linear - 0.5).abs() < 0.03,
        "milieu de front en linéaire attendu ~0,5, obtenu {avg_linear} ({left}/{right})"
    );
    assert!(
        left > 150 && right < 220,
        "les deux pixels du front doivent être proches du milieu perceptuel (~188), obtenu {left}/{right}"
    );

    // Un pixel blanc opaque unique sur fond transparent : le flou étale alpha
    // et couleur en prémultiplié ; toute matière créée reste blanche.
    let mut single = TileGrid::new(16, 16);
    single.set(8, 8, Rgba8::WHITE);
    let spread = run_with("gaussian", &set_number("gaussian", "radius", 4.0), &single);
    let center = spread.get(8, 8);
    assert!(center.a > 0 && center.a < 255, "alpha central diffusé");
    assert_eq!((center.r, center.g, center.b), (255, 255, 255));
    let neighbor = spread.get(9, 8);
    assert!(neighbor.a > 0, "alpha voisin diffusé");
    assert_eq!(
        (neighbor.r, neighbor.g, neighbor.b),
        (255, 255, 255),
        "pas de frange sombre en prémultiplié"
    );
    // Les pixels d'entrée restent inchangés.
    assert_eq!(single.get(8, 8), Rgba8::WHITE);
    assert_eq!(single.get(0, 0), Rgba8::TRANSPARENT);
}

#[test]
fn posterize_quantifie_en_srgb_encode() {
    let gray = uniform(Rgba8::new(128, 128, 128, 255), 8, 8);
    let out = run_with("posterize", &set_number("posterize", "levels", 4.0), &gray);
    // 128/255 sRGB -> 2/3 sRGB -> 170 ; une quantification linéaire donnerait ~156.
    assert_eq!(out.get(2, 2).r, 170);
    assert_eq!(out.get(2, 2).a, 255);
}

#[test]
fn bokeh_polygone_orientation_et_normalisation() {
    let input = synthetic(32, 32);
    let hex = run_default("bokeh", &input);
    let owner = effect_owner_id("bokeh");
    let mut triangle = ControlStore::new();
    triangle.set_number(&owner, "blades", 3.0);
    let triangle = run_with("bokeh", &triangle, &input);
    assert_ne!(hex, triangle, "le nombre de lamelles modifie le noyau");
    let mut rotated = ControlStore::new();
    rotated.set_number(&owner, "rotation", 30.0);
    let rotated = run_with("bokeh", &rotated, &input);
    assert_ne!(rotated, hex, "la rotation modifie le noyau");
    let flat = uniform(Rgba8::new(90, 120, 150, 255), 16, 16);
    assert_eq!(
        run_default("bokeh", &flat),
        flat,
        "noyau normalisé : un aplat reste identique"
    );
}

#[test]
fn bruit_amplitude_lineaire_et_gaussien_douze_uniformes() {
    let input = uniform(Rgba8::new(128, 128, 128, 255), 32, 32);
    let base = srgb_u8_to_linear(128);
    let owner = effect_owner_id("noise");
    for gaussian in [0.0, 1.0] {
        let mut store = ControlStore::new();
        store.set_number(&owner, "amount", 0.25);
        store.set_number(&owner, "gaussian", gaussian);
        let out = run_with("noise", &store, &input);
        let mut max_delta = 0.0f32;
        for y in 0..32 {
            for x in 0..32 {
                let p = out.get(x, y);
                for value in [p.r, p.g, p.b] {
                    let delta = (srgb_u8_to_linear(value) - base).abs();
                    max_delta = max_delta.max(delta);
                }
                assert_eq!(p.a, 255);
            }
        }
        let limit = if gaussian == 0.0 { 0.05 } else { 0.30 };
        assert!(
            max_delta > 0.005,
            "le bruit doit agir (gaussian={gaussian}, max={max_delta})"
        );
        assert!(
            max_delta <= limit + 0.012,
            "amplitude linéaire bornée (gaussian={gaussian}, max={max_delta})"
        );
        if gaussian == 0.0 {
            let mono = out.get(4, 4);
            assert_eq!(mono.r, mono.g);
            assert_eq!(mono.g, mono.b);
            for y in 0..32 {
                for x in 0..32 {
                    let p = out.get(x, y);
                    assert_eq!(p.r, p.g, "monochrome");
                    assert_eq!(p.g, p.b, "monochrome");
                }
            }
        }
    }
    let mut uniform_store = ControlStore::new();
    uniform_store.set_number(&owner, "amount", 0.25);
    let mut gaussian_store = uniform_store.clone();
    gaussian_store.set_number(&owner, "gaussian", 1.0);
    assert_ne!(
        run_with("noise", &uniform_store, &input),
        run_with("noise", &gaussian_store, &input)
    );
}

#[test]
fn halos_par_effet_et_classification() {
    let store = ControlStore::new();
    let mut pointwise = vec![
        "displace",
        "vintage",
        "crossProcess",
        "bleach",
        "sepia",
        "posterize",
        "halftoneDots",
        "halftoneLines",
        "clouds",
        "noise",
        "vignette",
    ];
    pointwise.sort_unstable();
    for id in pointwise {
        let halo = effect_halo(id, &store, &effect_owner_id(id), 64, 64).unwrap();
        assert_eq!(halo, Some(0), "{id} doit être ponctuel");
        assert!(apply_effect_tiled(
            id,
            &store,
            &effect_owner_id(id),
            &synthetic(32, 32),
            32,
            32,
            16
        )
        .is_ok());
    }
    for id in ["tile", "kaleidoscope", "offset"] {
        assert_eq!(
            effect_halo(id, &store, &effect_owner_id(id), 64, 64).unwrap(),
            None,
            "{id} lit le document entier"
        );
    }
    for id in [
        "gaussian",
        "motion",
        "radial",
        "zoom",
        "bokeh",
        "lens",
        "bump",
        "pinch",
        "twirl",
        "glass",
        "ripple",
        "unsharp",
        "edges",
        "comic",
        "oil",
        "crystallize",
        "glow",
    ] {
        let halo = effect_halo(id, &store, &effect_owner_id(id), 64, 64)
            .unwrap()
            .unwrap_or_else(|| panic!("{id} doit avoir un halo fini"));
        assert!(halo > 0, "{id} doit avoir un halo non nul");
    }
    assert!(effect_halo("inconnu", &store, "effect:inconnu", 16, 16).is_err());
}

#[test]
fn rendu_tuile_avec_halo_identique_au_plein_buffer() {
    // Dimensions non multiples et alpha varié pour éprouver tuiles de bord,
    // transparence et propagation en prémultiplié.
    let input = alpha_pattern(83, 61);
    let width = input.width();
    let height = input.height();
    let tile_size = 24u32;
    let store = ControlStore::new();
    for id in EFFECT_IDS {
        let owner = effect_owner_id(id);
        let full = run_default(id, &input);
        let tiled = apply_effect_tiled(id, &store, &owner, &input, width, height, tile_size)
            .unwrap_or_else(|e| panic!("{id} tuilé : {e:?}"));
        assert_eq!((tiled.width(), tiled.height()), (width, height), "{id}");
        let mut max_diff = 0i32;
        let mut worst = (0u32, 0u32);
        for y in 0..height {
            for x in 0..width {
                let a = full.get(x as i32, y as i32);
                let b = tiled.get(x as i32, y as i32);
                let diff = [
                    (a.r as i32 - b.r as i32).abs(),
                    (a.g as i32 - b.g as i32).abs(),
                    (a.b as i32 - b.b as i32).abs(),
                    (a.a as i32 - b.a as i32).abs(),
                ]
                .into_iter()
                .max()
                .unwrap();
                if diff > max_diff {
                    max_diff = diff;
                    worst = (x, y);
                }
            }
        }
        assert!(
            max_diff <= 1,
            "{id}: écart max {max_diff} entre tuilé et plein buffer en {worst:?}"
        );

        // Assemblage via l'API tuile unitaire avec halo.
        let mut assembled = TileGrid::new(width, height);
        for ty in 0..height.div_ceil(tile_size) {
            for tx in 0..width.div_ceil(tile_size) {
                let tile =
                    apply_effect_tile(id, &store, &owner, &input, width, height, tx, ty, tile_size)
                        .unwrap_or_else(|e| panic!("{id} tuile ({tx},{ty}) : {e:?}"));
                let bx = tx * tile_size;
                let by = ty * tile_size;
                for y in 0..tile.height() {
                    for x in 0..tile.width() {
                        assembled.set(
                            (bx + x) as i32,
                            (by + y) as i32,
                            tile.get(x as i32, y as i32),
                        );
                    }
                }
            }
        }
        assert_eq!(assembled, tiled, "{id}: assemblage de tuiles unitaires");
    }
}
