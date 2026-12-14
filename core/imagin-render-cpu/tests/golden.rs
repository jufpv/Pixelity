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
//!
//! La planche `blend_board` se lit ligne par ligne, de gauche à droite, dans
//! l'ordre de `BlendMode::ALL` (Normal … Traversant). Chaque case comporte un
//! index binaire de 5 blocs en haut à gauche, un fond à trois bandes (sombre,
//! dégradé, clair), une source en quadrants colorés dont la moitié basse est
//! semi-transparente. Un calque Traversant se comporte comme Normal, comme
//! documenté par `imagin_core::blend`.
//!
//! ## Seuils (`docs/PLAN.md` §7.1)
//!
//! - géométrie, aplats, alpha et masques : **pixel-exact** ;
//! - modes de fusion et effets : **SSIM ≥ 0,995**, **ΔE00 moyen ≤ 1,0**,
//!   **ΔE00 max ≤ 3,0**.
//!
//! ## Régénération
//!
//! ```sh
//! IMAGIN_UPDATE_GOLDENS=1 cargo test -p imagin-render-cpu --test golden
//! cargo test -p imagin-render-cpu --test golden       # vérification stricte
//! ```
//!
//! La composition passe par `imagin_core::compose_document`, jamais par un
//! état de renderer : les goldens ne dépendent que du compositeur pur.

mod support;

use std::sync::Arc;

use imagin_core::crop::CropSpec;
use imagin_core::paint::{BrushSettings, PaintStroke, PointerSample};
use imagin_core::{
    compose_document, selection, Affine, BlendMode, ContentMap, DocModel, Rect, Rgba8, TileGrid,
};
use support::{grid, paint, solid, GoldenImage, Tolerance};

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
