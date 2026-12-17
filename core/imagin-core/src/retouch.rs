//! Outils de retouche classiques M8 (sans ML, sans aléa).
//!
//! Un trait ([`RetouchStroke`]) répartit une suite de touches (« dabs ») le
//! long du chemin lissé du pointeur selon l'espacement demandé, exactement
//! comme le pinceau de [`crate::paint`]. Chaque touche dépose une couverture
//! radiale dans une grille d'accumulation interne au trait ; les opérations
//! photométriques locales (esquive, brûlage, saturation, netteté, flou,
//! clonage, réparation) recalculent ensuite le pixel de sortie à partir de la
//! grille de base immuable et de la couverture accumulée. Les opérations
//! géométriques et de traînée (étalement, déformation) lisent également la
//! base immuable (ou un instantané de la sortie pour l'étalement) et bornent
//! leurs coordonnées au canevas.
//!
//! Sémantique documentée par outil :
//!
//! - **Esquive / brûlage** : exposition linéaire locale (`±2·exposure·C·m(Y)`
//!   EV, soit ±2 EV au maximum) sur les canaux RVB, avec les masques tonaux
//!   linéaires `(1−Y)²`, `4Y(1−Y)`, `Y²` ; couverture de trait par maximum.
//! - **Saturation** : étirement du chroma linéaire `Y + (1 + s)·(x − Y)`
//!   autour de la luminance linéaire, pondéré par la couverture et
//!   `strength` ; la teinte et la luminance sont conservées avant écrêtage.
//! - **Netteté / adoucissement** : flou gaussien local (`σ = clamp(size/12,
//!   0.6, 4)`) calculé dans la base immuable ; la netteté applique un détail
//!   borné par les min/max locaux 3×3, l'adoucissement remplace vers le flou.
//! - **Étalement** : tampon porté prémultiplié persistant entre les touches ;
//!   `finger` initialise/mélange avec la couleur d'avant-plan, sinon prélève
//!   le calque courant par échantillonnage bilinéaire.
//! - **Déformation** : champ de déplacement accumulé en mémoire pendant le
//!   trait (aucune écriture intermédiaire), puis appliqué une seule fois en
//!   fin de geste par mapping inverse à point fixe et échantillonnage
//!   bilinéaire prémultiplié (hors bornes = transparent).
//! - **Clonage** : copie depuis un décalage stable choisi au début du trait
//!   (source explicite [`CloneSource`] ou, par défaut, à droite puis à gauche,
//!   distance `max(8, round(size))` pixels), en lisant un tampon figé (calque
//!   actif ou composite fourni quand `sample_all` est actif) ; la couverture du
//!   trait est la couverture maximale par pixel et le mélange prémultiplié met
//!   à jour couleur et alpha. Avec `aligned = true`, le décalage est conservé
//!   entre les gestes successifs d'une même instance ; avec `aligned = false`,
//!   il est ré-ancré au début de chaque geste.
//! - **Réparation** : PatchMatch local déterministe borné à une ROI (patch
//!   7×7, propagation + recherche aléatoire hachée, vote par moyenne des
//!   patches, modes `Objet`/`Réparation`/`Correcteur`, garde 16 MP). Aucun
//!   candidat source valide → pixels d'origine conservés (pas de moyenne de
//!   repli). Alpha de destination préservé.
//!
//! Les brosses sans mémoire (esquive, brûlage, netteté, adoucissement,
//! saturation) et le clonage utilisent une couverture par **maximum** par
//! pixel sur le trait : un trait qui repasse sur lui-même n'accumule pas un
//! effet dépendant de la vitesse. Toutes les opérations sont déterministes :
//! aucune horloge, aucun générateur aléatoire.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use crate::color::{linear_to_srgb_u8, srgb_u8_to_linear, LinRgba, Rgba8};
use crate::geom::Rect;
use crate::paint::PointerSample;
use crate::tile::{read_rgba, write_rgba, TileGrid, TileId, TILE_PIXELS, TILE_SIZE};

/// Nombre d'itérations du mapping inverse de la déformation.
const WARP_ITERATIONS: usize = 2;

/// Borne des coordonnées manipulées (évite tout débordement entier).
const COORD_LIMIT: f32 = 1.0e7;

/// Distance minimale entre deux touches, en pixels.
const MIN_SPACING: f32 = 0.5;

/// Écart minimal pour tamponner une dernière touche à la fin du trait.
const FINISH_EPSILON: f32 = 0.01;

/// Demi-côté du patch de réparation (patch 7×7).
const REPAIR_PATCH_RADIUS: i32 = 3;
/// Nombre d'itérations de propagation/recherche PatchMatch.
const REPAIR_ITERATIONS: usize = 5;
/// Nombre de boucles EM (NNF puis vote) de la réparation.
const REPAIR_EM_ITERATIONS: usize = 2;
/// Seuil de couverture du masque de réparation.
const REPAIR_MASK_EPS: f32 = 1.0e-3;
/// Budget mémoire maximal de la ROI de réparation (16 MP).
const REPAIR_MAX_PIXELS: u64 = 16_000_000;
/// Poids de la pénalité de distance au bord du masque (mode Objet).
const REPAIR_OBJECT_LAMBDA: f32 = 0.25;
/// Sigma du flou de séparation basse/haute fréquence (mode Correcteur).
const REPAIR_HEAL_SIGMA: f32 = 4.0;

/// Source explicite de l'outil de clonage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CloneSource {
    /// Décalage destination → source en pixels entiers (`source = destination + delta`).
    Delta((i32, i32)),
    /// Point source en coordonnées document ; le décalage est dérivé de la
    /// destination au premier appui du geste.
    Point((f32, f32)),
}

/// Outil de retouche classique.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RetouchKind {
    /// Clonage depuis un décalage stable.
    Clone,
    /// Réparation par patch voisin minimisant la différence quadratique.
    Repair,
    /// Étalement / prélèvement de couleur le long du trait.
    Smudge,
    /// Esquive (augmente l'exposition locale).
    Dodge,
    /// Brûlage (diminue l'exposition locale).
    Burn,
    /// Netteté locale par renforcement du voisinage 3×3.
    Sharpen,
    /// Adoucissement local par moyenne 3×3.
    Soften,
    /// Augmentation locale de la saturation (vibrance positive).
    Saturate,
    /// Déformation géométrique locale.
    Warp,
}

/// Réglages d'un outil de retouche.
#[derive(Clone, Debug, PartialEq)]
pub struct RetouchSettings {
    /// Outil appliqué par le trait.
    pub kind: RetouchKind,
    /// Diamètre de la touche en pixels du document (borné à `>= 1`).
    pub size: f32,
    /// Dureté `[0, 1]` : `1` = bord plein, `0` = dégradé doux jusqu'au bord.
    pub hardness: f32,
    /// Intensité générique `[0, 1]` (netteté, adoucissement, saturation,
    /// étalement, déformation). `0` désactive ces outils.
    pub strength: f32,
    /// Exposition locale `[0, 1]` pour l'esquive et le brûlage.
    pub exposure: f32,
    /// Intervalle de luminance ciblé : `"Tons moyens"`, `"Ombres"` ou
    /// `"Hautes lumières"` (libellé inconnu → tons moyens).
    pub range: String,
    /// Stabilisation `[0, 1]` (lissage exponentiel de la position).
    pub smoothing: f32,
    /// Fraction de la taille entre deux touches, bornée `[0.01, 2]`.
    pub spacing: f32,
    /// Influence de la pression `[0, 1]` sur la taille et le dépôt.
    pub pressure_sensitivity: f32,
    /// Option « doigt » de l'étalement : ajoute une légère moyenne locale.
    pub finger: bool,
    /// Clone aligné sur le décalage source entre les traits.
    pub aligned: bool,
    /// Échantillonner tous les calques visibles pour le clone/la réparation.
    pub sample_all: bool,
    /// Mode de réparation : `"Objet"`, `"Réparation"` ou `"Correcteur"`.
    pub repair_mode: String,
    /// Mode de déformation : `"Pousser"`, `"Tirer"`, `"Contracter"`,
    /// `"Expanser"` ou `"Tourner"` (libellé inconnu → pousser).
    pub warp_mode: String,
}

impl Default for RetouchSettings {
    fn default() -> Self {
        Self {
            kind: RetouchKind::Clone,
            size: 40.0,
            hardness: 0.7,
            strength: 0.5,
            exposure: 0.5,
            range: "Tons moyens".to_string(),
            smoothing: 0.2,
            spacing: 0.10,
            pressure_sensitivity: 0.6,
            finger: false,
            aligned: true,
            sample_all: false,
            repair_mode: "Réparation".to_string(),
            warp_mode: "Pousser".to_string(),
        }
    }
}

/// Intervalle de luminance ciblé par l'esquive et le brûlage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToneRange {
    Shadows,
    Midtones,
    Highlights,
}

/// Mode de déformation locale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WarpMode {
    Push,
    Pull,
    Contract,
    Expand,
    Turn,
}

/// Mode de réparation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RepairMode {
    /// Remplissage depuis un anneau de contexte élargi (fond lointain privilégié).
    Object,
    /// Continuation locale de texture.
    Standard,
    /// Texture synthétisée haute fréquence + raccord basse fréquence harmonique.
    Heal,
}

/// Paramètres immuables d'une touche (copiés pour éviter les emprunts).
#[derive(Clone, Copy, Debug)]
struct DabParams {
    strength: f32,
    radius: f32,
    pressure_scale: f32,
    delta: (f32, f32),
    warp_mode: WarpMode,
}

/// Champ de déplacement en mémoire pour l'outil de déformation.
///
/// Les cellules sont indexées par tuile 256² comme le calque, mais stockent
/// un vecteur `[dx, dy]` par pixel ; une tuile absente vaut déplacement nul.
#[derive(Clone, Debug, Default)]
struct WarpField {
    tiles: BTreeMap<TileId, Vec<[f32; 2]>>,
}

impl WarpField {
    fn add(&mut self, id: TileId, local_x: u32, local_y: u32, dx: f32, dy: f32) {
        let tile = self
            .tiles
            .entry(id)
            .or_insert_with(|| vec![[0.0f32; 2]; TILE_PIXELS]);
        let index = (local_y * TILE_SIZE + local_x) as usize;
        let cell = &mut tile[index];
        cell[0] = (cell[0] + dx).clamp(-COORD_LIMIT, COORD_LIMIT);
        cell[1] = (cell[1] + dy).clamp(-COORD_LIMIT, COORD_LIMIT);
    }

    fn get(&self, x: i32, y: i32) -> [f32; 2] {
        let id = TileId::of_pixel_signed(x, y);
        let Some(tile) = self.tiles.get(&id) else {
            return [0.0, 0.0];
        };
        let (local_x, local_y) = TileId::local_pixel(x, y);
        let index = (local_y * TILE_SIZE + local_x) as usize;
        tile[index]
    }

    /// Interpolation bilinéaire du champ aux coordonnées continues (centres
    /// de pixels à `x + 0.5`), hors champ → déplacement nul.
    fn sample(&self, coord_x: f32, coord_y: f32) -> [f32; 2] {
        if !coord_x.is_finite() || !coord_y.is_finite() {
            return [0.0, 0.0];
        }
        let sx = coord_x - 0.5;
        let sy = coord_y - 0.5;
        let x0 = sx.floor() as i32;
        let y0 = sy.floor() as i32;
        let x1 = x0.saturating_add(1);
        let y1 = y0.saturating_add(1);
        let fx = (sx - x0 as f32).clamp(0.0, 1.0);
        let fy = (sy - y0 as f32).clamp(0.0, 1.0);
        let p00 = self.get(x0, y0);
        let p10 = self.get(x1, y0);
        let p01 = self.get(x0, y1);
        let p11 = self.get(x1, y1);
        let mix = |a: f32, b: f32, c: f32, d: f32| -> f32 {
            let top = a + (b - a) * fx;
            let bottom = c + (d - c) * fx;
            top + (bottom - top) * fy
        };
        [
            mix(p00[0], p10[0], p01[0], p11[0]),
            mix(p00[1], p10[1], p01[1], p11[1]),
        ]
    }

    fn max_norm(&self) -> f32 {
        let mut max = 0.0f32;
        for tile in self.tiles.values() {
            for cell in tile {
                let norm = (cell[0] * cell[0] + cell[1] * cell[1]).sqrt();
                if norm.is_finite() && norm > max {
                    max = norm;
                }
            }
        }
        max
    }

    fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }
}

/// Tampons réutilisés pour le flou séparable des brosses netteté/adoucir.
#[derive(Clone, Debug, Default)]
struct BlurScratch {
    source: Vec<[f32; 3]>,
    horizontal: Vec<[f32; 3]>,
    blurred: Vec<[f32; 3]>,
    min: Vec<[f32; 3]>,
    max: Vec<[f32; 3]>,
}

/// Sauvegarde des pixels modifiés par l'aperçu de l'étalement.
///
/// L'étalement est séquentiel (il relit la cible et fait évoluer un tampon
/// porté), donc son état committé ne se déduit pas de la base et de la
/// couverture accumulée. On restaure à l'identique les pixels remplacés par
/// l'aperçu, et on retire les tuiles créées uniquement par lui.
#[derive(Clone, Debug)]
struct PreviewTileRestore {
    id: TileId,
    existed: bool,
    pixels: Vec<(u32, u32, Rgba8)>,
}

/// Paramètres immuables de la formule pixel d'une touche (hors étalement).
#[derive(Clone, Copy)]
struct RetouchPixelContext {
    kind: RetouchKind,
    strength: f32,
    exposure: f32,
    range: ToneRange,
}

/// Outil dont l'aperçu vivant modifie réellement la cible.
///
/// La déformation n'écrit qu'en fin de geste (champ accumulé) et la réparation
/// n'applique son résultat qu'en fin de geste : leur cible reste égale à la
/// base pendant tout le trait, un aperçu n'y apporterait rien.
fn supports_live_preview(kind: RetouchKind) -> bool {
    !matches!(kind, RetouchKind::Warp | RetouchKind::Repair)
}

/// État d'un trait de retouche (une instance par geste).
#[derive(Clone, Debug)]
pub struct RetouchStroke {
    width: u32,
    height: u32,
    unbounded: bool,
    settings: RetouchSettings,
    color: Rgba8,
    selection: Option<Arc<TileGrid>>,
    accum: BTreeMap<TileId, Vec<f32>>,
    writes: Vec<(u32, u32, Rgba8)>,
    smudge_buffer: Option<LinRgba>,
    warp_field: WarpField,
    warp_bounds: Option<Rect>,
    started: bool,
    smoothed: (f32, f32),
    last_dab: (f32, f32),
    last_pressure: f32,
    clone_offset: Option<(i32, i32)>,
    clone_source: Option<CloneSource>,
    sample_source: Option<Arc<TileGrid>>,
    repair_skipped: bool,
    dabs: u32,
    blur_scratch: BlurScratch,
    range: ToneRange,
    warp_mode: WarpMode,
    blur_kernel: Vec<f32>,
    live_preview: bool,
    preview_dirty: Rect,
    preview_restore: Vec<PreviewTileRestore>,
}

impl RetouchStroke {
    /// Prépare un trait de retouche.
    ///
    /// `selection` est un masque optionnel dont le canal `r` (`0..255`) limite
    /// les modifications (`0` = interdit, couverture proportionnelle). Les
    /// réglages sont bornés aux domaines documentés ; l'accumulation du trait
    /// reste interne à l'instance. `color` est la couleur d'avant-plan,
    /// utilisée par l'estompe lorsque `finger = true`.
    pub fn new(
        width: u32,
        height: u32,
        settings: RetouchSettings,
        color: Rgba8,
        selection: Option<Arc<TileGrid>>,
    ) -> Self {
        let settings = sanitize_settings(settings);
        let range = parse_range(&settings.range);
        let warp_mode = parse_warp_mode(&settings.warp_mode);
        let blur_kernel = if matches!(settings.kind, RetouchKind::Sharpen | RetouchKind::Soften) {
            gaussian_kernel(clamp_blur_sigma(settings.size))
        } else {
            Vec::new()
        };
        Self {
            width,
            height,
            unbounded: false,
            settings,
            color,
            selection,
            accum: BTreeMap::new(),
            writes: Vec::new(),
            smudge_buffer: None,
            warp_field: WarpField::default(),
            warp_bounds: None,
            started: false,
            smoothed: (0.0, 0.0),
            last_dab: (0.0, 0.0),
            last_pressure: 1.0,
            clone_offset: None,
            clone_source: None,
            sample_source: None,
            repair_skipped: false,
            dabs: 0,
            blur_scratch: BlurScratch::default(),
            range,
            warp_mode,
            blur_kernel,
            live_preview: false,
            preview_dirty: Rect::empty(),
            preview_restore: Vec::new(),
        }
    }

    /// Prépare un trait de retouche sur un calque non borné.
    pub fn new_unbounded(
        settings: RetouchSettings,
        color: Rgba8,
        selection: Option<Arc<TileGrid>>,
    ) -> Self {
        let mut stroke = Self::new(u32::MAX, u32::MAX, settings, color, selection);
        stroke.unbounded = true;
        stroke
    }

    fn clip_to_canvas(&self, rect: Rect) -> Rect {
        if self.unbounded {
            rect
        } else {
            rect.intersection(&Rect::from_size(self.width, self.height))
        }
    }

    /// Active l'aperçu vivant de la touche courante pendant le trait.
    ///
    /// À fort zoom, les échantillons du pointeur avancent de moins que
    /// l'espacement entre touches : sans aperçu, la frame ne changerait
    /// qu'à chaque nouvelle touche. L'aperçu dessine la touche provisoire à
    /// la position lissée courante sans modifier la couverture accumulée, le
    /// tampon d'étalement ni le résultat final ; la touche suivante restaure
    /// puis redessine exactement la zone d'aperçu. La déformation et la
    /// réparation n'ont pas d'aperçu (leur cible ne change qu'en fin de geste).
    pub fn with_live_preview(mut self, enabled: bool) -> Self {
        self.live_preview = enabled;
        self
    }

    /// Définit une source explicite pour l'outil de clonage.
    ///
    /// Cette source est optionnelle : sans elle, le décalage par défaut reste
    /// calculé automatiquement depuis la taille du pinceau et la position de
    /// départ. `CloneSource::Point` ancre la source par rapport au point de
    /// départ du geste ; `aligned` contrôle sa conservation entre gestes.
    pub fn with_clone_source(mut self, source: CloneSource) -> Self {
        self.clone_source = Some(source);
        self
    }

    /// Raccourci pour `with_clone_source(CloneSource::Delta((dx, dy)))`.
    pub fn with_clone_source_delta(self, dx: i32, dy: i32) -> Self {
        self.with_clone_source(CloneSource::Delta((dx, dy)))
    }

    /// Raccourci pour `with_clone_source(CloneSource::Point((x, y)))`.
    pub fn with_clone_source_point(self, x: f32, y: f32) -> Self {
        self.with_clone_source(CloneSource::Point((x, y)))
    }

    /// Fournit le composite visible utilisé lorsque `sample_all = true`.
    ///
    /// Sans tampon fourni, `sample_all` retombe sur le calque actif (aucune
    /// autre tuile n'étant disponible dans cette API pure). Le tampon fourni
    /// est lu en lecture seule : seules les tuiles du calque actif sont écrites.
    pub fn with_sample_source(mut self, source: Arc<TileGrid>) -> Self {
        self.sample_source = Some(source);
        self
    }

    /// Décalage de clonage effectivement retenu (diagnostic et persistance
    /// éventuelle entre gestes par l'appelant).
    pub fn clone_delta(&self) -> Option<(i32, i32)> {
        self.clone_offset
    }

    /// Vrai si la réparation du dernier geste a été refusée par la garde de
    /// budget ROI (16 MP) ; le calque est alors resté inchangé.
    pub fn repair_skipped(&self) -> bool {
        self.repair_skipped
    }

    /// Démarre le trait : tamponne la touche initiale et renvoie le rectangle
    /// document sale de cet appel (`Rect::empty()` si rien n'a changé).
    pub fn begin(&mut self, sample: PointerSample, base: &TileGrid, target: &mut TileGrid) -> Rect {
        if self.started {
            return Rect::empty();
        }
        let Some(position) = finite_position(&sample) else {
            return Rect::empty();
        };
        self.started = true;
        self.repair_skipped = false;
        self.accum.clear();
        self.smudge_buffer = None;
        self.preview_dirty = Rect::empty();
        self.preview_restore.clear();
        self.smoothed = position;
        self.last_dab = position;
        self.last_pressure = normalize_pressure(sample.pressure);
        if self.settings.kind == RetouchKind::Clone {
            let keep_previous = self.settings.aligned && self.clone_offset.is_some();
            if !keep_previous || matches!(self.clone_source, Some(CloneSource::Delta(_))) {
                let offset = match self.clone_source {
                    Some(CloneSource::Delta((dx, dy))) => (dx, dy),
                    Some(CloneSource::Point((sx, sy))) => clone_offset_from_point(sx, sy, position),
                    None => compute_clone_offset(
                        self.unbounded,
                        self.width,
                        self.height,
                        self.settings.size,
                        position,
                    ),
                };
                self.clone_offset = Some(offset);
            }
        }
        let pressure = self.last_pressure;
        self.stamp_dab(position, (0.0, 0.0), pressure, base, target)
    }

    /// Poursuit le trait : lissage, puis touches interpolées à l'espacement
    /// entre la dernière touche et la nouvelle position lissée. Met à jour
    /// `target` à partir de `base` et renvoie l'union des rectangles sales de
    /// cet appel.
    pub fn update(
        &mut self,
        sample: PointerSample,
        base: &TileGrid,
        target: &mut TileGrid,
    ) -> Rect {
        if !self.started {
            return self.begin(sample, base, target);
        }
        let Some(position) = finite_position(&sample) else {
            return Rect::empty();
        };
        let pressure = normalize_pressure(sample.pressure);
        self.last_pressure = pressure;

        let smoothing = self.settings.smoothing;
        let factor = if smoothing <= 0.0 {
            1.0
        } else {
            (1.0 - smoothing * 0.95).clamp(0.05, 1.0)
        };
        self.smoothed.0 += (position.0 - self.smoothed.0) * factor;
        self.smoothed.1 += (position.1 - self.smoothed.1) * factor;

        let spacing = sanitize_spacing(self.settings.spacing);
        let step = (spacing * self.settings.size).max(MIN_SPACING);
        let mut dirty = Rect::empty();
        if self.live_preview && !self.preview_dirty.is_empty() {
            let restored = self.restore_preview(base, target);
            self.preview_dirty = Rect::empty();
            dirty = dirty.union(&restored);
        }
        loop {
            let delta_x = self.smoothed.0 - self.last_dab.0;
            let delta_y = self.smoothed.1 - self.last_dab.1;
            let distance = (delta_x * delta_x + delta_y * delta_y).sqrt();
            if !distance.is_finite() || distance < step || distance <= 0.0 {
                break;
            }
            let advance = step.min(distance);
            let previous = self.last_dab;
            self.last_dab.0 += delta_x / distance * advance;
            self.last_dab.1 += delta_y / distance * advance;
            let dab_position = self.last_dab;
            let dab_delta = (dab_position.0 - previous.0, dab_position.1 - previous.1);
            let dab_dirty = self.stamp_dab(dab_position, dab_delta, pressure, base, target);
            dirty = dirty.union(&dab_dirty);
        }
        if self.live_preview && supports_live_preview(self.settings.kind) {
            let delta_x = self.smoothed.0 - self.last_dab.0;
            let delta_y = self.smoothed.1 - self.last_dab.1;
            let distance = (delta_x * delta_x + delta_y * delta_y).sqrt();
            if distance.is_finite() && distance > FINISH_EPSILON {
                let position = self.smoothed;
                let pressure = self.last_pressure;
                let preview =
                    self.stamp_preview(position, (delta_x, delta_y), pressure, base, target);
                if !preview.is_empty() {
                    self.preview_dirty = preview;
                    dirty = dirty.union(&preview);
                }
            }
        }
        dirty
    }

    /// Termine le trait : si la position finale diffère de la dernière touche
    /// de plus de `0.01` px, tamponne une dernière touche à cette position.
    /// Pour la déformation, applique une seule fois le champ accumulé au
    /// calque cible.
    pub fn finish(&mut self, base: &TileGrid, target: &mut TileGrid) -> Rect {
        if !self.started {
            return Rect::empty();
        }
        let mut dirty = Rect::empty();
        if self.live_preview && !self.preview_dirty.is_empty() {
            let restored = self.restore_preview(base, target);
            self.preview_dirty = Rect::empty();
            dirty = dirty.union(&restored);
        }
        let delta_x = self.smoothed.0 - self.last_dab.0;
        let delta_y = self.smoothed.1 - self.last_dab.1;
        let distance = (delta_x * delta_x + delta_y * delta_y).sqrt();
        if distance.is_finite() && distance > FINISH_EPSILON {
            let position = self.smoothed;
            self.last_dab = position;
            let pressure = self.last_pressure;
            let dab_dirty = self.stamp_dab(position, (delta_x, delta_y), pressure, base, target);
            dirty = dirty.union(&dab_dirty);
        } else {
            self.last_dab = self.smoothed;
        }
        if self.settings.kind == RetouchKind::Warp {
            let warp_dirty = self.apply_warp_field(base, target);
            dirty = dirty.union(&warp_dirty);
        } else if self.settings.kind == RetouchKind::Repair {
            let repair_dirty = self.apply_repair(base, target);
            dirty = dirty.union(&repair_dirty);
        }
        // Prépare l'instance pour un éventuel geste suivant sur le même
        // trait : les buffers par geste sont libérés ; en clonage aligné le
        // décalage est conservé, sinon il sera ré-ancré au prochain `begin`.
        self.accum.clear();
        self.smudge_buffer = None;
        self.preview_dirty = Rect::empty();
        self.preview_restore.clear();
        self.warp_field = WarpField::default();
        self.warp_bounds = None;
        if !self.settings.aligned {
            self.clone_offset = None;
        }
        self.started = false;
        dirty
    }

    /// Nombre de touches tamponnées (diagnostic et tests).
    pub fn dabs(&self) -> u32 {
        self.dabs
    }

    /// Décalage de clonage effectif pour une position donnée.
    fn effective_clone_offset(&self, kind: RetouchKind, position: (f32, f32)) -> (i32, i32) {
        match kind {
            RetouchKind::Clone => self.clone_offset.unwrap_or_else(|| {
                compute_clone_offset(
                    self.unbounded,
                    self.width,
                    self.height,
                    self.settings.size,
                    position,
                )
            }),
            _ => (0, 0),
        }
    }

    /// Restaure la zone d'aperçu à l'état committé.
    ///
    /// Pour tous les outils sauf l'étalement, l'état committé est une fonction
    /// pure de la base immuable et de la couverture accumulée : on le
    /// recalcule donc exactement (y compris le flou de netteté/adoucissement,
    /// dont les tampons sont recalculés pour la zone restaurée). Pour
    /// l'étalement, séquentiel, on remet les pixels sauvegardés par l'aperçu.
    fn restore_preview(&mut self, base: &TileGrid, target: &mut TileGrid) -> Rect {
        let dirty = self.preview_dirty;
        if dirty.is_empty() {
            return Rect::empty();
        }
        if self.settings.kind == RetouchKind::Smudge {
            return self.restore_smudge_preview(target);
        }
        let area = self.clip_to_canvas(dirty);
        if area.is_empty() {
            return Rect::empty();
        }
        let kind = self.settings.kind;
        let strength = self.settings.strength;
        let exposure = self.settings.exposure;
        let sample_all = self.settings.sample_all;
        let range = self.range;
        let selection = self.selection.as_deref();
        let selection_mask_present = selection.is_some();
        let ctx = RetouchPixelContext {
            kind,
            strength,
            exposure,
            range,
        };
        let has_blur = matches!(kind, RetouchKind::Sharpen | RetouchKind::Soften);
        if has_blur {
            let kernel = self.blur_kernel.as_slice();
            prepare_blur_scratch(
                &mut self.blur_scratch,
                base,
                area,
                kernel,
                kind == RetouchKind::Sharpen,
            );
        }
        let analysis_base: &TileGrid = if sample_all {
            self.sample_source.as_deref().unwrap_or(base)
        } else {
            base
        };
        let clone_offset = if kind == RetouchKind::Clone {
            self.clone_offset.unwrap_or((0, 0))
        } else {
            (0, 0)
        };
        let area_width = area.width as usize;
        let first_column = area.x.div_euclid(TILE_SIZE as i32);
        let last_column = (area.right() - 1).div_euclid(TILE_SIZE as i32);
        let first_row = area.y.div_euclid(TILE_SIZE as i32);
        let last_row = (area.bottom() - 1).div_euclid(TILE_SIZE as i32);
        let mut bounds = DirtyBounds::default();
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                let id = TileId::from_signed(column, row);
                let tile_rect = id.rect();
                let sub = area.intersection(&tile_rect);
                if sub.is_empty() {
                    continue;
                }
                let selection_tile = selection.and_then(|mask| mask.tile(id).map(|t| t.as_bytes()));
                let base_tile = base.tile(id).map(|tile| tile.as_bytes());
                let base_present = base_tile.is_some();
                let accum_tile = self.accum.get(&id).map(|tile| tile.as_slice());
                if base_tile.is_none() && accum_tile.is_none() {
                    if target.tile(id).is_some() {
                        target.remove_tile(id);
                        bounds.include(sub.x, sub.y);
                        bounds.include(sub.right() - 1, sub.bottom() - 1);
                    }
                    continue;
                }
                let clone_sources = if kind == RetouchKind::Clone {
                    Some(CloneSourceTiles::new(
                        analysis_base,
                        sub.x + clone_offset.0,
                        sub.y + clone_offset.1,
                    ))
                } else {
                    None
                };
                {
                    let Some(tile) = target.tile_mut(id) else {
                        continue;
                    };
                    let bytes = tile.as_bytes_mut();
                    for y in sub.y..sub.bottom() {
                        let local_y = (y - tile_rect.y) as u32;
                        let row_index = (local_y * TILE_SIZE) as usize;
                        let row_offset = row_index * 4;
                        for x in sub.x..sub.right() {
                            let local_x = (x - tile_rect.x) as u32;
                            let index = row_index + local_x as usize;
                            let offset = row_offset + local_x as usize * 4;
                            let selection_coverage = match selection_tile {
                                Some(mask) => mask[offset] as f32 * (1.0 / 255.0),
                                None => {
                                    if selection_mask_present {
                                        0.0
                                    } else {
                                        1.0
                                    }
                                }
                            };
                            let accumulated = accum_tile.map_or(0.0, |values| values[index]);
                            let effective = (accumulated * selection_coverage).clamp(0.0, 1.0);
                            let base_pixel = match base_tile {
                                Some(bytes) => read_rgba(bytes, offset),
                                None => Rgba8::TRANSPARENT,
                            };
                            let clone_source = clone_sources
                                .as_ref()
                                .map(|cache| cache.get(x + clone_offset.0, y + clone_offset.1));
                            let blur = if has_blur {
                                let blur_index =
                                    (y - area.y) as usize * area_width + (x - area.x) as usize;
                                Some((&self.blur_scratch, blur_index))
                            } else {
                                None
                            };
                            let next_pixel =
                                apply_retouch_pixel(ctx, base_pixel, effective, blur, clone_source);
                            let current_pixel = read_rgba(bytes, offset);
                            if next_pixel != current_pixel {
                                bounds.include(x, y);
                                write_rgba(bytes, offset, next_pixel);
                            }
                        }
                    }
                }
                if !base_present && target.tile(id).is_some_and(|tile| tile.is_empty()) {
                    target.remove_tile(id);
                }
            }
        }
        let rect = bounds.to_rect();
        target.include_content_bounds(rect);
        rect
    }

    /// Restaure les pixels modifiés par l'aperçu d'étalement et retire les
    /// tuiles qu'il a créées.
    fn restore_smudge_preview(&mut self, target: &mut TileGrid) -> Rect {
        let restore = std::mem::take(&mut self.preview_restore);
        if restore.is_empty() {
            return Rect::empty();
        }
        let mut bounds = DirtyBounds::default();
        for entry in restore {
            if entry.existed {
                if let Some(tile) = target.tile_mut(entry.id) {
                    for (local_x, local_y, pixel) in entry.pixels {
                        let current = tile.get(local_x, local_y);
                        if current != pixel {
                            let x = entry.id.rect().x + local_x as i32;
                            let y = entry.id.rect().y + local_y as i32;
                            bounds.include(x, y);
                            tile.set(local_x, local_y, pixel);
                        }
                    }
                }
            } else {
                for (local_x, local_y, _) in entry.pixels {
                    let x = entry.id.rect().x + local_x as i32;
                    let y = entry.id.rect().y + local_y as i32;
                    bounds.include(x, y);
                }
                target.remove_tile(entry.id);
            }
        }
        let rect = bounds.to_rect();
        target.include_content_bounds(rect);
        rect
    }

    /// Dessine une touche provisoire non committée à la position courante.
    ///
    /// Reproduit exactement le calcul pixel d'une touche committée à cette
    /// position (couverture maximale avec l'accumulation existante, sélection,
    /// source de clonage, flou local, tampon d'étalement) sans modifier
    /// `accum`, `smudge_buffer`, `warp_field` ni `dabs`.
    fn stamp_preview(
        &mut self,
        position: (f32, f32),
        delta: (f32, f32),
        pressure: f32,
        base: &TileGrid,
        target: &mut TileGrid,
    ) -> Rect {
        self.preview_restore.clear();
        let kind = self.settings.kind;
        if !supports_live_preview(kind) {
            return Rect::empty();
        }
        if !self.unbounded && (self.width == 0 || self.height == 0) {
            return Rect::empty();
        }
        if !position.0.is_finite() || !position.1.is_finite() {
            return Rect::empty();
        }
        let hardness = self.settings.hardness;
        let strength = self.settings.strength;
        let exposure = self.settings.exposure;
        let pressure_sensitivity = self.settings.pressure_sensitivity;
        let finger = self.settings.finger;
        let range = self.range;
        let warp_mode = self.warp_mode;
        let sample_all = self.settings.sample_all;
        let selection = self.selection.as_deref();
        let pressure_scale = 1.0 - pressure_sensitivity + pressure_sensitivity * pressure;
        let radius = self.settings.size * 0.5 * pressure_scale;
        if !radius.is_finite() || radius <= 0.0 {
            return Rect::empty();
        }
        let uses_strength = matches!(
            kind,
            RetouchKind::Saturate
                | RetouchKind::Sharpen
                | RetouchKind::Soften
                | RetouchKind::Smudge
                | RetouchKind::Warp
        );
        if uses_strength && strength <= 0.0 {
            return Rect::empty();
        }
        if matches!(kind, RetouchKind::Dodge | RetouchKind::Burn) && exposure <= 0.0 {
            return Rect::empty();
        }
        let params = DabParams {
            strength,
            radius,
            pressure_scale,
            delta,
            warp_mode,
        };
        let clone_offset = self.effective_clone_offset(kind, position);
        let analysis_base: &TileGrid = if sample_all {
            self.sample_source.as_deref().unwrap_or(base)
        } else {
            base
        };
        let half = radius;
        let x0 = clamp_coord((position.0 - half - 1.0).floor());
        let y0 = clamp_coord((position.1 - half - 1.0).floor());
        let x1 = clamp_coord((position.0 + half + 1.0).ceil());
        let y1 = clamp_coord((position.1 + half + 1.0).ceil());
        let bounding = Rect::new(x0, y0, x1 - x0, y1 - y0);
        let area = self.clip_to_canvas(bounding);
        if area.is_empty() {
            return Rect::empty();
        }
        let has_blur = matches!(kind, RetouchKind::Sharpen | RetouchKind::Soften);
        if has_blur {
            let kernel = self.blur_kernel.as_slice();
            prepare_blur_scratch(
                &mut self.blur_scratch,
                base,
                area,
                kernel,
                kind == RetouchKind::Sharpen,
            );
        }
        // Aperçu d'étalement : on échantillonne la cible committée (l'aperçu
        // précédent a déjà été restauré) et on simule l'évolution du tampon
        // porté sur une copie locale, sans modifier le tampon persistant.
        let smudge_carried = (kind == RetouchKind::Smudge).then(|| {
            next_smudge_buffer(
                self.smudge_buffer,
                self.color,
                target,
                position,
                strength,
                finger,
            )
        });
        let ctx = RetouchPixelContext {
            kind,
            strength,
            exposure,
            range,
        };
        let area_width = area.width as usize;
        let first_column = area.x.div_euclid(TILE_SIZE as i32);
        let last_column = (area.right() - 1).div_euclid(TILE_SIZE as i32);
        let first_row = area.y.div_euclid(TILE_SIZE as i32);
        let last_row = (area.bottom() - 1).div_euclid(TILE_SIZE as i32);
        let mut bounds = DirtyBounds::default();
        let mut restore_tiles: Vec<PreviewTileRestore> = Vec::new();
        let mut writes: Vec<(u32, u32, Rgba8)> = Vec::new();
        let mut old_pixels: Vec<(u32, u32, Rgba8)> = Vec::new();
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                let id = TileId::from_signed(column, row);
                let tile_rect = id.rect();
                let sub = area.intersection(&tile_rect);
                if sub.is_empty() {
                    continue;
                }
                let selection_tile = match selection {
                    Some(mask) => match mask.tile(id) {
                        Some(tile) => Some(tile.as_bytes()),
                        None => continue,
                    },
                    None => None,
                };
                let base_tile = base.tile(id).map(|tile| tile.as_bytes());
                let accum_tile = self.accum.get(&id).map(|tile| tile.as_slice());
                let old_target = target.tile(id).cloned();
                let existed = old_target.is_some();
                let old_bytes = old_target.as_deref().map(|tile| tile.as_bytes());
                let clone_sources = if kind == RetouchKind::Clone {
                    Some(CloneSourceTiles::new(
                        analysis_base,
                        sub.x + clone_offset.0,
                        sub.y + clone_offset.1,
                    ))
                } else {
                    None
                };
                writes.clear();
                old_pixels.clear();
                for y in sub.y..sub.bottom() {
                    let local_y = (y - tile_rect.y) as u32;
                    let py = y as f32 + 0.5 - position.1;
                    let row_index = (local_y * TILE_SIZE) as usize;
                    let row_offset = row_index * 4;
                    for x in sub.x..sub.right() {
                        let local_x = (x - tile_rect.x) as u32;
                        let index = row_index + local_x as usize;
                        let offset = row_offset + local_x as usize * 4;
                        let px = x as f32 + 0.5 - position.0;
                        let nx = px / radius;
                        let ny = py / radius;
                        let distance = (nx * nx + ny * ny).sqrt();
                        let coverage = falloff(distance, hardness);
                        if coverage <= 0.0 {
                            continue;
                        }
                        let selection_coverage = match selection_tile {
                            Some(mask) => {
                                let value = mask[offset];
                                if value == 0 {
                                    continue;
                                }
                                value as f32 * (1.0 / 255.0)
                            }
                            None => 1.0,
                        };
                        let candidate = (coverage * pressure_scale).clamp(0.0, 1.0);
                        if candidate <= 0.0 {
                            continue;
                        }
                        let current_pixel = match old_bytes {
                            Some(bytes) => read_rgba(bytes, offset),
                            None => Rgba8::TRANSPARENT,
                        };
                        let next_pixel = if kind == RetouchKind::Smudge {
                            match smudge_carried {
                                Some(carried) => smudge_pixel(
                                    current_pixel,
                                    carried,
                                    &params,
                                    coverage,
                                    selection_coverage,
                                ),
                                None => current_pixel,
                            }
                        } else {
                            let previous = accum_tile.map_or(0.0, |values| values[index]);
                            let accumulated = if candidate > previous {
                                candidate
                            } else {
                                previous
                            };
                            let effective = (accumulated * selection_coverage).clamp(0.0, 1.0);
                            let base_pixel = match base_tile {
                                Some(bytes) => read_rgba(bytes, offset),
                                None => Rgba8::TRANSPARENT,
                            };
                            let clone_source = clone_sources
                                .as_ref()
                                .map(|cache| cache.get(x + clone_offset.0, y + clone_offset.1));
                            let blur = if has_blur {
                                let blur_index =
                                    (y - area.y) as usize * area_width + (x - area.x) as usize;
                                Some((&self.blur_scratch, blur_index))
                            } else {
                                None
                            };
                            apply_retouch_pixel(ctx, base_pixel, effective, blur, clone_source)
                        };
                        if next_pixel != current_pixel {
                            bounds.include(x, y);
                            writes.push((local_x, local_y, next_pixel));
                            if kind == RetouchKind::Smudge {
                                old_pixels.push((local_x, local_y, current_pixel));
                            }
                        }
                    }
                }
                if !writes.is_empty() {
                    if let Some(tile) = target.tile_mut(id) {
                        let bytes = tile.as_bytes_mut();
                        for &(local_x, local_y, pixel) in &writes {
                            let offset = ((local_y * TILE_SIZE + local_x) as usize) * 4;
                            write_rgba(bytes, offset, pixel);
                        }
                    }
                    if kind == RetouchKind::Smudge {
                        restore_tiles.push(PreviewTileRestore {
                            id,
                            existed,
                            pixels: std::mem::take(&mut old_pixels),
                        });
                    }
                }
            }
        }
        if kind == RetouchKind::Smudge {
            self.preview_restore = restore_tiles;
        }
        let rect = bounds.to_rect();
        target.include_content_bounds(rect);
        rect
    }

    fn stamp_dab(
        &mut self,
        position: (f32, f32),
        delta: (f32, f32),
        pressure: f32,
        base: &TileGrid,
        target: &mut TileGrid,
    ) -> Rect {
        self.dabs = self.dabs.saturating_add(1);
        if !self.unbounded && (self.width == 0 || self.height == 0) {
            return Rect::empty();
        }
        if !position.0.is_finite() || !position.1.is_finite() {
            return Rect::empty();
        }

        // Copie des réglages pour libérer l'emprunt mutable de l'accumulateur.
        let kind = self.settings.kind;
        let hardness = self.settings.hardness;
        let strength = self.settings.strength;
        let exposure = self.settings.exposure;
        let pressure_sensitivity = self.settings.pressure_sensitivity;
        let finger = self.settings.finger;
        let range = self.range;
        let warp_mode = self.warp_mode;
        let width = self.width;
        let height = self.height;
        let sample_all = self.settings.sample_all;
        let selection = self.selection.as_deref();

        let pressure_scale = 1.0 - pressure_sensitivity + pressure_sensitivity * pressure;
        let radius = self.settings.size * 0.5 * pressure_scale;
        if !radius.is_finite() || radius <= 0.0 {
            return Rect::empty();
        }

        let uses_strength = matches!(
            kind,
            RetouchKind::Saturate
                | RetouchKind::Sharpen
                | RetouchKind::Soften
                | RetouchKind::Smudge
                | RetouchKind::Warp
        );
        if uses_strength && strength <= 0.0 {
            return Rect::empty();
        }
        if matches!(kind, RetouchKind::Dodge | RetouchKind::Burn) && exposure <= 0.0 {
            return Rect::empty();
        }

        let params = DabParams {
            strength,
            radius,
            pressure_scale,
            delta,
            warp_mode,
        };
        if kind == RetouchKind::Warp {
            self.accumulate_warp(position, &params, width, height);
            return Rect::empty();
        }

        let clone_offset = self.effective_clone_offset(kind, position);
        let sampled_source = self.sample_source.as_deref();
        let analysis_base: &TileGrid = if sample_all {
            sampled_source.unwrap_or(base)
        } else {
            base
        };

        let half = radius;
        let x0 = clamp_coord((position.0 - half - 1.0).floor());
        let y0 = clamp_coord((position.1 - half - 1.0).floor());
        let x1 = clamp_coord((position.0 + half + 1.0).ceil());
        let y1 = clamp_coord((position.1 + half + 1.0).ceil());
        let bounding = Rect::new(x0, y0, x1 - x0, y1 - y0);
        let area = self.clip_to_canvas(bounding);
        if area.is_empty() {
            return Rect::empty();
        }

        let blur_kernel = if matches!(kind, RetouchKind::Sharpen | RetouchKind::Soften) {
            Some(self.blur_kernel.as_slice())
        } else {
            None
        };
        let has_blur = blur_kernel.is_some();
        if let Some(kernel) = blur_kernel {
            prepare_blur_scratch(
                &mut self.blur_scratch,
                base,
                area,
                kernel,
                kind == RetouchKind::Sharpen,
            );
        }

        // Pour l'étalement, lire la couleur courante au centre de la touche et
        // faire évoluer le tampon porté avant de déposer la touche.
        let smudge_carried = if kind == RetouchKind::Smudge {
            let updated = next_smudge_buffer(
                self.smudge_buffer,
                self.color,
                target,
                position,
                strength,
                finger,
            );
            self.smudge_buffer = Some(updated);
            Some(updated)
        } else {
            None
        };

        let first_column = area.x.div_euclid(TILE_SIZE as i32);
        let last_column = (area.right() - 1).div_euclid(TILE_SIZE as i32);
        let first_row = area.y.div_euclid(TILE_SIZE as i32);
        let last_row = (area.bottom() - 1).div_euclid(TILE_SIZE as i32);
        let mut bounds = DirtyBounds::default();
        let area_width = area.width as usize;
        let blur_scratch = &self.blur_scratch;
        let ctx = RetouchPixelContext {
            kind,
            strength,
            exposure,
            range,
        };

        for row in first_row..=last_row {
            for column in first_column..=last_column {
                let id = TileId::from_signed(column, row);
                let tile_rect = id.rect();
                let sub = area.intersection(&tile_rect);
                if sub.is_empty() {
                    continue;
                }
                let selection_tile = match selection {
                    Some(mask) => match mask.tile(id) {
                        Some(tile) => Some(tile.as_bytes()),
                        None => continue,
                    },
                    None => None,
                };
                let base_tile = base.tile(id).map(|tile| tile.as_bytes());
                let in_grid = target.allows_tile(id);
                let unique_tile = in_grid
                    && target
                        .tile(id)
                        .is_some_and(|tile| Arc::strong_count(tile) == 1);
                let old_target = if unique_tile {
                    None
                } else {
                    target.tile(id).cloned()
                };
                let mut direct_bytes = if unique_tile {
                    Some(
                        target
                            .tile_mut(id)
                            .expect("tuile dans la grille")
                            .as_bytes_mut(),
                    )
                } else {
                    None
                };
                let old_bytes = old_target.as_deref().map(|tile| tile.as_bytes());
                let clone_sources = if kind == RetouchKind::Clone {
                    Some(CloneSourceTiles::new(
                        analysis_base,
                        sub.x + clone_offset.0,
                        sub.y + clone_offset.1,
                    ))
                } else {
                    None
                };
                let writes = &mut self.writes;
                writes.clear();
                let mut tile_changed = false;
                {
                    let accum_tile = self
                        .accum
                        .entry(id)
                        .or_insert_with(|| vec![0.0f32; TILE_PIXELS]);
                    for y in sub.y..sub.bottom() {
                        let local_y = (y - tile_rect.y) as u32;
                        let py = y as f32 + 0.5 - position.1;
                        let row_index = (local_y * TILE_SIZE) as usize;
                        let row_offset = row_index * 4;
                        for x in sub.x..sub.right() {
                            let local_x = (x - tile_rect.x) as u32;
                            let index = row_index + local_x as usize;
                            let offset = row_offset + local_x as usize * 4;
                            let px = x as f32 + 0.5 - position.0;
                            let nx = px / radius;
                            let ny = py / radius;
                            let distance = (nx * nx + ny * ny).sqrt();
                            let coverage = falloff(distance, hardness);
                            if coverage <= 0.0 {
                                continue;
                            }
                            let selection_coverage = match selection_tile {
                                Some(mask) => {
                                    let value = mask[offset];
                                    if value == 0 {
                                        continue;
                                    }
                                    value as f32 * (1.0 / 255.0)
                                }
                                None => 1.0,
                            };
                            let candidate = (coverage * pressure_scale).clamp(0.0, 1.0);
                            if candidate <= 0.0 {
                                continue;
                            }
                            let previous = accum_tile[index];
                            let accumulated = if candidate > previous {
                                accum_tile[index] = candidate;
                                candidate
                            } else {
                                previous
                            };
                            // Couverture maximale du trait (pas d'accumulation
                            // multiple liée à la vitesse), multipliée par la
                            // sélection active.
                            let effective = (accumulated * selection_coverage).clamp(0.0, 1.0);

                            let base_pixel = match base_tile {
                                Some(bytes) => read_rgba(bytes, offset),
                                None => Rgba8::TRANSPARENT,
                            };
                            let current_pixel = if let Some(bytes) = direct_bytes.as_deref() {
                                read_rgba(bytes, offset)
                            } else if let Some(bytes) = old_bytes {
                                read_rgba(bytes, offset)
                            } else {
                                Rgba8::TRANSPARENT
                            };
                            let next_pixel = match kind {
                                RetouchKind::Smudge => match smudge_carried {
                                    Some(carried) => smudge_pixel(
                                        current_pixel,
                                        carried,
                                        &params,
                                        coverage,
                                        selection_coverage,
                                    ),
                                    None => current_pixel,
                                },
                                RetouchKind::Repair => current_pixel,
                                RetouchKind::Warp => base_pixel,
                                _ => {
                                    let clone_source = (kind == RetouchKind::Clone).then(|| {
                                        let source_x = x + clone_offset.0;
                                        let source_y = y + clone_offset.1;
                                        match &clone_sources {
                                            Some(cache) => cache.get(source_x, source_y),
                                            None => analysis_base.get(source_x, source_y),
                                        }
                                    });
                                    let blur = has_blur.then(|| {
                                        let blur_index = (y - area.y) as usize * area_width
                                            + (x - area.x) as usize;
                                        (blur_scratch, blur_index)
                                    });
                                    apply_retouch_pixel(
                                        ctx,
                                        base_pixel,
                                        effective,
                                        blur,
                                        clone_source,
                                    )
                                }
                            };
                            if next_pixel != current_pixel {
                                bounds.include(x, y);
                                tile_changed = true;
                                if let Some(bytes) = direct_bytes.as_deref_mut() {
                                    write_rgba(bytes, offset, next_pixel);
                                } else {
                                    writes.push((local_x, local_y, next_pixel));
                                }
                            }
                        }
                    }
                }
                if !unique_tile && tile_changed {
                    drop(old_target);
                    if let Some(tile) = target.tile_mut(id) {
                        let bytes = tile.as_bytes_mut();
                        for &(local_x, local_y, pixel) in writes.iter() {
                            let offset = ((local_y * TILE_SIZE + local_x) as usize) * 4;
                            write_rgba(bytes, offset, pixel);
                        }
                    }
                }
            }
        }
        let rect = bounds.to_rect();
        target.include_content_bounds(rect);
        rect
    }

    /// Accumule la contribution d'une touche au champ de déplacement du trait.
    fn accumulate_warp(
        &mut self,
        position: (f32, f32),
        params: &DabParams,
        width: u32,
        height: u32,
    ) {
        if params.strength <= 0.0 || params.radius <= 0.0 {
            return;
        }
        let half = params.radius;
        let x0 = clamp_coord((position.0 - half - 1.0).floor());
        let y0 = clamp_coord((position.1 - half - 1.0).floor());
        let x1 = clamp_coord((position.0 + half + 1.0).ceil());
        let y1 = clamp_coord((position.1 + half + 1.0).ceil());
        let bounding = Rect::new(x0, y0, x1 - x0, y1 - y0);
        let area = if self.unbounded {
            bounding
        } else {
            bounding.intersection(&Rect::from_size(width, height))
        };
        if area.is_empty() {
            return;
        }
        let first_column = area.x.div_euclid(TILE_SIZE as i32);
        let last_column = (area.right() - 1).div_euclid(TILE_SIZE as i32);
        let first_row = area.y.div_euclid(TILE_SIZE as i32);
        let last_row = (area.bottom() - 1).div_euclid(TILE_SIZE as i32);
        let mut changed = false;
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                let id = TileId::from_signed(column, row);
                let tile_rect = id.rect();
                let sub = area.intersection(&tile_rect);
                if sub.is_empty() {
                    continue;
                }
                for y in sub.y..sub.bottom() {
                    let local_y = (y - tile_rect.y) as u32;
                    let py = y as f32 + 0.5 - position.1;
                    for x in sub.x..sub.right() {
                        let local_x = (x - tile_rect.x) as u32;
                        let px = x as f32 + 0.5 - position.0;
                        let distance = (px * px + py * py).sqrt() / params.radius;
                        if !distance.is_finite() || distance >= 1.0 {
                            continue;
                        }
                        let soft = 1.0 - smoothstep(0.0, 1.0, distance);
                        let weight = soft * soft;
                        let wp = (params.strength * weight).clamp(0.0, 1.0);
                        if wp <= 0.0 {
                            continue;
                        }
                        let (dx, dy) = match params.warp_mode {
                            WarpMode::Push => (params.delta.0 * wp, params.delta.1 * wp),
                            WarpMode::Pull => (-params.delta.0 * wp, -params.delta.1 * wp),
                            WarpMode::Contract => (-px * 0.5 * wp, -py * 0.5 * wp),
                            WarpMode::Expand => (px * 0.5 * wp, py * 0.5 * wp),
                            WarpMode::Turn => {
                                let angle = if params.delta.0.abs() > 1.0e-3 {
                                    params.delta.0.signum() * std::f32::consts::FRAC_PI_2 * wp
                                } else {
                                    std::f32::consts::FRAC_PI_2 * wp
                                };
                                let (sin, cos) = angle.sin_cos();
                                let rotated_x = px * cos - py * sin;
                                let rotated_y = px * sin + py * cos;
                                (rotated_x - px, rotated_y - py)
                            }
                        };
                        if !dx.is_finite() || !dy.is_finite() || (dx == 0.0 && dy == 0.0) {
                            continue;
                        }
                        self.warp_field.add(id, local_x, local_y, dx, dy);
                        changed = true;
                        min_x = min_x.min(x);
                        max_x = max_x.max(x);
                        min_y = min_y.min(y);
                        max_y = max_y.max(y);
                    }
                }
            }
        }
        if changed {
            let rect = Rect::new(min_x, min_y, max_x - min_x + 1, max_y - min_y + 1);
            self.warp_bounds = Some(match self.warp_bounds {
                Some(previous) => previous.union(&rect),
                None => rect,
            });
        }
    }

    /// Applique le champ de déplacement accumulé au calque cible à partir de
    /// la base immuable (mapping inverse à point fixe, échantillonnage
    /// bilinéaire prémultiplié).
    fn apply_warp_field(&mut self, base: &TileGrid, target: &mut TileGrid) -> Rect {
        let Some(footprint) = self.warp_bounds else {
            return Rect::empty();
        };
        if self.warp_field.is_empty() {
            return Rect::empty();
        }
        let max_norm = self.warp_field.max_norm();
        if !max_norm.is_finite() || max_norm <= 0.0 {
            self.warp_field = WarpField::default();
            self.warp_bounds = None;
            return Rect::empty();
        }
        let pad = max_norm.ceil().clamp(0.0, COORD_LIMIT) as i32;
        let expanded = Rect::new(
            footprint.x.saturating_sub(pad),
            footprint.y.saturating_sub(pad),
            footprint.width.saturating_add(pad.saturating_mul(2)),
            footprint.height.saturating_add(pad.saturating_mul(2)),
        );
        let area = self.clip_to_canvas(expanded);
        if area.is_empty() {
            self.warp_field = WarpField::default();
            self.warp_bounds = None;
            return Rect::empty();
        }
        let selection = self.selection.clone();
        let first_column = area.x.div_euclid(TILE_SIZE as i32);
        let last_column = (area.right() - 1).div_euclid(TILE_SIZE as i32);
        let first_row = area.y.div_euclid(TILE_SIZE as i32);
        let last_row = (area.bottom() - 1).div_euclid(TILE_SIZE as i32);
        let mut bounds = DirtyBounds::default();
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                let id = TileId::from_signed(column, row);
                let tile_rect = id.rect();
                let sub = area.intersection(&tile_rect);
                if sub.is_empty() {
                    continue;
                }
                let selection_tile = match &selection {
                    Some(mask) => match mask.tile(id) {
                        Some(tile) => Some(tile.clone()),
                        None => continue,
                    },
                    None => None,
                };
                let old_target = target.tile(id).cloned();
                let mut writes: Vec<(u32, u32, Rgba8)> = Vec::new();
                for y in sub.y..sub.bottom() {
                    let local_y = (y - tile_rect.y) as u32;
                    for x in sub.x..sub.right() {
                        let local_x = (x - tile_rect.x) as u32;
                        let selection_coverage = match &selection_tile {
                            Some(mask) => {
                                let value = mask.get(local_x, local_y).r;
                                if value == 0 {
                                    continue;
                                }
                                value as f32 * (1.0 / 255.0)
                            }
                            None => 1.0,
                        };
                        let qx = x as f32 + 0.5;
                        let qy = y as f32 + 0.5;
                        let mut px = qx;
                        let mut py = qy;
                        let mut finite = true;
                        for _ in 0..WARP_ITERATIONS {
                            let displacement = self.warp_field.sample(px, py);
                            px = qx - displacement[0];
                            py = qy - displacement[1];
                            if !px.is_finite() || !py.is_finite() {
                                finite = false;
                                break;
                            }
                        }
                        let base_pixel = base.get(x, y);
                        let sampled_lin = if finite {
                            sample_grid_linear(base, px, py, false)
                        } else {
                            LinRgba::TRANSPARENT
                        };
                        let next_pixel = if selection_coverage >= 1.0 {
                            if finite && (px - qx).abs() <= 1.0e-6 && (py - qy).abs() <= 1.0e-6 {
                                base_pixel
                            } else {
                                Rgba8::from_linear_premultiplied(sampled_lin)
                            }
                        } else {
                            let dst = base_pixel.to_linear_premultiplied();
                            let blended = dst.lerp(sampled_lin, selection_coverage);
                            Rgba8::from_linear_premultiplied(blended)
                        };
                        let current_pixel = match &old_target {
                            Some(tile) => tile.get(local_x, local_y),
                            None => Rgba8::TRANSPARENT,
                        };
                        if next_pixel != current_pixel {
                            writes.push((local_x, local_y, next_pixel));
                            bounds.include(x, y);
                        }
                    }
                }
                if !writes.is_empty() {
                    if let Some(tile) = target.tile_mut(id) {
                        for (local_x, local_y, pixel) in writes {
                            tile.set(local_x, local_y, pixel);
                        }
                    }
                }
            }
        }
        self.warp_field = WarpField::default();
        self.warp_bounds = None;
        let rect = bounds.to_rect();
        target.include_content_bounds(rect);
        rect
    }

    /// Applique la réparation PatchMatch de tout le geste à la fin de celui-ci.
    ///
    /// Le masque `M` est l'union des touches accumulées ; la ROI est la boîte
    /// englobante élargie de la marge de contexte. Seules les tuiles du calque
    /// actif intersectant `M ∩ sélection` sont écrites.
    fn apply_repair(&mut self, base: &TileGrid, target: &mut TileGrid) -> Rect {
        self.repair_skipped = false;
        let width = self.width;
        let height = self.height;
        if (!self.unbounded && (width == 0 || height == 0)) || self.accum.is_empty() {
            return Rect::empty();
        }

        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;
        let limit_x = width as i32;
        let limit_y = height as i32;
        for (id, tile) in &self.accum {
            let tile_x = id.rect().x;
            let tile_y = id.rect().y;
            for (index, &value) in tile.iter().enumerate() {
                if value <= REPAIR_MASK_EPS {
                    continue;
                }
                let local_x = (index % TILE_SIZE as usize) as i32;
                let local_y = (index / TILE_SIZE as usize) as i32;
                let x = tile_x + local_x;
                let y = tile_y + local_y;
                if !self.unbounded && (x < 0 || y < 0 || x >= limit_x || y >= limit_y) {
                    continue;
                }
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
        if min_x > max_x || min_y > max_y {
            return Rect::empty();
        }

        let bbox_w = max_x - min_x + 1;
        let bbox_h = max_y - min_y + 1;
        let mode = parse_repair_mode(&self.settings.repair_mode);
        let base_margin = ((bbox_w.max(bbox_h) as f32 * 0.5).ceil()).clamp(32.0, 128.0);
        let margin = match mode {
            RepairMode::Object => (base_margin * 1.5).ceil().min(192.0),
            RepairMode::Standard | RepairMode::Heal => base_margin,
        } as i32;
        let roi_x0 = if self.unbounded {
            min_x - margin
        } else {
            (min_x - margin).max(0)
        };
        let roi_y0 = if self.unbounded {
            min_y - margin
        } else {
            (min_y - margin).max(0)
        };
        let roi_x1 = if self.unbounded {
            max_x + 1 + margin
        } else {
            (max_x + 1 + margin).min(limit_x)
        };
        let roi_y1 = if self.unbounded {
            max_y + 1 + margin
        } else {
            (max_y + 1 + margin).min(limit_y)
        };
        if roi_x1 <= roi_x0 || roi_y1 <= roi_y0 {
            return Rect::empty();
        }
        let rw = (roi_x1 - roi_x0) as usize;
        let rh = (roi_y1 - roi_y0) as usize;
        if (rw as u64).saturating_mul(rh as u64) > REPAIR_MAX_PIXELS {
            self.repair_skipped = true;
            return Rect::empty();
        }
        let n = rw * rh;

        let mut mask = vec![false; n];
        for (id, tile) in &self.accum {
            let tile_rect = id.rect();
            let tile_x = tile_rect.x;
            let tile_y = tile_rect.y;
            let x0 = tile_rect.x.max(roi_x0);
            let y0 = tile_rect.y.max(roi_y0);
            let x1 = tile_rect.right().min(roi_x1);
            let y1 = tile_rect.bottom().min(roi_y1);
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            for y in y0..y1 {
                let local_y = (y - tile_y) as usize;
                let row = y - roi_y0;
                for x in x0..x1 {
                    let local_x = (x - tile_x) as usize;
                    let value = tile[local_y * TILE_SIZE as usize + local_x];
                    if value > REPAIR_MASK_EPS {
                        mask[row as usize * rw + (x - roi_x0) as usize] = true;
                    }
                }
            }
        }
        if !mask.iter().any(|&v| v) {
            return Rect::empty();
        }

        let sample_source = self.sample_source.clone();
        let analysis: &TileGrid = if self.settings.sample_all {
            sample_source.as_deref().unwrap_or(base)
        } else {
            base
        };
        let mut col_src = vec![[0.0f32; 3]; n];
        let mut alpha = vec![0.0f32; n];
        for ly in 0..rh {
            let gy = roi_y0 + ly as i32;
            for lx in 0..rw {
                let gx = roi_x0 + lx as i32;
                let pixel = analysis.get(gx, gy);
                let idx = ly * rw + lx;
                col_src[idx] = linear_rgb(pixel);
                alpha[idx] = pixel.a as f32 * (1.0 / 255.0);
            }
        }

        let stride = rw + 1;
        let mut prefix = vec![0u32; (rw + 1) * (rh + 1)];
        for y in 0..rh {
            let mut row_sum = 0u32;
            for x in 0..rw {
                row_sum += mask[y * rw + x] as u32;
                prefix[(y + 1) * stride + x + 1] = prefix[y * stride + x + 1] + row_sum;
            }
        }
        let radius = REPAIR_PATCH_RADIUS;
        let mut valid_source = vec![false; n];
        let mut active = vec![false; n];
        let mut first_valid: Option<(i32, i32)> = None;
        let patch_ok = rw as i32 > radius * 2 && rh as i32 > radius * 2;
        for y in 0..rh as i32 {
            for x in 0..rw as i32 {
                let count = patch_mask_count(&prefix, stride, x, y, radius, rw as i32, rh as i32);
                let idx = y as usize * rw + x as usize;
                if count > 0 {
                    active[idx] = true;
                }
                if patch_ok
                    && x >= radius
                    && y >= radius
                    && x < rw as i32 - radius
                    && y < rh as i32 - radius
                    && count == 0
                    && alpha[idx] > 0.0
                {
                    valid_source[idx] = true;
                    if first_valid.is_none() {
                        first_valid = Some((x, y));
                    }
                }
            }
        }
        let Some(first_valid) = first_valid else {
            return Rect::empty();
        };

        let (feature, low_frequency) = match mode {
            RepairMode::Heal => {
                let blur = normalized_gaussian_blur_rgb(
                    &col_src,
                    &alpha,
                    &mask,
                    rw,
                    rh,
                    REPAIR_HEAL_SIGMA,
                );
                let mut high = vec![[0.0f32; 3]; n];
                for idx in 0..n {
                    if !mask[idx] {
                        high[idx] = [
                            col_src[idx][0] - blur[idx][0],
                            col_src[idx][1] - blur[idx][1],
                            col_src[idx][2] - blur[idx][2],
                        ];
                    }
                }
                let iterations = ((bbox_w.max(bbox_h) * 8).clamp(16, 64)) as usize;
                let lf = harmonic_low_frequency(&blur, &mask, rw, rh, iterations);
                (high, Some(lf))
            }
            RepairMode::Object | RepairMode::Standard => (col_src.clone(), None),
        };
        let mask_distance = if mode == RepairMode::Object {
            Some(mask_distance_transform(&mask, rw, rh))
        } else {
            None
        };
        let search_radius = bbox_w.max(bbox_h).clamp(1, 256);
        let inpainted = patchmatch_inpaint(
            &feature,
            &alpha,
            &mask,
            &valid_source,
            &active,
            rw,
            rh,
            radius,
            search_radius,
            first_valid,
            mask_distance.as_deref(),
        );

        let mut bounds = DirtyBounds::default();
        let mut any_written = false;
        for ly in 0..rh {
            let gy = roi_y0 + ly as i32;
            for lx in 0..rw {
                let idx = ly * rw + lx;
                if !mask[idx] || !inpainted.valid[idx] {
                    continue;
                }
                let gx = roi_x0 + lx as i32;
                let dest_base = base.get(gx, gy);
                if dest_base.a == 0 {
                    continue;
                }
                let selection_coverage = match &self.selection {
                    Some(selection) => {
                        let value = selection.get(gx, gy).r;
                        if value == 0 {
                            continue;
                        }
                        value as f32 * (1.0 / 255.0)
                    }
                    None => 1.0,
                };
                let mut fill = inpainted.colors[idx];
                if let Some(lf) = &low_frequency {
                    for channel in 0..3 {
                        fill[channel] = (lf[idx][channel] + fill[channel]).clamp(0.0, 1.0);
                    }
                } else {
                    for channel in &mut fill {
                        *channel = channel.clamp(0.0, 1.0);
                    }
                }
                let dst_linear = linear_rgb(dest_base);
                let mixed = if selection_coverage >= 1.0 {
                    fill
                } else {
                    [
                        dst_linear[0] + (fill[0] - dst_linear[0]) * selection_coverage,
                        dst_linear[1] + (fill[1] - dst_linear[1]) * selection_coverage,
                        dst_linear[2] + (fill[2] - dst_linear[2]) * selection_coverage,
                    ]
                };
                let next_pixel = Rgba8::new(
                    linear_to_srgb_u8(mixed[0]),
                    linear_to_srgb_u8(mixed[1]),
                    linear_to_srgb_u8(mixed[2]),
                    dest_base.a,
                );
                let current = target.get(gx, gy);
                if next_pixel != current {
                    let id = TileId::of_pixel_signed(gx, gy);
                    let (local_x, local_y) = TileId::local_pixel(gx, gy);
                    if let Some(tile) = target.tile_mut(id) {
                        tile.set(local_x, local_y, next_pixel);
                    }
                    bounds.include(gx, gy);
                    any_written = true;
                }
            }
        }
        if any_written {
            let rect = bounds.to_rect();
            target.include_content_bounds(rect);
            rect
        } else {
            Rect::empty()
        }
    }
}

/// Couverture radiale pour une distance normalisée `d` (`1` au bord du rayon).
fn falloff(distance: f32, hardness: f32) -> f32 {
    if !distance.is_finite() {
        return 0.0;
    }
    if distance <= hardness {
        return 1.0;
    }
    if distance >= 1.0 {
        return 0.0;
    }
    let span = 1.0 - hardness;
    if span <= 1.0e-6 {
        return 0.0;
    }
    let t = ((distance - hardness) / span).clamp(0.0, 1.0);
    let smooth = t * t * (3.0 - 2.0 * t);
    1.0 - smooth
}

/// Rampe cubique douce entre `edge0` et `edge1`.
fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    if edge1 <= edge0 {
        return if value >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Canaux linéaires (sRGB décodé) d'un pixel opaque ou à alpha partiel.
fn linear_rgb(pixel: Rgba8) -> [f32; 3] {
    [
        srgb_u8_to_linear(pixel.r),
        srgb_u8_to_linear(pixel.g),
        srgb_u8_to_linear(pixel.b),
    ]
}

/// Luminance linéaire Rec. 709 d'un pixel.
fn linear_luma(pixel: Rgba8) -> f32 {
    let rgb = linear_rgb(pixel);
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

/// Poids d'appartenance d'un pixel à l'intervalle de luminance ciblé
/// (masques quadratiques linéaires, évalués sur `Y` avant opération).
fn range_weight(range: ToneRange, pixel: Rgba8) -> f32 {
    if pixel.a == 0 {
        return 0.0;
    }
    let y = linear_luma(pixel).clamp(0.0, 1.0);
    match range {
        ToneRange::Shadows => (1.0 - y) * (1.0 - y),
        ToneRange::Midtones => 4.0 * y * (1.0 - y),
        ToneRange::Highlights => y * y,
    }
    .clamp(0.0, 1.0)
}

/// Esquive ou brûlage : exposition linéaire locale (`±E` EV), alpha préservé.
fn exposure_pixel(pixel: Rgba8, ev: f32, dodge: bool) -> Rgba8 {
    if pixel.a == 0 || !ev.is_finite() || ev <= 0.0 {
        return pixel;
    }
    let ev = ev.clamp(0.0, 2.0);
    let gain = 2.0f32.powf(if dodge { ev } else { -ev });
    let adjust = |value: u8| -> u8 { linear_to_srgb_u8(srgb_u8_to_linear(value) * gain) };
    Rgba8::new(adjust(pixel.r), adjust(pixel.g), adjust(pixel.b), pixel.a)
}

/// Saturation locale : étirement du chroma linéaire autour de `Y`.
fn saturate_pixel(pixel: Rgba8, t: f32) -> Rgba8 {
    if pixel.a == 0 || !t.is_finite() || t <= 0.0 {
        return pixel;
    }
    if pixel.r == pixel.g && pixel.g == pixel.b {
        return pixel;
    }
    let t = t.clamp(0.0, 1.0);
    let rgb = linear_rgb(pixel);
    let y = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    let factor = 1.0 + t;
    let mix = |channel: f32| -> u8 { linear_to_srgb_u8(y + (channel - y) * factor) };
    Rgba8::new(mix(rgb[0]), mix(rgb[1]), mix(rgb[2]), pixel.a)
}

/// Écart-type du flou local pour netteté/adoucissement.
fn clamp_blur_sigma(size: f32) -> f32 {
    (size / 12.0).clamp(0.6, 4.0)
}

/// Noyau gaussien normalisé tronqué à `⌈3σ⌉`.
fn gaussian_kernel(sigma: f32) -> Vec<f32> {
    let sigma = sigma.clamp(0.6, 4.0);
    let radius = (3.0 * sigma).ceil() as i32;
    let mut kernel = Vec::with_capacity((radius * 2 + 1) as usize);
    let mut sum = 0.0f32;
    for offset in -radius..=radius {
        let weight = (-(offset as f32 * offset as f32) / (2.0 * sigma * sigma)).exp();
        kernel.push(weight);
        sum += weight;
    }
    if sum > 0.0 {
        for weight in &mut kernel {
            *weight /= sum;
        }
    }
    kernel
}

/// Prépare le flou gaussien séparable et les bornes min/max 3×3 pour la zone
/// d'une touche, à partir de la base immuable avec bords clampés.
fn prepare_blur_scratch(
    scratch: &mut BlurScratch,
    base: &TileGrid,
    area: Rect,
    kernel: &[f32],
    with_minmax: bool,
) {
    let area_width = area.width as usize;
    let area_height = area.height as usize;
    if area_width == 0 || area_height == 0 || kernel.is_empty() {
        return;
    }
    let radius = kernel.len() / 2;
    let source_width = area_width + 2 * radius;
    let source_height = area_height + 2 * radius;
    let unbounded = base.is_unbounded();
    let canvas_width = base.width() as i32;
    let canvas_height = base.height() as i32;
    if !unbounded && (canvas_width <= 0 || canvas_height <= 0) {
        return;
    }
    scratch
        .source
        .resize(source_width * source_height, [0.0; 3]);
    for iy in 0..source_height {
        let raw_y = area.y - radius as i32 + iy as i32;
        let sy = if unbounded {
            raw_y
        } else {
            raw_y.clamp(0, canvas_height - 1)
        };
        let row = iy * source_width;
        for ix in 0..source_width {
            let raw_x = area.x - radius as i32 + ix as i32;
            let sx = if unbounded {
                raw_x
            } else {
                raw_x.clamp(0, canvas_width - 1)
            };
            scratch.source[row + ix] = linear_rgb(base.get(sx, sy));
        }
    }
    scratch
        .horizontal
        .resize(area_width * source_height, [0.0; 3]);
    for iy in 0..source_height {
        let source_row = iy * source_width;
        let horizontal_row = iy * area_width;
        for ix in 0..area_width {
            let mut sum = [0.0f32; 3];
            for (offset, &weight) in kernel.iter().enumerate() {
                if weight <= 0.0 {
                    continue;
                }
                let sample = scratch.source[source_row + ix + offset];
                sum[0] += sample[0] * weight;
                sum[1] += sample[1] * weight;
                sum[2] += sample[2] * weight;
            }
            scratch.horizontal[horizontal_row + ix] = sum;
        }
    }
    scratch.blurred.resize(area_width * area_height, [0.0; 3]);
    for iy in 0..area_height {
        for ix in 0..area_width {
            let mut out = [0.0f32; 3];
            for (offset, &weight) in kernel.iter().enumerate() {
                if weight <= 0.0 {
                    continue;
                }
                let sample = scratch.horizontal[(iy + offset) * area_width + ix];
                out[0] += sample[0] * weight;
                out[1] += sample[1] * weight;
                out[2] += sample[2] * weight;
            }
            scratch.blurred[iy * area_width + ix] = out;
        }
    }
    if with_minmax {
        scratch.min.resize(area_width * area_height, [0.0; 3]);
        scratch.max.resize(area_width * area_height, [0.0; 3]);
        for iy in 0..area_height {
            let center_y = iy + radius;
            for ix in 0..area_width {
                let center_x = ix + radius;
                let mut min = [1.0f32; 3];
                let mut max = [0.0f32; 3];
                for dy in -1isize..=1 {
                    let sy = (center_y as isize + dy) as usize;
                    let row = sy * source_width;
                    for dx in -1isize..=1 {
                        let sx = (center_x as isize + dx) as usize;
                        let sample = scratch.source[row + sx];
                        for channel in 0..3 {
                            let value = sample[channel].clamp(0.0, 1.0);
                            min[channel] = min[channel].min(value);
                            max[channel] = max[channel].max(value);
                        }
                    }
                }
                let index = iy * area_width + ix;
                scratch.min[index] = min;
                scratch.max[index] = max;
            }
        }
    }
}

/// Applique netteté ou adoucissement à partir du flou précalculé.
fn apply_blur_retouch(
    kind: RetouchKind,
    center: Rgba8,
    t: f32,
    scratch: &BlurScratch,
    index: usize,
) -> Rgba8 {
    if center.a == 0 || !t.is_finite() || t <= 0.0 {
        return center;
    }
    if index >= scratch.blurred.len() {
        return center;
    }
    let t = t.clamp(0.0, 1.0);
    let center_lin = linear_rgb(center);
    let blurred = scratch.blurred[index];
    let mut out = [0u8; 3];
    match kind {
        RetouchKind::Sharpen => {
            if index >= scratch.min.len() || index >= scratch.max.len() {
                return center;
            }
            let min = scratch.min[index];
            let max = scratch.max[index];
            for channel in 0..3 {
                let detail = center_lin[channel] - blurred[channel];
                let value = (center_lin[channel] + t * detail).clamp(min[channel], max[channel]);
                out[channel] = linear_to_srgb_u8(value);
            }
        }
        RetouchKind::Soften => {
            for channel in 0..3 {
                let value = center_lin[channel] + (blurred[channel] - center_lin[channel]) * t;
                out[channel] = linear_to_srgb_u8(value);
            }
        }
        _ => return center,
    }
    Rgba8::new(out[0], out[1], out[2], center.a)
}

/// Calcule le pixel committé d'une touche photométrique ou de clonage à
/// partir du pixel de base et de la couverture effective (max × sélection).
///
/// Utilisé par l'aperçu vivant et sa restauration ; les formules sont
/// strictement celles de [`RetouchStroke::stamp_dab`].
fn apply_retouch_pixel(
    ctx: RetouchPixelContext,
    base_pixel: Rgba8,
    effective: f32,
    blur: Option<(&BlurScratch, usize)>,
    clone_source: Option<Rgba8>,
) -> Rgba8 {
    match ctx.kind {
        RetouchKind::Dodge | RetouchKind::Burn => {
            let gate = range_weight(ctx.range, base_pixel);
            let ev = (2.0 * ctx.exposure * effective * gate).clamp(0.0, 2.0);
            exposure_pixel(base_pixel, ev, ctx.kind == RetouchKind::Dodge)
        }
        RetouchKind::Saturate => {
            let t = (effective * ctx.strength).clamp(0.0, 1.0);
            saturate_pixel(base_pixel, t)
        }
        RetouchKind::Sharpen | RetouchKind::Soften => {
            let t = (effective * ctx.strength).clamp(0.0, 1.0);
            match blur {
                Some((scratch, index)) => {
                    apply_blur_retouch(ctx.kind, base_pixel, t, scratch, index)
                }
                None => base_pixel,
            }
        }
        RetouchKind::Clone => match clone_source {
            Some(source) => clone_pixel(base_pixel, source, effective),
            None => base_pixel,
        },
        RetouchKind::Repair | RetouchKind::Smudge | RetouchKind::Warp => base_pixel,
    }
}

/// Cache des tuiles source d'une touche de clonage (au plus 2×2 tuiles).
struct CloneSourceTiles<'a> {
    grid: &'a TileGrid,
    base_column: i32,
    base_row: i32,
    tiles: [Option<&'a [u8]>; 4],
}

impl<'a> CloneSourceTiles<'a> {
    fn new(grid: &'a TileGrid, origin_x: i32, origin_y: i32) -> Self {
        let size = TILE_SIZE as i32;
        let base_column = origin_x.div_euclid(size);
        let base_row = origin_y.div_euclid(size);
        let mut tiles = [None; 4];
        for row_offset in 0..2 {
            for column_offset in 0..2 {
                let column = base_column + column_offset;
                let row = base_row + row_offset;
                let id = TileId::from_signed(column, row);
                if grid.allows_tile(id) {
                    tiles[(row_offset * 2 + column_offset) as usize] =
                        grid.tile(id).map(|tile| tile.as_bytes());
                }
            }
        }
        Self {
            grid,
            base_column,
            base_row,
            tiles,
        }
    }

    fn get(&self, x: i32, y: i32) -> Rgba8 {
        if !self.grid.is_unbounded()
            && (x < 0 || y < 0 || x >= self.grid.width() as i32 || y >= self.grid.height() as i32)
        {
            return Rgba8::TRANSPARENT;
        }
        let column = x.div_euclid(TILE_SIZE as i32) - self.base_column;
        let row = y.div_euclid(TILE_SIZE as i32) - self.base_row;
        if !(0..2).contains(&column) || !(0..2).contains(&row) {
            return self.grid.get(x, y);
        }
        match self.tiles[(row * 2 + column) as usize] {
            Some(bytes) => {
                let (local_x, local_y) = TileId::local_pixel(x, y);
                let offset = ((local_y * TILE_SIZE + local_x) as usize) * 4;
                read_rgba(bytes, offset)
            }
            None => Rgba8::TRANSPARENT,
        }
    }
}

/// Clonage : copie la source au décalage stable en prémultiplié, couleur et
/// alpha mis à jour par la couverture `t`. Une source transparente est ignorée.
/// `source_grid` peut être le calque actif ou le composite visible (`sample_all`).
fn clone_pixel(pixel: Rgba8, source: Rgba8, t: f32) -> Rgba8 {
    if !t.is_finite() || t <= 0.0 {
        return pixel;
    }
    if source.a == 0 {
        return pixel;
    }
    let t = t.clamp(0.0, 1.0);
    let dst = pixel.to_linear_premultiplied();
    let src = source.to_linear_premultiplied();
    let blended = LinRgba {
        r: dst.r + (src.r - dst.r) * t,
        g: dst.g + (src.g - dst.g) * t,
        b: dst.b + (src.b - dst.b) * t,
        a: dst.a + (src.a - dst.a) * t,
    };
    Rgba8::from_linear_premultiplied(blended)
}

/// Fait évoluer le tampon porté d'une touche d'étalement à partir de la cible.
fn next_smudge_buffer(
    previous: Option<LinRgba>,
    color: Rgba8,
    target: &TileGrid,
    position: (f32, f32),
    strength: f32,
    finger: bool,
) -> LinRgba {
    let sampled = sample_grid_linear(target, position.0, position.1, true);
    let kappa = if finger { 0.25 } else { 0.5 } * strength;
    let initial = previous.unwrap_or_else(|| {
        if finger {
            color.to_linear_premultiplied()
        } else {
            sampled
        }
    });
    initial.lerp(sampled, kappa.clamp(0.0, 1.0))
}

/// Échantillonnage bilinéaire linéaire prémultiplié (centres à `x + 0.5`).
///
/// Si `clamp_edges` est vrai, les coordonnées sont bornées au canevas ; sinon
/// toute lecture hors document vaut transparent (utilisé par la déformation).
fn sample_grid_linear(grid: &TileGrid, coord_x: f32, coord_y: f32, clamp_edges: bool) -> LinRgba {
    let width = grid.width();
    let height = grid.height();
    let unbounded = grid.is_unbounded();
    if (!unbounded && (width == 0 || height == 0)) || !coord_x.is_finite() || !coord_y.is_finite() {
        return LinRgba::TRANSPARENT;
    }
    let max_x = width as f32 - 1.0;
    let max_y = height as f32 - 1.0;
    let clamp = clamp_edges && !unbounded;
    let (sx, sy) = if clamp {
        (
            (coord_x - 0.5).clamp(0.0, max_x),
            (coord_y - 0.5).clamp(0.0, max_y),
        )
    } else {
        (coord_x - 0.5, coord_y - 0.5)
    };
    let x0 = sx.floor() as i32;
    let y0 = sy.floor() as i32;
    let x1 = if clamp {
        x0.saturating_add(1).min(width as i32 - 1)
    } else {
        x0.saturating_add(1)
    };
    let y1 = if clamp {
        y0.saturating_add(1).min(height as i32 - 1)
    } else {
        y0.saturating_add(1)
    };
    let fx = (sx - x0 as f32).clamp(0.0, 1.0);
    let fy = (sy - y0 as f32).clamp(0.0, 1.0);
    let samples = [
        (grid.get(x0, y0), (1.0 - fx) * (1.0 - fy)),
        (grid.get(x1, y0), fx * (1.0 - fy)),
        (grid.get(x0, y1), (1.0 - fx) * fy),
        (grid.get(x1, y1), fx * fy),
    ];
    let mut out = LinRgba::TRANSPARENT;
    for (pixel, weight) in samples {
        if weight <= 0.0 {
            continue;
        }
        let linear = pixel.to_linear_premultiplied();
        out.r += linear.r * weight;
        out.g += linear.g * weight;
        out.b += linear.b * weight;
        out.a += linear.a * weight;
    }
    out
}

/// Étalement : dépose le tampon porté prémultiplié avec la couverture de la
/// touche (la sélection limite la destination).
fn smudge_pixel(
    current: Rgba8,
    carried: LinRgba,
    params: &DabParams,
    coverage: f32,
    selection: f32,
) -> Rgba8 {
    if params.strength <= 0.0 || coverage <= 0.0 || selection <= 0.0 {
        return current;
    }
    let weight = (params.strength * coverage * selection * params.pressure_scale).clamp(0.0, 1.0);
    if weight <= 0.0 {
        return current;
    }
    let dst = current.to_linear_premultiplied();
    Rgba8::from_linear_premultiplied(dst.lerp(carried, weight))
}

/// Décalage de clonage stable choisi depuis la position initiale du trait.
fn compute_clone_offset(
    unbounded: bool,
    width: u32,
    height: u32,
    size: f32,
    position: (f32, f32),
) -> (i32, i32) {
    let distance = size.round().clamp(8.0, 1.0e6) as i32;
    if unbounded {
        return (distance, 0);
    }
    if width == 0 || height == 0 {
        return (0, 0);
    }
    let px = position.0.floor() as i32;
    let py = position.1.floor() as i32;
    let candidates = [(distance, 0), (-distance, 0), (0, distance), (0, -distance)];
    for (ox, oy) in candidates {
        let sx = px + ox;
        let sy = py + oy;
        if sx >= 0 && sy >= 0 && sx < width as i32 && sy < height as i32 {
            return (ox, oy);
        }
    }
    (distance, 0)
}

/// Décalage entier destination → source dérivé d'un point source explicite.
///
/// Échantillonnage au plus proche voisin avec arrondi déterministe
/// `floor(x + 0.5)` conformément à la spécification RTC-02.
fn clone_offset_from_point(source_x: f32, source_y: f32, destination: (f32, f32)) -> (i32, i32) {
    let dx = if source_x.is_finite() && destination.0.is_finite() {
        (source_x - destination.0 + 0.5)
            .floor()
            .clamp(-1.0e7, 1.0e7) as i32
    } else {
        0
    };
    let dy = if source_y.is_finite() && destination.1.is_finite() {
        (source_y - destination.1 + 0.5)
            .floor()
            .clamp(-1.0e7, 1.0e7) as i32
    } else {
        0
    };
    (dx, dy)
}

/// Libellé de mode de réparation → énumération (tolérant casse/accents).
fn parse_repair_mode(label: &str) -> RepairMode {
    let normalized = label.trim().to_lowercase();
    if normalized.contains("objet") || normalized.contains("object") {
        RepairMode::Object
    } else if normalized.contains("correct") || normalized.contains("heal") {
        RepairMode::Heal
    } else {
        RepairMode::Standard
    }
}

/// Hachage entier stable splitmix64 (aucun état global, aucune horloge).
fn splitmix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Hachage déterministe d'une coordonnée, d'un niveau et d'un index.
fn hash_coords(x: i32, y: i32, level: u32, index: u64) -> u64 {
    let h = (x as i64 as u64).wrapping_mul(0x9E37_79B1_85EB_CA87)
        ^ (y as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (level as u64).wrapping_mul(0x1656_67B1_9E37_79F9)
        ^ index.wrapping_mul(0x85EB_CA77_C2B2_AE63);
    splitmix64(h)
}

/// Somme des pixels masqués dans le rectangle `[x-r, x+r] × [y-r, y+r]` borné.
fn patch_mask_count(
    prefix: &[u32],
    stride: usize,
    x: i32,
    y: i32,
    radius: i32,
    rw: i32,
    rh: i32,
) -> u32 {
    let x0 = (x - radius).max(0);
    let y0 = (y - radius).max(0);
    let x1 = (x + radius + 1).min(rw);
    let y1 = (y + radius + 1).min(rh);
    if x1 <= x0 || y1 <= y0 {
        return 0;
    }
    let at = |px: i32, py: i32| -> u32 { prefix[py as usize * stride + px as usize] };
    at(x1, y1) + at(x0, y0) - at(x1, y0) - at(x0, y1)
}

/// Résultat du remplissage PatchMatch pour la ROI.
struct InpaintResult {
    colors: Vec<[f32; 3]>,
    valid: Vec<bool>,
}

/// Score SSD pondéré par l'alpha entre un patch cible centré en `(px, py)` et
/// un patch source centré en `(qx, qy)`.
///
/// Les tableaux sont élargis de `radius` pixels de chaque côté (bord
/// transparent, alpha nul) : la boucle interne n'a aucune borne à vérifier et
/// les pixels hors ROI ont un poids nul, exactement comme l'ancien test de
/// bornes. `best_score` permet une coupure anticipée sûre : `weight_sum` ne
/// dépasse jamais `(2·radius+1)²`, donc un total partiel supérieur à
/// `best_score · (2·radius+1)²` ne peut plus battre le candidat courant.
#[allow(clippy::too_many_arguments)]
fn patch_score_padded(
    current: &[[f32; 3]],
    source: &[[f32; 3]],
    alpha: &[f32],
    mask: &[bool],
    rw: usize,
    pw: usize,
    pad: i32,
    px: i32,
    py: i32,
    qx: i32,
    qy: i32,
    radius: i32,
    include_mask: bool,
    object_distance: Option<&[u32]>,
    best_score: f32,
) -> f32 {
    let side = (2 * radius + 1) as usize;
    let max_weight_sum = (side * side) as f32;
    let abort_threshold = if best_score.is_finite() {
        best_score * max_weight_sum + 1.0e-6
    } else {
        f32::INFINITY
    };
    let mut total = 0.0f32;
    let mut weight_sum = 0.0f32;
    let t_center = (py + pad) as usize * pw + (px + pad) as usize;
    let s_center = (qy + pad) as usize * pw + (qx + pad) as usize;
    let r = radius as usize;
    let mut t_row = t_center - r * pw - r;
    let mut s_row = s_center - r * pw - r;
    for _ in 0..side {
        let mut t_idx = t_row;
        let mut s_idx = s_row;
        for _ in 0..side {
            if !(include_mask || !mask[t_idx]) {
                t_idx += 1;
                s_idx += 1;
                continue;
            }
            let alpha_t = alpha[t_idx];
            let alpha_s = alpha[s_idx];
            let weight = alpha_t.min(alpha_s);
            if weight > 0.0 {
                let ct = current[t_idx];
                let cs = source[s_idx];
                let dr = ct[0] * alpha_t - cs[0] * alpha_s;
                let dg = ct[1] * alpha_t - cs[1] * alpha_s;
                let db = ct[2] * alpha_t - cs[2] * alpha_s;
                total += weight * (dr * dr + dg * dg + db * db);
                weight_sum += weight;
                if total > abort_threshold {
                    return f32::INFINITY;
                }
            }
            t_idx += 1;
            s_idx += 1;
        }
        t_row += pw;
        s_row += pw;
    }
    let score = if weight_sum > 1.0e-6 {
        total / weight_sum
    } else {
        0.0
    };
    match object_distance {
        Some(dist) => {
            let q_idx = qy as usize * rw + qx as usize;
            let d = dist[q_idx] as f32;
            score + REPAIR_OBJECT_LAMBDA / (1.0 + d)
        }
        None => score,
    }
}

/// Remplacement déterministe d'un candidat selon `(score, qy, qx)`.
fn better_candidate(
    score: f32,
    qx: i32,
    qy: i32,
    best_score: f32,
    best_qx: i32,
    best_qy: i32,
) -> bool {
    if score < best_score - 1.0e-7 {
        true
    } else if (score - best_score).abs() <= 1.0e-7 {
        (qy, qx) < (best_qy, best_qx)
    } else {
        false
    }
}

/// Une passe de propagation + recherche aléatoire PatchMatch (ordre alterné).
#[allow(clippy::too_many_arguments)]
fn patchmatch_pass(
    current: &[[f32; 3]],
    source: &[[f32; 3]],
    alpha: &[f32],
    mask_flat: &[bool],
    mask: &[bool],
    valid_source: &[bool],
    active: &[bool],
    active_list: &[(i32, i32, usize)],
    offsets: &mut [(i32, i32)],
    rw: usize,
    rh: usize,
    pw: usize,
    pad: i32,
    radius: i32,
    search_radius: i32,
    iteration: usize,
    include_mask: bool,
    only_known: bool,
    object_distance: Option<&[u32]>,
) {
    let forward = iteration % 2 == 0;
    let neighbors: [(i32, i32); 2] = if forward {
        [(-1, 0), (0, -1)]
    } else {
        [(1, 0), (0, 1)]
    };
    let mut step = |x: i32, y: i32, idx: usize| {
        if only_known && mask_flat[idx] {
            return;
        }
        let initial_offset = offsets[idx];
        let mut best_q = (x + initial_offset.0, y + initial_offset.1);
        let mut best_score = patch_score_padded(
            current,
            source,
            alpha,
            mask,
            rw,
            pw,
            pad,
            x,
            y,
            best_q.0,
            best_q.1,
            radius,
            include_mask,
            object_distance,
            f32::INFINITY,
        );
        // Propagation depuis le voisin gauche/haut (avant) ou droit/bas (arrière).
        for (nx, ny) in neighbors {
            let nxp = x + nx;
            let nyp = y + ny;
            if nxp < 0 || nyp < 0 || nxp >= rw as i32 || nyp >= rh as i32 {
                continue;
            }
            let nidx = nyp as usize * rw + nxp as usize;
            if !active[nidx] || (only_known && mask_flat[nidx]) {
                continue;
            }
            let offset = offsets[nidx];
            let qx = x + offset.0;
            let qy = y + offset.1;
            if qx < 0 || qy < 0 || qx >= rw as i32 || qy >= rh as i32 {
                continue;
            }
            let qidx = qy as usize * rw + qx as usize;
            if !valid_source[qidx] {
                continue;
            }
            let score = patch_score_padded(
                current,
                source,
                alpha,
                mask,
                rw,
                pw,
                pad,
                x,
                y,
                qx,
                qy,
                radius,
                include_mask,
                object_distance,
                best_score,
            );
            if better_candidate(score, qx, qy, best_score, best_q.0, best_q.1) {
                best_score = score;
                best_q = (qx, qy);
            }
        }
        // Recherche aléatoire déterministe à rayon décroissant.
        let mut r = search_radius.max(1);
        let mut k = 0u64;
        while r >= 1 {
            let h1 = hash_coords(x, y, iteration as u32 + 1, k.wrapping_mul(2));
            let h2 = hash_coords(x, y, iteration as u32 + 1, k.wrapping_mul(2) + 1);
            let span = (2 * r + 1) as u64;
            let ox = (h1 % span) as i32 - r;
            let oy = (h2 % span) as i32 - r;
            for sign in [1i32, -1i32] {
                let qx = (best_q.0 + sign * ox).clamp(0, rw as i32 - 1);
                let qy = (best_q.1 + sign * oy).clamp(0, rh as i32 - 1);
                let qidx = qy as usize * rw + qx as usize;
                if !valid_source[qidx] {
                    continue;
                }
                let score = patch_score_padded(
                    current,
                    source,
                    alpha,
                    mask,
                    rw,
                    pw,
                    pad,
                    x,
                    y,
                    qx,
                    qy,
                    radius,
                    include_mask,
                    object_distance,
                    best_score,
                );
                if better_candidate(score, qx, qy, best_score, best_q.0, best_q.1) {
                    best_score = score;
                    best_q = (qx, qy);
                }
            }
            r /= 2;
            k += 1;
        }
        offsets[idx] = (best_q.0 - x, best_q.1 - y);
    };
    if forward {
        for &(x, y, idx) in active_list {
            step(x, y, idx);
        }
    } else {
        for &(x, y, idx) in active_list.iter().rev() {
            step(x, y, idx);
        }
    }
}

/// Remplissage PatchMatch local déterministe (initialisation hachée,
/// propagation/recherche, propagation cohérente dans le masque, vote).
#[allow(clippy::too_many_arguments)]
fn patchmatch_inpaint(
    source: &[[f32; 3]],
    alpha: &[f32],
    mask: &[bool],
    valid_source: &[bool],
    active: &[bool],
    rw: usize,
    rh: usize,
    radius: i32,
    search_radius: i32,
    first_valid: (i32, i32),
    object_distance: Option<&[u32]>,
) -> InpaintResult {
    let n = rw * rh;
    let pad = radius as usize;
    let pw = rw + pad * 2;
    let ph = rh + pad * 2;
    let mut source_pad = vec![[0.0f32; 3]; pw * ph];
    let mut alpha_pad = vec![0.0f32; pw * ph];
    let mut mask_pad = vec![false; pw * ph];
    for y in 0..rh {
        for x in 0..rw {
            let idx = y * rw + x;
            let pidx = (y + pad) * pw + (x + pad);
            source_pad[pidx] = source[idx];
            alpha_pad[pidx] = alpha[idx];
            mask_pad[pidx] = mask[idx];
        }
    }
    let mut active_list = Vec::new();
    for y in 0..rh as i32 {
        for x in 0..rw as i32 {
            let idx = y as usize * rw + x as usize;
            if active[idx] {
                active_list.push((x, y, idx));
            }
        }
    }
    let mut offsets = vec![(0i32, 0i32); n];
    // Initialisation déterministe : 16 tirages hachés, puis balayage ligne à ligne.
    let interior_w = rw as i32 - 2 * radius;
    let interior_h = rh as i32 - 2 * radius;
    for y in 0..rh as i32 {
        for x in 0..rw as i32 {
            let idx = y as usize * rw + x as usize;
            if !active[idx] {
                continue;
            }
            let mut chosen = None;
            if interior_w > 0 && interior_h > 0 {
                for attempt in 0..16u64 {
                    let h = hash_coords(x, y, 0, attempt);
                    let low = (h & 0xFFFF_FFFF) as i32;
                    let high = (h >> 32) as i32;
                    let qx = radius + low.rem_euclid(interior_w);
                    let qy = radius + high.rem_euclid(interior_h);
                    let qidx = qy as usize * rw + qx as usize;
                    if valid_source[qidx] {
                        chosen = Some((qx, qy));
                        break;
                    }
                }
            }
            let q = chosen.unwrap_or(first_valid);
            offsets[idx] = (q.0 - x, q.1 - y);
        }
    }

    let mut current = source_pad.clone();
    // Phase initiale : NNF des pixels connus uniquement (le masque ne
    // contribue pas au score).
    for it in 0..REPAIR_ITERATIONS {
        patchmatch_pass(
            &current,
            &source_pad,
            &alpha_pad,
            mask,
            &mask_pad,
            valid_source,
            active,
            &active_list,
            &mut offsets,
            rw,
            rh,
            pw,
            pad as i32,
            radius,
            search_radius,
            it,
            false,
            true,
            object_distance,
        );
    }

    // Initialisation cohérente des décalages du masque par propagation depuis
    // les pixels connus voisins (parcours déterministe en vagues).
    let mut assigned = vec![false; n];
    for idx in 0..n {
        if active[idx] && !mask[idx] {
            assigned[idx] = true;
        }
    }
    let mut pending: Vec<usize> = (0..n).filter(|&i| active[i] && mask[i]).collect();
    let mut guard = 0usize;
    let mask_stride = pw;
    while !pending.is_empty() && guard < rw * rh + 4 {
        guard += 1;
        let mut next_pending = Vec::new();
        let mut progressed = false;
        for idx in pending {
            let x = (idx % rw) as i32;
            let y = (idx / rw) as i32;
            let mut chosen: Option<(i32, i32)> = None;
            for (nx, ny) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                let nxp = x + nx;
                let nyp = y + ny;
                if nxp < 0 || nyp < 0 || nxp >= rw as i32 || nyp >= rh as i32 {
                    continue;
                }
                let nidx = nyp as usize * rw + nxp as usize;
                if !assigned[nidx] {
                    continue;
                }
                let delta = offsets[nidx];
                let qx = x + delta.0;
                let qy = y + delta.1;
                if qx < 0 || qy < 0 || qx >= rw as i32 || qy >= rh as i32 {
                    continue;
                }
                let qidx = qy as usize * rw + qx as usize;
                if valid_source[qidx] {
                    chosen = Some((qx, qy));
                    break;
                }
            }
            if chosen.is_none() {
                let qx = first_valid.0;
                let qy = first_valid.1;
                let qidx = qy as usize * rw + qx as usize;
                if valid_source[qidx] {
                    chosen = Some((qx, qy));
                }
            }
            match chosen {
                Some((qx, qy)) => {
                    offsets[idx] = (qx - x, qy - y);
                    let pidx = (y as usize + pad) * mask_stride + (x as usize + pad);
                    current[pidx] = source_pad[(qy as usize + pad) * pw + (qx as usize + pad)];
                    assigned[idx] = true;
                    progressed = true;
                }
                None => next_pending.push(idx),
            }
        }
        pending = next_pending;
        if !progressed && !pending.is_empty() {
            for idx in pending.drain(..) {
                let x = (idx % rw) as i32;
                let y = (idx / rw) as i32;
                let qx = first_valid.0;
                let qy = first_valid.1;
                offsets[idx] = (qx - x, qy - y);
                let pidx = (y as usize + pad) * mask_stride + (x as usize + pad);
                current[pidx] = source_pad[(qy as usize + pad) * pw + (qx as usize + pad)];
            }
        }
    }

    let mut result = InpaintResult {
        colors: vec![[0.0f32; 3]; n],
        valid: vec![false; n],
    };
    // Boucles EM : NNF puis vote des patches sources sur les pixels du masque.
    // Deux passes EM suffisent à la convergence pratiquée sur les mires et
    // divisent par plus de deux le coût de la réparation sur 12 MP.
    for em in 0..REPAIR_EM_ITERATIONS {
        for it in 0..REPAIR_ITERATIONS {
            patchmatch_pass(
                &current,
                &source_pad,
                &alpha_pad,
                mask,
                &mask_pad,
                valid_source,
                active,
                &active_list,
                &mut offsets,
                rw,
                rh,
                pw,
                pad as i32,
                radius,
                search_radius,
                em * REPAIR_ITERATIONS + it,
                true,
                false,
                object_distance,
            );
        }
        let last_em = em + 1 == REPAIR_EM_ITERATIONS;
        for y in 0..rh as i32 {
            for x in 0..rw as i32 {
                let idx = y as usize * rw + x as usize;
                if !mask[idx] {
                    continue;
                }
                let mut sum = [0.0f32; 3];
                let mut count = 0u32;
                for dy in -radius..=radius {
                    let cy = y + dy;
                    if cy < 0 || cy >= rh as i32 {
                        continue;
                    }
                    for dx in -radius..=radius {
                        let cx = x + dx;
                        if cx < 0 || cx >= rw as i32 {
                            continue;
                        }
                        let cidx = cy as usize * rw + cx as usize;
                        if !active[cidx] {
                            continue;
                        }
                        let delta = offsets[cidx];
                        let sx = x + delta.0;
                        let sy = y + delta.1;
                        if sx < 0 || sy < 0 || sx >= rw as i32 || sy >= rh as i32 {
                            continue;
                        }
                        let sidx = sy as usize * rw + sx as usize;
                        if mask[sidx] || alpha[sidx] <= 0.0 {
                            continue;
                        }
                        for channel in 0..3 {
                            sum[channel] += source[sidx][channel];
                        }
                        count += 1;
                    }
                }
                let pidx = (y as usize + pad) * pw + (x as usize + pad);
                if count > 0 {
                    let inv = 1.0 / count as f32;
                    let color = [sum[0] * inv, sum[1] * inv, sum[2] * inv];
                    current[pidx] = color;
                    if last_em {
                        result.colors[idx] = color;
                        result.valid[idx] = true;
                    }
                } else if last_em {
                    // Aucun vote : on conserve l'état précédent pour l'itération
                    // suivante, sans inventer de couleur.
                    result.colors[idx] = current[pidx];
                    result.valid[idx] = false;
                }
            }
        }
    }
    result
}

/// Flou gaussien séparable normalisé sur les pixels connus (hors masque) ;
/// les pixels masqués sont exclus des poids pour ne pas contaminer le bord.
fn normalized_gaussian_blur_rgb(
    colors: &[[f32; 3]],
    alpha: &[f32],
    mask: &[bool],
    rw: usize,
    rh: usize,
    sigma: f32,
) -> Vec<[f32; 3]> {
    let radius = (3.0 * sigma).ceil() as i32;
    let mut kernel = Vec::with_capacity((radius * 2 + 1) as usize);
    for offset in -radius..=radius {
        let value = (-(offset as f32 * offset as f32) / (2.0 * sigma * sigma)).exp();
        kernel.push(value);
    }
    let mut horizontal_rgb = vec![[0.0f32; 3]; rw * rh];
    let mut horizontal_weight = vec![0.0f32; rw * rh];
    for y in 0..rh {
        for x in 0..rw {
            let idx = y * rw + x;
            let mut sum = [0.0f32; 3];
            let mut weight_sum = 0.0f32;
            for offset in -radius..=radius {
                let sx = (x as i32 + offset).clamp(0, rw as i32 - 1) as usize;
                let sidx = y * rw + sx;
                if mask[sidx] || alpha[sidx] <= 0.0 {
                    continue;
                }
                let weight = kernel[(offset + radius) as usize] * alpha[sidx];
                for channel in 0..3 {
                    sum[channel] += colors[sidx][channel] * weight;
                }
                weight_sum += weight;
            }
            horizontal_rgb[idx] = sum;
            horizontal_weight[idx] = weight_sum;
        }
    }
    let mut out = vec![[0.0f32; 3]; rw * rh];
    for y in 0..rh {
        for x in 0..rw {
            let idx = y * rw + x;
            let mut sum = [0.0f32; 3];
            let mut weight_sum = 0.0f32;
            for offset in -radius..=radius {
                let sy = (y as i32 + offset).clamp(0, rh as i32 - 1) as usize;
                let sidx = sy * rw + x;
                let weight = kernel[(offset + radius) as usize];
                for channel in 0..3 {
                    sum[channel] += horizontal_rgb[sidx][channel] * weight;
                }
                weight_sum += horizontal_weight[sidx] * weight;
            }
            if weight_sum > 1.0e-6 {
                out[idx] = [
                    sum[0] / weight_sum,
                    sum[1] / weight_sum,
                    sum[2] / weight_sum,
                ];
            }
        }
    }
    out
}

/// Interpolation harmonique bornée de la composante basse fréquence dans `M`
/// (Gauss-Seidel déterministe, balayage ligne par ligne, itérations bornées).
fn harmonic_low_frequency(
    low_pass: &[[f32; 3]],
    mask: &[bool],
    rw: usize,
    rh: usize,
    iterations: usize,
) -> Vec<[f32; 3]> {
    let n = rw * rh;
    let mut lf = low_pass.to_vec();
    let mut sum = [0.0f32; 3];
    let mut count = 0u32;
    for idx in 0..n {
        if !mask[idx] {
            for channel in 0..3 {
                sum[channel] += low_pass[idx][channel];
            }
            count += 1;
        }
    }
    let mean = if count > 0 {
        [
            sum[0] / count as f32,
            sum[1] / count as f32,
            sum[2] / count as f32,
        ]
    } else {
        [0.0f32; 3]
    };
    for idx in 0..n {
        if mask[idx] {
            lf[idx] = mean;
        }
    }
    for _ in 0..iterations {
        for y in 0..rh {
            for x in 0..rw {
                let idx = y * rw + x;
                if !mask[idx] {
                    continue;
                }
                let mut acc = [0.0f32; 3];
                let mut neighbors = 0u32;
                if x > 0 {
                    let nidx = idx - 1;
                    for channel in 0..3 {
                        acc[channel] += lf[nidx][channel];
                    }
                    neighbors += 1;
                }
                if x + 1 < rw {
                    let nidx = idx + 1;
                    for channel in 0..3 {
                        acc[channel] += lf[nidx][channel];
                    }
                    neighbors += 1;
                }
                if y > 0 {
                    let nidx = idx - rw;
                    for channel in 0..3 {
                        acc[channel] += lf[nidx][channel];
                    }
                    neighbors += 1;
                }
                if y + 1 < rh {
                    let nidx = idx + rw;
                    for channel in 0..3 {
                        acc[channel] += lf[nidx][channel];
                    }
                    neighbors += 1;
                }
                if neighbors > 0 {
                    let inv = 1.0 / neighbors as f32;
                    lf[idx] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
                }
            }
        }
    }
    lf
}

/// Distance de Chebyshev (en pas de 8-voisinage) à la zone masquée.
fn mask_distance_transform(mask: &[bool], rw: usize, rh: usize) -> Vec<u32> {
    let n = rw * rh;
    let mut dist = vec![u32::MAX; n];
    let mut queue = VecDeque::new();
    for idx in 0..n {
        if mask[idx] {
            dist[idx] = 0;
            queue.push_back(idx);
        }
    }
    while let Some(idx) = queue.pop_front() {
        let x = (idx % rw) as i32;
        let y = (idx / rw) as i32;
        let next_dist = dist[idx].saturating_add(1);
        for dy in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let nx = x + dx;
                let ny = y + dy;
                if nx < 0 || ny < 0 || nx >= rw as i32 || ny >= rh as i32 {
                    continue;
                }
                let nidx = ny as usize * rw + nx as usize;
                if next_dist < dist[nidx] {
                    dist[nidx] = next_dist;
                    queue.push_back(nidx);
                }
            }
        }
    }
    for value in &mut dist {
        if *value == u32::MAX {
            *value = (rw + rh) as u32;
        }
    }
    dist
}

/// Normalise la pression : `<= 0` ou non finie → `1`, sinon bornée `[0.05, 1]`.
fn normalize_pressure(raw: f32) -> f32 {
    if !raw.is_finite() || raw <= 0.0 {
        1.0
    } else {
        raw.clamp(0.05, 1.0)
    }
}

/// Position d'échantillon finie, bornée en amplitude.
fn finite_position(sample: &PointerSample) -> Option<(f32, f32)> {
    if !sample.x.is_finite() || !sample.y.is_finite() {
        return None;
    }
    Some((
        sample.x.clamp(-COORD_LIMIT, COORD_LIMIT),
        sample.y.clamp(-COORD_LIMIT, COORD_LIMIT),
    ))
}

/// Borne une coordonnée flottante avant conversion entière.
fn clamp_coord(value: f32) -> i32 {
    if value.is_nan() {
        return 0;
    }
    value.clamp(-COORD_LIMIT, COORD_LIMIT) as i32
}

/// Borne une valeur finie dans `[0, 1]`.
fn clamp_unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Espacement borné `[0.01, 2]`.
fn sanitize_spacing(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.02, 0.25)
    } else {
        0.10
    }
}

/// Libellé d'intervalle → énumération (tolérant casse et accents).
fn parse_range(label: &str) -> ToneRange {
    let normalized = label.trim().to_lowercase();
    if normalized.contains("ombre") || normalized.contains("shadow") {
        ToneRange::Shadows
    } else if normalized.contains("haute")
        || normalized.contains("high")
        || normalized.contains("lumiere")
        || normalized.contains("lumière")
    {
        ToneRange::Highlights
    } else {
        ToneRange::Midtones
    }
}

/// Libellé de mode de déformation → énumération (tolérant casse).
fn parse_warp_mode(label: &str) -> WarpMode {
    let normalized = label.trim().to_lowercase();
    if normalized.contains("tir") || normalized.contains("pull") {
        WarpMode::Pull
    } else if normalized.contains("contract") || normalized.contains("pinch") {
        WarpMode::Contract
    } else if normalized.contains("expans") || normalized.contains("bloat") {
        WarpMode::Expand
    } else if normalized.contains("tour") || normalized.contains("twirl") {
        WarpMode::Turn
    } else {
        WarpMode::Push
    }
}

/// Applique les bornes documentées aux réglages de retouche.
fn sanitize_settings(mut settings: RetouchSettings) -> RetouchSettings {
    let (min_size, max_size) = match settings.kind {
        RetouchKind::Warp => (10.0, 500.0),
        _ => (1.0, 300.0),
    };
    settings.size = if settings.size.is_finite() {
        settings.size.clamp(min_size, max_size)
    } else {
        min_size
    };
    settings.hardness = clamp_unit(settings.hardness);
    settings.strength = clamp_unit(settings.strength);
    settings.exposure = clamp_unit(settings.exposure);
    settings.spacing = sanitize_spacing(settings.spacing);
    settings.pressure_sensitivity = clamp_unit(settings.pressure_sensitivity);
    settings.smoothing = clamp_unit(settings.smoothing);
    settings
}

/// Accumulateur de boîte englobante des pixels réellement modifiés.
#[derive(Default)]
struct DirtyBounds {
    min_x: i32,
    min_y: i32,
    max_x: i32,
    max_y: i32,
    any: bool,
}

impl DirtyBounds {
    fn include(&mut self, x: i32, y: i32) {
        if self.any {
            self.min_x = self.min_x.min(x);
            self.min_y = self.min_y.min(y);
            self.max_x = self.max_x.max(x);
            self.max_y = self.max_y.max(y);
        } else {
            self.min_x = x;
            self.min_y = y;
            self.max_x = x;
            self.max_y = y;
            self.any = true;
        }
    }

    fn to_rect(&self) -> Rect {
        if !self.any {
            Rect::empty()
        } else {
            Rect::new(
                self.min_x,
                self.min_y,
                self.max_x - self.min_x + 1,
                self.max_y - self.min_y + 1,
            )
        }
    }
}
