//! Contenu de démonstration « Painted Hills » (implémenté par le lot A).
//!
//! Ce module génère l'illustration de démonstration **par tuile**, à la
//! demande, afin que la première frame ne compose que la zone visible.
//!
//! Le rendu est le portage Rust de `_ArtworkPainter`
//! (`ui/lib/features/editor/canvas_view.dart`) : ciel en dégradé vertical,
//! soleil et halo, nuages, crêtes lointaines sur le calque
//! [`BACKGROUND_LAYER`] ; collines striées, stries sédimentaires, végétation et
//! vignettage sur le calque [`FOREGROUND_LAYER`], accompagné d'un masque de
//! révélation douce.
//!
//! Toutes les coordonnées sont exprimées en **fraction du document** puis
//! converties en pixels, si bien que l'image reste continue d'une tuile à
//! l'autre. Le tirage pseudo-aléatoire de l'illustration d'origine
//! (`math.Random(seed)`) est remplacé par un LCG explicite : mêmes appels,
//! mêmes sorties, sans état global.

use std::collections::BTreeSet;
use std::f32::consts::PI;
use std::sync::{Arc, OnceLock};

use imagin_core::{raster, ContentMap, Rect, Rgba8, Tile, TileGrid, TileId, TILE_SIZE};

/// Identifiant du calque de fond de la graine M1.
pub const BACKGROUND_LAYER: &str = "l-bg";

/// Identifiant du calque détouré de la graine M1.
pub const FOREGROUND_LAYER: &str = "l-cutout";

/// Graine du document de démonstration (`seed × 7919 + 13` dans l'interface).
const DEMO_SEED: u64 = 3 * 7919 + 13;

/// Multiplicateur du générateur congruentiel linéaire (Knuth, MMIX).
const LCG_MULTIPLIER: u64 = 6_364_136_223_846_793_005;

/// Incrément du générateur congruentiel linéaire.
const LCG_INCREMENT: u64 = 1_442_695_040_888_963_407;

/// Nombre de nuages de l'illustration.
const CLOUD_COUNT: u32 = 5;

/// Nombre de brins de végétation.
const BLADE_COUNT: u32 = 420;

/// Nombre de stries sédimentaires.
const STRIPE_COUNT: u32 = 14;

/// Arrêts du ciel, identiques à l'illustration Flutter.
const SKY_STOPS: [(f32, Rgba8); 4] = [
    (0.0, Rgba8::from_hex(0x1B_2A_4A_FF)),
    (0.38, Rgba8::from_hex(0x4E_6B_93_FF)),
    (0.62, Rgba8::from_hex(0xB0_8A_78_FF)),
    (0.78, Rgba8::from_hex(0xE0_A9_6D_FF)),
];

/// Halo du soleil : chaud et translucide au centre, transparent au bord.
const SUN_HALO_STOPS: [(f32, Rgba8); 2] = [
    (0.0, Rgba8::from_hex(0xFF_E7_B8_D9)),
    (1.0, Rgba8::from_hex(0xFF_C4_6B_00)),
];

/// Disque du soleil.
const SUN_CORE: Rgba8 = Rgba8::from_hex(0xFF_F3_D6_FF);

/// Crêtes lointaines : `(base, amplitude, phase)` en fraction de la hauteur.
const RIDGES: [(f32, f32, f32, Rgba8); 3] = [
    (0.62, 0.035, 0.6, Rgba8::from_hex(0x3A_47_63_FF)),
    (0.70, 0.050, 1.7, Rgba8::from_hex(0x5A_53_64_FF)),
    (0.78, 0.040, 2.9, Rgba8::from_hex(0x8A_6A_55_FF)),
];

/// Collines du premier plan.
const HILL_COLORS: [Rgba8; 4] = [
    Rgba8::from_hex(0xC0_8A_57_FF),
    Rgba8::from_hex(0xA9_6F_45_FF),
    Rgba8::from_hex(0x7E_4E_35_FF),
    Rgba8::from_hex(0x4A_32_26_FF),
];

/// Stries sédimentaires (noir translucide).
const STRIPE_COLOR: Rgba8 = Rgba8::from_hex(0x00_00_00_14);

/// Vignettage : transparent au centre, noir doux dans les coins.
const VIGNETTE_STOPS: [(f32, Rgba8); 2] = [
    (0.55, Rgba8::TRANSPARENT),
    (1.0, Rgba8::from_hex(0x00_00_00_52)),
];

/// Générateur congruentiel linéaire déterministe (état 64 bits).
struct Lcg {
    state: u64,
}

impl Lcg {
    fn new(seed: u64) -> Self {
        Self {
            state: seed
                .wrapping_mul(LCG_MULTIPLIER)
                .wrapping_add(LCG_INCREMENT),
        }
    }

    fn next_u32(&mut self) -> u32 {
        self.state = self
            .state
            .wrapping_mul(LCG_MULTIPLIER)
            .wrapping_add(LCG_INCREMENT);
        (self.state >> 33) as u32
    }

    fn next_f32(&mut self) -> f32 {
        self.next_u32() as f32 * (1.0 / 4_294_967_296.0)
    }
}

/// Ellipse de nuage, en coordonnées du document.
struct CloudEllipse {
    center: (f32, f32),
    radius: (f32, f32),
    color: Rgba8,
}

/// Brin de végétation, en coordonnées du document.
struct Blade {
    from: (f32, f32),
    to: (f32, f32),
    width: f32,
    color: Rgba8,
}

/// Éléments aléatoires de l'illustration, tirés une fois par appel.
struct Scene {
    clouds: Vec<CloudEllipse>,
    blades: Vec<Blade>,
}

impl Scene {
    /// Tire nuages et végétation dans le même ordre que l'illustration
    /// d'origine : les nuages consomment d'abord leurs quatre tirages, puis
    /// chaque brin consomme ses cinq tirages.
    fn new(width: f32, height: f32) -> Self {
        Self::with_lcg_seed(width, height, DEMO_SEED)
    }

    /// Variante pour un document de démonstration récent : la graine du
    /// document module nuages et végétation comme `_ArtworkPainter(seed)`.
    fn for_document_seed(width: f32, height: f32, seed: u64) -> Self {
        Self::with_lcg_seed(width, height, seed.wrapping_mul(7919).wrapping_add(13))
    }

    fn with_lcg_seed(width: f32, height: f32, lcg_seed: u64) -> Self {
        let width = width.max(1.0);
        let height = height.max(1.0);
        let mut rnd = Lcg::new(lcg_seed);

        let mut clouds = Vec::with_capacity((CLOUD_COUNT * 4) as usize);
        for _ in 0..CLOUD_COUNT {
            let cloud_x = width * (0.08 + rnd.next_f32() * 0.85);
            let cloud_y = height * (0.08 + rnd.next_f32() * 0.22);
            let cloud_width = width * (0.06 + rnd.next_f32() * 0.14);
            let alpha = 0.045 + rnd.next_f32() * 0.05;
            let color = Rgba8::new(255, 255, 255, (alpha * 255.0).round() as u8);
            for lobe in 0..4 {
                let offset_y = if lobe % 2 == 0 {
                    cloud_width * 0.06
                } else {
                    0.0
                };
                clouds.push(CloudEllipse {
                    center: (
                        cloud_x + lobe as f32 * cloud_width * 0.32,
                        cloud_y - offset_y,
                    ),
                    radius: (cloud_width * 0.5, cloud_width * 0.14),
                    color,
                });
            }
        }

        let mut blades = Vec::with_capacity(BLADE_COUNT as usize);
        for _ in 0..BLADE_COUNT {
            let x = rnd.next_f32() * width;
            let y = height * (0.9 + rnd.next_f32() * 0.1);
            let length = height * (0.006 + rnd.next_f32() * 0.02);
            let tone = rnd.next_f32();
            let color = Rgba8::from_hex(0x3B_2E_20_FF).lerp(Rgba8::from_hex(0x8C_74_48_FF), tone);
            let tip = x + rnd.next_f32() * 3.0 - 1.5;
            blades.push(Blade {
                from: (x, y),
                to: (tip, y - length),
                width: (height * 0.0018).max(0.6),
                color,
            });
        }

        Self { clouds, blades }
    }
}

/// Génère les tuiles de démonstration manquantes qui recouvrent `region`.
///
/// Seules les tuiles qui intersectent à la fois `region` et le canevas
/// `width × height` sont produites. `generated` mémorise les tuiles déjà
/// rendues : une tuile qui y figure, ou qui est déjà présente dans `content`
/// pour ses deux calques et son masque, n'est pas régénérée. L'opération est
/// donc idempotente.
///
/// Retourne le nombre de **positions de tuile** (identifiants [`TileId`])
/// nouvellement produites ; chaque position alimente les deux calques et le
/// masque, mais n'est comptée qu'une fois.
pub fn ensure_region(
    content: &mut ContentMap,
    generated: &mut BTreeSet<TileId>,
    width: u32,
    height: u32,
    region: Rect,
) -> usize {
    if width == 0 || height == 0 {
        return 0;
    }
    let area = region.intersection(&Rect::from_size(width, height));
    if area.is_empty() {
        return 0;
    }

    let scene = Scene::new(width as f32, height as f32);
    let mut background = content
        .tiles(BACKGROUND_LAYER)
        .map(Arc::clone)
        .unwrap_or_else(|| Arc::new(TileGrid::new(width, height)));
    let mut foreground = content
        .tiles(FOREGROUND_LAYER)
        .map(Arc::clone)
        .unwrap_or_else(|| Arc::new(TileGrid::new(width, height)));
    let mut mask = content
        .mask(FOREGROUND_LAYER)
        .map(Arc::clone)
        .unwrap_or_else(|| Arc::new(TileGrid::new(width, height)));

    let first_column = area.x as u32 / TILE_SIZE;
    let last_column = (area.right() - 1) as u32 / TILE_SIZE;
    let first_row = area.y as u32 / TILE_SIZE;
    let last_row = (area.bottom() - 1) as u32 / TILE_SIZE;

    let mut inserted = 0;
    {
        let background = Arc::make_mut(&mut background);
        let foreground = Arc::make_mut(&mut foreground);
        let mask = Arc::make_mut(&mut mask);

        for row in first_row..=last_row {
            for column in first_column..=last_column {
                let id = TileId::new(column, row);
                if generated.contains(&id) {
                    continue;
                }
                let has_background = background.tile(id).is_some();
                let has_foreground = foreground.tile(id).is_some();
                let has_mask = mask.tile(id).is_some();
                if has_background && has_foreground && has_mask {
                    generated.insert(id);
                    continue;
                }
                if !has_background {
                    background.set_tile(id, render_background(&scene, id, width, height));
                }
                if !has_foreground {
                    foreground.set_tile(id, render_foreground(&scene, id, width, height));
                }
                if !has_mask {
                    mask.set_tile(id, render_mask(id, width, height));
                }
                generated.insert(id);
                inserted += 1;
            }
        }
    }

    if inserted > 0 {
        content.set_raster(BACKGROUND_LAYER, background);
        content.set_raster(FOREGROUND_LAYER, foreground);
        content.set_mask(FOREGROUND_LAYER, mask);
    }
    inserted
}

/// Génère l'illustration complète dans un seul calque pour un document récent
/// de démonstration (fond et premier plan composés dans la même tuile).
///
/// Contrairement à [`ensure_region`] (graine M1 à deux calques et masque), le
/// contenu est écrit dans `layer_id` avec la graine du document, ce qui permet
/// à un récent de démonstration de se charger comme son aperçu.
pub fn ensure_recent_region(
    content: &mut ContentMap,
    generated: &mut BTreeSet<TileId>,
    width: u32,
    height: u32,
    region: Rect,
    layer_id: &str,
    document_seed: u64,
) -> usize {
    if width == 0 || height == 0 {
        return 0;
    }
    let area = region.intersection(&Rect::from_size(width, height));
    if area.is_empty() {
        return 0;
    }

    let scene = Scene::for_document_seed(width as f32, height as f32, document_seed);
    let mut raster = content
        .tiles(layer_id)
        .map(Arc::clone)
        .unwrap_or_else(|| Arc::new(TileGrid::new(width, height)));

    let first_column = area.x as u32 / TILE_SIZE;
    let last_column = (area.right() - 1) as u32 / TILE_SIZE;
    let first_row = area.y as u32 / TILE_SIZE;
    let last_row = (area.bottom() - 1) as u32 / TILE_SIZE;

    let mut inserted = 0;
    {
        let raster = Arc::make_mut(&mut raster);
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                let id = TileId::new(column, row);
                if generated.contains(&id) {
                    continue;
                }
                if raster.tile(id).is_some() {
                    generated.insert(id);
                    continue;
                }
                raster.set_tile(id, render_scene(&scene, id, width, height));
                generated.insert(id);
                inserted += 1;
            }
        }
    }

    if inserted > 0 {
        content.set_raster(layer_id, raster);
    }
    inserted
}

// --- rendu par tuile -------------------------------------------------------

/// Rendu du calque de fond : ciel, soleil, nuages, crêtes lointaines.
fn render_background(scene: &Scene, id: TileId, width: u32, height: u32) -> Arc<Tile> {
    let mut grid = TileGrid::new(TILE_SIZE, TILE_SIZE);
    paint_background(&mut grid, scene, id, width, height);
    extract_tile(&grid)
}

fn paint_background(grid: &mut TileGrid, scene: &Scene, id: TileId, width: u32, height: u32) {
    let (offset_x, offset_y) = tile_offset(id);
    let canvas_width = width as f32;
    let canvas_height = height as f32;
    let rect = grid.rect();

    raster::fill_linear_gradient(
        grid,
        rect,
        (0.0 - offset_x, 0.0 - offset_y),
        (0.0 - offset_x, canvas_height * 0.8 - offset_y),
        &SKY_STOPS,
    );

    let sun = (
        canvas_width * 0.7 - offset_x,
        canvas_height * 0.36 - offset_y,
    );
    raster::fill_radial_gradient(grid, sun, canvas_width * 0.09, &SUN_HALO_STOPS);
    let core_radius = canvas_width * 0.017;
    raster::fill_ellipse(grid, sun, (core_radius, core_radius), SUN_CORE);

    for cloud in &scene.clouds {
        raster::fill_ellipse(
            grid,
            (cloud.center.0 - offset_x, cloud.center.1 - offset_y),
            cloud.radius,
            cloud.color,
        );
    }

    for (base, amplitude, phase, color) in RIDGES {
        let points = ridge_points(
            canvas_width,
            canvas_height,
            canvas_height * base,
            canvas_height * amplitude,
            phase,
            (offset_x, offset_y),
        );
        raster::fill_polygon(grid, &points, color);
    }
}

/// Rendu du calque détouré : collines, stries, végétation, vignettage.
fn render_foreground(scene: &Scene, id: TileId, width: u32, height: u32) -> Arc<Tile> {
    let mut grid = TileGrid::new(TILE_SIZE, TILE_SIZE);
    paint_foreground(&mut grid, scene, id, width, height);
    extract_tile(&grid)
}

fn paint_foreground(grid: &mut TileGrid, scene: &Scene, id: TileId, width: u32, height: u32) {
    let (offset_x, offset_y) = tile_offset(id);
    let canvas_width = width as f32;
    let canvas_height = height as f32;

    for (index, color) in HILL_COLORS.into_iter().enumerate() {
        let base = canvas_height * (0.8 + index as f32 * 0.05);
        let points = hill_points(
            canvas_width,
            canvas_height,
            base,
            canvas_height * 0.035,
            index as f32,
            (offset_x, offset_y),
        );
        raster::fill_polygon(grid, &points, color);
    }

    let stripe_width = (canvas_height * 0.004).max(1.0);
    for index in 0..STRIPE_COUNT {
        let base = canvas_height * (0.78 + index as f32 * 0.016);
        let mut previous: Option<(f32, f32)> = None;
        for step in 0..=10 {
            let x = canvas_width * step as f32 / 10.0;
            let y =
                base + ((x / canvas_width) * PI * 3.0 + index as f32).sin() * canvas_height * 0.006;
            let point = (x - offset_x, y - offset_y);
            if let Some(previous) = previous {
                raster::stroke_line(grid, previous, point, stripe_width, STRIPE_COLOR);
            }
            previous = Some(point);
        }
    }

    for blade in &scene.blades {
        raster::stroke_line(
            grid,
            (blade.from.0 - offset_x, blade.from.1 - offset_y),
            (blade.to.0 - offset_x, blade.to.1 - offset_y),
            blade.width,
            blade.color,
        );
    }

    raster::fill_radial_gradient(
        grid,
        (
            canvas_width * 0.5 - offset_x,
            canvas_height * 0.5 - offset_y,
        ),
        0.85 * canvas_width.min(canvas_height),
        &VIGNETTE_STOPS,
    );
}

/// Illustration complète (fond + premier plan) dans une seule tuile.
fn render_scene(scene: &Scene, id: TileId, width: u32, height: u32) -> Arc<Tile> {
    let mut grid = TileGrid::new(TILE_SIZE, TILE_SIZE);
    paint_background(&mut grid, scene, id, width, height);
    paint_foreground(&mut grid, scene, id, width, height);
    extract_tile(&grid)
}

/// Masque du calque détouré : révélation douce circulaire centrée sur le sujet.
///
/// La couverture est stockée dans le canal rouge (`255` = opaque), comme
/// attendu par la composition ([`imagin_core::render`] lit `mask.r`). Le bord
/// du disque est adouci par un `smoothstep`.
fn render_mask(id: TileId, width: u32, height: u32) -> Arc<Tile> {
    let mut tile = Tile::transparent();
    let (offset_x, offset_y) = tile_offset(id);
    let canvas_width = width as f32;
    let canvas_height = height as f32;
    let center_x = canvas_width * 0.5;
    let center_y = canvas_height * 0.55;
    let radius = 0.62 * canvas_width.min(canvas_height);
    let inverse_radius = 1.0 / radius.max(1.0);
    let curve = mask_curve();
    let bytes = tile.as_bytes_mut();

    for local_y in 0..TILE_SIZE {
        let document_y = offset_y + local_y as f32 + 0.5;
        let dy = (document_y - center_y) * inverse_radius;
        let dy_squared = dy * dy;
        for local_x in 0..TILE_SIZE {
            let document_x = offset_x + local_x as f32 + 0.5;
            let dx = (document_x - center_x) * inverse_radius;
            let distance_squared = dx * dx + dy_squared;
            let index =
                ((distance_squared * MASK_CURVE_STEPS as f32) as usize).min(MASK_CURVE_STEPS);
            let value = curve[index];
            let offset = ((local_y * TILE_SIZE + local_x) * 4) as usize;
            bytes[offset] = value;
            bytes[offset + 1] = value;
            bytes[offset + 2] = value;
            bytes[offset + 3] = 255;
        }
    }
    Arc::new(tile)
}

/// Nombre d'échantillons de la courbe de révélation du masque.
const MASK_CURVE_STEPS: usize = 1024;

/// Courbe de révélation : distance normalisée au carré → couverture (0–255).
///
/// La table évite une racine carrée par pixel ; la quantification est bien
/// plus fine que les 256 niveaux du canal de sortie.
fn mask_curve() -> &'static [u8; MASK_CURVE_STEPS + 1] {
    static TABLE: OnceLock<[u8; MASK_CURVE_STEPS + 1]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0u8; MASK_CURVE_STEPS + 1];
        let feather = 0.22_f32;
        for (index, slot) in table.iter_mut().enumerate() {
            let distance = (index as f32 / MASK_CURVE_STEPS as f32).sqrt();
            let t = ((1.0 - distance) / feather).clamp(0.0, 1.0);
            let coverage = t * t * (3.0 - 2.0 * t);
            *slot = (coverage * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        table
    })
}

// --- géométrie -------------------------------------------------------------

/// Origine d'une tuile, en pixels du document.
fn tile_offset(id: TileId) -> (f32, f32) {
    ((id.x * TILE_SIZE) as f32, (id.y * TILE_SIZE) as f32)
}

/// Extrait l'unique tuile d'une grille locale 256².
fn extract_tile(grid: &TileGrid) -> Arc<Tile> {
    grid.tile(TileId::new(0, 0))
        .cloned()
        .unwrap_or_else(|| Arc::new(Tile::transparent()))
}

/// Polygone d'une crête : bord supérieur sinusoïdal, refermé sur le bas.
fn ridge_points(
    width: f32,
    height: f32,
    base: f32,
    amplitude: f32,
    phase: f32,
    offset: (f32, f32),
) -> Vec<(f32, f32)> {
    let (offset_x, offset_y) = offset;
    let mut points = Vec::with_capacity(28);
    points.push((0.0 - offset_x, height - offset_y));
    points.push((0.0 - offset_x, base - offset_y));
    let steps = 24;
    for index in 0..=steps {
        let x = width * index as f32 / steps as f32;
        let angle = (x / width) * PI;
        let y = base
            + (angle * 2.2 + phase).sin() * amplitude
            + (angle * 5.1 + phase * 2.0).sin() * amplitude * 0.35;
        points.push((x - offset_x, y - offset_y));
    }
    points.push((width - offset_x, height - offset_y));
    points
}

/// Polygone d'une colline du premier plan.
fn hill_points(
    width: f32,
    height: f32,
    base: f32,
    amplitude: f32,
    index: f32,
    offset: (f32, f32),
) -> Vec<(f32, f32)> {
    let (offset_x, offset_y) = offset;
    let mut points = Vec::with_capacity(20);
    points.push((0.0 - offset_x, height - offset_y));
    points.push((0.0 - offset_x, base - offset_y));
    let steps = 16;
    for step in 0..=steps {
        let x = width * step as f32 / steps as f32;
        let angle = (x / width) * PI * (1.6 + index * 0.5) + index * 1.3;
        let y = base + angle.sin() * amplitude;
        points.push((x - offset_x, y - offset_y));
    }
    points.push((width - offset_x, height - offset_y));
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(width: u32, height: u32, region: Rect) -> (ContentMap, BTreeSet<TileId>, usize) {
        let mut content = ContentMap::new();
        let mut generated = BTreeSet::new();
        let inserted = ensure_region(&mut content, &mut generated, width, height, region);
        (content, generated, inserted)
    }

    #[test]
    fn determinisme_des_tuiles() {
        let region = Rect::new(0, 0, 520, 400);
        let (first, first_generated, first_count) = scene(520, 400, region);
        let (second, second_generated, second_count) = scene(520, 400, region);
        assert_eq!(first_count, second_count);
        assert!(first_count > 0);
        assert_eq!(first_generated, second_generated);
        assert_eq!(
            first.tiles(BACKGROUND_LAYER),
            second.tiles(BACKGROUND_LAYER)
        );
        assert_eq!(
            first.tiles(FOREGROUND_LAYER),
            second.tiles(FOREGROUND_LAYER)
        );
        assert_eq!(first.mask(FOREGROUND_LAYER), second.mask(FOREGROUND_LAYER));
    }

    #[test]
    fn generation_limitee_aux_tuiles_de_la_region() {
        let (content, generated, count) = scene(600, 400, Rect::new(300, 10, 10, 10));
        assert_eq!(count, 1);
        assert_eq!(generated.len(), 1);
        let background = content.tiles(BACKGROUND_LAYER).expect("calque de fond");
        assert!(background.tile(TileId::new(1, 0)).is_some());
        assert!(background.tile(TileId::new(0, 0)).is_none());
        assert!(background.tile(TileId::new(2, 1)).is_none());
        let foreground = content.tiles(FOREGROUND_LAYER).expect("calque détouré");
        assert!(foreground.tile(TileId::new(1, 0)).is_some());
        assert!(foreground.tile(TileId::new(0, 0)).is_none());
        // Région hors canevas ou canevas vide : aucune génération.
        let (_, _, outside) = scene(600, 400, Rect::new(2000, 2000, 10, 10));
        assert_eq!(outside, 0);
        let (_, _, empty) = scene(0, 400, Rect::new(0, 0, 10, 10));
        assert_eq!(empty, 0);
    }

    #[test]
    fn masque_present_et_revelation_douce() {
        let (content, _, _) = scene(256, 256, Rect::from_size(256, 256));
        let mask = content.mask(FOREGROUND_LAYER).expect("masque du détourage");
        assert!(mask.tile(TileId::new(0, 0)).is_some());
        // Centre du sujet : pleinement révélé.
        assert_eq!(mask.get(128, 141).r, 255);
        // Coins : totalement masqués, sans panique.
        assert_eq!(mask.get(0, 0).r, 0);
        assert_eq!(mask.get(255, 255).r, 0);
        // Le masque est graduel : une valeur intermédiaire existe sur le bord.
        let mut intermediate = false;
        for x in 0..256 {
            let value = mask.get(x, 141).r;
            if value > 0 && value < 255 {
                intermediate = true;
                break;
            }
        }
        assert!(intermediate);
    }

    #[test]
    fn teintes_du_ciel_et_des_crètes() {
        let (content, _, _) = scene(256, 256, Rect::from_size(256, 256));
        let background = content.tiles(BACKGROUND_LAYER).expect("calque de fond");
        let top = background.get(10, 10);
        assert_eq!(top.a, 255);
        assert!(top.b > top.r, "le haut du ciel doit être bleu : {top:?}");
        assert!(top.b > 60);
        // Bas de l'image : les crêtes lointaines, chaudes et sombres.
        let bottom = background.get(10, 255);
        assert_eq!(bottom.a, 255);
        assert!(bottom.r > bottom.b, "le bas doit être chaud : {bottom:?}");
    }

    #[test]
    fn idempotence_des_appels() {
        let mut content = ContentMap::new();
        let mut generated = BTreeSet::new();
        let region = Rect::from_size(300, 300);
        let first = ensure_region(&mut content, &mut generated, 300, 300, region);
        assert!(first > 0);
        let snapshot = content.clone();
        let second = ensure_region(&mut content, &mut generated, 300, 300, region);
        assert_eq!(second, 0);
        assert_eq!(content, snapshot);
        assert_eq!(generated.len(), first);
    }

    #[test]
    fn recent_genere_une_illustration_complete_dans_un_calque() {
        let mut content = ContentMap::new();
        let mut generated = BTreeSet::new();
        let region = Rect::from_size(300, 300);
        let first = ensure_recent_region(&mut content, &mut generated, 300, 300, region, "l-2", 7);
        assert!(first > 0);
        let raster = content.tiles("l-2").expect("calque récent");
        assert!(raster.tile(TileId::new(0, 0)).is_some());
        let snapshot = content.clone();
        let second = ensure_recent_region(&mut content, &mut generated, 300, 300, region, "l-2", 7);
        assert_eq!(second, 0);
        assert_eq!(content, snapshot);

        // Une autre graine produit une illustration différente.
        let mut other = ContentMap::new();
        let mut other_generated = BTreeSet::new();
        ensure_recent_region(
            &mut other,
            &mut other_generated,
            300,
            300,
            region,
            "l-2",
            11,
        );
        assert_ne!(content.tiles("l-2"), other.tiles("l-2"));
    }

    #[test]
    fn tuiles_de_bord_et_fractionnaires() {
        // Un canevas non multiple de 256 génère une tuile de bord sans panique,
        // et une région fractionnaire recouvre exactement les tuiles attendues.
        let (content, generated, count) = scene(300, 520, Rect::new(250, 250, 20, 20));
        assert_eq!(count, 4);
        assert_eq!(generated.len(), 4);
        let background = content.tiles(BACKGROUND_LAYER).expect("calque de fond");
        for id in generated {
            assert!(background.tile(id).is_some());
        }
    }
}
