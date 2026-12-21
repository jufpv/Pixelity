//! Goldens de composition CPU — jalon M3, lot C.
//!
//! ## Corpus
//!
//! Seize scénarios synthétiques, générés par le code (aucun asset externe),
//! dans `tests/golden/*.png` :
//!
//! | Golden | Taille | Ce qui est éprouvé |
//! |---|---|---|
//! | `flat_solid` | 128² | aplats opaques, ordre de peinture |
//! | `alpha_partial` | 128² | alpha partiel, empilement de translucides |
//! | `blend_board` | 504 × 168 | planche des **27 modes de fusion** (9 × 3 cases de 56 px) |
//! | `mask_binary` | 128² | masque binaire (aplats, cercle) |
//! | `mask_soft` | 128² | masque doux (dégradé radial) |
//! | `group_isolated` | 256² | groupe isolé (opacité 0,5, enfant à 0,6) |
//! | `group_passthrough` | 256² | groupe traversant (enfants Produit/Superposition) |
//! | `opacity_visibility` | 256² | opacité de calque et visibilité |
//! | `gradient` | 512² | dégradé continu à travers la frontière x = 256 |
//! | `checker_fine` | 512² | damier 2 px + lignes de 1 px sur x/y = 256 |
//! | `translate_integer` | 320 × 256 | translation entière de calque (77, 41) |
//! | `empty_document` | 128² | document vide (frame entièrement transparente) |
//! | `m4_selection_mask` | 192 × 128 | masque issu d'une sélection composée (ellipse + rectangle, contraction) |
//! | `m4_brush_stroke` | 256² | trait de pinceau avec pression, flux, opacité et clipping de sélection |
//! | `m4_crop_translate` | 160 × 144 | vue recadrée non destructive (`CropSpec`) |
//! | `m4_transform_bilinear` | 256² | rotation + échelle bilinéaire d'un calque |
//! | `m5_exposure_wb` | 256² | exposition + contraste et balance des blancs sur mire de dégradés/teintes |
//! | `m5_levels_curves` | 256² | niveaux et courbe en S (`strength`) sur calque de réglage |
//! | `m5_hsl_vibrance` | 256² | roue chromatique, bandes HSL et vibrance/saturation |
//! | `m5_color_balance_mixer` | 256² | étalonnage lift/gain (ombres/hautes lumières) + mélangeur de canaux |
//! | `m5_adjustment_mask_opacity` | 256² | réglage masqué (binaire + doux), opacité, calque raster au-dessus non affecté |
//! | `m5_profile_p3` | 256² | mire interprétée en Display P3, sortie sRGB comparée à un calcul analytique f64 |
//! | `m5_detail_clarity_sharpen` | 320² | mire haute fréquence/texte synthétique, clarté + netteté |
//! | `m5_color_replace_invert` | 256² | remplacement de couleur ciblé + inversions partielles par canal |
//!
//! Les huit scénarios M5 utilisent des calques de réglage résolus via
//! `AdjustmentOp::resolve` + `ControlStore` et `DocModel::from_layers_with_render`.
//! Ils sont comparés en tolérance perceptuelle (`Tolerance::PERCEPTUAL`).
//!
//! `m5_detail_clarity_sharpen` fait 320 × 320 et traverse donc les frontières
//! de tuiles x = 256 et y = 256. Les opérateurs spatiaux (clarté, netteté)
//! sont évalués sur un tampon étendu de leur halo (`tile_halo`) à l'origine
//! document : le golden est sans couture de tuile et identique au plein buffer.
//! Le corpus `m5_color_corpus.rs` vérifie cette égalité multi-tuiles pour tous
//! les opérateurs spatiaux (clarté, netteté, débruitage, débanding,
//! super-résolution locale).
//!
//! La planche `blend_board` se lit ligne par ligne, de gauche à droite, dans
//! l'ordre de `BlendMode::ALL` (Normal … Traversant). Chaque case comporte un
//! index binaire de 5 blocs en haut à gauche, un fond à trois bandes (sombre,
//! dégradé, clair), une source en quadrants colorés dont la moitié basse est
//! semi-transparente. Un calque Traversant se comporte comme Normal, comme
//! documenté par `pixelity_core::blend`.
//!
//! ## Seuils (`docs/PERFORMANCE.md`)
//!
//! - géométrie, aplats, alpha et masques : **pixel-exact** ;
//! - modes de fusion et effets : **SSIM ≥ 0,995**, **ΔE00 moyen ≤ 1,0**,
//!   **ΔE00 max ≤ 3,0**.
//!
//! ## Régénération
//!
//! ```sh
//! PIXELITY_UPDATE_GOLDENS=1 cargo test -p pixelity-render-cpu --test golden
//! cargo test -p pixelity-render-cpu --test golden       # vérification stricte
//! ```
//!
//! La composition passe par `pixelity_core::compose_document`, jamais par un
//! état de renderer : les goldens ne dépendent que du compositeur pur.

mod support;

use std::sync::Arc;

use pixelity_core::adjustments::AdjustmentOp;
use pixelity_core::crop::CropSpec;
use pixelity_core::paint::{BrushSettings, PaintStroke, PointerSample};
use pixelity_core::{
    compare_images, compose_document, selection, Affine, BlendMode, ColorProfile, ContentMap,
    DocModel, Rect, Rgba8, TileGrid,
};
use support::{frame_pixel, grid, paint, solid, GoldenImage, Tolerance};

/// Compose puis compare (ou met à jour) le golden `name`.
fn check(name: &str, doc: &DocModel, tolerance: Tolerance) {
    let frame = compose_document(doc);
    support::check_golden(name, &frame, tolerance);
}

// --- aplats et alpha -------------------------------------------------------

#[test]
fn flat_solid() {
    let (width, height) = (128, 128);
    let base = Rgba8::rgb(28, 34, 46);
    let shapes = [
        (Rect::new(8, 8, 112, 32), Rgba8::rgb(226, 82, 56)),
        (Rect::new(8, 48, 112, 32), Rgba8::rgb(70, 186, 118)),
        (Rect::new(8, 88, 112, 32), Rgba8::rgb(64, 108, 224)),
        (Rect::new(48, 56, 32, 24), Rgba8::rgb(250, 214, 72)),
        (Rect::new(96, 16, 16, 16), Rgba8::rgb(250, 250, 250)),
    ];
    let mut content = ContentMap::new();
    content.set_raster("aplats", paint(width, height, base, &shapes));
    let layers = [support::raster("aplats")];
    let doc = support::document(width, height, &layers, &content, 1);
    check("flat_solid", &doc, Tolerance::EXACT);
}

#[test]
fn alpha_partial() {
    let (width, height) = (128, 128);
    let mut content = ContentMap::new();
    content.set_raster("fond", solid(width, height, Rgba8::rgb(248, 246, 240)));
    content.set_raster("voile", solid(width, height, Rgba8::new(12, 16, 36, 36)));
    content.set_raster(
        "bleu",
        paint(
            width,
            height,
            Rgba8::TRANSPARENT,
            &[(Rect::new(56, 56, 56, 56), Rgba8::new(32, 96, 216, 96))],
        ),
    );
    content.set_raster(
        "rouge",
        paint(
            width,
            height,
            Rgba8::TRANSPARENT,
            &[(Rect::new(24, 24, 64, 64), Rgba8::new(224, 48, 72, 128))],
        ),
    );
    let layers = [
        support::raster("rouge"),
        support::raster("bleu"),
        support::raster("voile"),
        support::raster("fond"),
    ];
    let doc = support::document(width, height, &layers, &content, 2);
    check("alpha_partial", &doc, Tolerance::EXACT);
}

// --- planche des 27 modes de fusion ---------------------------------------

const CELL: u32 = 56;
const COLUMNS: u32 = 9;
const ROWS: u32 = 3;

fn board_size() -> (u32, u32) {
    (CELL * COLUMNS, CELL * ROWS)
}

/// Fond à trois bandes (sombre, dégradé, clair) : les modes se distinguent sur
/// les basses et les hautes lumières comme sur les tons moyens.
fn board_backdrop(x: u32, y: u32) -> Rgba8 {
    let local_x = x % CELL;
    let local_y = y % CELL;
    if local_y < 12 {
        return Rgba8::rgb(18, 18, 20);
    }
    if local_y >= 44 {
        return Rgba8::rgb(244, 244, 244);
    }
    let t = local_x as f32 / (CELL - 1) as f32;
    Rgba8::lerp(Rgba8::rgb(28, 44, 70), Rgba8::rgb(236, 216, 178), t)
}

/// Source de la case `cell` : disque en quadrants colorés, moitié basse à
/// alpha 168, transparence hors du disque et hors de la case.
fn board_source(cell: u32, x: u32, y: u32) -> Rgba8 {
    if x / CELL != cell % COLUMNS || y / CELL != cell / COLUMNS {
        return Rgba8::TRANSPARENT;
    }
    let center = (CELL / 2) as i32;
    let dx = (x % CELL) as i32 - center;
    let dy = (y % CELL) as i32 - center;
    if dx * dx + dy * dy > 18 * 18 {
        return Rgba8::TRANSPARENT;
    }
    let color = match (dx >= 0, dy >= 0) {
        (true, false) => Rgba8::rgb(232, 70, 56),
        (false, false) => Rgba8::rgb(246, 200, 60),
        (false, true) => Rgba8::rgb(70, 196, 112),
        (true, true) => Rgba8::rgb(56, 112, 232),
    };
    // La moitié basse exerce le chemin alpha partiel de la fusion.
    let alpha = if dy >= 0 { 168 } else { 255 };
    Rgba8::new(color.r, color.g, color.b, alpha)
}

/// Index binaire de 5 blocs (poids faible à gauche) en haut à gauche de chaque
/// case : la planche reste lisible sans texte ni police.
fn board_marker(x: u32, y: u32) -> Rgba8 {
    let local_x = (x % CELL) as i32;
    let local_y = (y % CELL) as i32;
    if !(2..5).contains(&local_y) {
        return Rgba8::TRANSPARENT;
    }
    let cell = (y / CELL) * COLUMNS + (x / CELL);
    for bit in 0..5 {
        let start = 2 + bit * 4;
        if (start..start + 3).contains(&local_x) {
            return if (cell >> bit) & 1 == 1 {
                Rgba8::WHITE
            } else {
                Rgba8::rgb(24, 24, 24)
            };
        }
    }
    Rgba8::TRANSPARENT
}

#[test]
fn blend_board() {
    let (width, height) = board_size();
    let mut content = ContentMap::new();
    content.set_raster("fond", grid(width, height, board_backdrop));
    content.set_raster("index", grid(width, height, board_marker));

    // Un calque par mode : chaque source ne peint que sa case, la composition
    // est donc indépendante case par case.
    let mut layers = vec![support::raster("index")];
    for (index, mode) in BlendMode::ALL.iter().enumerate() {
        let id = format!("mode-{}", mode.id());
        let cell = index as u32;
        content.set_raster(
            &id,
            grid(width, height, move |x, y| board_source(cell, x, y)),
        );
        layers.push(support::with_blend(support::raster(&id), *mode));
    }
    layers.push(support::raster("fond"));

    let doc = support::document(width, height, &layers, &content, 3);
    let frame = compose_document(&doc);

    // Garde-fou : la planche doit réellement distinguer les modes (fond varié,
    // sources colorées et semi-transparentes), pas produire un aplat.
    let mut colors = std::collections::BTreeSet::new();
    for pixel in frame.pixels.chunks_exact(4) {
        colors.insert([pixel[0], pixel[1], pixel[2], pixel[3]]);
    }
    assert!(
        colors.len() > 1_000,
        "planche des modes trop uniforme : {} couleurs distinctes",
        colors.len()
    );

    support::check_golden("blend_board", &frame, Tolerance::PERCEPTUAL);
}

// --- masques ---------------------------------------------------------------

#[test]
fn mask_binary() {
    let (width, height) = (128, 128);
    let mut content = ContentMap::new();
    content.set_raster("fond", solid(width, height, Rgba8::rgb(96, 96, 104)));
    content.set_raster(
        "contenu",
        paint(
            width,
            height,
            Rgba8::rgb(232, 120, 64),
            &[
                (Rect::new(0, 0, 128, 40), Rgba8::rgb(60, 140, 220)),
                (Rect::new(0, 88, 128, 40), Rgba8::rgb(80, 200, 120)),
            ],
        ),
    );
    content.set_mask(
        "contenu",
        grid(width, height, |x, y| {
            let dx = x as i32 - 96;
            let dy = y as i32 - 64;
            if x < 64 || dx * dx + dy * dy <= 22 * 22 {
                Rgba8::WHITE
            } else {
                Rgba8::BLACK
            }
        }),
    );
    let layers = [support::raster("contenu"), support::raster("fond")];
    let doc = support::document(width, height, &layers, &content, 4);
    check("mask_binary", &doc, Tolerance::EXACT);
}

#[test]
fn mask_soft() {
    let (width, height) = (128, 128);
    let mut content = ContentMap::new();
    content.set_raster("fond", solid(width, height, Rgba8::rgb(18, 22, 30)));
    content.set_raster(
        "contenu",
        grid(width, height, |x, _| {
            Rgba8::lerp(
                Rgba8::rgb(240, 90, 60),
                Rgba8::rgb(60, 120, 240),
                x as f32 / (width - 1) as f32,
            )
        }),
    );
    content.set_mask(
        "contenu",
        grid(width, height, |x, y| {
            let dx = x as f32 - 64.0;
            let dy = y as f32 - 64.0;
            let distance = (dx * dx + dy * dy).sqrt();
            let value = (1.0 - distance / 58.0).clamp(0.0, 1.0);
            let level = (value * 255.0).round() as u8;
            Rgba8::rgb(level, level, level)
        }),
    );
    let layers = [support::raster("contenu"), support::raster("fond")];
    let doc = support::document(width, height, &layers, &content, 5);
    check("mask_soft", &doc, Tolerance::EXACT);
}

// --- groupes ---------------------------------------------------------------

#[test]
fn group_isolated() {
    let (width, height) = (256, 256);
    let mut content = ContentMap::new();
    content.set_raster(
        "fond",
        grid(width, height, |_, y| {
            Rgba8::lerp(
                Rgba8::rgb(16, 20, 28),
                Rgba8::rgb(60, 110, 130),
                y as f32 / (height - 1) as f32,
            )
        }),
    );
    content.set_raster(
        "a",
        paint(
            width,
            height,
            Rgba8::TRANSPARENT,
            &[(Rect::new(24, 32, 144, 120), Rgba8::rgb(228, 86, 64))],
        ),
    );
    content.set_raster(
        "b",
        paint(
            width,
            height,
            Rgba8::TRANSPARENT,
            &[(Rect::new(88, 96, 144, 120), Rgba8::rgb(52, 120, 220))],
        ),
    );
    content.set_raster(
        "c",
        paint(
            width,
            height,
            Rgba8::TRANSPARENT,
            &[(Rect::new(40, 168, 176, 56), Rgba8::rgb(240, 214, 90))],
        ),
    );

    let mut groupe = support::group("g");
    groupe.opacity = 0.5;
    let mut enfant_c = support::raster("c");
    enfant_c.opacity = 0.6;
    let layers = [
        groupe,
        support::raster("a").with_depth(1),
        support::raster("b").with_depth(1),
        enfant_c.with_depth(1),
        support::raster("fond"),
    ];
    let doc = support::document(width, height, &layers, &content, 6);
    check("group_isolated", &doc, Tolerance::EXACT);
}

#[test]
fn group_passthrough() {
    let (width, height) = (256, 256);
    let mut content = ContentMap::new();
    content.set_raster(
        "fond",
        grid(width, height, |x, _| {
            Rgba8::lerp(
                Rgba8::rgb(230, 228, 220),
                Rgba8::rgb(40, 52, 76),
                x as f32 / (width - 1) as f32,
            )
        }),
    );
    content.set_raster(
        "produit",
        paint(
            width,
            height,
            Rgba8::TRANSPARENT,
            &[(Rect::new(24, 24, 176, 120), Rgba8::rgb(120, 190, 110))],
        ),
    );
    content.set_raster(
        "superposition",
        paint(
            width,
            height,
            Rgba8::TRANSPARENT,
            &[(Rect::new(72, 96, 176, 120), Rgba8::rgb(150, 90, 200))],
        ),
    );
    content.set_raster(
        "fondu",
        paint(
            width,
            height,
            Rgba8::TRANSPARENT,
            &[(Rect::new(40, 56, 176, 96), Rgba8::new(250, 190, 60, 200))],
        ),
    );

    let mut groupe = support::group("g");
    groupe.blend = BlendMode::PassThrough.label().to_string();
    let mut enfant_fondu = support::raster("fondu");
    enfant_fondu.opacity = 0.75;
    let layers = [
        groupe,
        support::with_blend(
            support::raster("produit").with_depth(1),
            BlendMode::Multiply,
        ),
        support::with_blend(
            support::raster("superposition").with_depth(1),
            BlendMode::Screen,
        ),
        enfant_fondu.with_depth(1),
        support::raster("fond"),
    ];
    let doc = support::document(width, height, &layers, &content, 7);
    check("group_passthrough", &doc, Tolerance::EXACT);
}

// --- opacité et visibilité -------------------------------------------------

#[test]
fn opacity_visibility() {
    let (width, height) = (256, 256);
    let mut content = ContentMap::new();
    content.set_raster("fond", solid(width, height, Rgba8::rgb(30, 34, 42)));
    content.set_raster(
        "blanc",
        paint(
            width,
            height,
            Rgba8::TRANSPARENT,
            &[(Rect::new(16, 16, 100, 96), Rgba8::WHITE)],
        ),
    );
    content.set_raster(
        "rouge",
        paint(
            width,
            height,
            Rgba8::TRANSPARENT,
            &[(Rect::new(140, 24, 96, 88), Rgba8::rgb(220, 60, 50))],
        ),
    );
    // Peint puis masqué par `visible = false` : ne doit laisser aucune trace.
    content.set_raster("vert", solid(width, height, Rgba8::rgb(0, 210, 90)));
    content.set_raster(
        "bleu",
        paint(
            width,
            height,
            Rgba8::TRANSPARENT,
            &[(Rect::new(140, 140, 96, 80), Rgba8::new(70, 120, 230, 120))],
        ),
    );

    let mut blanc = support::raster("blanc");
    blanc.opacity = 0.75;
    let mut rouge = support::raster("rouge");
    rouge.opacity = 0.25;
    let mut vert = support::raster("vert");
    vert.visible = false;
    let mut bleu = support::raster("bleu");
    bleu.opacity = 0.5;

    let layers = [blanc, rouge, vert, bleu, support::raster("fond")];
    let doc = support::document(width, height, &layers, &content, 8);
    check("opacity_visibility", &doc, Tolerance::EXACT);
}

// --- géométrie des tuiles --------------------------------------------------

#[test]
fn gradient() {
    let (width, height) = (512, 512);
    let mut content = ContentMap::new();
    content.set_raster(
        "degrade",
        grid(width, height, |x, y| {
            let horizontal = Rgba8::lerp(
                Rgba8::rgb(20, 36, 80),
                Rgba8::rgb(244, 180, 72),
                x as f32 / (width - 1) as f32,
            );
            let vertical = (y as f32 / (height - 1) as f32) * 0.5;
            Rgba8::lerp(horizontal, Rgba8::rgb(30, 150, 120), vertical)
        }),
    );
    let layers = [support::raster("degrade")];
    let doc = support::document(width, height, &layers, &content, 9);
    check("gradient", &doc, Tolerance::EXACT);
}

#[test]
fn checker_fine() {
    let (width, height) = (512, 512);
    let mut content = ContentMap::new();
    content.set_raster(
        "damier",
        grid(width, height, |x, y| {
            // Deux lignes de 1 px alignées sur la frontière des tuiles :
            // toute couture ou tout décalage d'échantillonnage devient visible.
            if x == 256 {
                Rgba8::rgb(230, 60, 50)
            } else if y == 256 {
                Rgba8::rgb(60, 120, 230)
            } else if ((x / 2) + (y / 2)) % 2 == 0 {
                Rgba8::rgb(236, 232, 222)
            } else {
                Rgba8::rgb(20, 26, 36)
            }
        }),
    );
    let layers = [support::raster("damier")];
    let doc = support::document(width, height, &layers, &content, 10);
    check("checker_fine", &doc, Tolerance::EXACT);
}

#[test]
fn translate_integer() {
    let (width, height) = (320, 256);
    let mut content = ContentMap::new();
    content.set_raster("fond", solid(width, height, Rgba8::rgb(22, 26, 34)));
    content.set_raster(
        "motif",
        grid(180, 140, |x, y| {
            if ((x / 10) + (y / 10)) % 2 == 0 {
                Rgba8::rgb(240, 190, 70)
            } else {
                Rgba8::rgb(60, 130, 200)
            }
        }),
    );
    let layers = [support::raster("motif"), support::raster("fond")];
    let mut doc = support::document(width, height, &layers, &content, 11);
    // M3 n'applique que la translation entière de la transformation de calque.
    doc.root.children[0].transform = support::translate(77.0, 41.0);
    check("translate_integer", &doc, Tolerance::EXACT);
}

#[test]
fn empty_document() {
    let doc = DocModel::empty(128, 128, 12);
    check("empty_document", &doc, Tolerance::EXACT);

    // Une frame vide n'a que des zéros dans les quatre canaux.
    let frame = compose_document(&doc);
    let image = GoldenImage::from_frame(&frame);
    assert!(image.pixels.iter().all(|value| *value == 0));
}

// --- outils M4 : sélection, pinceau, recadrage, transformation ------------

#[test]
fn m4_selection_mask() {
    let (width, height) = (192, 128);
    let mut content = ContentMap::new();
    content.set_raster("fond", solid(width, height, Rgba8::rgb(20, 24, 32)));
    content.set_raster(
        "contenu",
        grid(width, height, |x, y| {
            Rgba8::lerp(
                Rgba8::rgb(240, 96, 64),
                Rgba8::rgb(64, 140, 236),
                x as f32 / (width - 1) as f32,
            )
            .lerp(
                Rgba8::rgb(250, 220, 90),
                y as f32 / (height - 1) as f32 * 0.35,
            )
        }),
    );
    // Union d'une ellipse adoucie et d'un rectangle, puis contraction : le
    // masque produit par le module de sélection est utilisé tel quel.
    let ellipse = selection::from_ellipse(width, height, Rect::new(16, 12, 112, 104), true);
    let rect = selection::from_rect(width, height, Rect::new(112, 40, 64, 48), false);
    let union = selection::combine(Some(&ellipse), &rect, selection::SelectionMode::Add);
    let mask = selection::shrink(&union, 2);
    content.set_mask("contenu", Arc::new(mask));
    let layers = [support::raster("contenu"), support::raster("fond")];
    let doc = support::document(width, height, &layers, &content, 20);
    check("m4_selection_mask", &doc, Tolerance::EXACT);
}

#[test]
fn m4_brush_stroke() {
    let (width, height) = (256, 256);
    let base = TileGrid::new(width, height);
    let mut target = base.clone();
    let settings = BrushSettings {
        size: 26.0,
        hardness: 0.55,
        opacity: 0.85,
        flow: 0.65,
        spacing: 0.08,
        pressure_sensitivity: 0.6,
        smoothing: 0.15,
        tilt_sensitivity: 0.4,
        blend: BlendMode::Normal,
        erase: false,
    };
    let clip = Arc::new(selection::from_rect(
        width,
        height,
        Rect::new(16, 16, 224, 224),
        false,
    ));
    let mut stroke = PaintStroke::new(
        width,
        height,
        settings,
        Rgba8::rgb(242, 176, 72),
        Some(clip),
    );
    let path = |index: usize| -> PointerSample {
        let t = index as f32 / 23.0;
        PointerSample {
            x: 40.0 + 176.0 * t,
            y: 128.0 + 72.0 * (t * std::f32::consts::TAU).sin() * 0.5,
            pressure: 0.35 + 0.65 * t,
            tilt_x: 0.25,
            tilt_y: 0.15,
        }
    };
    let _ = stroke.begin(path(0), &base, &mut target);
    for index in 1..24 {
        let _ = stroke.update(path(index), &base, &mut target);
    }
    let _ = stroke.finish(&base, &mut target);
    assert!(!target.is_empty());

    let mut content = ContentMap::new();
    content.set_raster("fond", solid(width, height, Rgba8::rgb(26, 32, 44)));
    content.set_raster("trait", Arc::new(target));
    let layers = [support::raster("trait"), support::raster("fond")];
    let doc = support::document(width, height, &layers, &content, 21);
    check("m4_brush_stroke", &doc, Tolerance::EXACT);
}

#[test]
fn m4_crop_translate() {
    let (source_width, source_height) = (256, 256);
    let mut content = ContentMap::new();
    content.set_raster(
        "motif",
        grid(source_width, source_height, |x, y| {
            if x < 8 || y < 8 || x >= source_width - 8 || y >= source_height - 8 {
                Rgba8::rgb(240, 80, 64)
            } else if ((x / 16) + (y / 16)) % 2 == 0 {
                Rgba8::rgb(228, 210, 170)
            } else {
                Rgba8::rgb(48, 72, 104)
            }
        }),
    );
    let layers = [support::raster("motif")];
    let crop = CropSpec::new(40.0, 24.0, 160, 144, 0.0);
    let source = ContentMap::clone(&content);
    let doc = DocModel::from_layers_with_view(
        crop.output_size().0,
        crop.output_size().1,
        source_width,
        source_height,
        crop.output_to_source(),
        &layers,
        &source,
        22,
    );
    check("m4_crop_translate", &doc, Tolerance::EXACT);
}

#[test]
fn m4_transform_bilinear() {
    let (width, height) = (256, 256);
    let mut content = ContentMap::new();
    content.set_raster(
        "fond",
        grid(width, height, |_, y| {
            Rgba8::lerp(
                Rgba8::rgb(18, 22, 30),
                Rgba8::rgb(42, 52, 68),
                y as f32 / (height - 1) as f32,
            )
        }),
    );
    content.set_raster(
        "motif",
        grid(width, height, |x, y| {
            let dx = x as i32 - 128;
            let dy = y as i32 - 128;
            if dx.abs() > 40 || dy.abs() > 40 {
                return Rgba8::TRANSPARENT;
            }
            if dx.abs() < 8 || dy.abs() < 8 || ((dx / 10 + dy / 10) & 1) == 0 {
                Rgba8::rgb(236, 92, 64)
            } else {
                Rgba8::rgb(64, 190, 132)
            }
        }),
    );
    let mut motif = support::raster("motif");
    motif.transform = Affine::around(128.0, 128.0, Affine::rotation(0.42) * Affine::scale(1.35));
    let layers = [motif, support::raster("fond")];
    let doc = support::document(width, height, &layers, &content, 23);
    check("m4_transform_bilinear", &doc, Tolerance::EXACT);
}

// --- M5 : calques de réglage et profils ------------------------------------

/// Couleur HSB → Rgba8 opaque (générateur de mire, indépendant du moteur).
fn hsv_rgb(hue: f32, saturation: f32, value: f32) -> Rgba8 {
    let h = hue.rem_euclid(360.0) / 60.0;
    let s = saturation.clamp(0.0, 1.0);
    let v = value.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h.floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Rgba8::rgb(
        ((r + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

/// Couleur ARGB `0xAARRGGBB` pour les contrôles `Color`.
fn argb(r: u8, g: u8, b: u8) -> f64 {
    (0xFF00_0000u32 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32) as f64
}

/// Vérifie les garde-fous d'un golden M5 puis compare/écrit le PNG.
fn guarded_check(
    name: &str,
    base: &DocModel,
    adjusted: &DocModel,
    tolerance: Tolerance,
    min_colors: usize,
    min_changed: usize,
) {
    let base_frame = compose_document(base);
    let frame = compose_document(adjusted);
    let colors = support::distinct_colors(&frame);
    assert!(
        colors >= min_colors,
        "golden `{name}` trop uniforme : {colors} couleurs distinctes (< {min_colors})"
    );
    let changed = support::changed_pixels(&base_frame, &frame);
    assert!(
        changed >= min_changed,
        "golden `{name}` : seulement {changed} pixel(s) modifié(s) par le réglage (< {min_changed})"
    );
    support::check_golden(name, &frame, tolerance);
}

fn m5_exposure_mire(x: u32, y: u32) -> Rgba8 {
    if y < 64 {
        hsv_rgb(
            x as f32 * 360.0 / 255.0,
            0.85,
            0.30 + 0.65 * (y as f32 / 63.0),
        )
    } else if y < 128 {
        let t = x as f32 / 255.0;
        let base = Rgba8::lerp(Rgba8::rgb(18, 38, 92), Rgba8::rgb(246, 196, 112), t);
        let v = (y - 64) as f32 / 63.0;
        Rgba8::lerp(Rgba8::rgb(20, 24, 30), base, 0.35 + 0.65 * v)
    } else if y < 192 {
        let level = x as u8;
        Rgba8::rgb(level, level, level)
    } else {
        let palette = [
            Rgba8::rgb(42, 36, 32),
            Rgba8::rgb(238, 226, 204),
            Rgba8::rgb(214, 168, 132),
            Rgba8::rgb(132, 86, 58),
            Rgba8::rgb(220, 58, 48),
            Rgba8::rgb(236, 150, 42),
            Rgba8::rgb(244, 216, 76),
            Rgba8::rgb(64, 176, 104),
            Rgba8::rgb(48, 160, 196),
            Rgba8::rgb(54, 96, 226),
            Rgba8::rgb(152, 72, 196),
            Rgba8::rgb(220, 96, 152),
        ];
        let index = ((x / 32) + 4 * ((y - 192) / 16)) as usize % palette.len();
        Rgba8::lerp(
            palette[index],
            Rgba8::rgb(255, 255, 255),
            (x % 32) as f32 / 64.0,
        )
    }
}

#[test]
fn m5_exposure_wb() {
    let (width, height) = (256, 256);
    let mut content = ContentMap::new();
    content.set_raster("mire", grid(width, height, m5_exposure_mire));
    let base_layers = [support::raster("mire")];
    let base = support::document(width, height, &base_layers, &content, 30);

    let layers = [
        support::adjustment_layer("adj-exp"),
        support::adjustment_layer("adj-wb"),
        support::raster("mire"),
    ];
    let adjustments = vec![
        (
            "adj-exp".to_string(),
            support::adjustment_op("exposure", "adj:exp", |controls| {
                controls.set_number("adj:exp", "exposure", 0.55);
                controls.set_number("adj:exp", "brightness", 0.05);
                controls.set_number("adj:exp", "contrast", 0.30);
                controls.set_number("adj:exp", "blackPoint", 0.02);
                controls.set_number("adj:exp", "recovery", 0.20);
                controls.set_number("adj:exp", "preserveLuminance", 0.0);
            }),
        ),
        (
            "adj-wb".to_string(),
            support::adjustment_op("whiteBalance", "adj:wb", |controls| {
                controls.set_number("adj:wb", "temperature", 8200.0);
                controls.set_number("adj:wb", "tint", 18.0);
            }),
        ),
    ];
    let adjusted = support::adjustment_document(
        width,
        height,
        ColorProfile::Srgb,
        &layers,
        &content,
        &adjustments,
        30,
    );
    guarded_check(
        "m5_exposure_wb",
        &base,
        &adjusted,
        Tolerance::PERCEPTUAL,
        800,
        10_000,
    );
}

fn m5_tone_mire(x: u32, y: u32) -> Rgba8 {
    if y < 64 {
        let level = x as u8;
        Rgba8::rgb(level, level, level)
    } else if y < 128 {
        let u = x as f32 / 255.0;
        let base = Rgba8::lerp(Rgba8::rgb(28, 56, 148), Rgba8::rgb(242, 190, 78), u);
        let v = (y - 64) as f32 / 63.0;
        Rgba8::lerp(Rgba8::rgb(22, 26, 34), base, 0.4 + 0.6 * v)
    } else if y < 192 {
        hsv_rgb(
            x as f32 * 360.0 / 255.0,
            0.80,
            0.25 + 0.70 * ((y - 128) as f32 / 63.0),
        )
    } else {
        let palette = [
            Rgba8::rgb(220, 58, 48),
            Rgba8::rgb(238, 150, 42),
            Rgba8::rgb(244, 214, 72),
            Rgba8::rgb(70, 188, 108),
            Rgba8::rgb(58, 186, 210),
            Rgba8::rgb(60, 100, 230),
            Rgba8::rgb(188, 72, 200),
            Rgba8::rgb(128, 128, 128),
        ];
        let c = palette[((x / 16) as usize) % palette.len()];
        let v = ((y - 192) as f32 / 63.0) * 0.35;
        Rgba8::lerp(c, Rgba8::rgb(18, 20, 26), v)
    }
}

#[test]
fn m5_levels_curves() {
    let (width, height) = (256, 256);
    let mut content = ContentMap::new();
    content.set_raster("mire", grid(width, height, m5_tone_mire));
    let base_layers = [support::raster("mire")];
    let base = support::document(width, height, &base_layers, &content, 31);

    let layers = [
        support::adjustment_layer("adj-curves"),
        support::adjustment_layer("adj-levels"),
        support::raster("mire"),
    ];
    let adjustments = vec![
        (
            "adj-curves".to_string(),
            support::adjustment_op("curves", "adj:curves", |controls| {
                controls.set_number("adj:curves", "strength", 0.85);
            }),
        ),
        (
            "adj-levels".to_string(),
            support::adjustment_op("levels", "adj:levels", |controls| {
                controls.set_number("adj:levels", "inBlack", 0.06);
                controls.set_number("adj:levels", "inWhite", 0.92);
                controls.set_number("adj:levels", "gamma", 1.35);
                controls.set_number("adj:levels", "outBlack", 0.02);
                controls.set_number("adj:levels", "outWhite", 0.97);
            }),
        ),
    ];
    let adjusted = support::adjustment_document(
        width,
        height,
        ColorProfile::Srgb,
        &layers,
        &content,
        &adjustments,
        31,
    );
    guarded_check(
        "m5_levels_curves",
        &base,
        &adjusted,
        Tolerance::PERCEPTUAL,
        800,
        10_000,
    );
}

fn m5_hsl_mire(x: u32, y: u32) -> Rgba8 {
    if y < 144 {
        hsv_rgb(
            x as f32 * 360.0 / 255.0,
            0.90,
            0.30 + 0.65 * (y as f32 / 143.0),
        )
    } else if y < 208 {
        let skin = Rgba8::lerp(
            Rgba8::rgb(244, 206, 178),
            Rgba8::rgb(88, 52, 38),
            x as f32 / 255.0,
        );
        let v = (y - 144) as f32 / 63.0;
        Rgba8::lerp(skin, Rgba8::rgb(255, 235, 220), v * 0.15)
    } else {
        hsv_rgb(
            x as f32 * 360.0 / 255.0,
            0.15 + 0.80 * ((y - 208) as f32 / 47.0),
            0.85,
        )
    }
}

#[test]
fn m5_hsl_vibrance() {
    let (width, height) = (256, 256);
    let mut content = ContentMap::new();
    content.set_raster("roue", grid(width, height, m5_hsl_mire));
    let base_layers = [support::raster("roue")];
    let base = support::document(width, height, &base_layers, &content, 32);

    let layers = [
        support::adjustment_layer("adj-vib"),
        support::adjustment_layer("adj-hsl-red"),
        support::adjustment_layer("adj-hsl-green"),
        support::raster("roue"),
    ];
    let adjustments = vec![
        (
            "adj-vib".to_string(),
            support::adjustment_op("vibrance", "adj:vib", |controls| {
                controls.set_number("adj:vib", "vibrance", 0.55);
                controls.set_number("adj:vib", "saturation", 0.12);
                controls.set_number("adj:vib", "skinProtect", 1.0);
            }),
        ),
        (
            "adj-hsl-red".to_string(),
            support::adjustment_op("hsl", "adj:hsl-red", |controls| {
                controls.set_choice("adj:hsl-red", "band", "Rouge");
                controls.set_number("adj:hsl-red", "hue", -20.0);
                controls.set_number("adj:hsl-red", "saturation", -0.20);
                controls.set_number("adj:hsl-red", "luminance", 0.05);
                controls.set_number("adj:hsl-red", "overlap", 0.4);
            }),
        ),
        (
            "adj-hsl-green".to_string(),
            support::adjustment_op("hsl", "adj:hsl-green", |controls| {
                controls.set_choice("adj:hsl-green", "band", "Vert");
                controls.set_number("adj:hsl-green", "hue", 35.0);
                controls.set_number("adj:hsl-green", "saturation", 0.35);
                controls.set_number("adj:hsl-green", "luminance", 0.12);
                controls.set_number("adj:hsl-green", "overlap", 0.6);
            }),
        ),
    ];
    let adjusted = support::adjustment_document(
        width,
        height,
        ColorProfile::Srgb,
        &layers,
        &content,
        &adjustments,
        32,
    );
    guarded_check(
        "m5_hsl_vibrance",
        &base,
        &adjusted,
        Tolerance::PERCEPTUAL,
        800,
        10_000,
    );
}

fn m5_calibration_mire(x: u32, y: u32) -> Rgba8 {
    let column = x / 32;
    let value = 0.06 + 0.90 * (y as f32 / 255.0);
    if column == 0 {
        let gray = (value * 255.0).round() as u8;
        Rgba8::rgb(gray, gray, gray)
    } else {
        let hue = match column {
            1 => 0.0,
            2 => 30.0,
            3 => 60.0,
            4 => 120.0,
            5 => 180.0,
            6 => 240.0,
            _ => 300.0,
        };
        hsv_rgb(hue, 0.78, value)
    }
}

#[test]
fn m5_color_balance_mixer() {
    let (width, height) = (256, 256);
    let mut content = ContentMap::new();
    content.set_raster("echelle", grid(width, height, m5_calibration_mire));
    let base_layers = [support::raster("echelle")];
    let base = support::document(width, height, &base_layers, &content, 33);

    let layers = [
        support::adjustment_layer("adj-mix-red"),
        support::adjustment_layer("adj-mix-blue"),
        support::adjustment_layer("adj-bal-hi"),
        support::adjustment_layer("adj-bal-sh"),
        support::raster("echelle"),
    ];
    let adjustments = vec![
        (
            "adj-mix-red".to_string(),
            support::adjustment_op("channelMixer", "adj:mix-red", |controls| {
                controls.set_choice("adj:mix-red", "output", "Rouge");
                controls.set_number("adj:mix-red", "red", 0.78);
                controls.set_number("adj:mix-red", "green", 0.16);
                controls.set_number("adj:mix-red", "blue", 0.06);
            }),
        ),
        (
            "adj-mix-blue".to_string(),
            support::adjustment_op("channelMixer", "adj:mix-blue", |controls| {
                controls.set_choice("adj:mix-blue", "output", "Bleu");
                controls.set_number("adj:mix-blue", "red", 0.08);
                controls.set_number("adj:mix-blue", "green", 0.12);
                controls.set_number("adj:mix-blue", "blue", 0.80);
            }),
        ),
        (
            "adj-bal-hi".to_string(),
            support::adjustment_op("colorBalance", "adj:bal-hi", |controls| {
                controls.set_choice("adj:bal-hi", "range", "Hautes lumières");
                controls.set_number("adj:bal-hi", "hue", 40.0);
                controls.set_number("adj:bal-hi", "amount", 0.50);
                controls.set_number("adj:bal-hi", "preserveLuminosity", 1.0);
            }),
        ),
        (
            "adj-bal-sh".to_string(),
            support::adjustment_op("colorBalance", "adj:bal-sh", |controls| {
                controls.set_choice("adj:bal-sh", "range", "Ombres");
                controls.set_number("adj:bal-sh", "hue", 220.0);
                controls.set_number("adj:bal-sh", "amount", 0.45);
                controls.set_number("adj:bal-sh", "preserveLuminosity", 1.0);
            }),
        ),
    ];
    let adjusted = support::adjustment_document(
        width,
        height,
        ColorProfile::Srgb,
        &layers,
        &content,
        &adjustments,
        33,
    );
    guarded_check(
        "m5_color_balance_mixer",
        &base,
        &adjusted,
        Tolerance::PERCEPTUAL,
        600,
        10_000,
    );
}

#[test]
fn m5_adjustment_mask_opacity() {
    let (width, height) = (256, 256);
    let mut content = ContentMap::new();
    content.set_raster(
        "bas",
        grid(width, height, |x, y| {
            let horizontal = Rgba8::lerp(
                Rgba8::rgb(22, 34, 62),
                Rgba8::rgb(238, 190, 120),
                x as f32 / 255.0,
            );
            Rgba8::lerp(
                horizontal,
                Rgba8::rgb(60, 150, 130),
                y as f32 / 255.0 * 0.35,
            )
        }),
    );
    content.set_raster(
        "haut",
        paint(
            width,
            height,
            Rgba8::TRANSPARENT,
            &[
                (Rect::new(32, 32, 88, 88), Rgba8::rgb(242, 190, 64)),
                (Rect::new(144, 136, 80, 80), Rgba8::rgb(54, 164, 206)),
            ],
        ),
    );
    // Masque du réglage : bande binaire à gauche (x < 72), rampe douce
    // 72..128, noir ensuite.
    let mask = grid(width, height, |x, _| {
        let value = if x < 72 {
            255u8
        } else if x < 128 {
            (((128 - x) * 255) / 56) as u8
        } else {
            0
        };
        Rgba8::rgb(value, value, value)
    });
    content.set_mask("adj", Arc::clone(&mask));

    let base_layers = [support::raster("haut"), support::raster("bas")];
    let base = support::document(width, height, &base_layers, &content, 34);

    let mut adjustment = support::adjustment_layer("adj");
    adjustment.opacity = 0.7;
    let layers = [support::raster("haut"), adjustment, support::raster("bas")];
    let adjustments = vec![(
        "adj".to_string(),
        support::adjustment_op("exposure", "adj:test", |controls| {
            controls.set_number("adj:test", "exposure", 1.1);
            controls.set_number("adj:test", "brightness", 0.05);
            controls.set_number("adj:test", "contrast", 0.15);
            controls.set_number("adj:test", "preserveLuminance", 0.0);
        }),
    )];
    let adjusted = support::adjustment_document(
        width,
        height,
        ColorProfile::Srgb,
        &layers,
        &content,
        &adjustments,
        34,
    );

    let base_frame = compose_document(&base);
    let frame = compose_document(&adjusted);
    let colors = support::distinct_colors(&frame);
    assert!(colors >= 800, "mire de masque trop uniforme : {colors}");
    let changed = support::changed_pixels(&base_frame, &frame);
    assert!(
        changed >= 8_000,
        "masque : seulement {changed} pixel(s) modifié(s)"
    );
    // Hors du masque (x >= 128), rien ne bouge : ni le fond, ni le calque haut.
    for y in 0..height {
        for x in 128..width {
            assert_eq!(
                frame_pixel(&frame, x, y),
                frame_pixel(&base_frame, x, y),
                "pixel hors masque ({x}, {y}) modifié"
            );
        }
    }
    // Le calque raster au-dessus du réglage n'est jamais affecté.
    for y in 32..120 {
        for x in 32..120 {
            assert_eq!(
                frame_pixel(&frame, x, y),
                frame_pixel(&base_frame, x, y),
                "calque raster au-dessus affecté en ({x}, {y})"
            );
        }
    }
    support::check_golden("m5_adjustment_mask_opacity", &frame, Tolerance::PERCEPTUAL);
}

fn m5_p3_mire(x: u32, y: u32) -> Rgba8 {
    if y < 192 {
        hsv_rgb(
            x as f32 * 360.0 / 255.0,
            0.90,
            0.35 + 0.65 * (y as f32 / 191.0),
        )
    } else {
        let level = x as u8;
        Rgba8::rgb(level, level, level)
    }
}

#[test]
fn m5_profile_p3() {
    let (width, height) = (256, 256);
    let mut content = ContentMap::new();
    content.set_raster("mire-p3", grid(width, height, m5_p3_mire));
    let layers = [support::raster("mire-p3")];
    let base = support::document(width, height, &layers, &content, 35);
    let doc = support::adjustment_document(
        width,
        height,
        ColorProfile::DisplayP3,
        &layers,
        &content,
        &[],
        35,
    );
    let base_frame = compose_document(&base);
    let frame = compose_document(&doc);
    let colors = support::distinct_colors(&frame);
    assert!(colors >= 800, "mire P3 trop uniforme : {colors}");
    let changed = support::changed_pixels(&base_frame, &frame);
    assert!(
        changed >= 10_000,
        "mire P3 : seulement {changed} pixel(s) diffèrent de l'interprétation sRGB"
    );

    // Référence analytique indépendante : primaires P3 D65 → linéaire sRGB →
    // encodage sRGB 8 bits, calculée en f64 sans appeler le moteur de couleur.
    let mut expected = Vec::with_capacity(frame.pixels.len());
    for y in 0..height {
        for x in 0..width {
            let pixel =
                support::analytic_profile_to_srgb(ColorProfile::DisplayP3, m5_p3_mire(x, y));
            expected.extend_from_slice(&[pixel.r, pixel.g, pixel.b, pixel.a]);
        }
    }
    let metrics = compare_images(&expected, &frame.pixels).expect("métriques P3");
    println!(
        "m5_profile_p3 analytique: SSIM={:.6} ΔE00 moyen={:.4} max={:.4}",
        metrics.ssim, metrics.delta_e_mean, metrics.delta_e_max
    );
    assert!(
        metrics.ssim >= Tolerance::SSIM_MIN,
        "m5_profile_p3 SSIM {:.6}",
        metrics.ssim
    );
    assert!(
        metrics.delta_e_mean <= Tolerance::DELTA_E_MEAN_MAX,
        "m5_profile_p3 ΔE00 moyen {:.4}",
        metrics.delta_e_mean
    );
    assert!(
        metrics.delta_e_max <= Tolerance::DELTA_E_MAX,
        "m5_profile_p3 ΔE00 max {:.4}",
        metrics.delta_e_max
    );
    let mut max_channel_delta = 0i32;
    for (expected_pixel, actual) in expected.chunks_exact(4).zip(frame.pixels.chunks_exact(4)) {
        for channel in 0..4 {
            max_channel_delta = max_channel_delta
                .max((expected_pixel[channel] as i32 - actual[channel] as i32).abs());
        }
    }
    assert!(
        max_channel_delta <= 2,
        "m5_profile_p3 : écart de canal max {max_channel_delta} vs analytique"
    );

    support::check_golden("m5_profile_p3", &frame, Tolerance::PERCEPTUAL);
}

const M5_TEXT: &[u8] = b"PIXEL5";

fn m5_glyph_rows(character: u8) -> [u8; 7] {
    match character {
        b'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        b'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        b'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        b'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        b'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        b'5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        _ => [0x00; 7],
    }
}

fn m5_text_ink(x: u32, y: u32) -> bool {
    const SCALE: u32 = 3;
    const CHAR_STRIDE: u32 = 18;
    const COLUMNS: [u32; 2] = [20, 170];
    const LINES: [u32; 6] = [20, 64, 108, 152, 196, 240];
    for (line_index, &y0) in LINES.iter().enumerate() {
        if y < y0 || y >= y0 + 7 * SCALE {
            continue;
        }
        for &x0 in &COLUMNS {
            if x < x0 || x >= x0 + (M5_TEXT.len() as u32 - 1) * CHAR_STRIDE + 5 * SCALE {
                continue;
            }
            let local_x = x - x0;
            let char_index = (local_x / CHAR_STRIDE) as usize;
            let glyph_x = (local_x % CHAR_STRIDE) / SCALE;
            if glyph_x >= 5 || char_index >= M5_TEXT.len() {
                continue;
            }
            let glyph_y = ((y - y0) / SCALE) as usize;
            let character = M5_TEXT[(char_index + line_index) % M5_TEXT.len()];
            let rows = m5_glyph_rows(character);
            if (rows[glyph_y] >> (4 - glyph_x)) & 1 == 1 {
                return true;
            }
        }
    }
    false
}

fn m5_detail_mire(x: u32, y: u32) -> Rgba8 {
    if y >= 280 {
        return if ((x / 2) + (y / 2)) % 2 == 0 {
            Rgba8::rgb(32, 82, 142)
        } else {
            Rgba8::rgb(240, 210, 124)
        };
    }
    if m5_text_ink(x, y) {
        return Rgba8::rgb(26, 30, 36);
    }
    let shade = 186 + ((x + y) / 18) as u8;
    Rgba8::rgb(shade, shade.saturating_sub(4), shade.saturating_sub(14))
}

#[test]
fn m5_detail_clarity_sharpen() {
    let (width, height) = (320, 320);
    let mut content = ContentMap::new();
    content.set_raster("mire-detail", grid(width, height, m5_detail_mire));
    let base_layers = [support::raster("mire-detail")];
    let base = support::document(width, height, &base_layers, &content, 36);

    let layers = [
        support::adjustment_layer("adj-sharpen"),
        support::adjustment_layer("adj-clarity"),
        support::raster("mire-detail"),
    ];
    let adjustments = vec![
        (
            "adj-sharpen".to_string(),
            support::adjustment_op("sharpen", "adj:sharpen", |controls| {
                controls.set_number("adj:sharpen", "amount", 0.85);
                controls.set_number("adj:sharpen", "radius", 1.4);
                controls.set_number("adj:sharpen", "threshold", 0.02);
                controls.set_number("adj:sharpen", "halo", 1.0);
            }),
        ),
        (
            "adj-clarity".to_string(),
            support::adjustment_op("clarity", "adj:clarity", |controls| {
                controls.set_number("adj:clarity", "clarity", 0.65);
                controls.set_number("adj:clarity", "texture", 0.35);
                controls.set_choice("adj:clarity", "range", "Tout");
            }),
        ),
    ];
    let adjusted = support::adjustment_document(
        width,
        height,
        ColorProfile::Srgb,
        &layers,
        &content,
        &adjustments,
        36,
    );
    guarded_check(
        "m5_detail_clarity_sharpen",
        &base,
        &adjusted,
        Tolerance::PERCEPTUAL,
        300,
        10_000,
    );
}

fn m5_replace_mire(x: u32, y: u32) -> Rgba8 {
    let target = Rgba8::rgb(230, 58, 42);
    if y < 128 {
        let palette = [
            target,
            Rgba8::rgb(240, 140, 44),
            Rgba8::rgb(244, 214, 72),
            Rgba8::rgb(68, 188, 110),
            Rgba8::rgb(56, 188, 208),
            Rgba8::rgb(58, 100, 230),
            Rgba8::rgb(188, 72, 200),
            Rgba8::rgb(128, 128, 128),
        ];
        let c = palette[((x / 32) as usize) % palette.len()];
        let v = (y as f32 / 127.0) * 0.45;
        Rgba8::lerp(c, Rgba8::rgb(18, 20, 26), v)
    } else if y < 192 {
        Rgba8::lerp(Rgba8::rgb(40, 120, 220), target, x as f32 / 255.0)
    } else {
        Rgba8::lerp(target, Rgba8::rgb(250, 230, 120), x as f32 / 255.0)
    }
}

#[test]
fn m5_color_replace_invert() {
    let (width, height) = (256, 256);
    let mut content = ContentMap::new();
    content.set_raster("nuancier", grid(width, height, m5_replace_mire));
    let base_layers = [support::raster("nuancier")];
    let base = support::document(width, height, &base_layers, &content, 37);

    let layers = [
        support::adjustment_layer("adj-inv-red"),
        support::adjustment_layer("adj-inv-blue"),
        support::adjustment_layer("adj-replace"),
        support::raster("nuancier"),
    ];
    let adjustments: Vec<(String, AdjustmentOp)> = vec![
        (
            "adj-inv-red".to_string(),
            support::adjustment_op("invert", "adj:inv-red", |controls| {
                controls.set_choice("adj:inv-red", "channel", "Rouge");
                controls.set_number("adj:inv-red", "opacity", 0.60);
            }),
        ),
        (
            "adj-inv-blue".to_string(),
            support::adjustment_op("invert", "adj:inv-blue", |controls| {
                controls.set_choice("adj:inv-blue", "channel", "Bleu");
                controls.set_number("adj:inv-blue", "opacity", 0.45);
            }),
        ),
        (
            "adj-replace".to_string(),
            support::adjustment_op("colorReplace", "adj:replace", |controls| {
                controls.set_number("adj:replace", "target", argb(230, 58, 42));
                controls.set_number("adj:replace", "replacement", argb(40, 170, 235));
                controls.set_number("adj:replace", "tolerance", 0.14);
                controls.set_number("adj:replace", "softness", 0.26);
            }),
        ),
    ];
    let adjusted = support::adjustment_document(
        width,
        height,
        ColorProfile::Srgb,
        &layers,
        &content,
        &adjustments,
        37,
    );
    guarded_check(
        "m5_color_replace_invert",
        &base,
        &adjusted,
        Tolerance::PERCEPTUAL,
        300,
        10_000,
    );
}
