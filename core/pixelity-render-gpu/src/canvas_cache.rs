//! Cache résident du canevas composite et chaîne de mipmaps GPU.
//!
//! Le canevas est une texture linéaire prémultipliée (même format que la cible
//! intermédiaire de composition) à la résolution du document, accompagnée de
//! toute sa chaîne de mipmaps. Il n'existe qu'une seule entrée résidente à la
//! fois : un changement de document, de taille, de vue, de profil ou de
//! contenu remplace l'ancienne (mémoire bornée par [`MAX_CANVAS_PIXELS`] et la
//! dimension maximale de texture de l'adaptateur). Un document trop grand pour
//! ce budget n'entre pas en cache et le renderer retombe sur le chemin de
//! composition directe (surface Legacy ou readback) sans canevas.

use std::sync::atomic::{AtomicU64, Ordering};

use pixelity_core::{Affine, ColorProfile, Rect};

use crate::pipeline::{create_mip_bind_group, GpuPipelines};
use crate::renderer::{same_render_nodes, DocumentSignature, RenderNode};

/// Identifiant unique par canevas résident construit (clé de réutilisation des
/// ressources d'affichage liées à sa vue d'échantillonnage).
static NEXT_CANVAS_ID: AtomicU64 = AtomicU64::new(1);

/// Budget maximal de pixels du canevas résident (niveau 0).
pub(crate) const MAX_CANVAS_PIXELS: u64 = 4096 * 4096;

/// Filtre d'échantillonnage du canevas lors de la passe d'affichage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisplayFilter {
    /// Filtrage automatique : nearest en 1:1 entier, trilinéaire sinon.
    #[default]
    Auto,
    /// Plus proche voisin (niveau 0).
    Nearest,
    /// Bilinéaire (niveau 0).
    Bilinear,
    /// Trilinéaire sur la chaîne de mipmaps (LOD selon le zoom).
    Trilinear,
}

/// Options de la passe d'affichage du canevas résident.
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayOptions {
    /// Filtre d'échantillonnage.
    pub filter: DisplayFilter,
    /// Rotation de la vue en degrés autour du centre de la sortie.
    pub rotation_degrees: f64,
    /// Affiche un damier derrière la transparence et hors du canevas.
    pub checkerboard: bool,
    /// Taille d'une case du damier en pixels écran.
    pub checker_size: f32,
}

impl Default for DisplayOptions {
    fn default() -> Self {
        Self {
            filter: DisplayFilter::Auto,
            rotation_degrees: 0.0,
            checkerboard: false,
            checker_size: 8.0,
        }
    }
}

/// Nombre de niveaux de mip d'une texture `width` × `height`.
pub(crate) fn mip_level_count(width: u32, height: u32) -> u32 {
    let largest = width.max(height);
    if largest == 0 {
        1
    } else {
        32 - largest.leading_zeros()
    }
}

/// Vrai si un document de cette taille peut entrer dans le canevas résident.
pub(crate) fn canvas_eligible(width: u32, height: u32, max_dimension: u32) -> bool {
    if width == 0 || height == 0 || width > max_dimension || height > max_dimension {
        return false;
    }
    u64::from(width)
        .checked_mul(u64::from(height))
        .is_some_and(|pixels| pixels <= MAX_CANVAS_PIXELS)
}

/// Texture du canevas composite et sa chaîne de mipmaps pré-liée.
pub(crate) struct CachedCanvas {
    /// Identifiant unique de cette texture de canevas.
    id: u64,
    /// Largeur du niveau 0.
    width: u32,
    /// Hauteur du niveau 0.
    height: u32,
    /// Nombre de niveaux de mip (au moins 1).
    pub mip_levels: u32,
    /// Texture maintenue vivante avec ses vues.
    texture: wgpu::Texture,
    /// Vue sur toute la chaîne (échantillonnage de la passe d'affichage).
    pub sample_view: wgpu::TextureView,
    /// Vues mono-niveau, indexées par niveau de mip.
    mip_views: Vec<wgpu::TextureView>,
    /// Bind groups de réduction `niveau n → n+1`, indexés par niveau cible - 1.
    mip_bind_groups: Vec<wgpu::BindGroup>,
    /// Rectangles sales en attente par niveau (> 0), dérivés des éditions du
    /// niveau 0 pas encore répercutées sur ce niveau. Les niveaux au-delà du
    /// dernier niveau requis par l'affichage courant restent ainsi « sales »
    /// sans être régénérés tant qu'ils ne sont pas échantillonnés.
    pending_mip_dirty: Vec<Vec<Rect>>,
}

impl CachedCanvas {
    /// Alloue le canevas et sa chaîne de mipmaps pour un format donné.
    pub fn new(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
        pipelines: &GpuPipelines,
    ) -> Self {
        let mip_levels = mip_level_count(width, height);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pixelity resident canvas"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: mip_levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let sample_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut mip_views = Vec::with_capacity(mip_levels as usize);
        for level in 0..mip_levels {
            mip_views.push(texture.create_view(&wgpu::TextureViewDescriptor {
                label: Some("pixelity canvas mip view"),
                format: None,
                dimension: Some(wgpu::TextureViewDimension::D2),
                usage: None,
                aspect: wgpu::TextureAspect::All,
                base_mip_level: level,
                mip_level_count: Some(1),
                base_array_layer: 0,
                array_layer_count: Some(1),
            }));
        }
        let mut mip_bind_groups = Vec::with_capacity(mip_levels.saturating_sub(1) as usize);
        for level in 1..mip_levels as usize {
            mip_bind_groups.push(create_mip_bind_group(
                device,
                &pipelines.mip_layout,
                &mip_views[level - 1],
                &pipelines.sampler_linear,
            ));
        }
        Self {
            id: NEXT_CANVAS_ID.fetch_add(1, Ordering::Relaxed),
            width,
            height,
            mip_levels,
            texture,
            sample_view,
            mip_views,
            mip_bind_groups,
            pending_mip_dirty: vec![Vec::new(); mip_levels as usize],
        }
    }

    /// Identifiant unique du canevas (stable pendant sa vie).
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Vue cible du niveau 0 (destination de la copie du composite).
    pub fn level_zero_view(&self) -> &wgpu::TextureView {
        &self.mip_views[0]
    }

    /// Texture du canevas (copies de régions vers/depuis le niveau 0).
    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    /// Encode la génération complète de la chaîne de mipmaps (niveaux 1..n).
    ///
    /// Toute la chaîne étant régénérée, aucun niveau ne reste sale.
    /// Retourne le nombre de passes de mip encodées.
    pub fn encode_mip_chain(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        pipelines: &GpuPipelines,
    ) -> u32 {
        for pending in &mut self.pending_mip_dirty[1..] {
            pending.clear();
        }
        let mut passes = 0;
        for level in 1..self.mip_levels as usize {
            let color_attachment = Some(wgpu::RenderPassColorAttachment {
                view: &self.mip_views[level],
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pixelity mip pass"),
                color_attachments: &[color_attachment],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipelines.mip);
            pass.set_bind_group(0, &self.mip_bind_groups[level - 1], &[]);
            pass.draw(0..3, 0..1);
            passes += 1;
        }
        passes
    }

    /// Dernier niveau de mip valide (index maximal).
    pub fn max_mip_level(&self) -> u32 {
        self.mip_levels.saturating_sub(1)
    }

    /// Vrai si au moins un niveau jusqu'à `max_level` (inclus) attend une
    /// régénération de ses régions sales.
    pub fn has_pending_mips_up_to(&self, max_level: u32) -> bool {
        let target = max_level.min(self.max_mip_level()) as usize;
        if target == 0 {
            return false;
        }
        self.pending_mip_dirty[1..=target]
            .iter()
            .any(|pending| !pending.is_empty())
    }

    /// Enregistre les rectangles sales du niveau 0 et régénère seulement les
    /// niveaux de mip nécessaires (`1..=max_level`), par régions scissorées.
    ///
    /// Les rectangles sales sont propagés (réduction par deux + marge d'un
    /// texel) à toute la chaîne et mémorisés par niveau. Seuls les niveaux
    /// jusqu'à `max_level` sont encodés ; les niveaux plus profonds restent
    /// marqués sales avec l'accumulation de toutes les éditions et seront
    /// rattrapés plus tard par un appel avec un `max_level` plus grand.
    /// Retourne le nombre de passes mip encodées.
    pub fn encode_mip_update(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        pipelines: &GpuPipelines,
        dirty_level_zero: &[Rect],
        max_level: u32,
    ) -> u32 {
        self.record_level_zero_dirty(dirty_level_zero);
        let target = max_level.min(self.max_mip_level()) as usize;
        let mut passes = 0;
        for level in 1..=target {
            let level_rects = std::mem::take(&mut self.pending_mip_dirty[level]);
            if level_rects.is_empty() {
                continue;
            }
            let color_attachment = Some(wgpu::RenderPassColorAttachment {
                view: &self.mip_views[level],
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pixelity mip partial pass"),
                color_attachments: &[color_attachment],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipelines.mip);
            pass.set_bind_group(0, &self.mip_bind_groups[level - 1], &[]);
            for rect in &level_rects {
                pass.set_scissor_rect(
                    rect.x as u32,
                    rect.y as u32,
                    rect.width as u32,
                    rect.height as u32,
                );
                pass.draw(0..3, 0..1);
            }
            passes += 1;
        }
        passes
    }

    /// Propage des rectangles sales du niveau 0 vers chaque niveau de la
    /// chaîne et les ajoute aux rectangles en attente du niveau.
    fn record_level_zero_dirty(&mut self, dirty_level_zero: &[Rect]) {
        let mut rects: Vec<Rect> = dirty_level_zero
            .iter()
            .filter_map(|rect| {
                let clipped = rect.clip(self.width, self.height);
                (!clipped.is_empty()).then_some(clipped)
            })
            .collect();
        if rects.is_empty() {
            return;
        }
        for level in 1..self.mip_levels as usize {
            let level_width = (self.width >> level).max(1);
            let level_height = (self.height >> level).max(1);
            let level_rects: Vec<Rect> = rects
                .iter()
                .filter_map(|rect| reduce_dirty_rect(*rect, level_width, level_height))
                .collect();
            if level_rects.is_empty() {
                break;
            }
            for rect in &level_rects {
                push_pending_rect(&mut self.pending_mip_dirty[level], *rect);
            }
            rects = level_rects;
        }
    }
}

/// Ajoute un rectangle sale à la liste en attente d'un niveau de mip, en
/// fusionnant avec un rectangle qui le recoupe et en bornant le nombre
/// d'entrées (au-delà, fusion en boîte englobante).
fn push_pending_rect(pending: &mut Vec<Rect>, rect: Rect) {
    if rect.is_empty() {
        return;
    }
    if let Some(existing) = pending
        .iter_mut()
        .find(|existing| existing.intersects(&rect))
    {
        *existing = existing.union(&rect);
    } else if !pending.iter().any(|existing| existing.covers(&rect)) {
        pending.push(rect);
    }
    if pending.len() > MAX_PENDING_MIP_RECTS {
        let mut merged = pending[0];
        for other in &pending[1..] {
            merged = merged.union(other);
        }
        *pending = vec![merged];
    }
}

/// Nombre maximal de rectangles sales conservés par niveau de mip avant
/// fusion en une boîte englobante.
const MAX_PENDING_MIP_RECTS: usize = 32;

/// Réduit un rectangle sale d'un niveau de mip au niveau suivant, avec une
/// marge d'un texel pour couvrir le filtrage bilinéaire au bord.
fn reduce_dirty_rect(rect: Rect, width: u32, height: u32) -> Option<Rect> {
    if rect.is_empty() || width == 0 || height == 0 {
        return None;
    }
    let x0 = rect.x.max(0) as u32;
    let y0 = rect.y.max(0) as u32;
    let x1 = rect.right().max(0) as u32;
    let y1 = rect.bottom().max(0) as u32;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let dx0 = (x0 / 2).saturating_sub(1).min(width);
    let dy0 = (y0 / 2).saturating_sub(1).min(height);
    let dx1 = x1.div_ceil(2).saturating_add(1).min(width);
    let dy1 = y1.div_ceil(2).saturating_add(1).min(height);
    if dx1 <= dx0 || dy1 <= dy0 {
        return None;
    }
    Some(Rect::new(
        dx0 as i32,
        dy0 as i32,
        (dx1 - dx0) as i32,
        (dy1 - dy0) as i32,
    ))
}

/// Métadonnées d'identité d'un canevas résident.
pub(crate) struct CanvasMetadata {
    /// Largeur du canevas (document).
    pub width: u32,
    /// Hauteur du canevas (document).
    pub height: u32,
    /// Largeur de l'espace source.
    pub source_width: u32,
    /// Hauteur de l'espace source.
    pub source_height: u32,
    /// Transformation sortie → source du document.
    pub view: Affine,
    /// Profil colorimétrique.
    pub profile: ColorProfile,
    /// Révision de rendu du document.
    pub revision: u64,
    /// Plan canonique (viewports indépendants) utilisé pour détecter un
    /// changement de contenu à révision égale.
    pub canonical_nodes: Vec<RenderNode>,
    /// Empreinte rapide du document (arbre, propriétés, pointeurs des grilles
    /// et données d'assets) au moment de la construction/mise à jour.
    pub document_signature: DocumentSignature,
}

impl CanvasMetadata {
    /// Vrai si ce canevas correspond exactement au document courant.
    #[allow(clippy::too_many_arguments)]
    pub fn matches(
        &self,
        width: u32,
        height: u32,
        source_width: u32,
        source_height: u32,
        view: Affine,
        profile: ColorProfile,
        revision: u64,
        canonical_nodes: &[RenderNode],
    ) -> bool {
        self.width == width
            && self.height == height
            && self.source_width == source_width
            && self.source_height == source_height
            && self.view == view
            && self.profile == profile
            && self.revision == revision
            && same_render_nodes(&self.canonical_nodes, canonical_nodes)
    }
}

struct CachedEntry {
    metadata: CanvasMetadata,
    canvas: CachedCanvas,
}

/// Cache résident (une seule entrée) et compteurs de diagnostic.
pub(crate) struct CanvasCache {
    entry: Option<CachedEntry>,
    builds: u64,
    partials: u64,
    hits: u64,
    mip_updates: u64,
    drops: u64,
}

impl CanvasCache {
    /// Cache vide.
    pub fn new() -> Self {
        Self {
            entry: None,
            builds: 0,
            partials: 0,
            hits: 0,
            mip_updates: 0,
            drops: 0,
        }
    }

    /// Vrai si l'entrée résidente correspond au document courant sans
    /// comparaison du plan canonique (chemin rapide caméra seule).
    ///
    /// L'identité documentaire, la révision et l'empreinte structurelle du
    /// document doivent correspondre. L'empreinte inclut les pointeurs des
    /// grilles `Arc<TileGrid>` et les propriétés de rendu, ce qui détecte aussi
    /// un changement de contenu à révision égale sans reconstruire le plan.
    #[allow(clippy::too_many_arguments)]
    pub fn matches_fast(
        &self,
        width: u32,
        height: u32,
        source_width: u32,
        source_height: u32,
        view: Affine,
        profile: ColorProfile,
        revision: u64,
        signature: DocumentSignature,
    ) -> bool {
        self.entry.as_ref().is_some_and(|entry| {
            entry.metadata.width == width
                && entry.metadata.height == height
                && entry.metadata.source_width == source_width
                && entry.metadata.source_height == source_height
                && entry.metadata.view == view
                && entry.metadata.profile == profile
                && entry.metadata.revision == revision
                && entry.metadata.document_signature == signature
        })
    }

    /// Vrai si l'entrée résidente correspond au document courant.
    #[allow(clippy::too_many_arguments)]
    pub fn matches(
        &self,
        width: u32,
        height: u32,
        source_width: u32,
        source_height: u32,
        view: Affine,
        profile: ColorProfile,
        revision: u64,
        canonical_nodes: &[RenderNode],
    ) -> bool {
        self.entry.as_ref().is_some_and(|entry| {
            entry.metadata.matches(
                width,
                height,
                source_width,
                source_height,
                view,
                profile,
                revision,
                canonical_nodes,
            )
        })
    }

    /// Vrai si le canevas résident a la même identité documentaire que la
    /// demande (dimensions, source, vue, profil) et peut être mis à jour par
    /// tuiles/mips sur dirty-rect.
    #[allow(clippy::too_many_arguments)]
    pub fn compatible_identity(
        &self,
        width: u32,
        height: u32,
        source_width: u32,
        source_height: u32,
        view: Affine,
        profile: ColorProfile,
    ) -> bool {
        self.entry.as_ref().is_some_and(|entry| {
            entry.metadata.width == width
                && entry.metadata.height == height
                && entry.metadata.source_width == source_width
                && entry.metadata.source_height == source_height
                && entry.metadata.view == view
                && entry.metadata.profile == profile
        })
    }

    /// Retire temporairement l'entrée compatible pour une mise à jour
    /// partielle ; l'appelant la restitue via [`Self::store_updated`].
    #[allow(clippy::too_many_arguments)]
    pub fn take_compatible(
        &mut self,
        width: u32,
        height: u32,
        source_width: u32,
        source_height: u32,
        view: Affine,
        profile: ColorProfile,
    ) -> Option<(CanvasMetadata, CachedCanvas)> {
        if !self.compatible_identity(width, height, source_width, source_height, view, profile) {
            return None;
        }
        let entry = self.entry.take()?;
        Some((entry.metadata, entry.canvas))
    }

    /// Restitue une entrée après une mise à jour partielle sans compter de
    /// suppression.
    pub fn store_updated(&mut self, metadata: CanvasMetadata, canvas: CachedCanvas) {
        self.entry = Some(CachedEntry { metadata, canvas });
    }

    /// Enregistre une mise à jour partielle (statistiques).
    pub fn record_partial_update(&mut self, mip_passes: u32) {
        self.partials = self.partials.saturating_add(1);
        self.record_mip_updates(mip_passes);
    }

    /// Enregistre des passes de mip générées paresseusement (statistiques).
    pub fn record_mip_updates(&mut self, mip_passes: u32) {
        self.mip_updates = self.mip_updates.saturating_add(u64::from(mip_passes));
    }

    /// Enregistre un hit (affichage sans recomposition).
    pub fn record_hit(&mut self) {
        self.hits = self.hits.saturating_add(1);
    }

    /// Enregistre une construction de canevas.
    pub fn record_build(&mut self, mip_passes: u32) {
        self.builds = self.builds.saturating_add(1);
        self.mip_updates = self.mip_updates.saturating_add(u64::from(mip_passes));
    }

    /// Remplace l'entrée résidente (l'ancienne est abandonnée).
    pub fn store(&mut self, metadata: CanvasMetadata, canvas: CachedCanvas) {
        if self
            .entry
            .replace(CachedEntry { metadata, canvas })
            .is_some()
        {
            self.drops = self.drops.saturating_add(1);
        }
    }

    /// Abandonne l'entrée résidente (changement de document/taille/erreur).
    pub fn invalidate(&mut self) {
        if self.entry.take().is_some() {
            self.drops = self.drops.saturating_add(1);
        }
    }

    /// Vue d'échantillonnage du canevas résident.
    pub fn sample_view(&self) -> Option<&wgpu::TextureView> {
        self.entry.as_ref().map(|entry| &entry.canvas.sample_view)
    }

    /// Identifiant unique de la texture du canevas résident.
    pub fn sample_view_id(&self) -> Option<u64> {
        self.entry.as_ref().map(|entry| entry.canvas.id())
    }

    /// Accès mutable au canevas résident (mise à jour paresseuse des mips).
    pub fn entry_canvas_mut(&mut self) -> Option<&mut CachedCanvas> {
        self.entry.as_mut().map(|entry| &mut entry.canvas)
    }

    /// Constructeur du canevas résident à partir de son plan canonique.
    #[allow(clippy::too_many_arguments)]
    pub fn build_canvas(
        &self,
        device: &wgpu::Device,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
        pipelines: &GpuPipelines,
    ) -> CachedCanvas {
        CachedCanvas::new(device, width, height, format, pipelines)
    }

    /// Nombre de constructions du canevas résident.
    pub fn builds(&self) -> u64 {
        self.builds
    }

    /// Nombre de mises à jour partielles par tuiles/mips.
    pub fn partial_updates(&self) -> u64 {
        self.partials
    }

    /// Nombre de réutilisations sans recomposition.
    pub fn hits(&self) -> u64 {
        self.hits
    }

    /// Nombre de niveaux de mip générés (passes GPU).
    pub fn mip_updates(&self) -> u64 {
        self.mip_updates
    }

    /// Nombre d'entrées abandonnées (changement de document/taille/erreur).
    pub fn drops(&self) -> u64 {
        self.drops
    }
}
