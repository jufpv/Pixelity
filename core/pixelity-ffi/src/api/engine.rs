//! Poignée opaque exposée à Dart et commandes de session.
//!
//! Chaque méthode de commande bloque le thread de travail FFI jusqu'à ce que
//! l'acteur ait appliqué la commande : Dart les enchaîne donc dans l'ordre via
//! une file de `Future`s. Les instantanés arrivent ensuite par le flux.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use pixelity_app::archive::PersistedPreferences;
use pixelity_app::ports::GeometryKernel;
use pixelity_app::ports::{
    DocumentJournal, RenderRequest, Renderer, RendererBackend, RendererDiagnostics,
    ViewportPresent, ViewportSurfaceTarget,
};
use pixelity_app::{
    NodePart as CoreNodePart, SessionActor, SessionArchive, SessionCommand, SessionSnapshot,
    SessionState,
};
use pixelity_core::{
    Affine, BooleanOp, ColorProfile, DocModel, ExportSettings, FillRule, Rect, Rgba8, TextData,
    TileGrid, VectorData, VectorPath,
};
use pixelity_io::{EncodeOptions, ImageFormat, LegacyImgnToPixelityConverter, WalJournal};

use crate::frb_generated::StreamSink;
use crate::renderer::RendererConfig;

use super::import::{
    archive_from_decoded, archive_from_svg, fit_transform, imported_layer_name, looks_like_svg,
    transform_imported_vector,
};
use super::viewport_transport::{
    crop_pixels_to_region_in_place, dirty_bounds, premultiply_rgba_in_place, viewport_key,
};

use super::dto::{
    AdjustmentInfoDto, ControlChoiceDto, ControlNumberDto, ExportFileDto, ExportSettingsDto,
    FillDto, FrameDto, HistogramDto, LayerKindDto, LayerStyleDto, NewDocumentSpecDto,
    PathStrokeDto, PixelityError, PointDto, PsdImportIssueDto, PsdImportReportDto,
    RecentDocumentDto, RendererDiagnosticsDto, SessionEventDto, SessionSnapshotDto,
    ShapeGeometryDto, TextDataDto, TransformDto, VectorDataDto, ViewportPresentDto,
    ViewportRequestDto,
};
#[cfg(test)]
use super::dto::{EventKindDto, RectDto};

type SharedSink = Arc<Mutex<Option<StreamSink<SessionEventDto>>>>;

const AUTOSAVE_WAL_FILE: &str = "autosave.pixelity.wal";
const LEGACY_AUTOSAVE_WAL_FILE: &str = "autosave.imgn.wal";
const PREFERENCES_FILE: &str = "preferences.json";

fn autosave_wal_path(directory: &Path) -> PathBuf {
    directory.join(AUTOSAVE_WAL_FILE)
}

fn preferences_path(directory: &Path) -> PathBuf {
    directory.join(PREFERENCES_FILE)
}

fn legacy_autosave_wal_path(directory: &Path) -> PathBuf {
    directory.join(LEGACY_AUTOSAVE_WAL_FILE)
}

/// Session Rust possédée par Dart.
///
/// Le type est opaque côté Dart : le handle garde l'acteur (thread dédié) et
/// le puits d'événements partagé. `shutdown` arrête proprement le thread ; le
/// `Drop` de l'acteur fait de même si Dart oublie de l'appeler.
#[flutter_rust_bridge::frb(opaque)]
pub struct SessionHandle {
    actor: Mutex<Option<SessionActor>>,
    sink: SharedSink,
    /// Cache d'instantanés partagé avec l'acteur : `snapshot()` peut le lire
    /// sans attendre la fin d'une commande en cours.
    latest: Arc<Mutex<SessionSnapshot>>,
    /// Répertoire de stockage et d'autosave configuré par Dart (M6).
    storage_dir: Mutex<Option<PathBuf>>,
    /// Diagnostic vivant du renderer (partagé avec le wrapper de repli, M9).
    renderer_diagnostics: Arc<Mutex<RendererDiagnostics>>,
    /// Configuration de sélection du renderer résolue au démarrage (M9).
    renderer_config: RendererConfig,
    /// Dernière frame complète envoyée au client et dirty-rect cumulée depuis,
    /// pour transporter uniquement les patchs utiles (GPU et CPU).
    viewport_cache: Mutex<Option<ViewportCache>>,
    /// Surface de présentation directe actuellement attachée (Android).
    attached_surface: Mutex<Option<AttachedSurfaceState>>,
    /// Compteurs de diagnostic du transport viewport (octets pleins/partiels,
    /// passes de prémultiplication CPU, réutilisations du cache).
    viewport_transport: Mutex<ViewportTransportStats>,
    /// Renderer CPU dédié aux vignettes de calques (hors chemin viewport).
    thumbnail_renderer: Mutex<pixelity_render_cpu::CpuRenderer>,
    /// Dernier rapport d'import PSD produit par une ouverture (P3.2).
    import_report: Mutex<Option<PsdImportReportDto>>,
}

/// État de la surface zéro-copie attachée à la session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AttachedSurfaceState {
    surface_id: u64,
    width: u32,
    height: u32,
}

#[cfg(all(target_os = "android", feature = "gpu"))]
fn viewport_surface_target(surface_id: u64) -> Option<Box<dyn ViewportSurfaceTarget>> {
    crate::android_surface::acquire_surface_target(surface_id)
}

#[cfg(not(all(target_os = "android", feature = "gpu")))]
fn viewport_surface_target(_surface_id: u64) -> Option<Box<dyn ViewportSurfaceTarget>> {
    None
}

#[cfg(target_os = "android")]
fn registered_surface_size(surface_id: u64) -> Option<(u32, u32)> {
    crate::android_surface::surface_size(surface_id)
}

#[cfg(not(target_os = "android"))]
fn registered_surface_size(_surface_id: u64) -> Option<(u32, u32)> {
    None
}

/// Clé d'identification d'une requête de viewport (comparaison bit à bit).
type ViewportKey = [u64; 6];

/// Métadonnées de la dernière frame complète transmise et zone sale cumulée.
///
/// Les pixels de base ne sont pas dupliqués ici : le renderer fournit déjà la
/// frame complète, le pont ne crop que la zone sale à partir de ce tampon et
/// le client Dart conserve l'image de base décodée. Éviter cette copie plein
/// cadre supprime une allocation + un memcpy par frame complète.
struct ViewportCache {
    viewport: ViewportKey,
    width: u32,
    height: u32,
    premultiplied: bool,
    dirty: Rect,
}

/// Compteurs de diagnostic du transport FFI des frames viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ViewportTransportStats {
    /// Frames complètes envoyées au client.
    pub(crate) full_frames: u64,
    /// Frames partielles (patch) envoyées au client.
    pub(crate) partial_frames: u64,
    /// Octets de pixels transférés dans les frames complètes.
    pub(crate) full_bytes: u64,
    /// Octets de pixels transférés dans les frames partielles.
    pub(crate) partial_bytes: u64,
    /// Passes de prémultiplication CPU plein cadre (repli/legacy GPU).
    pub(crate) premultiply_passes: u64,
    /// Octets prémultipliés côté CPU.
    pub(crate) premultiply_bytes: u64,
    /// Clones/copies du tampon de base dans le cache (doit rester 0).
    pub(crate) full_cache_clones: u64,
    /// Crop de patch effectué en place dans le tampon de la frame (sans
    /// réallocation), par opposition à une copie vers un nouveau tampon.
    pub(crate) partial_crops_in_place: u64,
}

impl SessionHandle {
    fn dispatch(&self, command: SessionCommand) -> Result<(), PixelityError> {
        let replaces_document = matches!(
            &command,
            SessionCommand::CreateDocument(_)
                | SessionCommand::OpenRecent(_)
                | SessionCommand::OpenArchive(_)
                | SessionCommand::CloseDocument
        );
        let result = {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match guard.as_ref() {
                Some(actor) => actor.dispatch(command).map_err(PixelityError::from),
                None => Err(PixelityError {
                    code: "session_closed".to_string(),
                    message: "La session est fermée.".to_string(),
                    detail: None,
                }),
            }
        };
        if result.is_ok() && replaces_document {
            // Le diff GPU compare des pixels : un nouveau document ne doit
            // jamais être patché sur l'ancien, même à viewport identique.
            self.viewport_cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take();
        }
        result
    }
}

/// Adaptateur du port géométrique vers le moteur vectoriel/texte CPU.
struct RenderCpuGeometryKernel;

impl GeometryKernel for RenderCpuGeometryKernel {
    fn boolean_paths(
        &self,
        base: &VectorPath,
        base_rule: FillRule,
        other: &VectorPath,
        other_rule: FillRule,
        op: BooleanOp,
    ) -> pixelity_app::ports::PortResult<VectorPath> {
        Ok(pixelity_render_cpu::boolean_operation_with_fill_rules(
            base, base_rule, other, other_rule, op,
        ))
    }

    fn merge_subpaths(
        &self,
        path: &VectorPath,
        fill_rule: FillRule,
        _op: BooleanOp,
    ) -> pixelity_app::ports::PortResult<VectorPath> {
        Ok(pixelity_render_cpu::merge_subpaths_with_fill_rule(
            path, fill_rule,
        ))
    }

    fn text_to_path(
        &self,
        text: &TextData,
        path_target: Option<&VectorPath>,
    ) -> pixelity_app::ports::PortResult<VectorPath> {
        pixelity_render_cpu::text_to_path(
            text,
            path_target,
            pixelity_render_cpu::FontRegistry::bundled(),
        )
        .map_err(|error| pixelity_app::SessionError::new(error.code, error.message))
    }

    fn rasterize_vector(
        &self,
        data: &VectorData,
        width: u32,
        height: u32,
    ) -> pixelity_app::ports::PortResult<pixelity_core::TileGrid> {
        Ok(pixelity_render_cpu::rasterize_vector_grid(
            data, width, height,
        ))
    }

    fn render_model(
        &self,
        model: &DocModel,
    ) -> pixelity_app::ports::PortResult<pixelity_app::ports::Frame> {
        let mut renderer = pixelity_render_cpu::CpuRenderer::new();
        renderer.render_document(model)
    }
}

/// Crée une session Rust à l'état de démonstration de M1.
///
/// L'acteur possède un renderer CPU réel, toujours conservé comme vérité
/// document/export et repli du chemin GPU optionnel (M9) : le viewport est
/// composé sur le thread de session, jamais sur le thread UI. Le puits
/// d'événements est vide tant que Dart n'a pas créé le flux avec
/// [`SessionHandle::listen`] ; les commandes restent applicables entre-temps.
pub fn create_session() -> Result<SessionHandle, PixelityError> {
    create_session_with_renderer(crate::renderer::create_production_renderer())
}

fn create_session_with_renderer(
    selected: crate::renderer::SelectedRenderer,
) -> Result<SessionHandle, PixelityError> {
    let sink: SharedSink = Arc::new(Mutex::new(None));
    let actor_sink = Arc::clone(&sink);
    let crate::renderer::SelectedRenderer {
        mut renderer,
        diagnostics: renderer_diagnostics,
        config: renderer_config,
    } = selected;
    // Le GPU résout directement en RGBA8 sRGB prémultiplié (zéro passe CPU
    // plein cadre côté transport) ; le CPU garde son contrat RGBA8 droit.
    renderer.set_premultiplied_output(true);
    let event_diagnostics = Arc::clone(&renderer_diagnostics);
    let event_config = renderer_config.clone();
    let state = SessionState::seeded().with_geometry_kernel(Arc::new(RenderCpuGeometryKernel));
    let actor = SessionActor::spawn_with_renderer(state, renderer, move |event| {
        if let Ok(guard) = actor_sink.lock() {
            if let Some(sink) = guard.as_ref() {
                let mut dto: SessionEventDto = event.into();
                dto.snapshot.renderer = renderer_dto(&event_diagnostics, &event_config);
                let _ = sink.add(dto);
            }
        }
    })
    .map_err(PixelityError::from)?;
    let latest = actor.snapshot_cache();
    Ok(SessionHandle {
        actor: Mutex::new(Some(actor)),
        sink,
        latest,
        storage_dir: Mutex::new(None),
        renderer_diagnostics,
        renderer_config,
        viewport_cache: Mutex::new(None),
        attached_surface: Mutex::new(None),
        viewport_transport: Mutex::new(ViewportTransportStats::default()),
        thumbnail_renderer: Mutex::new(pixelity_render_cpu::CpuRenderer::new()),
        import_report: Mutex::new(None),
    })
}

/// Extrait les pixels RGBA d'une grille de tuiles dans son rectangle de
/// contenu (`left, top, width, height, pixels`).
fn extract_tile_pixels(grid: &pixelity_core::TileGrid) -> Option<(i32, i32, u32, u32, Vec<u8>)> {
    let rect = grid.content_rect();
    if rect.is_empty() || rect.width <= 0 || rect.height <= 0 {
        return None;
    }
    let width = rect.width as u32;
    let height = rect.height as u32;
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    for y in 0..height {
        for x in 0..width {
            let pixel = grid.get(rect.x + x as i32, rect.y + y as i32);
            let offset = ((y * width + x) * 4) as usize;
            pixels[offset] = pixel.r;
            pixels[offset + 1] = pixel.g;
            pixels[offset + 2] = pixel.b;
            pixels[offset + 3] = pixel.a;
        }
    }
    Some((rect.x, rect.y, width, height, pixels))
}

/// Extrait la couverture (canal rouge) d'un masque bitmap.
fn extract_mask_pixels(grid: &pixelity_core::TileGrid) -> Option<(i32, i32, u32, u32, Vec<u8>)> {
    let rect = grid.content_rect();
    if rect.is_empty() || rect.width <= 0 || rect.height <= 0 {
        return None;
    }
    let width = rect.width as u32;
    let height = rect.height as u32;
    let mut pixels = vec![0u8; width as usize * height as usize];
    for y in 0..height {
        for x in 0..width {
            let pixel = grid.get(rect.x + x as i32, rect.y + y as i32);
            pixels[(y * width + x) as usize] = pixel.r;
        }
    }
    Some((rect.x, rect.y, width, height, pixels))
}

/// Nœud de la vue aplatie réutilisé pour reconstruire l'imbrication PSD.
enum PsdExportNode {
    Leaf(usize),
    Group(usize, Vec<PsdExportNode>),
}

fn build_psd_export_nodes(
    layers: &[pixelity_core::Layer],
    cursor: &mut usize,
    depth: u32,
) -> Vec<PsdExportNode> {
    let mut nodes = Vec::new();
    while *cursor < layers.len() {
        let index = *cursor;
        let layer = &layers[index];
        if layer.depth < depth {
            break;
        }
        *cursor += 1;
        if layer.kind == pixelity_core::LayerKind::Group {
            let children = build_psd_export_nodes(layers, cursor, depth + 1);
            nodes.push(PsdExportNode::Group(index, children));
        } else {
            nodes.push(PsdExportNode::Leaf(index));
        }
    }
    nodes
}

fn psd_kind_label(kind: pixelity_core::LayerKind) -> &'static str {
    match kind {
        pixelity_core::LayerKind::Raster => "raster",
        pixelity_core::LayerKind::Group => "groupe",
        pixelity_core::LayerKind::Text => "texte",
        pixelity_core::LayerKind::Vector => "vecteur",
        pixelity_core::LayerKind::Adjustment => "réglage",
        pixelity_core::LayerKind::Fill => "remplissage",
    }
}

fn layer_has_enabled_effects(layer: &pixelity_core::Layer) -> bool {
    layer.effects.iter().any(|effect| effect.enabled)
}

fn layer_needs_proxy(layer: &pixelity_core::Layer) -> bool {
    if !matches!(layer.kind, pixelity_core::LayerKind::Raster) {
        return true;
    }
    !layer.transform.is_identity()
        || layer.styles.is_some()
        || layer_has_enabled_effects(layer)
        || layer.vector_mask.is_some()
        || (layer.fill_opacity - 1.0).abs() > 1e-4
        || (layer.mask_density - 1.0).abs() > 1e-4
        || layer.mask_feather.abs() > 1e-4
}

fn layer_proxy_reason(layer: &pixelity_core::Layer) -> String {
    if layer.kind != pixelity_core::LayerKind::Raster {
        return psd_kind_label(layer.kind).to_string();
    }
    let mut reasons = Vec::new();
    if !layer.transform.is_identity() {
        reasons.push("transformation");
    }
    if layer.styles.is_some() {
        reasons.push("styles");
    }
    if layer_has_enabled_effects(layer) {
        reasons.push("effets");
    }
    if layer.vector_mask.is_some() {
        reasons.push("masque vectoriel");
    }
    if (layer.fill_opacity - 1.0).abs() > 1e-4 {
        reasons.push("opacité de remplissage");
    }
    if (layer.mask_density - 1.0).abs() > 1e-4 || layer.mask_feather.abs() > 1e-4 {
        reasons.push("paramètres de masque");
    }
    reasons.join(", ")
}

struct PsdExportContext<'a> {
    handle: &'a SessionHandle,
    archive: &'a SessionArchive,
    scale: f64,
    convert: &'a dyn Fn(Vec<u8>) -> Result<Vec<u8>, PixelityError>,
    warnings: &'a mut Vec<String>,
    out: &'a mut Vec<pixelity_io::PsdLayer>,
}

fn normalize_psd_blend(layer: &pixelity_core::Layer, warnings: &mut Vec<String>) -> String {
    if layer.blend == "Traversant" {
        warnings.push(format!(
            "« {} » : mode Traversant ramené à Normal sur un calque PSD.",
            layer.name
        ));
        "Normal".to_string()
    } else {
        layer.blend.clone()
    }
}

fn emit_psd_export_nodes(
    ctx: &mut PsdExportContext<'_>,
    nodes: &[PsdExportNode],
) -> Result<(), PixelityError> {
    let group_start = ctx.out.len();
    // Le PSD stocke les calques bas → haut ; la vue Pixelity est haut → bas.
    for node in nodes.iter().rev() {
        match node {
            PsdExportNode::Leaf(index)
                if ctx.archive.layers[*index].kind == pixelity_core::LayerKind::Adjustment =>
            {
                let layer = &ctx.archive.layers[*index];
                match ctx.handle.render_adjustment_proxy(&layer.id)? {
                    Some(frame)
                        if frame.width > 0
                            && frame.height > 0
                            && frame.pixels.len()
                                == frame.width as usize * frame.height as usize * 4 =>
                    {
                        ctx.warnings.push(format!(
                            "« {} » : calque de réglage aplati avec les calques inférieurs en proxy raster.",
                            layer.name
                        ));
                        let scaled_width =
                            ((frame.width as f64 * ctx.scale).round().max(1.0)) as u32;
                        let scaled_height =
                            ((frame.height as f64 * ctx.scale).round().max(1.0)) as u32;
                        let pixels = if scaled_width == frame.width && scaled_height == frame.height
                        {
                            frame.pixels
                        } else {
                            pixelity_core::resample_nearest(
                                &frame.pixels,
                                frame.width,
                                frame.height,
                                scaled_width,
                                scaled_height,
                            )
                        };
                        let pixels = (ctx.convert)(pixels)?;
                        let mut proxy = pixelity_io::PsdLayer::new(
                            format!("[Converti] {}", layer.name),
                            scaled_width,
                            scaled_height,
                            pixels,
                        );
                        proxy.visible = layer.visible;
                        proxy.opacity = layer.opacity;
                        proxy.blend = normalize_psd_blend(layer, ctx.warnings);
                        proxy.clipping = layer.clipping;
                        proxy.lock_transparency = layer.lock_transparency;
                        // Les calques inférieurs déjà émis dans ce groupe sont
                        // désormais inclus dans le proxy : on les remplace.
                        ctx.out.truncate(group_start);
                        ctx.out.push(proxy);
                    }
                    _ => {
                        ctx.warnings.push(format!(
                            "« {} » : calque de réglage sans calques inférieurs applicables ou rendu invalide, ignoré dans le PSD.",
                            layer.name
                        ));
                    }
                }
            }
            PsdExportNode::Group(index, children) => {
                let layer = &ctx.archive.layers[*index];
                if layer.styles.is_some()
                    || layer_has_enabled_effects(layer)
                    || !layer.transform.is_identity()
                {
                    ctx.warnings.push(format!(
                        "« {} » : styles, effets ou transformation du groupe non représentés dans le PSD.",
                        layer.name
                    ));
                }
                let mut end = pixelity_io::PsdLayer::new("</Layer group>", 0, 0, Vec::new());
                end.section_divider = Some(pixelity_io::PsdSectionDivider::BoundingDivider);
                end.visible = false;
                ctx.out.push(end);
                emit_psd_export_nodes(ctx, children)?;
                let mut header = pixelity_io::PsdLayer::new(layer.name.clone(), 0, 0, Vec::new());
                header.section_divider = Some(if layer.expanded {
                    pixelity_io::PsdSectionDivider::OpenFolder
                } else {
                    pixelity_io::PsdSectionDivider::ClosedFolder
                });
                header.visible = layer.visible;
                header.opacity = layer.opacity;
                header.blend = if layer.blend == "Traversant" {
                    "Traversant".to_string()
                } else {
                    normalize_psd_blend(layer, ctx.warnings)
                };
                ctx.out.push(header);
            }
            PsdExportNode::Leaf(index) => {
                emit_psd_export_leaf(ctx, *index)?;
            }
        }
    }
    Ok(())
}

fn emit_psd_export_leaf(ctx: &mut PsdExportContext<'_>, index: usize) -> Result<(), PixelityError> {
    let layer = &ctx.archive.layers[index];
    if layer.kind == pixelity_core::LayerKind::Adjustment {
        ctx.warnings.push(format!(
            "« {} » : calque de réglage non exporté en calque PSD ; son effet reste inclus dans l'image fusionnée.",
            layer.name
        ));
        return Ok(());
    }
    if layer_needs_proxy(layer) {
        let Some((origin_x, origin_y, frame)) = ctx.handle.render_layer_proxy(&layer.id)? else {
            ctx.warnings.push(format!(
                "« {} » : calque {} sans contenu affichable, ignoré dans le PSD.",
                layer.name,
                psd_kind_label(layer.kind)
            ));
            return Ok(());
        };
        if frame.width == 0
            || frame.height == 0
            || frame.pixels.len() != frame.width as usize * frame.height as usize * 4
        {
            ctx.warnings.push(format!(
                "« {} » : rendu proxy invalide, calque ignoré dans le PSD.",
                layer.name
            ));
            return Ok(());
        }
        let reason = layer_proxy_reason(layer);
        ctx.warnings.push(format!(
            "« {} » : calque {} aplati en proxy raster ({reason}).",
            layer.name,
            psd_kind_label(layer.kind)
        ));
        let scaled_width = ((frame.width as f64 * ctx.scale).round().max(1.0)) as u32;
        let scaled_height = ((frame.height as f64 * ctx.scale).round().max(1.0)) as u32;
        let pixels = if scaled_width == frame.width && scaled_height == frame.height {
            frame.pixels
        } else {
            pixelity_core::resample_nearest(
                &frame.pixels,
                frame.width,
                frame.height,
                scaled_width,
                scaled_height,
            )
        };
        let pixels = (ctx.convert)(pixels)?;
        let mut proxy = pixelity_io::PsdLayer::new(
            format!("[Rasterisé] {}", layer.name),
            scaled_width,
            scaled_height,
            pixels,
        );
        proxy.left = (origin_x as f64 * ctx.scale).round() as i32;
        proxy.top = (origin_y as f64 * ctx.scale).round() as i32;
        proxy.visible = layer.visible;
        proxy.opacity = layer.opacity;
        proxy.blend = normalize_psd_blend(layer, ctx.warnings);
        proxy.clipping = layer.clipping;
        proxy.lock_transparency = layer.lock_transparency;
        ctx.out.push(proxy);
        return Ok(());
    }
    let Some(grid) = ctx.archive.content.tiles(&layer.id) else {
        ctx.warnings.push(format!(
            "« {} » : calque raster vide ignoré dans le PSD.",
            layer.name
        ));
        return Ok(());
    };
    let Some((left, top, layer_width, layer_height, pixels)) = extract_tile_pixels(grid) else {
        ctx.warnings.push(format!(
            "« {} » : calque raster vide ignoré dans le PSD.",
            layer.name
        ));
        return Ok(());
    };
    let mask = ctx
        .archive
        .content
        .mask(&layer.id)
        .and_then(|mask| extract_mask_pixels(mask))
        .map(
            |(left, top, width, height, pixels)| pixelity_io::PsdLayerMask {
                left,
                top,
                width,
                height,
                pixels,
                disabled: layer.mask_disabled,
                inverted: layer.mask_inverted,
            },
        );
    if layer.has_mask && mask.is_none() {
        ctx.warnings.push(format!(
            "« {} » : masque bitmap absent du contenu, non exporté dans le PSD.",
            layer.name
        ));
    }
    if layer.has_mask && !layer.mask_linked {
        ctx.warnings.push(format!(
            "« {} » : liaison du masque non représentée dans le PSD.",
            layer.name
        ));
    }
    let scaled_width = ((layer_width as f64 * ctx.scale).round().max(1.0)) as u32;
    let scaled_height = ((layer_height as f64 * ctx.scale).round().max(1.0)) as u32;
    let pixels = if scaled_width == layer_width && scaled_height == layer_height {
        pixels
    } else {
        pixelity_core::resample_nearest(
            &pixels,
            layer_width,
            layer_height,
            scaled_width,
            scaled_height,
        )
    };
    let pixels = (ctx.convert)(pixels)?;
    let mut psd_layer =
        pixelity_io::PsdLayer::new(layer.name.clone(), scaled_width, scaled_height, pixels);
    psd_layer.left = (left as f64 * ctx.scale).round() as i32;
    psd_layer.top = (top as f64 * ctx.scale).round() as i32;
    psd_layer.visible = layer.visible;
    psd_layer.opacity = layer.opacity;
    psd_layer.blend = normalize_psd_blend(layer, ctx.warnings);
    psd_layer.clipping = layer.clipping;
    psd_layer.lock_transparency = layer.lock_transparency;
    psd_layer.mask = mask.map(|mut mask| {
        mask.left = (mask.left as f64 * ctx.scale).round() as i32;
        mask.top = (mask.top as f64 * ctx.scale).round() as i32;
        mask
    });
    ctx.out.push(psd_layer);
    Ok(())
}

fn psd_import_report_dto(report: &pixelity_io::PsdImportReport) -> PsdImportReportDto {
    PsdImportReportDto {
        file_name: report.file_name.clone(),
        version: report.version,
        width: report.width,
        height: report.height,
        bit_depth: report.bit_depth,
        color_mode: report.color_mode,
        layers_read: report.layers_read as u32,
        groups_read: report.groups_read as u32,
        composite_used: report.composite_used,
        issues: report
            .issues
            .iter()
            .map(|issue| PsdImportIssueDto {
                feature: issue.feature.clone(),
                layer_name: issue.layer_name.clone(),
                action: issue.action.clone(),
                message: issue.message.clone(),
                severity: issue.severity.clone(),
            })
            .collect(),
        policy: report.policy.as_str().to_string(),
        destructive_allowed: report.destructive_allowed,
        source_intact: report.source_intact,
    }
}

fn invalid_import_policy(value: &str) -> PixelityError {
    PixelityError {
        code: "invalid_policy".to_string(),
        message: format!("Politique d'import PSD inconnue : {value}"),
        detail: None,
    }
}

fn renderer_dto(
    diagnostics: &Arc<Mutex<RendererDiagnostics>>,
    config: &RendererConfig,
) -> RendererDiagnosticsDto {
    let guard = diagnostics
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    super::mapping::renderer_diagnostics_dto(&guard, config)
}

impl SessionHandle {
    /// Enregistre le puits du flux d'événements.
    ///
    /// `flutter_rust_bridge` transforme cette méthode en
    /// `Stream<SessionEventDto> listen()` côté Dart. Le mode synchrone garantit
    /// que le puits est enregistré avant le retour de `listen()` : aucune
    /// commande émise ensuite ne peut perdre son événement.
    #[flutter_rust_bridge::frb(sync)]
    pub fn listen(&self, sink: StreamSink<SessionEventDto>) {
        let mut guard = self
            .sink
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = Some(sink);
    }

    /// Dernier instantané publié par l'acteur.
    ///
    /// Le diagnostic du renderer (M9) est relu à chaud sur le handle pour
    /// refléter un repli GPU → CPU survenu pendant un rendu de viewport.
    #[flutter_rust_bridge::frb(sync)]
    pub fn snapshot(&self) -> SessionSnapshotDto {
        let snapshot = self
            .latest
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let mut dto: SessionSnapshotDto = snapshot.into();
        dto.renderer = self.renderer_diagnostics();
        dto
    }

    /// Diagnostic du moteur de rendu (M9) : backend actif, tentative/repli
    /// GPU, raison stable, adaptateur et capacités.
    #[flutter_rust_bridge::frb(sync)]
    pub fn renderer_diagnostics(&self) -> RendererDiagnosticsDto {
        renderer_dto(&self.renderer_diagnostics, &self.renderer_config)
    }

    /// Lit uniquement la génération du dernier instantané publié.
    ///
    /// Évite de cloner tout l'instantané (calques, contrôles, historique) sur
    /// les chemins chauds `request_viewport`/`present_viewport`. L'acteur met
    /// à jour `latest` avant de répondre à une commande ; lu sous le verrou
    /// `actor` (ou pour le repli sans surface), le numéro reflète donc le même
    /// état que l'acteur.
    fn latest_generation(&self) -> u64 {
        self.latest
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .generation
    }

    /// Encode réellement le document courant dans le format demandé (M6).
    ///
    /// Compose le document à l'échelle 1:1 via l'acteur, rééchantillonne à
    /// l'échelle demandée, convertit le profil colorimétrique puis encode avec
    /// `pixelity-io`. Le format `psd` produit une copie de compatibilité PSD
    /// (calques raster, RLE, image fusionnée). Les formats non pris en charge
    /// (`pdf`, `heic`…) et les profils inconnus renvoient une erreur typée.
    pub fn export_document_bytes(
        &self,
        settings: ExportSettingsDto,
    ) -> Result<ExportFileDto, PixelityError> {
        self.export_document_bytes_impl(settings, None)
    }

    /// Variante de [`SessionHandle::export_document_bytes`] ciblant un profil
    /// ICC arbitraire fourni en octets bruts.
    ///
    /// Le profil cible est validé par Little CMS (erreur typée `icc_parse`
    /// s'il est illisible), les pixels rendus (sRGB) sont convertis vers cet
    /// ICC puis encodés. Quand `keep_metadata` est vrai, l'ICC brut cible est
    /// embarqué tel quel dans PNG, JPEG, WebP et TIFF. `settings.profile` est
    /// ignoré pour les formats raster (seul le libellé du message le reprend) ;
    /// le format SVG garde les règles de l'export standard.
    pub fn export_document_bytes_with_icc(
        &self,
        settings: ExportSettingsDto,
        target_icc: Vec<u8>,
    ) -> Result<ExportFileDto, PixelityError> {
        self.export_document_bytes_impl(settings, Some(&target_icc))
    }

    fn export_document_bytes_impl(
        &self,
        settings: ExportSettingsDto,
        target_icc: Option<&[u8]>,
    ) -> Result<ExportFileDto, PixelityError> {
        let core_settings: ExportSettings = settings.clone().into();
        if settings.format.trim().eq_ignore_ascii_case("psd") {
            return self.export_psd_document_impl(&settings, target_icc, &core_settings);
        }
        if settings.format.trim().eq_ignore_ascii_case("svg") {
            let _target_profile =
                ColorProfile::parse_label(&settings.profile).ok_or_else(|| PixelityError {
                    code: "invalid_profile".to_string(),
                    message: format!("Profil colorimétrique inconnu : {}", settings.profile),
                    detail: None,
                })?;
            if let Some(icc) = target_icc {
                pixelity_color::validate_icc(icc).map_err(PixelityError::from)?;
            }
            let scale = if settings.scale.is_finite() {
                settings.scale.clamp(0.01, 4.0)
            } else {
                1.0
            };
            let archive = {
                let guard = self
                    .actor
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let Some(actor) = guard.as_ref() else {
                    return Err(session_closed());
                };
                actor.archive().map_err(PixelityError::from)?
            };
            let Some(document) = archive.document.as_ref() else {
                return Err(no_document());
            };
            let document_name = document.name.clone();
            let doc_width = document.width;
            let doc_height = document.height;
            let bytes = pixelity_io::export_svg(&archive, scale).map_err(PixelityError::from)?;
            let width = ((doc_width as f64 * scale).round().max(1.0)) as u32;
            let height = ((doc_height as f64 * scale).round().max(1.0)) as u32;
            let file_name = format!("{document_name}.svg");
            let message = format!(
                "Export — {file_name} ({width} px de large, {})",
                core_settings.summary()
            );
            return Ok(ExportFileDto {
                bytes,
                file_name,
                mime_type: "image/svg+xml".to_string(),
                message,
                width,
                height,
                warnings: Vec::new(),
            });
        }
        let format = ImageFormat::parse(&settings.format)
            .filter(|format| !matches!(format, ImageFormat::Heic))
            .ok_or_else(|| PixelityError {
                code: "unsupported_format".to_string(),
                message: format!("Format d'export non pris en charge : {}", settings.format),
                detail: None,
            })?;
        let (catalog_target, raw_target_icc) = match target_icc {
            Some(icc) => {
                pixelity_color::validate_icc(icc).map_err(PixelityError::from)?;
                (None, Some(icc))
            }
            None => {
                let profile =
                    ColorProfile::parse_label(&settings.profile).ok_or_else(|| PixelityError {
                        code: "invalid_profile".to_string(),
                        message: format!("Profil colorimétrique inconnu : {}", settings.profile),
                        detail: None,
                    })?;
                (Some(profile), None)
            }
        };
        let quality = if settings.quality.is_finite() {
            settings.quality.clamp(0.0, 1.0) as f32
        } else {
            0.9
        };

        let (document_name, frame) = {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            let archive = actor.archive().map_err(PixelityError::from)?;
            let Some(document) = archive.document else {
                return Err(no_document());
            };
            let frame = actor.render_document().map_err(PixelityError::from)?;
            (document.name, frame)
        };
        if frame.width == 0
            || frame.height == 0
            || frame.pixels.len() != frame.width as usize * frame.height as usize * 4
        {
            return Err(PixelityError {
                code: "invalid_render".to_string(),
                message: "Frame de document invalide.".to_string(),
                detail: None,
            });
        }

        let scale = if settings.scale.is_finite() {
            settings.scale.clamp(0.01, 4.0)
        } else {
            1.0
        };
        let width = ((frame.width as f64 * scale).round().max(1.0)) as u32;
        let height = ((frame.height as f64 * scale).round().max(1.0)) as u32;
        let mut pixels = if width == frame.width && height == frame.height {
            frame.pixels
        } else {
            pixelity_core::resample_nearest(&frame.pixels, frame.width, frame.height, width, height)
        };
        if let Some(icc) = raw_target_icc {
            pixels = pixelity_color::convert_to_icc_rgba8(&pixels, ColorProfile::Srgb, icc)
                .map_err(PixelityError::from)?;
        } else if let Some(target_profile) = catalog_target {
            if target_profile != ColorProfile::Srgb {
                pixels = pixelity_color::convert_rgba8(&pixels, ColorProfile::Srgb, target_profile)
                    .map_err(PixelityError::from)?;
            }
        }

        let options = EncodeOptions {
            format,
            quality,
            keep_metadata: settings.keep_metadata,
            transparent: settings.transparent,
        };
        let icc_profile = if settings.keep_metadata
            && matches!(
                format,
                ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Tiff
            ) {
            if let Some(icc) = raw_target_icc {
                Some(icc.to_vec())
            } else {
                let profile = catalog_target.expect("profil catalogue présent");
                Some(pixelity_color::icc_bytes(profile).map_err(PixelityError::from)?)
            }
        } else {
            None
        };
        let bytes = pixelity_io::encode_image_with_icc(
            width,
            height,
            &pixels,
            &options,
            icc_profile.as_deref(),
        )
        .map_err(PixelityError::from)?;
        let file_name = format!("{document_name}.{}", format.extension());
        let message = format!(
            "Export — {file_name} ({width} px de large, {})",
            core_settings.summary()
        );
        Ok(ExportFileDto {
            bytes,
            file_name,
            mime_type: format.mime().to_string(),
            message,
            width,
            height,
            warnings: Vec::new(),
        })
    }

    /// Rend un calque isolé en pleine résolution pour un proxy raster PSD.
    fn render_layer_proxy(
        &self,
        layer_id: &str,
    ) -> Result<Option<(i32, i32, pixelity_app::ports::Frame)>, PixelityError> {
        let model = {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            actor
                .layer_proxy_model(layer_id)
                .map_err(PixelityError::from)?
        };
        let Some(model) = model else {
            return Ok(None);
        };
        let origin_x = model.view.e.round() as i32;
        let origin_y = model.view.f.round() as i32;
        let frame = {
            let mut renderer = self
                .thumbnail_renderer
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            renderer
                .render_document(&model)
                .map_err(PixelityError::from)?
        };
        Ok(Some((origin_x, origin_y, frame)))
    }

    /// Rend un calque de réglage aplati avec les calques inférieurs qu'il
    /// affecte, pour un proxy raster PSD plein cadre.
    fn render_adjustment_proxy(
        &self,
        layer_id: &str,
    ) -> Result<Option<pixelity_app::ports::Frame>, PixelityError> {
        let model = {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            actor
                .adjustment_proxy_model(layer_id)
                .map_err(PixelityError::from)?
        };
        let Some(model) = model else {
            return Ok(None);
        };
        let frame = {
            let mut renderer = self
                .thumbnail_renderer
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            renderer
                .render_document(&model)
                .map_err(PixelityError::from)?
        };
        Ok(Some(frame))
    }

    /// Exporte le document courant en PSD de compatibilité (P2.1–P2.5) :
    /// en-tête RGB 8 bits, calques raster natifs, groupes `lsct`, masques
    /// bitmap, proxies raster pour les calques texte/vecteur/remplissage et
    /// tout calque portant styles/effets/transformation, image fusionnée et
    /// rapport d'avertissements.
    fn export_psd_document_impl(
        &self,
        settings: &ExportSettingsDto,
        target_icc: Option<&[u8]>,
        core_settings: &ExportSettings,
    ) -> Result<ExportFileDto, PixelityError> {
        let (document_name, document_resolution, document_icc, archive, frame) = {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            let archive = actor.archive().map_err(PixelityError::from)?;
            let Some(document) = archive.document.as_ref() else {
                return Err(no_document());
            };
            let frame = actor.render_document().map_err(PixelityError::from)?;
            (
                document.name.clone(),
                document.resolution,
                document.icc_profile.clone(),
                archive,
                frame,
            )
        };
        if frame.width == 0
            || frame.height == 0
            || frame.pixels.len() != frame.width as usize * frame.height as usize * 4
        {
            return Err(PixelityError {
                code: "invalid_render".to_string(),
                message: "Frame de document invalide.".to_string(),
                detail: None,
            });
        }
        let (catalog_target, raw_target_icc) = match target_icc {
            Some(icc) => {
                pixelity_color::validate_icc(icc).map_err(PixelityError::from)?;
                (None, Some(icc))
            }
            None => {
                let profile =
                    ColorProfile::parse_label(&settings.profile).ok_or_else(|| PixelityError {
                        code: "invalid_profile".to_string(),
                        message: format!("Profil colorimétrique inconnu : {}", settings.profile),
                        detail: None,
                    })?;
                (Some(profile), None)
            }
        };
        let scale = if settings.scale.is_finite() {
            settings.scale.clamp(0.01, 4.0)
        } else {
            1.0
        };
        let width = ((frame.width as f64 * scale).round().max(1.0)) as u32;
        let height = ((frame.height as f64 * scale).round().max(1.0)) as u32;
        let mut composite = if width == frame.width && height == frame.height {
            frame.pixels
        } else {
            pixelity_core::resample_nearest(&frame.pixels, frame.width, frame.height, width, height)
        };
        let mut warnings = Vec::new();
        let convert = |pixels: Vec<u8>| -> Result<Vec<u8>, PixelityError> {
            if let Some(icc) = raw_target_icc {
                return pixelity_color::convert_to_icc_rgba8(&pixels, ColorProfile::Srgb, icc)
                    .map_err(PixelityError::from);
            }
            if let Some(profile) = catalog_target {
                if profile != ColorProfile::Srgb {
                    return pixelity_color::convert_rgba8(&pixels, ColorProfile::Srgb, profile)
                        .map_err(PixelityError::from);
                }
            }
            Ok(pixels)
        };
        composite = convert(composite)?;
        if raw_target_icc.is_some() {
            warnings.push(
                "Couleurs converties vers le profil ICC cible avant encodage PSD.".to_string(),
            );
        } else if let Some(profile) = catalog_target {
            if profile != ColorProfile::Srgb {
                warnings.push(format!(
                    "Couleurs converties de sRGB vers « {} » dans la copie PSD.",
                    profile.label()
                ));
            }
        }
        if (scale - 1.0).abs() > 1e-6 {
            warnings.push(format!(
                "Échelle {} % appliquée aux pixels du PSD ({} × {} px).",
                (scale * 100.0).round(),
                width,
                height
            ));
        }
        let mut cursor = 0usize;
        let nodes = build_psd_export_nodes(&archive.layers, &mut cursor, 0);
        let mut psd_layers = Vec::new();
        {
            let mut ctx = PsdExportContext {
                handle: self,
                archive: &archive,
                scale,
                convert: &convert,
                warnings: &mut warnings,
                out: &mut psd_layers,
            };
            emit_psd_export_nodes(&mut ctx, &nodes)?;
        }
        if psd_layers.is_empty() {
            let layer =
                pixelity_io::PsdLayer::new("Image fusionnée", width, height, composite.clone());
            psd_layers.push(layer);
        }
        let icc_profile = if settings.keep_metadata {
            if let Some(icc) = raw_target_icc {
                Some(icc.to_vec())
            } else {
                let profile = catalog_target.unwrap_or(ColorProfile::Srgb);
                Some(pixelity_color::icc_bytes(profile).map_err(PixelityError::from)?)
            }
        } else {
            document_icc
        };
        let psd = pixelity_io::PsdDocument {
            width,
            height,
            layers: psd_layers,
            composite,
            icc_profile,
            resolution: document_resolution,
        };
        let bytes = pixelity_io::write_psd(&psd).map_err(PixelityError::from)?;
        let file_name = format!("{document_name}.psd");
        let suffix = if warnings.is_empty() {
            String::new()
        } else {
            format!(", {} avertissement(s)", warnings.len())
        };
        let message = format!(
            "Export — {file_name} ({width} px de large, {}{suffix})",
            core_settings.summary()
        );
        Ok(ExportFileDto {
            bytes,
            file_name,
            mime_type: pixelity_io::PSD_MIME_TYPE.to_string(),
            message,
            width,
            height,
            warnings,
        })
    }

    /// Sérialise le document courant au format natif `.pixelity`.
    pub fn save_native_document(&self) -> Result<Vec<u8>, PixelityError> {
        let archive = {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            actor.archive().map_err(PixelityError::from)?
        };
        let bytes = pixelity_io::write_pixelity(&archive).map_err(PixelityError::from)?;
        let _ = self.persist_recents();
        Ok(bytes)
    }

    /// Ouvre des octets bruts : archive native `.pixelity` (ZIP), ancienne
    /// archive `.imgn` convertie par le composant de compatibilité factice
    /// `.imgn` → `.pixelity`, PSD (parseur/convertisseur P3.1/P3.3), SVG
    /// vectoriel ou image décodable. Un PSD est ouvert avec la politique
    /// `Automatic` et son rapport est conservé dans `last_import_report` ;
    /// `open_document_bytes_with_import_policy` permet de choisir la politique
    /// et d'exiger une confirmation destructive.
    pub fn open_document_bytes(
        &self,
        bytes: Vec<u8>,
        file_name: String,
    ) -> Result<(), PixelityError> {
        let lower_name = file_name.to_ascii_lowercase();
        let is_legacy_imgn = pixelity_io::has_legacy_imgn_extension(&file_name);
        let is_archive = bytes.starts_with(&[0x50, 0x4B, 0x03, 0x04])
            || pixelity_io::has_pixelity_extension(&file_name)
            || is_legacy_imgn;
        let mut import_report = None;
        let archive = if is_legacy_imgn {
            // Compatibilité `.imgn` : le convertisseur factice valide l'ancienne
            // archive et la ré-émet sous forme d'archive native `.pixelity`.
            let native_bytes = LegacyImgnToPixelityConverter::new()
                .convert(&bytes)
                .map_err(PixelityError::from)?;
            pixelity_io::read_pixelity(&native_bytes).map_err(PixelityError::from)?
        } else if is_archive {
            pixelity_io::read_pixelity(&bytes).map_err(PixelityError::from)?
        } else if pixelity_io::is_psd_bytes(&bytes) || lower_name.ends_with(".psd") {
            let result = pixelity_io::import_psd(
                &bytes,
                &file_name,
                pixelity_io::PsdImportOptions {
                    policy: pixelity_io::PsdImportPolicy::Automatic,
                    allow_destructive: true,
                },
            )
            .map_err(PixelityError::from)?;
            import_report = Some(psd_import_report_dto(&result.report));
            result.archive
        } else if lower_name.ends_with(".svg") || looks_like_svg(&bytes) {
            archive_from_svg(&bytes, &file_name)?
        } else {
            let decoded = pixelity_io::decode_image(&bytes).map_err(PixelityError::from)?;
            archive_from_decoded(decoded, &file_name)?
        };
        self.dispatch(SessionCommand::OpenArchive(archive))?;
        {
            let mut guard = self
                .import_report
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *guard = import_report;
        }
        let _ = self.persist_recents();
        Ok(())
    }

    /// Ouvre un document en choisissant la politique d'import PSD
    /// (`strict`, `visual`, `automatic`) et, en compatibilité visuelle, si
    /// l'utilisateur autorise les conversions destructives.
    pub fn open_document_bytes_with_import_policy(
        &self,
        bytes: Vec<u8>,
        file_name: String,
        policy: String,
        allow_destructive: bool,
    ) -> Result<(), PixelityError> {
        let parsed = pixelity_io::PsdImportPolicy::parse(&policy)
            .ok_or_else(|| invalid_import_policy(&policy))?;
        let lower_name = file_name.to_ascii_lowercase();
        if pixelity_io::is_psd_bytes(&bytes) || lower_name.ends_with(".psd") {
            self.import_psd_document(
                bytes,
                file_name,
                parsed.as_str().to_string(),
                allow_destructive,
            )?;
            return Ok(());
        }
        self.open_document_bytes(bytes, file_name)
    }

    /// Importe explicitement un PSD avec la politique choisie et retourne le
    /// rapport structuré. En cas de refus (`psd_conversion_required`), aucune
    /// session n'est mutée.
    pub fn import_psd_document(
        &self,
        bytes: Vec<u8>,
        file_name: String,
        policy: String,
        allow_destructive: bool,
    ) -> Result<PsdImportReportDto, PixelityError> {
        let parsed = pixelity_io::PsdImportPolicy::parse(&policy)
            .ok_or_else(|| invalid_import_policy(&policy))?;
        let result = pixelity_io::import_psd(
            &bytes,
            &file_name,
            pixelity_io::PsdImportOptions {
                policy: parsed,
                allow_destructive,
            },
        )
        .map_err(PixelityError::from)?;
        let report = psd_import_report_dto(&result.report);
        self.dispatch(SessionCommand::OpenArchive(result.archive))?;
        {
            let mut guard = self
                .import_report
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *guard = Some(report.clone());
        }
        let _ = self.persist_recents();
        Ok(report)
    }

    /// Analyse un PSD sans muter la session et retourne son rapport d'import
    /// (pour afficher les conversions avant confirmation).
    pub fn inspect_psd_document(
        &self,
        bytes: Vec<u8>,
        file_name: String,
        policy: String,
    ) -> Result<PsdImportReportDto, PixelityError> {
        let parsed = pixelity_io::PsdImportPolicy::parse(&policy)
            .ok_or_else(|| invalid_import_policy(&policy))?;
        let report =
            pixelity_io::inspect_psd(&bytes, &file_name, parsed).map_err(PixelityError::from)?;
        Ok(psd_import_report_dto(&report))
    }

    /// Dernier rapport d'import PSD produit dans cette session, s'il existe.
    #[flutter_rust_bridge::frb(sync)]
    pub fn last_import_report(&self) -> Option<PsdImportReportDto> {
        self.import_report
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Écrit l'index et les archives des projets récents (20 maximum).
    fn persist_recents(&self) -> Result<(), PixelityError> {
        let Some(directory) = self
            .storage_dir
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
        else {
            return Ok(());
        };
        let entries = {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Ok(());
            };
            actor.recent_entries().map_err(PixelityError::from)?
        };
        pixelity_io::save_recent_projects(&directory, &entries).map_err(PixelityError::from)
    }

    /// Restaure les projets récents persistés dans la session.
    fn restore_persisted_recents(&self) -> Result<(), PixelityError> {
        let Some(directory) = self
            .storage_dir
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
        else {
            return Ok(());
        };
        let loaded = pixelity_io::load_recent_projects(&directory);
        if loaded.is_empty() {
            return Ok(());
        }
        let mut recents = Vec::with_capacity(loaded.len());
        let mut archives = BTreeMap::new();
        for (recent, archive) in loaded {
            if let Some(archive) = archive {
                archives.insert(recent.name.clone(), archive);
            }
            recents.push(recent);
        }
        self.dispatch(SessionCommand::RestoreRecents { recents, archives })
    }

    /// Écrit les préférences d'interface (langue, thème, etc.) dans le
    /// répertoire de stockage configuré, si présent.
    fn persist_preferences(&self) -> Result<(), PixelityError> {
        let Some(directory) = self
            .storage_dir
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
        else {
            return Ok(());
        };
        let snapshot = self.snapshot();
        let preferences = PersistedPreferences {
            autosave: snapshot.preferences.autosave,
            autosave_seconds: snapshot.preferences.autosave_seconds,
            undo_depth: snapshot.undo_depth,
            language: snapshot.preferences.language,
            theme_name: snapshot.preferences.theme_name,
            interpolation: snapshot.preferences.interpolation,
            brush_cursor: snapshot.preferences.brush_cursor,
            tool_rail_side: snapshot.preferences.tool_rail_side,
            compact_panels: snapshot.preferences.compact_panels,
        };
        pixelity_io::imgn::write_preferences_file(&preferences_path(&directory), &preferences)
            .map_err(PixelityError::from)
    }

    /// Restaure les préférences d'interface persistées, si le fichier existe
    /// et reste lisible. Un fichier absent ou corrompu conserve les défauts.
    fn restore_persisted_preferences(&self) -> Result<(), PixelityError> {
        let Some(directory) = self
            .storage_dir
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
        else {
            return Ok(());
        };
        let preferences =
            match pixelity_io::imgn::read_preferences_file(&preferences_path(&directory)) {
                Ok(Some(preferences)) => preferences,
                Ok(None) | Err(_) => return Ok(()),
            };
        self.dispatch(SessionCommand::RestorePreferences(preferences))
    }

    /// Configure le répertoire de stockage et branche le journal WAL (M6).
    pub fn set_storage_dir(&self, directory: String) -> Result<(), PixelityError> {
        let directory = PathBuf::from(directory);
        std::fs::create_dir_all(&directory).map_err(|error| PixelityError {
            code: "storage_error".to_string(),
            message: format!("Impossible de créer le répertoire de stockage : {error}"),
            detail: Some(error.to_string()),
        })?;
        let wal_path = autosave_wal_path(&directory);
        let journal = WalJournal::new(wal_path);
        {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            actor
                .set_journal(Some(Box::new(journal) as Box<dyn DocumentJournal>))
                .map_err(PixelityError::from)?;
        }
        *self
            .storage_dir
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(directory);
        self.restore_persisted_recents()?;
        self.restore_persisted_preferences()?;
        Ok(())
    }

    /// Reprend la dernière archive valide du journal WAL, si elle existe (M6).
    pub fn recover_autosave(&self) -> Result<bool, PixelityError> {
        let directory = self
            .storage_dir
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let Some(directory) = directory else {
            return Ok(false);
        };
        let primary_wal = autosave_wal_path(&directory);
        let legacy_wal = legacy_autosave_wal_path(&directory);
        let wal_path = if primary_wal.exists() {
            primary_wal
        } else if legacy_wal.exists() {
            legacy_wal
        } else {
            return Ok(false);
        };
        let archive = WalJournal::new(wal_path)
            .recover_archive()
            .map_err(PixelityError::from)?;
        match archive {
            Some(archive) => {
                let recovered_name = archive
                    .document
                    .as_ref()
                    .map(|document| document.name.clone());
                let saved_location = recovered_name.and_then(|name| {
                    self.snapshot()
                        .recents
                        .into_iter()
                        .find(|recent| recent.name == name && recent.location.is_some())
                        .and_then(|recent| recent.location)
                });
                self.dispatch(SessionCommand::OpenArchive(archive))?;
                if let Some(location) = saved_location {
                    self.dispatch(SessionCommand::SetDocumentLocation {
                        location: Some(location),
                    })?;
                }
                let _ = self.persist_recents();
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Force l'écriture immédiate de l'instantané d'autosave en attente.
    pub fn flush_autosave(&self) -> Result<(), PixelityError> {
        let guard = self
            .actor
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(actor) = guard.as_ref() else {
            return Err(session_closed());
        };
        actor.flush_journal().map_err(PixelityError::from)
    }

    /// Tronque le journal d'autosave puis le réattache (après sauvegarde).
    pub fn reset_autosave(&self) -> Result<(), PixelityError> {
        {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            actor.reset_journal().map_err(PixelityError::from)?;
        }
        let directory = self
            .storage_dir
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if let Some(directory) = directory {
            let wal_path = autosave_wal_path(&directory);
            for path in [wal_path.clone(), legacy_autosave_wal_path(&directory)] {
                if path.exists() {
                    let mut journal = WalJournal::new(path);
                    journal.reset().map_err(PixelityError::from)?;
                }
            }
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            actor
                .set_journal(Some(
                    Box::new(WalJournal::new(wal_path)) as Box<dyn DocumentJournal>
                ))
                .map_err(PixelityError::from)?;
        }
        Ok(())
    }

    /// Rend une vignette PNG d'un calque isolé, à la taille demandée.
    ///
    /// Le rendu est différé et calculé à basse résolution (une tuile au plus)
    /// depuis les données source du calque, avec un renderer CPU dédié qui ne
    /// touche ni au cache du viewport ni au chemin zéro-copie. Retourne un
    /// vecteur vide si le calque n'a pas de contenu affichable (réglage vide).
    pub fn layer_thumbnail(&self, id: String, size: u32) -> Result<Vec<u8>, PixelityError> {
        let size = size.clamp(8, 256);
        let model = {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            actor
                .layer_preview_model(&id, size)
                .map_err(PixelityError::from)?
        };
        let Some(model) = model else {
            return Ok(Vec::new());
        };
        let frame = {
            let mut renderer = self
                .thumbnail_renderer
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            renderer
                .render_document(&model)
                .map_err(PixelityError::from)?
        };
        let options = EncodeOptions {
            format: ImageFormat::Png,
            quality: 1.0,
            keep_metadata: false,
            transparent: true,
        };
        pixelity_io::encode_image(size, size, &frame.pixels, &options).map_err(PixelityError::from)
    }

    /// Rend une vignette PNG carrée d'un projet récent (archive réelle en
    /// cache, ou état courant si ce projet est ouvert). Retourne un vecteur
    /// vide pour un récent de démonstration sans archive.
    pub fn recent_thumbnail(&self, name: String, size: u32) -> Result<Vec<u8>, PixelityError> {
        let size = size.clamp(8, 256);
        let archive = {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            actor.recent_archive(&name).map_err(PixelityError::from)?
        };
        let Some(archive) = archive else {
            return Ok(Vec::new());
        };
        self.render_archive_thumbnail(&archive, size)
    }

    /// Rend une vignette PNG carrée depuis les octets d'une archive
    /// `.pixelity` enregistrée dans le système de fichiers.
    pub fn archive_thumbnail(&self, bytes: Vec<u8>, size: u32) -> Result<Vec<u8>, PixelityError> {
        let size = size.clamp(8, 256);
        let archive = pixelity_io::read_pixelity(&bytes).map_err(PixelityError::from)?;
        self.render_archive_thumbnail(&archive, size)
    }

    fn render_archive_thumbnail(
        &self,
        archive: &SessionArchive,
        size: u32,
    ) -> Result<Vec<u8>, PixelityError> {
        let Some(document) = archive.document.as_ref() else {
            return Ok(Vec::new());
        };
        let source_w = document.width.max(1);
        let source_h = document.height.max(1);
        let out = size as f32;
        let scale = (out / source_w as f32)
            .min(out / source_h as f32)
            .max(f32::EPSILON);
        let draw_w = source_w as f32 * scale;
        let draw_h = source_h as f32 * scale;
        let offset_x = (out - draw_w) * 0.5;
        let offset_y = (out - draw_h) * 0.5;
        let inv = 1.0 / scale;
        let view = Affine {
            a: inv,
            b: 0.0,
            c: 0.0,
            d: inv,
            e: -offset_x * inv,
            f: -offset_y * inv,
        };
        let profile = ColorProfile::parse_label(&document.color_space).unwrap_or_default();
        let model = DocModel::from_layers_with_render(
            size,
            size,
            source_w,
            source_h,
            view,
            profile,
            &archive.layers,
            &archive.content,
            &[],
            0,
        )
        .with_effect_controls(archive.controls.clone());
        let frame = {
            let mut renderer = self
                .thumbnail_renderer
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            renderer
                .render_document(&model)
                .map_err(PixelityError::from)?
        };
        let options = EncodeOptions {
            format: ImageFormat::Png,
            quality: 1.0,
            keep_metadata: false,
            transparent: true,
        };
        pixelity_io::encode_image(size, size, &frame.pixels, &options).map_err(PixelityError::from)
    }

    /// Compose une frame du viewport demandé.
    ///
    /// La commande est sérialisée avec les autres : la frame reflète donc
    /// toujours l'état laissé par les commandes précédentes. La génération de
    /// session est lue après le rendu et reportée dans la frame.
    pub fn request_viewport(&self, request: ViewportRequestDto) -> Result<FrameDto, PixelityError> {
        let render_request = RenderRequest {
            viewport: request.into(),
            dirty: Vec::new(),
        };
        let guard = self
            .actor
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(actor) = guard.as_ref() else {
            return Err(session_closed());
        };
        let frame = actor
            .render_viewport(render_request)
            .map_err(PixelityError::from)?;
        // Le rendu ne modifie pas la génération de session : lire directement
        // le cache `latest` évite un clone complet d'instantané par frame.
        let generation = self.latest_generation();
        let mut dto = FrameDto::from(frame);
        dto.generation = generation;
        let gpu_active = self
            .renderer_diagnostics
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .active_backend
            == RendererBackend::Gpu;
        drop(guard);
        let mut premultiplied_bytes = 0u64;
        if gpu_active {
            if dto.premultiplied {
                // Le resolve GPU a déjà produit du RGBA8 sRGB prémultiplié :
                // aucune passe CPU plein cadre n'est nécessaire.
            } else {
                // Repli/legacy : renderer GPU qui produit encore du droit. On
                // prémultiplie en place (aucune allocation) pour préserver le
                // contrat du transport GPU.
                premultiplied_bytes = dto.pixels.len() as u64;
                premultiply_rgba_in_place(&mut dto.pixels);
                dto.premultiplied = true;
            }
        } else {
            // Contrat CPU inchangé : pixels RGBA8 droits.
            dto.premultiplied = false;
        }
        if premultiplied_bytes > 0 {
            let mut stats = self
                .viewport_transport
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            stats.premultiply_passes = stats.premultiply_passes.saturating_add(1);
            stats.premultiply_bytes = stats.premultiply_bytes.saturating_add(premultiplied_bytes);
        }
        // GPU et CPU partagent le même transport : dirty-rect calculée par le
        // renderer, cumulée depuis la dernière frame complète, sans diff pixel
        // par pixel côté FFI.
        self.prepare_viewport_frame(&mut dto, &request);
        Ok(dto)
    }

    /// Attache une surface native Android déjà enregistrée côté JNI
    /// (`nativeRegisterSurface`) pour la présentation zéro-copie.
    ///
    /// Retourne `Ok(false)` sur hôte si la surface est inconnue ou si le
    /// renderer GPU ne peut pas la configurer. Sur Android (mode strict
    /// zéro-copie), toute indisponibilité renvoie une erreur typée explicite
    /// afin que Dart affiche un diagnostic au lieu de retomber sur le readback.
    pub fn attach_viewport_surface(
        &self,
        surface_id: u64,
        width: u32,
        height: u32,
    ) -> Result<bool, PixelityError> {
        let Some(target) = viewport_surface_target(surface_id) else {
            if cfg!(target_os = "android") {
                return Err(PixelityError {
                    code: "surface_unavailable".to_string(),
                    message: "Surface native zéro-copie introuvable ou non enregistrée."
                        .to_string(),
                    detail: Some(format!(
                        "surface_id={surface_id} ; vérifier nativeRegisterSurface/JNI \
                         ({})",
                        crate::renderer::RENDERER_BUILD_MARKER
                    )),
                });
            }
            return Ok(false);
        };
        let (width, height) = if width == 0 || height == 0 {
            match registered_surface_size(surface_id) {
                Some(size) => size,
                None => {
                    if cfg!(target_os = "android") {
                        return Err(PixelityError {
                            code: "surface_dimensions_unavailable".to_string(),
                            message: "Dimensions de la surface zéro-copie introuvables."
                                .to_string(),
                            detail: Some(format!("surface_id={surface_id}")),
                        });
                    }
                    return Ok(false);
                }
            }
        } else {
            (width, height)
        };
        let attached = {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            actor
                .attach_viewport_surface(target, width, height)
                .map_err(PixelityError::from)?
        };
        if attached {
            *self
                .attached_surface
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(AttachedSurfaceState {
                surface_id,
                width,
                height,
            });
        }
        Ok(attached)
    }

    /// Reconfigure la surface attachée (rotation, redimensionnement physique).
    ///
    /// Retourne `Ok(false)` si aucune surface n'est attachée ou si la
    /// plateforme ne la prend pas en charge.
    pub fn resize_viewport_surface(&self, width: u32, height: u32) -> Result<bool, PixelityError> {
        if width == 0 || height == 0 {
            return Ok(false);
        }
        let resized = {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            actor
                .resize_viewport_surface(width, height)
                .map_err(PixelityError::from)?
        };
        if resized {
            if let Some(state) = self
                .attached_surface
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .as_mut()
            {
                state.width = width;
                state.height = height;
            }
        }
        Ok(resized)
    }

    /// Détache et libère la surface de présentation directe.
    pub fn detach_viewport_surface(&self) -> Result<(), PixelityError> {
        {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            actor
                .detach_viewport_surface()
                .map_err(PixelityError::from)?;
        }
        *self
            .attached_surface
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        Ok(())
    }

    /// Demande la composition et la présentation directe du viewport sur la
    /// surface attachée, sans copie de pixels.
    ///
    /// Retourne un signal léger `ViewportPresentDto`. Si `presented` est faux
    /// sur hôte (aucune surface, erreur transitoire, repli GPU…), le client
    /// appelle `request_viewport` comme avant. Sur Android (mode strict
    /// zéro-copie), une erreur GPU remonte en `PixelityError` typée et aucune
    /// surface attachée produit un signal explicite `surface_not_attached`.
    /// En cas de redimensionnement natif enregistré via JNI, la surface est
    /// reconfigurée avant la présentation.
    pub fn present_viewport(
        &self,
        request: ViewportRequestDto,
    ) -> Result<ViewportPresentDto, PixelityError> {
        let Some(mut state) = *self
            .attached_surface
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
        else {
            let generation = self.latest_generation();
            return Ok(ViewportPresentDto {
                presented: false,
                width: 0,
                height: 0,
                revision: 0,
                generation,
                fallback_reason: Some("surface_not_attached".to_string()),
            });
        };
        if let Some((width, height)) = registered_surface_size(state.surface_id) {
            if width != state.width || height != state.height {
                let resized = {
                    let guard = self
                        .actor
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    let Some(actor) = guard.as_ref() else {
                        return Err(session_closed());
                    };
                    actor
                        .resize_viewport_surface(width, height)
                        .map_err(PixelityError::from)?
                };
                if resized {
                    state.width = width;
                    state.height = height;
                    *self
                        .attached_surface
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(state);
                }
            }
        }
        let render_request = RenderRequest {
            viewport: request.into(),
            dirty: Vec::new(),
        };
        let (present, generation) = {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            let present = actor
                .present_viewport(render_request)
                .map_err(PixelityError::from)?;
            // La présentation directe ne change pas la génération : évite le
            // clone plein de `SessionSnapshot` par frame présentée.
            let generation = self.latest_generation();
            (present, generation)
        };
        Ok(match present {
            ViewportPresent::Presented {
                width,
                height,
                revision,
            } => ViewportPresentDto {
                presented: true,
                width,
                height,
                revision,
                generation,
                fallback_reason: None,
            },
            ViewportPresent::Fallback { reason } => ViewportPresentDto {
                presented: false,
                width: 0,
                height: 0,
                revision: 0,
                generation,
                fallback_reason: Some(reason),
            },
        })
    }

    /// Réduit le transfert aux zones sales accumulées depuis la dernière frame
    /// complète, à partir des dirty-rects fournies par le renderer.
    fn prepare_viewport_frame(&self, dto: &mut FrameDto, request: &ViewportRequestDto) {
        if dto.width == 0 || dto.height == 0 || dto.pixels.is_empty() {
            return;
        }
        let expected = dto.width as usize * dto.height as usize * 4;
        if dto.pixels.len() != expected {
            return;
        }
        let key = viewport_key(request);
        let full = Rect::from_size(dto.width, dto.height);
        let renderer_dirty = dirty_bounds(&dto.dirty, dto.width, dto.height).unwrap_or(full);
        let mut cache = self
            .viewport_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (compatible, region) = match cache.as_ref() {
            Some(previous)
                if previous.viewport == key
                    && previous.width == dto.width
                    && previous.height == dto.height
                    && previous.premultiplied == dto.premultiplied =>
            {
                (
                    true,
                    previous.dirty.union(&renderer_dirty).intersection(&full),
                )
            }
            _ => (false, full),
        };
        if compatible && !region.is_empty() && region.area() * 2 < full.area() {
            // Crop en place : les lignes sources sont toujours après les
            // destinations, aucun nouveau tampon n'est alloué.
            if let Some(cropped_len) = crop_pixels_to_region_in_place(
                &mut dto.pixels,
                dto.width as usize,
                dto.height as usize,
                region,
            ) {
                dto.region = Some(region.into());
                if let Some(previous) = cache.as_mut() {
                    previous.dirty = region;
                }
                // Libère le verrou du cache avant celui des statistiques.
                drop(cache);
                let mut stats = self
                    .viewport_transport
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                stats.partial_frames = stats.partial_frames.saturating_add(1);
                stats.partial_bytes = stats.partial_bytes.saturating_add(cropped_len as u64);
                stats.partial_crops_in_place = stats.partial_crops_in_place.saturating_add(1);
                return;
            }
        }
        // Frame complète : elle devient la nouvelle référence. Le tampon de
        // pixels appartient à `dto.pixels` (transféré à Dart) et le cache ne
        // conserve que les métadonnées : aucune copie plein cadre.
        let full_bytes = dto.pixels.len() as u64;
        *cache = Some(ViewportCache {
            viewport: key,
            width: dto.width,
            height: dto.height,
            premultiplied: dto.premultiplied,
            dirty: Rect::empty(),
        });
        drop(cache);
        let mut stats = self
            .viewport_transport
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        stats.full_frames = stats.full_frames.saturating_add(1);
        stats.full_bytes = stats.full_bytes.saturating_add(full_bytes);
    }

    /// Arrête le thread de session.
    #[flutter_rust_bridge::frb(sync)]
    pub fn shutdown(&self) {
        let _ = self.persist_recents();
        let mut guard = self
            .actor
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(mut actor) = guard.take() {
            actor.shutdown();
        }
    }

    // --- document ---------------------------------------------------------

    /// Crée un document et réinitialise la session.
    pub fn create_document(&self, spec: NewDocumentSpecDto) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::CreateDocument(spec.into()))?;
        let _ = self.persist_recents();
        Ok(())
    }

    /// Redimensionne le canevas du document courant sans mettre à l'échelle
    /// les calques.
    pub fn resize_canvas(&self, width: u32, height: u32) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ResizeCanvas { width, height })
    }

    /// Ouvre un document récent.
    pub fn open_recent(&self, recent: RecentDocumentDto) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::OpenRecent(recent.into()))?;
        let _ = self.persist_recents();
        Ok(())
    }

    /// Associe le document courant à un emplacement système (`Some`) ou le
    /// marque comme projet temporaire non enregistré (`None`).
    pub fn set_document_location(&self, location: Option<String>) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetDocumentLocation { location })?;
        let _ = self.persist_recents();
        Ok(())
    }

    /// Renomme le document courant et son entrée récente.
    pub fn rename_document(&self, name: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::RenameDocument { name })?;
        let _ = self.persist_recents();
        Ok(())
    }

    /// Ferme le document courant et retire un projet temporaire des récents.
    pub fn discard_document(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::DiscardDocument)?;
        let _ = self.persist_recents();
        Ok(())
    }

    /// Ferme le document courant.
    pub fn close_document(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::CloseDocument)?;
        let _ = self.persist_recents();
        Ok(())
    }

    // --- outils et vue ----------------------------------------------------

    /// Sélectionne un outil.
    pub fn select_tool(&self, id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SelectTool(id))
    }

    /// Affiche ou masque les règles.
    pub fn toggle_rulers(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ToggleRulers)
    }

    /// Affiche ou masque la grille.
    pub fn toggle_grid(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ToggleGrid)
    }

    /// Affiche ou masque les repères.
    pub fn toggle_guides(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ToggleGuides)
    }

    /// Active ou désactive le magnétisme.
    pub fn toggle_snap(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ToggleSnap)
    }

    /// Change d'espace de travail.
    pub fn set_workspace(&self, name: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetWorkspace(name))
    }

    // --- calques ----------------------------------------------------------

    /// Sélectionne un calque.
    pub fn select_layer(&self, id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SelectLayer(id))
    }

    /// Inverse la visibilité d'un calque.
    pub fn toggle_layer_visibility(&self, id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ToggleLayerVisibility(id))
    }

    /// Masque ou affiche tous les calques ciblés en une seule intention.
    pub fn set_layers_visibility(
        &self,
        ids: Vec<String>,
        visible: bool,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetLayersVisibility { ids, visible })
    }

    /// Inverse le verrouillage d'un calque.
    pub fn toggle_layer_lock(&self, id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ToggleLayerLock(id))
    }

    /// Inverse l'état déplié d'un groupe.
    pub fn toggle_layer_expanded(&self, id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ToggleLayerExpanded(id))
    }

    /// Change l'opacité d'un calque.
    pub fn set_layer_opacity(&self, id: String, value: f64) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetLayerOpacity {
            id,
            value: value as f32,
        })
    }

    /// Change le mode de fusion d'un calque.
    pub fn set_layer_blend(&self, id: String, mode: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetLayerBlend { id, mode })
    }

    /// Change l'opacité de remplissage d'un calque.
    pub fn set_layer_fill_opacity(&self, id: String, value: f64) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetLayerFillOpacity {
            id,
            value: value as f32,
        })
    }

    /// Active ou désactive l'écrêtage d'un calque au calque inférieur.
    pub fn set_layer_clipping(&self, id: String, clipping: bool) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetLayerClipping { id, clipping })
    }

    /// Remplace les paramètres du masque bitmap d'un calque.
    pub fn set_layer_mask_settings(
        &self,
        id: String,
        density: f64,
        feather: f64,
        inverted: bool,
        linked: bool,
        disabled: bool,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetLayerMaskSettings {
            id,
            density: density as f32,
            feather: feather as f32,
            inverted,
            linked,
            disabled,
        })
    }

    /// Renomme un calque.
    pub fn rename_layer(&self, id: String, name: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::RenameLayer { id, name })
    }

    /// Ajoute un calque après le calque sélectionné.
    pub fn add_layer(&self, kind: LayerKindDto, name: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::AddLayer {
            kind: kind.into(),
            name,
        })
    }

    /// Duplique un calque.
    pub fn duplicate_layer(&self, id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::DuplicateLayer(id))
    }

    /// Duplique plusieurs calques en une seule intention d'historique.
    pub fn duplicate_layers(&self, ids: Vec<String>) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::DuplicateLayers(ids))
    }

    /// Supprime un calque.
    pub fn delete_layer(&self, id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::DeleteLayer(id))
    }

    /// Supprime plusieurs calques en une seule intention d'historique.
    pub fn delete_layers(&self, ids: Vec<String>) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::DeleteLayers(ids))
    }

    /// Ajoute un groupe en tête de pile.
    pub fn add_group(&self, name: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::AddGroup(name))
    }

    /// Crée un groupe et place le calque ciblé dedans.
    pub fn group_layer(&self, id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::GroupLayer(id))
    }

    /// Crée un groupe et y place tous les calques ciblés.
    pub fn group_layers(&self, ids: Vec<String>) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::GroupLayers(ids))
    }

    /// Ajoute un masque à un calque.
    pub fn add_mask(&self, id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::AddMask(id))
    }

    /// Déplace un calque dans la pile.
    pub fn move_layer(&self, id: String, delta: i32) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::MoveLayer { id, delta })
    }

    // --- vecteur, texte et styles de calque (M7) --------------------------

    /// Ajoute un calque vectoriel après le calque sélectionné.
    pub fn add_vector_layer(
        &self,
        data: VectorDataDto,
        name: Option<String>,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::AddVectorLayer {
            data: data.into(),
            name,
        })
    }

    /// Remplace les données d'un calque vectoriel.
    pub fn update_vector_layer(
        &self,
        id: String,
        data: VectorDataDto,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::UpdateVectorLayer {
            id,
            data: data.into(),
        })
    }

    /// Importe un fichier dans le document courant : image (JPEG, PNG, WebP,
    /// TIFF, HEIC) en calque pixel, SVG en calque vectoriel.
    ///
    /// Le contenu est centré dans le canevas et réduit si nécessaire pour y
    /// tenir sans déformation.
    pub fn import_layer(&self, bytes: Vec<u8>, file_name: String) -> Result<(), PixelityError> {
        if bytes.is_empty() {
            return Err(PixelityError {
                code: "empty_import".to_string(),
                message: "Le fichier sélectionné est vide.".to_string(),
                detail: None,
            });
        }
        let snapshot = self.snapshot();
        let Some(document) = snapshot.document else {
            return Err(no_document());
        };
        let doc_width = document.width.max(1) as f32;
        let doc_height = document.height.max(1) as f32;
        let lower = file_name.to_ascii_lowercase();
        let is_svg = lower.ends_with(".svg") || looks_like_svg(&bytes);
        if is_svg {
            let imported = pixelity_io::parse_svg(&bytes).map_err(PixelityError::from)?;
            let (scale, tx, ty) =
                fit_transform(doc_width, doc_height, imported.width, imported.height);
            let affine = Affine::translation(tx, ty) * Affine::scale(scale);
            let name = imported_layer_name(&file_name, "SVG");
            let mut layers: Vec<(String, VectorData)> = imported
                .layers
                .into_iter()
                .map(|layer| {
                    let mut data = layer.data;
                    transform_imported_vector(&mut data, affine, scale);
                    (layer.name, data)
                })
                .collect();
            if layers.len() == 1 {
                let (_, data) = layers.remove(0);
                self.dispatch(SessionCommand::AddVectorLayer {
                    data,
                    name: Some(name),
                })
            } else {
                self.dispatch(SessionCommand::AddVectorGroup { name, layers })
            }
        } else {
            let decoded = pixelity_io::decode_image(&bytes).map_err(PixelityError::from)?;
            let expected = (decoded.width as usize)
                .checked_mul(decoded.height as usize)
                .and_then(|pixels| pixels.checked_mul(4))
                .ok_or_else(|| PixelityError {
                    code: "invalid_image".to_string(),
                    message: "Dimensions d'image décodée invalides.".to_string(),
                    detail: None,
                })?;
            if decoded.width == 0 || decoded.height == 0 || decoded.pixels.len() != expected {
                return Err(PixelityError {
                    code: "invalid_image".to_string(),
                    message: "Dimensions ou pixels décodés incohérents.".to_string(),
                    detail: None,
                });
            }
            let width = decoded.width;
            let height = decoded.height;
            let pixels = decoded.pixels;
            let grid = TileGrid::from_fn(width, height, |x, y| {
                let offset = ((y as usize) * width as usize + x as usize) * 4;
                Rgba8::new(
                    pixels[offset],
                    pixels[offset + 1],
                    pixels[offset + 2],
                    pixels[offset + 3],
                )
            })
            .into_unbounded();
            let (scale, tx, ty) = fit_transform(doc_width, doc_height, width as f32, height as f32);
            let transform = Affine::translation(tx, ty) * Affine::scale(scale);
            let name = imported_layer_name(&file_name, "Image");
            self.dispatch(SessionCommand::AddRasterLayer {
                name,
                tiles: Arc::new(grid),
                transform,
            })
        }
    }

    /// Fusionne les sous-tracés d'un calque vectoriel en une géométrie unifiée
    /// (union booléenne successive des sous-tracés).
    pub fn merge_vector_paths(&self, id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::MergeVectorPaths { id })
    }

    /// Applique une opération booléenne entre deux calques vectoriels.
    ///
    /// Le tracé résultant est calculé par `pixelity-render-cpu` puis appliqué par
    /// la session : le calque `base_id` reçoit le résultat (sa forme
    /// paramétrique est effacée) et `other_id` est retiré. Un résultat vide est
    /// accepté (la forme peut disparaître, par exemple pour une intersection
    /// disjointe) et reste visible dans l'historique.
    pub fn boolean_vector_layers(
        &self,
        base_id: String,
        other_id: String,
        operation: String,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::BooleanVectorLayers {
            base_id,
            other_id,
            operation,
        })
    }

    /// Démarre une édition de nœuds coalescée sur un calque vectoriel.
    pub fn begin_node_edit(&self, layer_id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::BeginNodeEdit { layer_id })
    }

    /// Met à jour le glissement de nœud en cours (coordonnées locales).
    pub fn update_node_drag(
        &self,
        layer_id: String,
        subpath: u32,
        node: u32,
        part: String,
        x: f32,
        y: f32,
    ) -> Result<(), PixelityError> {
        let part = match part.as_str() {
            "anchor" => CoreNodePart::Anchor,
            "inHandle" | "in_handle" => CoreNodePart::InHandle,
            "outHandle" | "out_handle" => CoreNodePart::OutHandle,
            _ => {
                return Err(PixelityError {
                    code: "invalid_node_part".to_string(),
                    message: format!("Partie de nœud inconnue : {part}"),
                    detail: None,
                })
            }
        };
        self.dispatch(SessionCommand::UpdateNodeDrag {
            layer_id,
            subpath,
            node,
            part,
            x,
            y,
        })
    }

    /// Termine l'édition de nœuds en cours.
    pub fn end_node_edit(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::EndNodeEdit)
    }

    /// Annule l'édition de nœuds en cours.
    pub fn cancel_node_edit(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::CancelNodeEdit)
    }

    /// Supprime un nœud d'un calque vectoriel.
    pub fn delete_node(
        &self,
        layer_id: String,
        subpath: u32,
        node: u32,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::DeleteNode {
            layer_id,
            subpath,
            node,
        })
    }

    /// Insère un nœud au milieu du segment qui suit `node`.
    pub fn insert_node(
        &self,
        layer_id: String,
        subpath: u32,
        node: u32,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::InsertNode {
            layer_id,
            subpath,
            node,
        })
    }

    /// Fait tourner un nœud entre coin, lisse symétrique et poignées
    /// indépendantes.
    pub fn set_node_smooth(
        &self,
        layer_id: String,
        subpath: u32,
        node: u32,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetNodeSmooth {
            layer_id,
            subpath,
            node,
        })
    }

    /// Positionne précisément l'ancre d'un nœud (coordonnées locales).
    pub fn set_node_position(
        &self,
        layer_id: String,
        subpath: u32,
        node: u32,
        x: f32,
        y: f32,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetNodePosition {
            layer_id,
            subpath,
            node,
            x,
            y,
        })
    }

    /// Définit le rayon d'un coin arrondi : convertit un coin droit en deux
    /// nœuds tangents ou ajuste un arrondi existant (rayon 0 : coin net).
    pub fn round_node_corner(
        &self,
        layer_id: String,
        subpath: u32,
        node: u32,
        radius: f32,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::RoundNodeCorner {
            layer_id,
            subpath,
            node,
            radius,
        })
    }

    /// Ajoute une forme à un calque vectoriel existant.
    pub fn append_shape_to_vector_layer(
        &self,
        layer_id: String,
        shape: ShapeGeometryDto,
        fill: Option<FillDto>,
        stroke: Option<PathStrokeDto>,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::AppendShapeToVectorLayer {
            layer_id,
            shape: shape.into(),
            fill: fill.map(Into::into),
            stroke: stroke.map(Into::into),
        })
    }

    /// Applique un remplissage (couleur ou dégradé) à un calque vectoriel.
    pub fn set_vector_fill(
        &self,
        layer_id: String,
        fill: Option<FillDto>,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetVectorFill {
            layer_id,
            fill: fill.map(Into::into),
        })
    }

    /// Ajoute un calque de remplissage (couleur unie ou dégradé) avec un
    /// masque vectoriel optionnel.
    pub fn add_fill_layer(
        &self,
        fill: FillDto,
        vector_mask: Option<VectorDataDto>,
        name: Option<String>,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::AddFillLayer {
            fill: fill.into(),
            vector_mask: vector_mask.map(Into::into),
            name,
        })
    }

    /// Définit ou efface le remplissage d'un calque `Fill`.
    pub fn set_layer_fill(
        &self,
        layer_id: String,
        fill: Option<FillDto>,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetLayerFill {
            layer_id,
            fill: fill.map(Into::into),
        })
    }

    /// Définit ou efface le masque vectoriel d'un calque.
    pub fn set_layer_vector_mask(
        &self,
        layer_id: String,
        vector_mask: Option<VectorDataDto>,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetLayerVectorMask {
            layer_id,
            vector_mask: vector_mask.map(Into::into),
        })
    }

    /// Applique un contour (couleur ou dégradé) à un calque vectoriel.
    pub fn set_vector_stroke(
        &self,
        layer_id: String,
        stroke: Option<PathStrokeDto>,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetVectorStroke {
            layer_id,
            stroke: stroke.map(Into::into),
        })
    }

    /// Ajoute un calque texte après le calque sélectionné.
    pub fn add_text_layer(&self, data: TextDataDto) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::AddTextLayer(data.into()))
    }

    /// Met à jour le contenu et le style d'un calque texte.
    pub fn update_text_layer(&self, id: String, data: TextDataDto) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::UpdateTextLayer {
            id,
            data: data.into(),
        })
    }

    /// Convertit un calque texte en calque vectoriel (contour des glyphes).
    ///
    /// Le tracé cible du texte sur tracé, s'il pointe vers un calque
    /// vectoriel, est résolu avant l'appel au moteur texte. Les erreurs de
    /// façonnage remontent avec leur code stable (`text_unavailable`,
    /// `font_not_found`…).
    pub fn convert_text_to_vector(&self, id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ConvertTextToVector { id })
    }

    /// Convertit des calques non Pixel en calques Pixel (« Tramer »).
    pub fn tramer_layers(&self, layer_ids: Vec<String>) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::TramerLayers { layer_ids })
    }

    /// Démarre le redimensionnement interactif d'une boîte texte.
    pub fn begin_text_frame_resize(&self, id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::BeginTextFrameResize { id })
    }

    /// Met à jour la boîte texte pendant le geste de redimensionnement.
    pub fn update_text_frame_resize(
        &self,
        id: String,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::UpdateTextFrameResize {
            id,
            x,
            y,
            width,
            height,
        })
    }

    /// Termine le redimensionnement interactif de la boîte texte.
    pub fn end_text_frame_resize(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::EndTextFrameResize)
    }

    /// Annule le redimensionnement interactif de la boîte texte.
    pub fn cancel_text_frame_resize(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::CancelTextFrameResize)
    }

    /// Définit ou efface le style non destructif d'un calque.
    pub fn set_layer_style(
        &self,
        id: String,
        style: Option<LayerStyleDto>,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetLayerStyle {
            id,
            style: style.map(Into::into),
        })
    }

    // --- sélections (M4) --------------------------------------------------

    /// Sélectionne un rectangle (coordonnées du document affiché).
    #[allow(clippy::too_many_arguments)]
    pub fn select_rectangle(
        &self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        feather: f32,
        mode: String,
        antialias: bool,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SelectRectangle {
            x,
            y,
            width,
            height,
            feather,
            mode,
            antialias,
        })
    }

    /// Sélectionne une ellipse inscrite dans un rectangle.
    #[allow(clippy::too_many_arguments)]
    pub fn select_ellipse(
        &self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        feather: f32,
        mode: String,
        antialias: bool,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SelectEllipse {
            x,
            y,
            width,
            height,
            feather,
            mode,
            antialias,
        })
    }

    /// Sélection au lasso libre.
    pub fn select_lasso(
        &self,
        points: Vec<PointDto>,
        smooth: f32,
        feather: f32,
        mode: String,
        antialias: bool,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SelectLasso {
            points: points.into_iter().map(Into::into).collect(),
            smooth,
            feather,
            mode,
            antialias,
        })
    }

    /// Sélection polygonale.
    pub fn select_polygon(
        &self,
        points: Vec<PointDto>,
        feather: f32,
        mode: String,
        antialias: bool,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SelectPolygon {
            points: points.into_iter().map(Into::into).collect(),
            feather,
            mode,
            antialias,
        })
    }

    /// Baguette magique.
    #[allow(clippy::too_many_arguments)]
    pub fn magic_wand(
        &self,
        x: i32,
        y: i32,
        tolerance: f32,
        contiguous: bool,
        sample_all: bool,
        feather: f32,
        mode: String,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::MagicWand {
            x,
            y,
            tolerance,
            contiguous,
            sample_all,
            feather,
            mode,
        })
    }

    /// Sélection par plage de couleurs.
    #[allow(clippy::too_many_arguments)]
    pub fn color_range_select(
        &self,
        x: i32,
        y: i32,
        range: f32,
        smoothness: f32,
        sample_all: bool,
        mode: String,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ColorRangeSelect {
            x,
            y,
            range,
            smoothness,
            sample_all,
            mode,
        })
    }

    /// Démarre une sélection par couleur interactive (aperçu live).
    pub fn begin_color_selection(
        &self,
        x: i32,
        y: i32,
        tolerance: f32,
        mode: String,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::BeginColorSelection {
            x,
            y,
            tolerance,
            mode,
        })
    }

    /// Met à jour la tolérance de la sélection par couleur interactive.
    pub fn update_color_selection(&self, tolerance: f32) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::UpdateColorSelection { tolerance })
    }

    /// Valide la sélection par couleur interactive.
    pub fn end_color_selection(&self, tolerance: f32) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::EndColorSelection { tolerance })
    }

    /// Annule la prévisualisation de sélection par couleur.
    pub fn cancel_color_selection(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::CancelColorSelection)
    }

    /// Inverse la sélection active.
    pub fn invert_selection(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::InvertSelection)
    }

    /// Adoucit le contour de la sélection active.
    pub fn feather_selection(&self, radius: f32) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::FeatherSelection { radius })
    }

    /// Dilate la sélection active.
    pub fn grow_selection(&self, radius: i32) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::GrowSelection { radius })
    }

    /// Contracte la sélection active.
    pub fn shrink_selection(&self, radius: i32) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ShrinkSelection { radius })
    }

    /// Efface la sélection active.
    pub fn clear_selection(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ClearSelection)
    }

    /// Convertit la sélection active en masque du calque.
    pub fn mask_from_selection(&self, layer_id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::MaskFromSelection { layer_id })
    }

    // --- peinture (M4) ----------------------------------------------------

    /// Démarre un trait avec l'outil actif.
    pub fn begin_stroke(
        &self,
        x: f32,
        y: f32,
        pressure: f32,
        tilt_x: f32,
        tilt_y: f32,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::BeginStroke {
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
        })
    }

    /// Poursuit le trait en cours.
    pub fn update_stroke(
        &self,
        x: f32,
        y: f32,
        pressure: f32,
        tilt_x: f32,
        tilt_y: f32,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::UpdateStroke {
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
        })
    }

    /// Termine le trait en cours.
    pub fn end_stroke(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::EndStroke)
    }

    /// Annule le trait en cours sans entrée d'historique.
    pub fn cancel_stroke(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::CancelStroke)
    }

    /// Applique un remplissage par diffusion au point cliqué.
    ///
    /// La couleur et l'opacité proviennent des contrôles `tool:fill` de la
    /// session ; la tolérance est passée explicitement pour permettre au clic
    /// d'utiliser 100 % et au glissement de faire varier la valeur.
    pub fn flood_fill(
        &self,
        x: f32,
        y: f32,
        tolerance: f32,
        contiguous: bool,
        sample_all: bool,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::FloodFill {
            x,
            y,
            tolerance,
            contiguous,
            sample_all,
        })
    }

    /// Démarre un remplissage interactif avec une première prévisualisation.
    pub fn begin_flood_fill(
        &self,
        x: f32,
        y: f32,
        tolerance: f32,
        contiguous: bool,
        sample_all: bool,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::BeginFloodFill {
            x,
            y,
            tolerance,
            contiguous,
            sample_all,
        })
    }

    /// Met à jour la prévisualisation du remplissage interactif.
    pub fn update_flood_fill(&self, tolerance: f32) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::UpdateFloodFill { tolerance })
    }

    /// Valide le remplissage interactif en cours.
    pub fn end_flood_fill(&self, tolerance: f32) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::EndFloodFill { tolerance })
    }

    /// Annule le remplissage interactif en cours.
    pub fn cancel_flood_fill(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::CancelFloodFill)
    }

    // --- recadrage et transformation (M4) ---------------------------------

    /// Applique un recadrage non destructif avec redressement.
    pub fn apply_crop(
        &self,
        x: f32,
        y: f32,
        width: u32,
        height: u32,
        angle_degrees: f32,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ApplyCrop {
            x,
            y,
            width,
            height,
            angle_degrees,
        })
    }

    /// Rétablit le canevas source entier.
    pub fn clear_crop(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ClearCrop)
    }

    /// Rogne le calque sélectionné (masque rectangulaire) sans redimensionner
    /// le document.
    pub fn crop_layers(
        &self,
        x: f32,
        y: f32,
        width: u32,
        height: u32,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::CropLayers {
            x,
            y,
            width,
            height,
        })
    }

    // --- actions automatiques classiques (M8) ------------------------------

    /// Amélioration automatique (AIM-03) : ajoute des réglages M5 non
    /// destructifs en une seule entrée d'historique.
    pub fn auto_enhance(&self, strength: f32, preserve_tone: bool) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::AutoEnhance {
            strength,
            preserve_tone,
        })
    }

    /// Suppression de fond automatique (AIM-02) : écrit un masque doux éditable
    /// sur le calque raster cible sans modifier ses pixels.
    pub fn remove_background(
        &self,
        layer_id: String,
        tolerance: f32,
        edge_refine: bool,
        feather: f32,
        sample_all: bool,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::RemoveBackground {
            layer_id,
            tolerance,
            edge_refine,
            feather,
            sample_all,
        })
    }

    /// Recadrage et redressement automatiques (AIM-05) non destructifs.
    ///
    /// `angle_degrees` nul détecte automatiquement l'horizon.
    pub fn auto_crop(
        &self,
        angle_degrees: Option<f32>,
        auto_crop: bool,
        ratio: String,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::AutoCrop {
            angle_degrees,
            auto_crop,
            ratio,
        })
    }

    /// Super-résolution classique (AIM-01) du document courant.
    pub fn super_resolution(
        &self,
        factor: f32,
        denoise: bool,
        face: bool,
        engine: String,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SuperResolution {
            factor,
            denoise,
            face,
            engine,
        })
    }

    /// Démarre un geste de déplacement groupé de plusieurs calques.
    pub fn begin_layers_transform(&self, ids: Vec<String>) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::BeginLayersTransform { ids })
    }

    /// Démarre un geste de déplacement interactif coalescé.
    pub fn begin_layer_transform(&self, id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::BeginLayerTransform { id })
    }

    /// Met à jour le déplacement cumulé du geste en cours.
    pub fn update_layer_transform(
        &self,
        id: String,
        dx: f32,
        dy: f32,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::UpdateLayerTransform { id, dx, dy })
    }

    /// Termine le geste de déplacement interactif.
    pub fn end_layer_transform(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::EndLayerTransform)
    }

    /// Annule le geste de déplacement interactif et restaure l'état initial.
    pub fn cancel_layer_transform(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::CancelLayerTransform)
    }

    /// Définit la transformation affine d'un calque.
    pub fn set_layer_transform(
        &self,
        id: String,
        transform: TransformDto,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetLayerTransform {
            id,
            transform: transform.into(),
        })
    }

    /// Définit en une seule transaction les transformations de plusieurs
    /// calques (sélection multiple ou groupe redimensionné/roté).
    pub fn set_layers_transform(
        &self,
        ids: Vec<String>,
        transforms: Vec<TransformDto>,
    ) -> Result<(), PixelityError> {
        if ids.len() != transforms.len() {
            return Err(PixelityError {
                code: "invalid_transform".to_string(),
                message: "Nombre d'identifiants et de transformations incohérent.".to_string(),
                detail: None,
            });
        }
        let transforms = ids
            .into_iter()
            .zip(transforms.into_iter().map(Affine::from))
            .collect();
        self.dispatch(SessionCommand::SetLayersTransform { transforms })
    }

    /// Translate un calque.
    pub fn translate_layer(&self, id: String, dx: f32, dy: f32) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::TranslateLayer { id, dx, dy })
    }

    /// Retourne un calque horizontalement ou verticalement.
    pub fn flip_layer(&self, id: String, horizontal: bool) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::FlipLayer { id, horizontal })
    }

    /// Tourne un calque autour de son centre.
    pub fn rotate_layer(&self, id: String, degrees: f32) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::RotateLayer { id, degrees })
    }

    /// Remet la transformation d'un calque à l'identité.
    pub fn reset_layer_transform(&self, id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ResetLayerTransform { id })
    }

    /// Démarre ou poursuit une déformation par grille 3×3 du calque raster.
    pub fn begin_layer_warp(&self, layer_id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::BeginLayerWarp { layer_id })
    }

    /// Met à jour l'aperçu de la déformation (neuf points document
    /// ligne par ligne, haut-gauche → bas-droite).
    pub fn update_layer_warp(
        &self,
        layer_id: String,
        points: Vec<PointDto>,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::UpdateLayerWarp {
            layer_id,
            points: points.into_iter().map(Into::into).collect(),
        })
    }

    /// Valide la déformation en cours (une seule entrée d'historique).
    pub fn commit_layer_warp(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::CommitLayerWarp)
    }

    /// Annule la déformation en cours et restaure le calque d'origine.
    pub fn cancel_layer_warp(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::CancelLayerWarp)
    }

    // --- descripteurs -----------------------------------------------------

    /// Enregistre une valeur numérique de contrôle.
    pub fn set_number(
        &self,
        owner_id: String,
        control_id: String,
        value: f64,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetNumber {
            owner_id,
            control_id,
            value,
        })
    }

    /// Enregistre une valeur de choix de contrôle.
    pub fn set_choice(
        &self,
        owner_id: String,
        control_id: String,
        value: String,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetChoice {
            owner_id,
            control_id,
            value,
        })
    }

    /// Réinitialise les contrôles d'un propriétaire.
    pub fn reset_owner(&self, owner_id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ResetOwner(owner_id))
    }

    /// Applique atomiquement des dérogations de contrôles à un propriétaire.
    ///
    /// `remove` est appliqué avant `numbers` et `choices` ; les contrôles non
    /// mentionnés sont conservés. Permet aux éditeurs PSD structurés de retirer
    /// les clés obsolètes (ex. points de courbe supprimés) sans réinitialiser
    /// les contrôles standard du propriétaire.
    pub fn set_controls(
        &self,
        owner_id: String,
        numbers: Vec<ControlNumberDto>,
        choices: Vec<ControlChoiceDto>,
        remove: Vec<String>,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetControls {
            owner_id,
            numbers: numbers.into_iter().map(Into::into).collect(),
            choices: choices.into_iter().map(Into::into).collect(),
            remove,
        })
    }

    // --- réglages ---------------------------------------------------------

    /// Applique un réglage.
    pub fn apply_adjustment(&self, info: AdjustmentInfoDto) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ApplyAdjustment(info.into()))
    }

    /// Applique un réglage et fixe ses dérogations initiales en une commande.
    pub fn apply_adjustment_with_controls(
        &self,
        info: AdjustmentInfoDto,
        numbers: Vec<ControlNumberDto>,
        choices: Vec<ControlChoiceDto>,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ApplyAdjustmentWithControls {
            info: info.into(),
            numbers: numbers.into_iter().map(Into::into).collect(),
            choices: choices.into_iter().map(Into::into).collect(),
        })
    }

    /// Active ou désactive le contournement des réglages (avant/après).
    pub fn set_preview_bypass(&self, enabled: bool) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetPreviewBypass(enabled))
    }

    /// Change le profil colorimétrique du document.
    pub fn set_document_profile(&self, profile: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetDocumentProfile(profile))
    }

    /// Calcule l'histogramme de l'image composée courante.
    ///
    /// Bloquant sur le thread de travail FFI comme l'export ; les commandes
    /// précédentes sont appliquées avant que la requête ne soit traitée.
    pub fn request_histogram(&self) -> Result<HistogramDto, PixelityError> {
        let guard = self
            .actor
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(actor) = guard.as_ref() else {
            return Err(session_closed());
        };
        actor
            .histogram()
            .map(HistogramDto::from)
            .map_err(Into::into)
    }

    /// Retire un réglage.
    pub fn remove_adjustment(&self, instance_id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::RemoveAdjustment(instance_id))
    }

    /// Active ou désactive un réglage.
    pub fn toggle_adjustment(&self, instance_id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ToggleAdjustment(instance_id))
    }

    // --- effets non destructifs (M8) --------------------------------------

    /// Ajoute un effet (valeurs par défaut du catalogue) à la pile d'un calque.
    ///
    /// Les contrôles de l'instance créée sont adressés par
    /// `SetNumber`/`SetChoice` sous le propriétaire `effect:<instance_id>`.
    pub fn add_effect(&self, layer_id: String, effect_id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::AddEffect {
            layer_id,
            effect_id,
        })
    }

    /// Retire un effet de la pile d'un calque et efface ses contrôles.
    pub fn remove_effect(
        &self,
        layer_id: String,
        instance_id: String,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::RemoveEffect {
            layer_id,
            instance_id,
        })
    }

    /// Active ou désactive un effet de la pile d'un calque.
    pub fn toggle_effect(
        &self,
        layer_id: String,
        instance_id: String,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::ToggleEffect {
            layer_id,
            instance_id,
        })
    }

    /// Déplace un effet dans la pile ordonnée d'un calque.
    pub fn move_effect(
        &self,
        layer_id: String,
        instance_id: String,
        delta: i32,
    ) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::MoveEffect {
            layer_id,
            instance_id,
            delta,
        })
    }

    /// Applique définitivement les effets d'un calque raster dans ses tuiles.
    pub fn rasterize_effects(&self, layer_id: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::RasterizeEffects { layer_id })
    }

    // --- historique -------------------------------------------------------

    /// Annule la dernière commande.
    pub fn undo(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::Undo)
    }

    /// Rétablit la commande annulée.
    pub fn redo(&self) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::Redo)
    }

    /// Saute à un état d'historique.
    pub fn jump_history(&self, index: i64) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::JumpHistory(index))
    }

    /// Journalise une action déclenchée par l'interface.
    pub fn push_history(&self, label: String, icon: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::PushHistory { label, icon })
    }

    // --- préférences ------------------------------------------------------

    /// Active ou désactive l'enregistrement automatique.
    pub fn set_autosave(&self, value: bool) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetAutosave(value))?;
        let _ = self.persist_preferences();
        Ok(())
    }

    /// Change la période d'enregistrement automatique.
    pub fn set_autosave_seconds(&self, seconds: u32) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetAutosaveSeconds(seconds))?;
        let _ = self.persist_preferences();
        Ok(())
    }

    /// Change la profondeur d'historique.
    pub fn set_undo_depth(&self, depth: u32) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetUndoDepth(depth))?;
        let _ = self.persist_preferences();
        Ok(())
    }

    /// Change la langue.
    pub fn set_language(&self, value: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetLanguage(value))?;
        let _ = self.persist_preferences();
        Ok(())
    }

    /// Change le thème.
    pub fn set_theme_name(&self, value: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetThemeName(value))?;
        let _ = self.persist_preferences();
        Ok(())
    }

    /// Change l'interpolation d'affichage.
    pub fn set_interpolation(&self, value: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetInterpolation(value))?;
        let _ = self.persist_preferences();
        Ok(())
    }

    /// Affiche ou masque le curseur de pinceau.
    pub fn set_brush_cursor(&self, value: bool) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetBrushCursor(value))?;
        let _ = self.persist_preferences();
        Ok(())
    }

    /// Change le côté du rail d'outils.
    pub fn set_tool_rail_side(&self, value: String) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetToolRailSide(value))?;
        let _ = self.persist_preferences();
        Ok(())
    }

    /// Active ou désactive les panneaux compacts.
    pub fn set_compact_panels(&self, value: bool) -> Result<(), PixelityError> {
        self.dispatch(SessionCommand::SetCompactPanels(value))?;
        let _ = self.persist_preferences();
        Ok(())
    }
}

/// Réduit le transfert FFI aux zones réellement modifiées quand elles
/// occupent moins de la moitié de la frame. Le client recompose le reste à
fn session_closed() -> PixelityError {
    PixelityError {
        code: "session_closed".to_string(),
        message: "La session est fermée.".to_string(),
        detail: None,
    }
}

fn no_document() -> PixelityError {
    PixelityError {
        code: "no_document".to_string(),
        message: "Aucun document ouvert.".to_string(),
        detail: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    fn handle_with_events() -> (SessionHandle, mpsc::Receiver<SessionEventDto>) {
        let (tx, rx) = mpsc::channel();
        let actor = SessionActor::spawn(move |event| {
            let _ = tx.send(event.into());
        })
        .expect("acteur de test");
        let latest = actor.snapshot_cache();
        (
            SessionHandle {
                actor: Mutex::new(Some(actor)),
                sink: Arc::new(Mutex::new(None)),
                latest,
                storage_dir: Mutex::new(None),
                renderer_diagnostics: Arc::new(Mutex::new(RendererDiagnostics::cpu())),
                renderer_config: RendererConfig::cpu_only(),
                viewport_cache: Mutex::new(None),
                attached_surface: Mutex::new(None),
                viewport_transport: Mutex::new(ViewportTransportStats::default()),
                thumbnail_renderer: Mutex::new(pixelity_render_cpu::CpuRenderer::new()),
                import_report: Mutex::new(None),
            },
            rx,
        )
    }

    #[test]
    fn layer_thumbnail_renvoie_un_png_pour_un_calque_de_contenu() {
        let handle = create_cpu_session().expect("session CPU");
        let bytes = handle
            .layer_thumbnail("l-bg".to_string(), 64)
            .expect("vignette");
        assert!(!bytes.is_empty());
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        // Calque de réglage sans pixels : aucun contenu à afficher.
        let empty = handle
            .layer_thumbnail("l-adjust".to_string(), 64)
            .expect("vignette vide");
        assert!(empty.is_empty());
        // Calque inexistant : vecteur vide également.
        let missing = handle
            .layer_thumbnail("l-404".to_string(), 64)
            .expect("calque absent");
        assert!(missing.is_empty());
    }

    fn create_cpu_session() -> Result<SessionHandle, PixelityError> {
        let selected = crate::renderer::select_renderer(
            &RendererConfig::cpu_only(),
            Box::new(pixelity_render_cpu::CpuRenderer::new()),
            None,
        );
        create_session_with_renderer(selected)
    }

    /// Faux renderer GPU : renvoie un tampon partagé, pour vérifier le
    /// transport FFI (prémultiplication, diff partiel, cache) sans dépendre
    /// d'un adaptateur wgpu réel.
    struct SharedBufferGpuRenderer {
        pixels: Arc<Mutex<Vec<u8>>>,
        dirty: Arc<Mutex<Vec<Rect>>>,
        premultiplied: bool,
    }

    impl pixelity_app::ports::Renderer for SharedBufferGpuRenderer {
        fn render_viewport(
            &mut self,
            document: &pixelity_core::DocModel,
            request: &RenderRequest,
        ) -> pixelity_app::ports::PortResult<pixelity_app::ports::Frame> {
            let (width, height) = request.viewport.output_size();
            let pixels = self
                .pixels
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            let dirty = self
                .dirty
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            Ok(pixelity_app::ports::Frame {
                width,
                height,
                pixels,
                revision: document.revision,
                dirty,
                premultiplied: self.premultiplied,
            })
        }
    }

    fn create_fake_gpu_session_with_format(
        pixels: Arc<Mutex<Vec<u8>>>,
        dirty: Arc<Mutex<Vec<Rect>>>,
        premultiplied: bool,
    ) -> Result<SessionHandle, PixelityError> {
        let selected = crate::renderer::select_renderer(
            &crate::renderer::RendererConfig {
                preference: crate::renderer::RendererPreference::Auto,
                gpu_feature_enabled: true,
                gpu_platform_supported: true,
            },
            Box::new(pixelity_render_cpu::CpuRenderer::new()),
            Some(Box::new(move || {
                Ok(crate::renderer::GpuRendererInit {
                    renderer: Box::new(SharedBufferGpuRenderer {
                        pixels,
                        dirty,
                        premultiplied,
                    }),
                    adapter_name: Some("Fake GPU".to_string()),
                    device_backend: Some("vulkan".to_string()),
                    capabilities: pixelity_app::ports::RendererCapabilities::default(),
                })
            })),
        );
        create_session_with_renderer(selected)
    }

    fn create_fake_gpu_session(
        pixels: Arc<Mutex<Vec<u8>>>,
        dirty: Arc<Mutex<Vec<Rect>>>,
    ) -> Result<SessionHandle, PixelityError> {
        create_fake_gpu_session_with_format(pixels, dirty, false)
    }

    fn transport_stats(handle: &SessionHandle) -> ViewportTransportStats {
        *handle
            .viewport_transport
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[test]
    fn premultiplication_rust_equivalente_a_dart() {
        let mut pixels = vec![
            200, 150, 100, 0, // alpha 0 -> noir transparent
            10, 20, 30, 255, // opaque inchangé
            200, 100, 50, 128, // poids alpha
        ];
        premultiply_rgba_in_place(&mut pixels);
        assert_eq!(&pixels[0..4], &[0, 0, 0, 0]);
        assert_eq!(&pixels[4..8], &[10, 20, 30, 255]);
        assert_eq!(&pixels[8..12], &[100, 50, 25, 128]);
    }

    #[test]
    fn dirty_bounds_fusionne_les_zones_du_renderer() {
        let rects = [
            RectDto {
                x: 2,
                y: 1,
                width: 2,
                height: 2,
            },
            RectDto {
                x: 3,
                y: 2,
                width: 1,
                height: 1,
            },
        ];
        assert_eq!(dirty_bounds(&rects, 8, 8), Some(Rect::new(2, 1, 2, 2)));
        assert_eq!(dirty_bounds(&[], 8, 8), None);
    }

    #[test]
    fn crop_en_place_conserve_les_pixels_de_la_region_sans_reallouer() {
        let (width, height) = (5usize, 4usize);
        let mut pixels: Vec<u8> = (0..(width * height))
            .flat_map(|index| [index as u8, 0, 0, 255])
            .collect();
        let capacity = pixels.capacity();
        let region = Rect::new(1, 1, 3, 2);
        let cropped_len =
            crop_pixels_to_region_in_place(&mut pixels, width, height, region).expect("crop");
        assert_eq!(cropped_len, 3 * 2 * 4);
        assert_eq!(pixels.len(), cropped_len);
        assert_eq!(pixels.capacity(), capacity, "aucune réallocation en place");
        let expected: Vec<u8> = [6usize, 7, 8, 11, 12, 13]
            .into_iter()
            .flat_map(|index| [index as u8, 0, 0, 255])
            .collect();
        assert_eq!(pixels, expected);

        // Région hors bornes : refus sans modifier le tampon.
        let intact = pixels.clone();
        assert_eq!(
            crop_pixels_to_region_in_place(&mut pixels, width, height, Rect::new(3, 0, 3, 1)),
            None
        );
        assert_eq!(pixels, intact);
    }

    #[test]
    fn generation_frame_et_presentation_suit_les_commandes() {
        let handle = create_cpu_session().expect("session");
        small_document(&handle, "Génération", 32, 32);
        let generation = handle.snapshot().generation;
        let frame = handle.request_viewport(viewport_32()).expect("frame");
        assert_eq!(frame.generation, generation);

        handle.toggle_rulers().expect("règles");
        let generation = handle.snapshot().generation;
        assert!(generation > 0);
        let present = handle
            .present_viewport(viewport_32())
            .expect("signal sans surface");
        assert!(!present.presented);
        assert_eq!(present.generation, generation);
        let frame = handle.request_viewport(viewport_32()).expect("frame");
        assert_eq!(frame.generation, generation);

        handle.toggle_grid().expect("grille");
        let generation = handle.snapshot().generation;
        let frame = handle.request_viewport(viewport_32()).expect("frame");
        assert_eq!(frame.generation, generation);
        handle.shutdown();
    }

    #[test]
    fn frame_gpu_transportee_premultipliee_et_patchee_partiellement() {
        let shared = Arc::new(Mutex::new(vec![0u8; 8 * 8 * 4]));
        let dirty = Arc::new(Mutex::new(Vec::new()));
        {
            let mut pixels = shared.lock().unwrap();
            pixels[0..4].copy_from_slice(&[200, 100, 50, 128]);
        }
        let handle = create_fake_gpu_session(Arc::clone(&shared), Arc::clone(&dirty))
            .expect("session GPU simulée");
        assert_eq!(handle.renderer_diagnostics().active_backend, "gpu");
        small_document(&handle, "Transport GPU", 8, 8);
        let viewport = ViewportRequestDto {
            x: 0.0,
            y: 0.0,
            width: 8.0,
            height: 8.0,
            out_width: 8,
            out_height: 8,
        };
        let first = handle.request_viewport(viewport).expect("frame GPU");
        assert!(first.premultiplied);
        assert_eq!(first.region, None);
        assert_eq!(first.pixels.len(), 8 * 8 * 4);
        assert_eq!(&first.pixels[0..4], &[100, 50, 25, 128]);

        // Modification d'un petit bloc signalée par la dirty-rect du renderer :
        // le transport ne renvoie que cette région, déjà prémultipliée.
        {
            let mut pixels = shared.lock().unwrap();
            for y in 2..4 {
                for x in 2..4 {
                    let offset = (y * 8 + x) * 4;
                    pixels[offset..offset + 4].copy_from_slice(&[200, 100, 50, 128]);
                }
            }
            *dirty.lock().unwrap() = vec![Rect::new(2, 2, 2, 2)];
        }
        let second = handle.request_viewport(viewport).expect("frame partielle");
        assert!(second.premultiplied);
        let region = second.region.expect("région partielle");
        assert_eq!(
            (region.x, region.y, region.width, region.height),
            (2, 2, 2, 2)
        );
        assert_eq!(second.pixels.len(), 2 * 2 * 4);
        assert_eq!(&second.pixels[0..4], &[100, 50, 25, 128]);

        // Changer tout le cadre force une frame complète (pas de patch).
        {
            let mut pixels = shared.lock().unwrap();
            for chunk in pixels.chunks_exact_mut(4) {
                chunk.copy_from_slice(&[255, 0, 0, 255]);
            }
            *dirty.lock().unwrap() = vec![Rect::from_size(8, 8)];
        }
        let third = handle.request_viewport(viewport).expect("frame complète");
        assert!(third.premultiplied);
        assert_eq!(third.region, None);
        assert_eq!(third.pixels.len(), 8 * 8 * 4);
        let stats = transport_stats(&handle);
        assert_eq!(stats.full_frames, 2);
        assert_eq!(stats.partial_frames, 1);
        assert_eq!(stats.full_bytes, 2 * 8 * 8 * 4);
        assert_eq!(stats.partial_bytes, 2 * 2 * 4);
        assert_eq!(stats.partial_crops_in_place, 1);
        assert_eq!(stats.full_cache_clones, 0);
        // Le faux renderer legacy renvoie du droit : une passe CPU par frame.
        assert_eq!(stats.premultiply_passes, 3);
        assert_eq!(stats.premultiply_bytes, 3 * 8 * 8 * 4);
        handle.shutdown();
    }

    #[test]
    fn frame_gpu_deja_premultipliee_evite_la_passe_cpu_et_reutilise_le_cache() {
        let shared = Arc::new(Mutex::new(vec![0u8; 8 * 8 * 4]));
        let dirty = Arc::new(Mutex::new(Vec::new()));
        {
            let mut pixels = shared.lock().unwrap();
            pixels[0..4].copy_from_slice(&[100, 50, 25, 128]);
        }
        let handle =
            create_fake_gpu_session_with_format(Arc::clone(&shared), Arc::clone(&dirty), true)
                .expect("session GPU prémultipliée");
        small_document(&handle, "GPU prémultiplié", 8, 8);
        let viewport = ViewportRequestDto {
            x: 0.0,
            y: 0.0,
            width: 8.0,
            height: 8.0,
            out_width: 8,
            out_height: 8,
        };
        let first = handle.request_viewport(viewport).expect("frame GPU");
        assert!(first.premultiplied);
        assert_eq!(&first.pixels[0..4], &[100, 50, 25, 128]);
        let stats = transport_stats(&handle);
        assert_eq!(stats.full_frames, 1);
        assert_eq!(stats.full_bytes, 8 * 8 * 4);
        assert_eq!(stats.premultiply_passes, 0);
        assert_eq!(stats.premultiply_bytes, 0);
        assert_eq!(stats.full_cache_clones, 0);

        {
            let mut pixels = shared.lock().unwrap();
            for y in 2..4 {
                for x in 2..4 {
                    let offset = (y * 8 + x) * 4;
                    pixels[offset..offset + 4].copy_from_slice(&[100, 50, 25, 128]);
                }
            }
            *dirty.lock().unwrap() = vec![Rect::new(2, 2, 2, 2)];
        }
        let partial = handle.request_viewport(viewport).expect("patch GPU");
        assert!(partial.premultiplied);
        assert_eq!(
            partial
                .region
                .as_ref()
                .map(|r| (r.x, r.y, r.width, r.height)),
            Some((2, 2, 2, 2))
        );
        assert_eq!(&partial.pixels[0..4], &[100, 50, 25, 128]);
        let stats = transport_stats(&handle);
        assert_eq!(stats.full_frames, 1);
        assert_eq!(stats.partial_frames, 1);
        assert_eq!(stats.partial_bytes, 2 * 2 * 4);
        assert_eq!(stats.partial_crops_in_place, 1);
        assert_eq!(stats.premultiply_passes, 0);
        assert_eq!(stats.full_cache_clones, 0);

        // Le cache est réutilisé (mêmes métadonnées) sans cloner la base
        // lorsqu'une frame complète suivante remplace la référence.
        *dirty.lock().unwrap() = vec![Rect::from_size(8, 8)];
        let second_full = handle.request_viewport(viewport).expect("frame complète");
        assert_eq!(second_full.region, None);
        assert_eq!(second_full.pixels.len(), 8 * 8 * 4);
        let stats = transport_stats(&handle);
        assert_eq!(stats.full_frames, 2);
        assert_eq!(stats.full_bytes, 2 * 8 * 8 * 4);
        assert_eq!(stats.partial_frames, 1);
        assert_eq!(stats.premultiply_passes, 0);
        assert_eq!(stats.full_cache_clones, 0);
        handle.shutdown();
    }

    #[test]
    fn premultiplication_gpu_legacy_et_resolve_direct_ont_la_meme_sortie() {
        let straight = vec![
            200, 100, 50, 128, // prémultiplié attendu : 100, 50, 25, 128
            10, 20, 30, 255, // opaque inchangé
            200, 150, 100, 0, // transparent nul
        ];
        let precomputed = vec![100, 50, 25, 128, 10, 20, 30, 255, 0, 0, 0, 0];

        let legacy_shared = Arc::new(Mutex::new(straight.clone()));
        let legacy_dirty = Arc::new(Mutex::new(Vec::new()));
        let legacy = create_fake_gpu_session(legacy_shared, legacy_dirty).expect("legacy");
        small_document(&legacy, "Legacy", 3, 1);
        let straight_viewport = ViewportRequestDto {
            x: 0.0,
            y: 0.0,
            width: 3.0,
            height: 1.0,
            out_width: 3,
            out_height: 1,
        };
        let legacy_frame = legacy
            .request_viewport(straight_viewport)
            .expect("legacy frame");
        assert!(legacy_frame.premultiplied);
        assert_eq!(legacy_frame.pixels, precomputed);
        assert_eq!(transport_stats(&legacy).premultiply_passes, 1);

        let direct_shared = Arc::new(Mutex::new(precomputed.clone()));
        let direct_dirty = Arc::new(Mutex::new(Vec::new()));
        let direct =
            create_fake_gpu_session_with_format(direct_shared, direct_dirty, true).expect("direct");
        small_document(&direct, "Direct", 3, 1);
        let direct_frame = direct
            .request_viewport(straight_viewport)
            .expect("direct frame");
        assert!(direct_frame.premultiplied);
        assert_eq!(direct_frame.pixels, legacy_frame.pixels);
        let stats = transport_stats(&direct);
        assert_eq!(stats.premultiply_passes, 0);
        assert_eq!(stats.premultiply_bytes, 0);
        legacy.shutdown();
        direct.shutdown();
    }

    #[test]
    fn graine_identique_a_m1() {
        let handle = create_session().expect("session");
        let snapshot = handle.snapshot();
        let document = snapshot.document.expect("document");
        assert_eq!(document.name, "Painted Hills");
        assert_eq!(snapshot.layers.len(), 5);
        assert_eq!(snapshot.history.len(), 5);
        assert_eq!(snapshot.history_index, 4);
        assert!(snapshot.can_undo);
        assert_eq!(snapshot.applied_adjustments.len(), 1);
        assert_eq!(snapshot.recents.len(), 0);
        assert_eq!(snapshot.active_tool, "draw");
        assert_eq!(snapshot.workspace, "Édition photo");
        handle.shutdown();
    }

    #[test]
    fn commande_produit_evenement_et_instantane() {
        let (handle, events) = handle_with_events();
        handle
            .dispatch(SessionCommand::ToggleRulers)
            .expect("dispatch");
        let event = events.recv_timeout(Duration::from_secs(1)).expect("event");
        assert_eq!(event.kind, EventKindDto::View);
        assert!(event.snapshot.show_rulers);
        assert_eq!(event.generation, 1);
        assert!(handle.snapshot().show_rulers);
        handle.shutdown();
    }

    #[test]
    fn erreur_typee_remontee() {
        let handle = create_session().expect("session");
        let error = handle.jump_history(99).expect_err("index invalide");
        assert_eq!(error.code, "invalid_history_index");
        handle.shutdown();
    }

    #[test]
    fn commandes_de_calque_et_de_reglage() {
        let handle = create_session().expect("session");
        handle
            .set_layer_opacity("l-bg".to_string(), 0.4)
            .expect("opacité");
        let layer = handle
            .snapshot()
            .layers
            .into_iter()
            .find(|layer| layer.id == "l-bg")
            .expect("calque");
        assert!((layer.opacity - 0.4).abs() < f32::EPSILON);

        handle
            .add_layer(LayerKindDto::Raster, "Calque".to_string())
            .expect("ajout");
        assert_eq!(handle.snapshot().layers.len(), 6);

        handle
            .apply_adjustment(AdjustmentInfoDto {
                id: "exposure".to_string(),
                name: "Exposition".to_string(),
                category: "Lumière".to_string(),
                summary: "Luminosité globale".to_string(),
            })
            .expect("réglage");
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.applied_adjustments.len(), 2);
        assert_eq!(snapshot.layers[0].name, "Réglage — Exposition");

        handle
            .set_number("adj:adj-1".to_string(), "exposure".to_string(), 0.75)
            .expect("valeur");
        assert!((handle.snapshot().preview.exposure - 0.75).abs() < 1e-9);
        handle.shutdown();
    }

    #[test]
    fn historique_annule_retablit_et_saute() {
        let handle = create_session().expect("session");
        handle
            .push_history("Test".to_string(), "circle".to_string())
            .expect("push");
        assert_eq!(handle.snapshot().history_index, 5);
        handle.undo().expect("undo");
        assert_eq!(handle.snapshot().history_index, 4);
        handle.redo().expect("redo");
        assert_eq!(handle.snapshot().history_index, 5);
        handle.jump_history(0).expect("jump");
        assert_eq!(handle.snapshot().history_index, 0);
        handle.shutdown();
    }

    fn small_document(handle: &SessionHandle, name: &str, width: u32, height: u32) {
        handle
            .create_document(NewDocumentSpecDto {
                name: name.to_string(),
                width,
                height,
                resolution: 72.0,
                color_space: "sRGB".to_string(),
                bit_depth: 8,
                background: "Transparent".to_string(),
            })
            .expect("document");
    }

    fn paint_red(handle: &SessionHandle) {
        handle
            .set_number(
                "tool:draw".to_string(),
                "color".to_string(),
                0xFFFF0000u32 as f64,
            )
            .expect("couleur");
        handle
            .set_number("tool:draw".to_string(), "size".to_string(), 8.0)
            .expect("taille");
        handle
            .set_number("tool:draw".to_string(), "hardness".to_string(), 1.0)
            .expect("dureté");
        handle
            .set_number("tool:draw".to_string(), "opacity".to_string(), 1.0)
            .expect("opacité");
        handle
            .set_number("tool:draw".to_string(), "flow".to_string(), 1.0)
            .expect("flux");
        handle.begin_stroke(8.0, 8.0, 1.0, 0.0, 0.0).expect("début");
        handle.end_stroke().expect("fin");
    }

    fn export_settings(format: &str, scale: f64, profile: &str) -> ExportSettingsDto {
        ExportSettingsDto {
            format: format.to_string(),
            quality: 0.9,
            scale,
            profile: profile.to_string(),
            keep_metadata: true,
            transparent: true,
        }
    }

    #[test]
    fn export_reel_et_session_fermee() {
        let handle = create_session().expect("session");
        small_document(&handle, "Petit", 16, 16);
        paint_red(&handle);
        let result = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export réel");
        assert!(result.message.starts_with("Export — Petit.png "));
        assert!(!result.message.contains("simulé"));
        assert_eq!((result.width, result.height), (16, 16));
        handle.shutdown();
        let error = handle.undo().expect_err("session fermée");
        assert_eq!(error.code, "session_closed");
    }

    #[test]
    fn preferences_et_controles() {
        let handle = create_session().expect("session");
        handle
            .set_choice(
                "adj:adj-1".to_string(),
                "mode".to_string(),
                "Doux".to_string(),
            )
            .expect("choix");
        handle.set_autosave(false).expect("autosave");
        handle.set_autosave_seconds(30).expect("secondes");
        handle.set_undo_depth(10).expect("profondeur");
        handle.set_language("English".to_string()).expect("langue");
        handle.set_theme_name("Clair".to_string()).expect("thème");
        handle
            .set_interpolation("Bilinéaire".to_string())
            .expect("interpolation");
        handle.set_brush_cursor(false).expect("curseur");
        handle
            .set_tool_rail_side("Droite".to_string())
            .expect("rail");
        handle.set_compact_panels(true).expect("panneaux");
        let snapshot = handle.snapshot();
        assert!(!snapshot.preferences.autosave);
        assert_eq!(snapshot.preferences.autosave_seconds, 30);
        assert_eq!(snapshot.undo_depth, 10);
        assert_eq!(snapshot.preferences.language, "English");
        assert_eq!(snapshot.preferences.theme_name, "Clair");
        assert_eq!(snapshot.preferences.interpolation, "Bilinéaire");
        assert!(!snapshot.preferences.brush_cursor);
        assert_eq!(snapshot.preferences.tool_rail_side, "Droite");
        assert!(snapshot.preferences.compact_panels);
        assert_eq!(snapshot.controls.len(), 1);
        handle.shutdown();
    }

    #[test]
    fn fermeture_document_puis_export_type() {
        let handle = create_session().expect("session");
        handle.close_document().expect("fermeture");
        assert!(handle.snapshot().document.is_none());
        let error = handle
            .export_document_bytes(ExportSettingsDto {
                format: "png".to_string(),
                quality: 1.0,
                scale: 1.0,
                profile: "sRGB".to_string(),
                keep_metadata: true,
                transparent: true,
            })
            .expect_err("aucun document");
        assert_eq!(error.code, "no_document");
        handle.shutdown();
    }

    fn viewport_32() -> ViewportRequestDto {
        ViewportRequestDto {
            x: 0.0,
            y: 0.0,
            width: 512.0,
            height: 512.0,
            out_width: 32,
            out_height: 32,
        }
    }

    #[test]
    fn frame_partielle_ne_transfere_que_la_zone_modifiee() {
        let handle = create_cpu_session().expect("session");
        small_document(&handle, "Partiel", 256, 256);
        let viewport = ViewportRequestDto {
            x: 0.0,
            y: 0.0,
            width: 256.0,
            height: 256.0,
            out_width: 256,
            out_height: 256,
        };
        let full = handle.request_viewport(viewport).expect("frame");
        assert_eq!(full.region, None);
        assert!(!full.premultiplied);
        assert_eq!(full.pixels.len(), 256 * 256 * 4);

        handle.select_tool("draw".to_string()).expect("outil");
        handle
            .set_number(
                "tool:draw".to_string(),
                "color".to_string(),
                0xFFFF0000u32 as f64,
            )
            .expect("couleur");
        for (key, value) in [
            ("size", 6.0),
            ("hardness", 1.0),
            ("opacity", 1.0),
            ("flow", 1.0),
            ("smoothing", 0.0),
        ] {
            handle
                .set_number("tool:draw".to_string(), key.to_string(), value)
                .expect("option");
        }
        handle
            .begin_stroke(128.0, 128.0, 1.0, 0.0, 0.0)
            .expect("début");
        handle
            .update_stroke(140.0, 128.0, 1.0, 0.0, 0.0)
            .expect("suite");
        handle.end_stroke().expect("fin");

        let partial = handle.request_viewport(viewport).expect("frame partielle");
        let region = partial.region.expect("région partielle");
        assert!(region.width > 0 && region.height > 0);
        assert!(region.width * region.height < 256 * 256 / 2);
        assert_eq!(
            partial.pixels.len(),
            (region.width as usize) * (region.height as usize) * 4
        );
        // Le pixel peint est bien dans la région transférée.
        let painted = partial
            .pixels
            .chunks_exact(4)
            .any(|pixel| pixel[0] == 255 && pixel[3] == 255);
        assert!(painted, "la zone partielle doit contenir le trait");
        handle.shutdown();
    }

    #[test]
    fn frame_de_viewport_non_nulle() {
        let handle = create_session().expect("session");
        let frame = handle.request_viewport(viewport_32()).expect("frame");
        assert_eq!((frame.width, frame.height), (32, 32));
        assert_eq!(frame.pixels.len(), 32 * 32 * 4);
        assert!(
            frame.pixels.iter().any(|value| *value != 0),
            "la frame de démonstration ne doit pas être vide"
        );
        assert!(frame.revision > 0);
        assert!(!frame.dirty.is_empty());
        handle.shutdown();
    }

    #[test]
    fn frame_apres_creation_de_document_reste_coherente() {
        let handle = create_session().expect("session");
        handle
            .create_document(NewDocumentSpecDto {
                name: "Rendu".to_string(),
                width: 512,
                height: 512,
                resolution: 72.0,
                color_space: "sRGB".to_string(),
                bit_depth: 8,
                background: "Blanc".to_string(),
            })
            .expect("document");
        let frame = handle.request_viewport(viewport_32()).expect("frame");
        assert_eq!((frame.width, frame.height), (32, 32));
        assert_eq!(frame.pixels.len(), 32 * 32 * 4);
        assert_eq!(frame.generation, handle.snapshot().generation);
        assert!(frame.revision > 0);
        handle.shutdown();
    }

    #[test]
    fn nouveau_document_fond_et_calque_deplacable() {
        let handle = create_session().expect("session");
        handle
            .create_document(NewDocumentSpecDto {
                name: "Fond blanc".to_string(),
                width: 64,
                height: 64,
                resolution: 72.0,
                color_space: "sRGB".to_string(),
                bit_depth: 8,
                background: "Blanc".to_string(),
            })
            .expect("document");
        let snapshot = handle.snapshot();
        let layer = snapshot.layers.first().expect("calque");
        assert_eq!((layer.bounds_x, layer.bounds_y), (0, 0));
        assert_eq!((layer.width, layer.height), (64, 64));
        let viewport = ViewportRequestDto {
            x: 0.0,
            y: 0.0,
            width: 64.0,
            height: 64.0,
            out_width: 64,
            out_height: 64,
        };
        let frame = handle.request_viewport(viewport).expect("frame");
        let center = (32 * 64 + 32) * 4;
        assert_eq!(&frame.pixels[center..center + 4], &[255, 255, 255, 255]);
        handle
            .begin_layer_transform(layer.id.clone())
            .expect("début");
        handle
            .update_layer_transform(layer.id.clone(), 8.0, 4.0)
            .expect("déplacement");
        handle.end_layer_transform().expect("fin");
        let moved = handle
            .snapshot()
            .layers
            .into_iter()
            .find(|item| item.id == layer.id)
            .expect("calque déplacé");
        assert!((moved.transform.e - 8.0).abs() < 1e-5);
        assert!((moved.transform.f - 4.0).abs() < 1e-5);
        handle.shutdown();

        let transparent = create_session().expect("session");
        transparent
            .create_document(NewDocumentSpecDto {
                name: "Vide".to_string(),
                width: 48,
                height: 32,
                resolution: 72.0,
                color_space: "sRGB".to_string(),
                bit_depth: 8,
                background: "Transparent".to_string(),
            })
            .expect("document");
        let snapshot = transparent.snapshot();
        let layer = snapshot.layers.first().expect("calque");
        assert_eq!((layer.width, layer.height), (0, 0));
        transparent.shutdown();
    }

    #[test]
    fn outils_m4_via_le_pont() {
        let handle = create_session().expect("session");
        handle
            .create_document(NewDocumentSpecDto {
                name: "M4".to_string(),
                width: 64,
                height: 64,
                resolution: 72.0,
                color_space: "sRGB".to_string(),
                bit_depth: 8,
                background: "Transparent".to_string(),
            })
            .expect("document");
        handle
            .set_number(
                "tool:draw".to_string(),
                "color".to_string(),
                0xFFFF0000u32 as f64,
            )
            .expect("couleur");

        handle
            .select_rectangle(0, 0, 32, 64, 0.0, "Nouveau".to_string(), false)
            .expect("sélection");
        let selection = handle.snapshot().selection.expect("sélection active");
        assert_eq!(selection.bounds.width, 32);
        assert!(selection.coverage > 0.49 && selection.coverage < 0.51);
        assert_eq!(selection.outline.len(), 1);
        assert_eq!(selection.outline[0].len(), 4);

        handle.select_tool("draw".to_string()).expect("outil");
        handle
            .set_number("tool:draw".to_string(), "size".to_string(), 10.0)
            .expect("taille");
        handle
            .set_number("tool:draw".to_string(), "opacity".to_string(), 1.0)
            .expect("opacité");
        handle
            .set_number("tool:draw".to_string(), "flow".to_string(), 1.0)
            .expect("flux");
        handle
            .set_number("tool:draw".to_string(), "hardness".to_string(), 1.0)
            .expect("dureté");
        handle
            .set_number("tool:draw".to_string(), "smoothing".to_string(), 0.0)
            .expect("lissage");
        handle
            .begin_stroke(5.0, 30.0, 1.0, 0.0, 0.0)
            .expect("début");
        handle
            .update_stroke(25.0, 30.0, 1.0, 0.0, 0.0)
            .expect("suite");
        handle.end_stroke().expect("fin");
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.history.last().unwrap().label, "Pinceau");
        assert!(snapshot.render_revision > 0);

        let frame = handle
            .request_viewport(ViewportRequestDto {
                x: 0.0,
                y: 0.0,
                width: 64.0,
                height: 64.0,
                out_width: 64,
                out_height: 64,
            })
            .expect("frame");
        let pixel = |x: usize, y: usize| -> (u8, u8, u8, u8) {
            let offset = (y * 64 + x) * 4;
            (
                frame.pixels[offset],
                frame.pixels[offset + 1],
                frame.pixels[offset + 2],
                frame.pixels[offset + 3],
            )
        };
        assert_eq!(pixel(10, 30), (255, 0, 0, 255));
        assert_eq!(pixel(50, 30), (0, 0, 0, 0));

        handle.apply_crop(0.0, 0.0, 32, 64, 0.0).expect("recadrage");
        let cropped = handle.snapshot();
        assert_eq!(cropped.document.unwrap().width, 32);
        assert!(cropped.crop.is_some());
        handle.undo().expect("annuler recadrage");
        assert_eq!(handle.snapshot().document.unwrap().width, 64);

        handle
            .translate_layer("l-1".to_string(), 2.0, 3.0)
            .expect("déplacer");
        let layer = handle
            .snapshot()
            .layers
            .into_iter()
            .find(|layer| layer.id == "l-1")
            .expect("calque");
        assert!((layer.transform.e - 2.0).abs() < 1e-5);
        handle
            .reset_layer_transform("l-1".to_string())
            .expect("réinitialiser");
        handle.flip_layer("l-1".to_string(), true).expect("miroir");
        handle
            .rotate_layer("l-1".to_string(), 90.0)
            .expect("rotation");
        handle
            .set_layer_transform(
                "l-1".to_string(),
                TransformDto {
                    a: 1.0,
                    b: 0.0,
                    c: 0.0,
                    d: 1.0,
                    e: 0.0,
                    f: 0.0,
                },
            )
            .expect("transformation");
        handle.shutdown();
    }

    #[test]
    fn ajustements_m5_via_le_pont() {
        let handle = create_session().expect("session");
        assert!(!handle.snapshot().preview_bypass);

        handle
            .apply_adjustment_with_controls(
                AdjustmentInfoDto {
                    id: "exposure".to_string(),
                    name: "Exposition".to_string(),
                    category: "Lumière".to_string(),
                    summary: "Luminosité globale".to_string(),
                },
                vec![ControlNumberDto {
                    control_id: "exposure".to_string(),
                    value: 0.5,
                }],
                vec![ControlChoiceDto {
                    control_id: "mode".to_string(),
                    value: "Doux".to_string(),
                }],
            )
            .expect("réglage avec contrôles");
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.applied_adjustments.len(), 2);
        assert_eq!(
            snapshot.history.last().expect("historique").label,
            "Réglage — Exposition"
        );
        assert_eq!(snapshot.controls.len(), 2);

        handle.set_preview_bypass(true).expect("contournement");
        assert!(handle.snapshot().preview_bypass);
        handle.set_preview_bypass(false).expect("rétablissement");
        assert!(!handle.snapshot().preview_bypass);

        handle
            .set_document_profile("Display P3".to_string())
            .expect("profil");
        let snapshot = handle.snapshot();
        assert_eq!(
            snapshot.document.as_ref().expect("document").color_space,
            "Display P3"
        );
        assert_eq!(
            snapshot.history.last().expect("historique").label,
            "Profil — Display P3"
        );
        assert_eq!(
            snapshot.history.last().expect("historique").icon,
            "color_lens"
        );

        let error = handle
            .set_document_profile("Inconnu".to_string())
            .expect_err("profil inconnu");
        assert_eq!(error.code, "invalid_profile");
        assert!(error.message.contains("Profil colorimétrique inconnu"));

        handle.undo().expect("annuler profil");
        assert_eq!(
            handle
                .snapshot()
                .document
                .as_ref()
                .expect("document")
                .color_space,
            "sRGB"
        );
        handle.shutdown();
    }

    #[test]
    fn histogramme_m5_via_le_pont() {
        let handle = create_session().expect("session");
        handle
            .create_document(NewDocumentSpecDto {
                name: "Histogramme".to_string(),
                width: 32,
                height: 32,
                resolution: 72.0,
                color_space: "sRGB".to_string(),
                bit_depth: 8,
                background: "Transparent".to_string(),
            })
            .expect("document");
        let empty = handle.request_histogram().expect("histogramme vide");
        assert_eq!(empty.red.len(), 256);
        assert_eq!(empty.green.len(), 256);
        assert_eq!(empty.blue.len(), 256);
        assert_eq!(empty.luma.len(), 256);
        assert_eq!(empty.red.iter().sum::<u32>(), 0);

        handle
            .set_number(
                "tool:draw".to_string(),
                "color".to_string(),
                0xFFFF0000u32 as f64,
            )
            .expect("couleur");
        handle
            .set_number("tool:draw".to_string(), "size".to_string(), 20.0)
            .expect("taille");
        handle
            .set_number("tool:draw".to_string(), "hardness".to_string(), 1.0)
            .expect("dureté");
        handle
            .set_number("tool:draw".to_string(), "opacity".to_string(), 1.0)
            .expect("opacité");
        handle
            .set_number("tool:draw".to_string(), "flow".to_string(), 1.0)
            .expect("flux");
        handle
            .begin_stroke(16.0, 16.0, 1.0, 0.0, 0.0)
            .expect("début");
        handle.end_stroke().expect("fin");

        let filled = handle.request_histogram().expect("histogramme");
        let red_total: u32 = filled.red.iter().sum();
        let green_total: u32 = filled.green.iter().sum();
        let blue_total: u32 = filled.blue.iter().sum();
        let luma_total: u32 = filled.luma.iter().sum();
        assert!(red_total > 0);
        assert_eq!(red_total, green_total);
        assert_eq!(green_total, blue_total);
        assert_eq!(blue_total, luma_total);
        assert!(filled.red[255] > 0);
        handle.shutdown();
    }

    #[test]
    fn viewport_apres_arret_est_type() {
        let handle = create_session().expect("session");
        handle.shutdown();
        let error = handle
            .request_viewport(viewport_32())
            .expect_err("session fermée");
        assert_eq!(error.code, "session_closed");
    }

    #[test]
    fn m9_diagnostic_renderer_dans_instantane_et_repli_cpu() {
        let handle = create_session().expect("session");
        let snapshot = handle.snapshot();
        let diagnostics = snapshot.renderer.clone();
        assert_eq!(diagnostics, handle.renderer_diagnostics());
        assert_eq!(
            diagnostics.gpu_feature_enabled,
            cfg!(feature = "gpu"),
            "le diagnostic doit refléter la feature compilée"
        );
        if cfg!(feature = "gpu") {
            assert!(
                diagnostics.active_backend == "gpu" || diagnostics.active_backend == "cpu",
                "backend inattendu : {}",
                diagnostics.active_backend
            );
            if diagnostics.active_backend == "cpu" && diagnostics.preference != "cpu" {
                assert!(diagnostics.fallback_active);
                assert!(diagnostics.fallback_reason.is_some());
            }
        } else {
            assert_eq!(diagnostics.active_backend, "cpu");
            assert!(!diagnostics.gpu_available);
            assert!(!diagnostics.gpu_attempted);
            if diagnostics.preference != "cpu" {
                assert!(diagnostics.fallback_active);
                assert_eq!(
                    diagnostics.fallback_reason.as_deref(),
                    Some("gpu_feature_disabled")
                );
            }
        }

        // Le repli CPU reste strictement fonctionnel pour le viewport et
        // l'export : aucune session en erreur faute de GPU.
        small_document(&handle, "Repli CPU", 32, 32);
        let frame = handle.request_viewport(viewport_32()).expect("frame CPU");
        assert_eq!((frame.width, frame.height), (32, 32));
        let event = handle.snapshot();
        assert_eq!(
            event.renderer.active_backend, diagnostics.active_backend,
            "le backend rendu ne doit pas changer après une frame simple"
        );
        let file = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export CPU");
        assert_eq!((file.width, file.height), (32, 32));
        handle.shutdown();
    }

    #[test]
    fn version_du_contrat_est_0_7_0() {
        assert_eq!(crate::api::API_VERSION, "0.7.0");
        assert_eq!(crate::api::api_version(), "0.7.0");
    }

    #[test]
    fn export_png_reel_sur_petit_document() {
        let handle = create_session().expect("session");
        small_document(&handle, "Petit", 32, 32);
        paint_red(&handle);
        let file = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export PNG");
        assert!(file
            .bytes
            .starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]));
        assert_eq!(file.file_name, "Petit.png");
        assert_eq!(file.mime_type, "image/png");
        assert_eq!((file.width, file.height), (32, 32));
        assert!(file
            .message
            .starts_with("Export — Petit.png (32 px de large, PNG"));
        assert!(!file.message.contains("simulé"));
        handle.shutdown();
    }

    #[test]
    fn recents_limites_a_20_et_persistes() {
        let dir =
            std::env::temp_dir().join(format!("pixelity-recents-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dossier temporaire");
        let handle = create_session().expect("session");
        handle
            .set_storage_dir(dir.to_string_lossy().to_string())
            .expect("stockage");
        for i in 0..22 {
            handle
                .create_document(NewDocumentSpecDto {
                    name: format!("Projet {i}"),
                    width: 16,
                    height: 16,
                    resolution: 72.0,
                    color_space: "sRGB".to_string(),
                    bit_depth: 8,
                    background: "Transparent".to_string(),
                })
                .expect("création");
        }
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.recents.len(), 20);
        assert_eq!(snapshot.recents[0].name, "Projet 21");
        assert!(!snapshot
            .recents
            .iter()
            .any(|recent| recent.name == "Projet 0"));

        // Une nouvelle session sur le même stockage retrouve les 20 récents.
        let restored = create_session().expect("session restaurée");
        restored
            .set_storage_dir(dir.to_string_lossy().to_string())
            .expect("stockage restauré");
        let restored_snapshot = restored.snapshot();
        assert_eq!(restored_snapshot.recents.len(), 20);
        assert_eq!(restored_snapshot.recents[0].name, "Projet 21");
        let project = restored_snapshot
            .recents
            .iter()
            .find(|recent| recent.name == "Projet 5")
            .cloned()
            .expect("projet conservé");
        restored
            .open_recent(RecentDocumentDto {
                name: project.name,
                size: project.size,
                age: project.age,
                seed: project.seed,
                location: project.location,
                temporary: project.temporary,
            })
            .expect("réouverture");
        assert_eq!(
            restored.snapshot().document.expect("document").name,
            "Projet 5"
        );

        restored.shutdown();
        handle.shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recent_enregistre_ne_stocke_que_emplacement_et_supprime_temporaire() {
        let dir = std::env::temp_dir().join(format!(
            "pixelity-recents-location-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dossier temporaire");
        let handle = create_session().expect("session");
        handle
            .set_storage_dir(dir.to_string_lossy().to_string())
            .expect("stockage");
        small_document(&handle, "Temporaire", 16, 16);
        assert_eq!(handle.snapshot().document_location, None);
        assert!(handle.snapshot().recents[0].temporary);
        assert!(handle.snapshot().recents[0].location.is_none());
        assert!(dir.join("recents/recent-0.pixelity").exists());

        let location = "content://documents/Temporaire.pixelity".to_string();
        handle
            .set_document_location(Some(location.clone()))
            .expect("emplacement");
        let snapshot = handle.snapshot();
        assert_eq!(
            snapshot.document_location.as_deref(),
            Some(location.as_str())
        );
        assert_eq!(
            snapshot.recents[0].location.as_deref(),
            Some(location.as_str())
        );
        assert!(!snapshot.recents[0].temporary);
        let index =
            std::fs::read_to_string(dir.join("recents/index.json")).expect("index des récents");
        assert!(index.contains(&location));
        assert!(!index.contains("recent-0.pixelity"));
        assert!(!dir.join("recents/recent-0.pixelity").exists());

        small_document(&handle, "À supprimer", 16, 16);
        assert!(handle.snapshot().recents[0].temporary);
        handle.discard_document().expect("suppression");
        let snapshot = handle.snapshot();
        assert!(snapshot.document.is_none());
        assert!(!snapshot
            .recents
            .iter()
            .any(|recent| recent.name == "À supprimer"));
        handle.shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn renommer_document_met_a_jour_recents_et_archive() {
        let handle = create_session().expect("session");
        small_document(&handle, "Ancien Nom", 16, 16);
        handle
            .rename_document("nouveau nom".to_string())
            .expect("renommage");
        let snapshot = handle.snapshot();
        assert_eq!(
            snapshot.document.as_ref().map(|doc| doc.name.as_str()),
            Some("nouveau nom")
        );
        assert_eq!(snapshot.recents[0].name, "nouveau nom");
        let bytes = handle.save_native_document().expect("archive");
        let other = create_session().expect("autre session");
        other
            .open_document_bytes(bytes, "nouveau_nom.pixelity".to_string())
            .expect("réouverture");
        assert_eq!(
            other
                .snapshot()
                .document
                .as_ref()
                .map(|doc| doc.name.as_str()),
            Some("nouveau nom")
        );
        handle.shutdown();
        other.shutdown();
    }

    #[test]
    fn vignette_projet_recent_png() {
        let handle = create_session().expect("session");
        small_document(&handle, "Projet Recent", 64, 40);
        let mut dto = m7_vector_dto();
        dto.fill = Some(FillDto {
            kind: "solid".to_string(),
            color_argb: Some(0xFFFF0000),
            start: None,
            end: None,
            center: None,
            radius: 0.0,
            stops: Vec::new(),
        });
        handle
            .add_vector_layer(dto, Some("Forme".to_string()))
            .expect("calque");
        let bytes = handle
            .recent_thumbnail("Projet Recent".to_string(), 64)
            .expect("vignette");
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let unknown = handle
            .recent_thumbnail("Inconnu".to_string(), 64)
            .expect("vide");
        assert!(unknown.is_empty());
        handle.shutdown();
    }

    #[test]
    fn export_svg_contient_les_traces_et_degrade() {
        let handle = create_session().expect("session");
        small_document(&handle, "Vecteur", 64, 64);
        let mut dto = m7_vector_dto();
        dto.fill = Some(FillDto {
            kind: "linear".to_string(),
            color_argb: None,
            start: Some(Vec2Dto { x: 0.0, y: 0.0 }),
            end: Some(Vec2Dto { x: 64.0, y: 0.0 }),
            center: None,
            radius: 0.0,
            stops: vec![
                GradientStopDto {
                    offset: 0.0,
                    color_argb: 0xFFFF0000,
                },
                GradientStopDto {
                    offset: 1.0,
                    color_argb: 0xFF0000FF,
                },
            ],
        });
        handle
            .add_vector_layer(dto, Some("Forme".to_string()))
            .expect("calque vectoriel");
        let file = handle
            .export_document_bytes(export_settings("svg", 1.0, "sRGB"))
            .expect("export SVG");
        let svg = String::from_utf8(file.bytes).expect("UTF-8");
        assert!(svg.contains("<svg "));
        assert!(svg.contains("<linearGradient"));
        assert!(svg.contains("<path "));
        assert_eq!(file.file_name, "Vecteur.svg");
        assert_eq!(file.mime_type, "image/svg+xml");
        handle.shutdown();
    }

    #[test]
    fn export_jpeg_webp_tiff_signatures() {
        let handle = create_session().expect("session");
        small_document(&handle, "Formats", 16, 16);
        paint_red(&handle);

        let jpeg = handle
            .export_document_bytes(export_settings("jpeg", 1.0, "sRGB"))
            .expect("export JPEG");
        assert!(jpeg.bytes.starts_with(&[0xFF, 0xD8]));
        assert_eq!(jpeg.file_name, "Formats.jpg");
        assert_eq!(jpeg.mime_type, "image/jpeg");

        let webp = handle
            .export_document_bytes(export_settings("webp", 1.0, "sRGB"))
            .expect("export WebP");
        assert!(webp.bytes.starts_with(b"RIFF"));
        assert_eq!(&webp.bytes[8..12], b"WEBP");
        assert_eq!(webp.file_name, "Formats.webp");
        assert_eq!(webp.mime_type, "image/webp");

        let tiff = handle
            .export_document_bytes(export_settings("tiff", 1.0, "sRGB"))
            .expect("export TIFF");
        assert!(
            tiff.bytes.starts_with(&[0x49, 0x49, 0x2A, 0x00])
                || tiff.bytes.starts_with(&[0x4D, 0x4D, 0x00, 0x2A])
        );
        assert_eq!(tiff.file_name, "Formats.tif");
        assert_eq!(tiff.mime_type, "image/tiff");
        let decoded_tiff = pixelity_io::decode_image(&tiff.bytes).expect("décodage TIFF");
        let expected_srgb =
            pixelity_color::icc_bytes(pixelity_color::ColorProfile::Srgb).expect("ICC sRGB");
        assert_eq!(
            decoded_tiff.metadata.icc_profile.as_deref(),
            Some(expected_srgb.as_slice())
        );
        handle.shutdown();
    }

    #[test]
    fn export_psd_minimal_et_reouverture() {
        let handle = create_session().expect("session");
        small_document(&handle, "Affiche", 16, 16);
        paint_red(&handle);
        let file = handle
            .export_document_bytes(export_settings("psd", 1.0, "sRGB"))
            .expect("export PSD");
        assert!(file.bytes.starts_with(b"8BPS"));
        assert_eq!(file.file_name, "Affiche.psd");
        assert_eq!(file.mime_type, "image/vnd.adobe.photoshop");
        assert_eq!((file.width, file.height), (16, 16));
        assert!(file
            .message
            .starts_with("Export — Affiche.psd (16 px de large, PSD"));
        let parsed = pixelity_io::read_psd(&file.bytes).expect("PSD relu");
        assert_eq!((parsed.width, parsed.height), (16, 16));
        assert_eq!(parsed.composite.len(), 16 * 16 * 4);
        let red = parsed
            .composite
            .chunks_exact(4)
            .any(|pixel| pixel[0] > 200 && pixel[1] < 40 && pixel[2] < 40 && pixel[3] == 255);
        assert!(red, "le composite PSD doit contenir le trait rouge");
        assert!(
            file.warnings.is_empty(),
            "avertissements : {:?}",
            file.warnings
        );

        let other = create_session().expect("autre session");
        other
            .open_document_bytes(file.bytes.clone(), "Affiche.psd".to_string())
            .expect("ouverture PSD");
        let snapshot = other.snapshot();
        let document = snapshot.document.expect("document importé");
        assert_eq!(document.name, "Affiche");
        assert_eq!((document.width, document.height), (16, 16));
        assert!(!snapshot.layers.is_empty());
        handle.shutdown();
        other.shutdown();
    }

    #[test]
    fn export_psd_avec_icc_brut_embarque_le_profil() {
        let handle = create_session().expect("session");
        small_document(&handle, "Profil", 8, 8);
        let p3_icc = pixelity_color::icc_bytes(ColorProfile::DisplayP3).expect("ICC P3");
        let file = handle
            .export_document_bytes_with_icc(export_settings("psd", 1.0, "sRGB"), p3_icc.clone())
            .expect("export PSD ICC");
        let parsed = pixelity_io::read_psd(&file.bytes).expect("PSD relu");
        assert_eq!(parsed.icc_profile, Some(p3_icc));
        handle.shutdown();
    }

    #[test]
    fn export_psd_proxies_texte_vecteur_groupes_et_avertissements() {
        let handle = create_session().expect("session");
        small_document(&handle, "Composition", 64, 64);
        paint_red(&handle);
        handle
            .add_vector_layer(m7_vector_dto(), Some("Forme".to_string()))
            .expect("vecteur");
        let vector_id = handle.snapshot().selected_layer.expect("sélection vecteur");
        handle
            .group_layer(vector_id.clone())
            .expect("groupe autour du vecteur");
        let mut text = m7_text_dto();
        text.content = "PSD".to_string();
        text.font_size = 14.0;
        text.x = 4.0;
        text.y = 4.0;
        text.box_width = 52.0;
        text.box_height = 24.0;
        text.path_layer_id = None;
        handle.add_text_layer(text).expect("texte");

        let file = handle
            .export_document_bytes(export_settings("psd", 1.0, "sRGB"))
            .expect("export PSD");
        assert!(
            file.warnings
                .iter()
                .any(|warning| { warning.contains("proxy raster") && warning.contains("texte") }),
            "avertissements : {:?}",
            file.warnings
        );
        assert!(
            file.warnings
                .iter()
                .any(|warning| { warning.contains("proxy raster") && warning.contains("vecteur") }),
            "avertissements : {:?}",
            file.warnings
        );
        assert!(file.message.contains("avertissement(s)"));
        let parsed = pixelity_io::read_psd(&file.bytes).expect("PSD relu");
        assert!(parsed
            .layers
            .iter()
            .any(|layer| { layer.name.starts_with("[Rasterisé]") && layer.name.contains("PSD") }));
        let vector_proxy = parsed
            .layers
            .iter()
            .find(|layer| layer.name.contains("Forme"))
            .expect("proxy vecteur");
        assert!(
            vector_proxy.name.starts_with("[Rasterisé]"),
            "nom : {}",
            vector_proxy.name
        );
        assert!(vector_proxy.pixels.chunks_exact(4).any(|px| px[3] > 0));
        assert!(parsed.layers.iter().any(|layer| {
            matches!(
                layer.section_divider,
                Some(
                    pixelity_io::PsdSectionDivider::OpenFolder
                        | pixelity_io::PsdSectionDivider::ClosedFolder
                )
            )
        }));
        assert!(parsed.layers.iter().any(|layer| {
            layer.section_divider == Some(pixelity_io::PsdSectionDivider::BoundingDivider)
        }));

        // Réouverture du PSD exporté : groupe, proxies et texte rasterisé.
        let other = create_session().expect("autre session");
        other
            .open_document_bytes(file.bytes, "Composition.psd".to_string())
            .expect("ouverture PSD");
        let snapshot = other.snapshot();
        assert!(snapshot
            .layers
            .iter()
            .any(|layer| layer.kind == LayerKindDto::Group));
        assert!(snapshot
            .layers
            .iter()
            .any(|layer| layer.name.contains("[Rasterisé]")));
        handle.shutdown();
        other.shutdown();
    }

    #[test]
    fn export_psd_avec_effets_et_transformation_produit_un_proxy() {
        let handle = create_session().expect("session");
        small_document(&handle, "Effets", 32, 32);
        paint_red(&handle);
        let layer_id = handle.snapshot().selected_layer.expect("calque");
        handle
            .add_effect(layer_id.clone(), "gaussian".to_string())
            .expect("effet");
        let file = handle
            .export_document_bytes(export_settings("psd", 1.0, "sRGB"))
            .expect("export PSD");
        assert!(
            file.warnings
                .iter()
                .any(|warning| warning.contains("effets") && warning.contains("proxy raster")),
            "avertissements : {:?}",
            file.warnings
        );
        let parsed = pixelity_io::read_psd(&file.bytes).expect("PSD relu");
        assert!(parsed
            .layers
            .iter()
            .any(|layer| layer.name.starts_with("[Rasterisé]")));
        handle.shutdown();
    }

    #[test]
    fn import_psd_rapport_et_politiques_stricte_visual_auto() {
        let flat = pixelity_io::write_psd(&pixelity_io::PsdDocument::new(
            2,
            1,
            vec![10, 20, 30, 255, 40, 50, 60, 255],
        ))
        .expect("PSD plat");
        let handle = create_session().expect("session");
        small_document(&handle, "Avant", 8, 8);

        let inspected = handle
            .inspect_psd_document(flat.clone(), "plat.psd".to_string(), "visual".to_string())
            .expect("inspection");
        assert!(inspected.composite_used);
        assert_eq!(inspected.issues.len(), 1);
        assert_eq!(inspected.issues[0].feature, "image_fusionnée");
        assert_eq!(inspected.issues[0].action, "converted_destructive");
        assert!(!inspected.destructive_allowed);
        assert!(inspected.source_intact);
        assert_eq!(inspected.policy, "visual");
        // L'inspection ne mute pas la session.
        assert_eq!(handle.snapshot().document.unwrap().name, "Avant");

        let strict = handle
            .import_psd_document(
                flat.clone(),
                "plat.psd".to_string(),
                "strict".to_string(),
                false,
            )
            .expect_err("strict bloque");
        assert_eq!(strict.code, "psd_conversion_required");
        assert_eq!(handle.snapshot().document.unwrap().name, "Avant");

        let unconfirmed = handle
            .open_document_bytes_with_import_policy(
                flat.clone(),
                "plat.psd".to_string(),
                "visual".to_string(),
                false,
            )
            .expect_err("confirmation requise");
        assert_eq!(unconfirmed.code, "psd_conversion_required");
        assert_eq!(handle.snapshot().document.unwrap().name, "Avant");

        let invalid = handle
            .inspect_psd_document(
                flat.clone(),
                "plat.psd".to_string(),
                "n'importe".to_string(),
            )
            .expect_err("politique invalide");
        assert_eq!(invalid.code, "invalid_policy");

        let report = handle
            .import_psd_document(
                flat.clone(),
                "plat.psd".to_string(),
                "visual".to_string(),
                true,
            )
            .expect("import confirmé");
        assert!(report.destructive_allowed);
        assert_eq!(report.policy, "visual");
        assert!(report.composite_used);
        assert_eq!(report.layers_read, 0);
        assert_eq!(handle.snapshot().document.unwrap().name, "plat");
        assert_eq!(
            handle.last_import_report().map(|report| report.file_name),
            Some("plat.psd".to_string())
        );

        // Politique automatique sur un PSD natif : aucun avertissement.
        let native = pixelity_io::write_psd(&{
            let mut doc = pixelity_io::PsdDocument::new(2, 1, vec![0u8; 8]);
            doc.layers.push(pixelity_io::PsdLayer::new(
                "Calque",
                1,
                1,
                vec![1, 2, 3, 255],
            ));
            doc
        })
        .expect("PSD natif");
        let report = handle
            .import_psd_document(native, "natif.psd".to_string(), "strict".to_string(), false)
            .expect("strict accepte un PSD natif");
        assert_eq!(report.layers_read, 1);
        assert!(report.issues.is_empty());
        assert!(!report.destructive_allowed);

        // Ouvrir un PNG efface le rapport PSD précédent.
        let png = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("PNG")
            .bytes;
        handle
            .open_document_bytes(png, "image.png".to_string())
            .expect("ouverture PNG");
        assert!(handle.last_import_report().is_none());
        handle.shutdown();
    }

    #[test]
    fn export_psd_aplatit_un_calque_de_reglage_en_proxy() {
        let handle = create_session().expect("session");
        small_document(&handle, "Reglage", 32, 32);
        paint_red(&handle);
        handle
            .apply_adjustment(AdjustmentInfoDto {
                id: "invert".to_string(),
                name: "Inversion".to_string(),
                category: "Couleur".to_string(),
                summary: "Inversion RVB".to_string(),
            })
            .expect("réglage inversion");
        let file = handle
            .export_document_bytes(export_settings("psd", 1.0, "sRGB"))
            .expect("export PSD");
        assert!(
            file.warnings.iter().any(|warning| {
                warning.contains("calque de réglage aplati")
                    && warning.contains("calques inférieurs")
            }),
            "avertissements : {:?}",
            file.warnings
        );
        let parsed = pixelity_io::read_psd(&file.bytes).expect("PSD relu");
        assert_eq!(
            parsed.layers.len(),
            1,
            "les calques inférieurs sont remplacés par le proxy"
        );
        let proxy = &parsed.layers[0];
        assert_eq!(proxy.name, "[Converti] Réglage — Inversion");
        assert_eq!((proxy.width, proxy.height), (32, 32));
        assert!(proxy
            .pixels
            .chunks_exact(4)
            .any(|pixel| { pixel[0] < 10 && pixel[1] > 245 && pixel[2] > 245 && pixel[3] == 255 }));

        let other = create_session().expect("autre session");
        other
            .open_document_bytes(file.bytes, "Reglage.psd".to_string())
            .expect("ouverture PSD");
        let snapshot = other.snapshot();
        assert!(snapshot
            .layers
            .iter()
            .any(|layer| layer.name == "[Converti] Réglage — Inversion"));
        handle.shutdown();
        other.shutdown();
    }

    #[test]
    fn importe_psd_inversion_native_et_rend_le_bon_pixel() {
        let bytes = include_bytes!("../../../pixelity-io/tests/fixtures/psd/invert_adjustment.psd")
            .to_vec();
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(bytes, "invert.psd".to_string())
            .expect("ouverture PSD inversion");
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.document.expect("document").name, "invert");
        assert!(snapshot
            .layers
            .iter()
            .any(|layer| layer.kind == LayerKindDto::Adjustment));
        let report = handle.last_import_report().expect("rapport");
        assert!(report.issues.is_empty());
        assert!(!report.composite_used);

        let png = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export PNG")
            .bytes;
        let decoded = pixelity_io::decode_image(&png).expect("décodage PNG");
        let offset = (4 * decoded.width as usize + 4) * 4;
        assert_eq!(
            &decoded.pixels[offset..offset + 4],
            &[155, 105, 55, 255],
            "l'inversion native doit être rendue par Pixelity"
        );
        handle.shutdown();
    }

    #[test]
    fn importe_psd_niveaux_natifs_et_rend_le_bon_pixel() {
        let bytes = include_bytes!("../../../pixelity-io/tests/fixtures/psd/levels_adjustment.psd")
            .to_vec();
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(bytes, "niveaux.psd".to_string())
            .expect("ouverture PSD niveaux");
        let snapshot = handle.snapshot();
        assert!(snapshot
            .layers
            .iter()
            .any(|layer| layer.kind == LayerKindDto::Adjustment));
        assert_eq!(
            handle.last_import_report().expect("rapport").issues.len(),
            0
        );
        let png = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export PNG")
            .bytes;
        let decoded = pixelity_io::decode_image(&png).expect("décodage PNG");
        let offset = (4 * decoded.width as usize + 4) * 4;
        let pixel = &decoded.pixels[offset..offset + 4];
        assert!(
            (pixel[0] as i32).abs() <= 2
                && (pixel[1] as i32 - 92).abs() <= 2
                && (pixel[2] as i32 - 211).abs() <= 2
                && pixel[3] == 255,
            "pixel niveaux inattendu : {pixel:?}"
        );
        handle.shutdown();
    }

    #[test]
    fn importe_psd_balance_couleur_native_et_rend_le_bon_pixel() {
        let bytes =
            include_bytes!("../../../pixelity-io/tests/fixtures/psd/color_balance_adjustment.psd")
                .to_vec();
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(bytes, "etalonnage.psd".to_string())
            .expect("ouverture PSD étalonnage");
        let snapshot = handle.snapshot();
        assert!(snapshot
            .layers
            .iter()
            .any(|layer| layer.kind == LayerKindDto::Adjustment));
        assert_eq!(
            handle.last_import_report().expect("rapport").issues.len(),
            0
        );
        let png = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export PNG")
            .bytes;
        let decoded = pixelity_io::decode_image(&png).expect("décodage PNG");
        let offset = (4 * decoded.width as usize + 4) * 4;
        let pixel = &decoded.pixels[offset..offset + 4];
        assert_ne!(&pixel[..3], &[100, 150, 200], "effet attendu non nul");
        assert_eq!(pixel[3], 255);
        handle.shutdown();
    }

    #[test]
    fn importe_psd_hsl_natif_et_rend_le_bon_pixel() {
        let bytes =
            include_bytes!("../../../pixelity-io/tests/fixtures/psd/hsl_adjustment.psd").to_vec();
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(bytes, "hsl.psd".to_string())
            .expect("ouverture PSD HSL");
        assert!(handle
            .snapshot()
            .layers
            .iter()
            .any(|layer| layer.kind == LayerKindDto::Adjustment));
        assert_eq!(
            handle.last_import_report().expect("rapport").issues.len(),
            0
        );
        let png = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export PNG")
            .bytes;
        let decoded = pixelity_io::decode_image(&png).expect("décodage PNG");
        let offset = (4 * decoded.width as usize + 4) * 4;
        let pixel = &decoded.pixels[offset..offset + 4];
        assert_ne!(&pixel[..3], &[100, 150, 200], "effet HSL non nul attendu");
        assert_eq!(pixel[3], 255);
        handle.shutdown();
    }

    #[test]
    fn importe_psd_courbes_natives_et_rend_le_bon_pixel() {
        let bytes = include_bytes!("../../../pixelity-io/tests/fixtures/psd/curves_adjustment.psd")
            .to_vec();
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(bytes, "courbes.psd".to_string())
            .expect("ouverture PSD courbes");
        assert!(handle
            .snapshot()
            .layers
            .iter()
            .any(|layer| layer.kind == LayerKindDto::Adjustment));
        assert_eq!(
            handle.last_import_report().expect("rapport").issues.len(),
            0
        );
        let png = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export PNG")
            .bytes;
        let decoded = pixelity_io::decode_image(&png).expect("décodage PNG");
        let offset = (4 * decoded.width as usize + 4) * 4;
        let pixel = &decoded.pixels[offset..offset + 4];
        assert_ne!(
            &pixel[..3],
            &[100, 150, 200],
            "effet Courbes non nul attendu"
        );
        assert_eq!(pixel[3], 255);
        handle.shutdown();
    }

    #[test]
    fn importe_psd_vibrance_native_et_rend_le_bon_pixel() {
        let bytes =
            include_bytes!("../../../pixelity-io/tests/fixtures/psd/vibrance_adjustment.psd")
                .to_vec();
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(bytes, "vibrance.psd".to_string())
            .expect("ouverture PSD Vibrance");
        assert!(handle
            .snapshot()
            .layers
            .iter()
            .any(|layer| layer.kind == LayerKindDto::Adjustment));
        assert_eq!(
            handle.last_import_report().expect("rapport").issues.len(),
            0
        );
        let png = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export PNG")
            .bytes;
        let decoded = pixelity_io::decode_image(&png).expect("décodage PNG");
        let offset = (4 * decoded.width as usize + 4) * 4;
        let pixel = &decoded.pixels[offset..offset + 4];
        assert_ne!(
            &pixel[..3],
            &[100, 150, 200],
            "effet Vibrance non nul attendu"
        );
        assert_eq!(pixel[3], 255);
        handle.shutdown();
    }

    #[test]
    fn importe_psd_noir_et_blanc_natif_et_rend_un_gris() {
        let bytes =
            include_bytes!("../../../pixelity-io/tests/fixtures/psd/black_white_adjustment.psd")
                .to_vec();
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(bytes, "nb.psd".to_string())
            .expect("ouverture PSD N&B");
        assert!(handle
            .snapshot()
            .layers
            .iter()
            .any(|layer| layer.kind == LayerKindDto::Adjustment));
        assert_eq!(
            handle.last_import_report().expect("rapport").issues.len(),
            0
        );
        let png = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export PNG")
            .bytes;
        let decoded = pixelity_io::decode_image(&png).expect("décodage PNG");
        let offset = (4 * decoded.width as usize + 4) * 4;
        let pixel = &decoded.pixels[offset..offset + 4];
        assert!(
            (pixel[0] as i32 - pixel[1] as i32).abs() <= 1
                && (pixel[1] as i32 - pixel[2] as i32).abs() <= 1,
            "le rendu N&B doit être gris : {pixel:?}"
        );
        assert_ne!(&pixel[..3], &[100, 150, 200]);
        assert_eq!(pixel[3], 255);
        handle.shutdown();
    }

    #[test]
    fn importe_psd_melangeur_de_canaux_natif_et_rend() {
        let bytes =
            include_bytes!("../../../pixelity-io/tests/fixtures/psd/channel_mixer_adjustment.psd")
                .to_vec();
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(bytes, "mixer.psd".to_string())
            .expect("ouverture PSD mélangeur");
        assert!(handle
            .snapshot()
            .layers
            .iter()
            .any(|layer| layer.kind == LayerKindDto::Adjustment));
        assert_eq!(
            handle.last_import_report().expect("rapport").issues.len(),
            0
        );
        let png = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export PNG")
            .bytes;
        let decoded = pixelity_io::decode_image(&png).expect("décodage PNG");
        let offset = (4 * decoded.width as usize + 4) * 4;
        let pixel = &decoded.pixels[offset..offset + 4];
        assert_ne!(
            &pixel[..3],
            &[100, 150, 200],
            "effet mélangeur non nul attendu"
        );
        assert_eq!(pixel[3], 255);
        handle.shutdown();
    }

    #[test]
    fn importe_psd_exposition_native_et_rend_le_bon_pixel() {
        let bytes =
            include_bytes!("../../../pixelity-io/tests/fixtures/psd/exposure_adjustment.psd")
                .to_vec();
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(bytes, "expo.psd".to_string())
            .expect("ouverture PSD exposition");
        assert!(handle
            .snapshot()
            .layers
            .iter()
            .any(|layer| layer.kind == LayerKindDto::Adjustment));
        assert_eq!(
            handle.last_import_report().expect("rapport").issues.len(),
            0
        );
        let png = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export PNG")
            .bytes;
        let decoded = pixelity_io::decode_image(&png).expect("décodage PNG");
        let offset = (4 * decoded.width as usize + 4) * 4;
        let pixel = &decoded.pixels[offset..offset + 4];
        assert_ne!(
            &pixel[..3],
            &[100, 150, 200],
            "effet exposition non nul attendu"
        );
        assert_eq!(pixel[3], 255);
        handle.shutdown();
    }

    #[test]
    fn importe_psd_degrade_lineaire_gdfl_natif_et_rend_le_degrade() {
        let bytes =
            include_bytes!("../../../pixelity-io/tests/fixtures/psd/gradient_fill_linear.psd")
                .to_vec();
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(bytes, "degrade.psd".to_string())
            .expect("ouverture PSD dégradé linéaire");
        assert!(handle
            .snapshot()
            .layers
            .iter()
            .any(|layer| layer.kind == LayerKindDto::Fill));
        assert_eq!(
            handle.last_import_report().expect("rapport").issues.len(),
            0
        );
        let png = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export PNG")
            .bytes;
        let decoded = pixelity_io::decode_image(&png).expect("décodage PNG");
        assert_eq!((decoded.width, decoded.height), (8, 8));
        let row_offset = (4 * decoded.width as usize) * 4;
        let left = &decoded.pixels[row_offset..row_offset + 4];
        let right_offset = row_offset + 7 * 4;
        let right = &decoded.pixels[right_offset..right_offset + 4];
        assert!(
            left[0] > 200 && left[2] < 80,
            "début du dégradé rouge attendu : {left:?}"
        );
        assert!(
            right[2] > 200 && right[0] < 80,
            "fin du dégradé bleu attendu : {right:?}"
        );
        assert_eq!(left[3], 255);
        assert_eq!(right[3], 255);
        handle.shutdown();
    }

    #[test]
    fn importe_psd_degrade_radial_gdfl_natif_et_rend_la_transparence() {
        let bytes =
            include_bytes!("../../../pixelity-io/tests/fixtures/psd/gradient_fill_radial.psd")
                .to_vec();
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(bytes, "radial.psd".to_string())
            .expect("ouverture PSD dégradé radial");
        assert!(handle
            .snapshot()
            .layers
            .iter()
            .any(|layer| layer.kind == LayerKindDto::Fill));
        assert_eq!(
            handle.last_import_report().expect("rapport").issues.len(),
            0
        );
        let png = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export PNG")
            .bytes;
        let decoded = pixelity_io::decode_image(&png).expect("décodage PNG");
        let center_offset = (4 * decoded.width as usize + 4) * 4;
        let center = &decoded.pixels[center_offset..center_offset + 4];
        let corner = &decoded.pixels[0..4];
        assert_ne!(&center[..3], &[255, 255, 255], "centre du dégradé visible");
        assert!(center[1] > center[0], "teinte verte au centre : {center:?}");
        assert_eq!(center[3], 255);
        assert_eq!(
            &corner[..3],
            &[255, 255, 255],
            "bord transparent laissant voir le fond blanc : {corner:?}"
        );
        handle.shutdown();
    }

    #[test]
    fn importe_psd_posterisation_post_native_et_rend_les_niveaux() {
        let bytes =
            include_bytes!("../../../pixelity-io/tests/fixtures/psd/posterize_adjustment.psd")
                .to_vec();
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(bytes, "post.psd".to_string())
            .expect("ouverture PSD postérisation");
        assert!(handle
            .snapshot()
            .layers
            .iter()
            .any(|layer| layer.kind == LayerKindDto::Adjustment));
        assert_eq!(
            handle.last_import_report().expect("rapport").issues.len(),
            0
        );
        let png = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export PNG")
            .bytes;
        let decoded = pixelity_io::decode_image(&png).expect("décodage PNG");
        let offset = (4 * decoded.width as usize + 4) * 4;
        let pixel = &decoded.pixels[offset..offset + 4];
        assert!(
            (pixel[0] as i32 - 85).abs() <= 2
                && (pixel[1] as i32 - 170).abs() <= 2
                && (pixel[2] as i32 - 255).abs() <= 2,
            "postérisation 4 niveaux attendue [85,170,255] : {pixel:?}"
        );
        assert_eq!(pixel[3], 255);
        handle.shutdown();
    }

    #[test]
    fn importe_psd_seuil_thrs_natif_et_rend_noir_blanc() {
        let bytes =
            include_bytes!("../../../pixelity-io/tests/fixtures/psd/threshold_adjustment.psd")
                .to_vec();
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(bytes, "seuil.psd".to_string())
            .expect("ouverture PSD seuil");
        assert!(handle
            .snapshot()
            .layers
            .iter()
            .any(|layer| layer.kind == LayerKindDto::Adjustment));
        assert_eq!(
            handle.last_import_report().expect("rapport").issues.len(),
            0
        );
        let png = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export PNG")
            .bytes;
        let decoded = pixelity_io::decode_image(&png).expect("décodage PNG");
        let offset = (4 * decoded.width as usize + 4) * 4;
        let pixel = &decoded.pixels[offset..offset + 4];
        assert_eq!(
            &pixel[..4],
            &[255, 255, 255, 255],
            "seuil 128 : luminance 141 doit produire du blanc"
        );
        handle.shutdown();
    }

    #[test]
    fn export_formats_experimentaux_rejetes() {
        let handle = create_session().expect("session");
        small_document(&handle, "Petit", 8, 8);
        for format in ["pdf", "heic", "inconnu"] {
            let error = handle
                .export_document_bytes(export_settings(format, 1.0, "sRGB"))
                .expect_err("format refusé");
            assert_eq!(error.code, "unsupported_format", "format {format}");
        }
        handle.shutdown();
    }

    #[test]
    fn export_echelle_demi_dimensions() {
        let handle = create_session().expect("session");
        small_document(&handle, "Echelle", 32, 16);
        paint_red(&handle);
        let file = handle
            .export_document_bytes(export_settings("png", 0.5, "sRGB"))
            .expect("export 50 %");
        assert_eq!((file.width, file.height), (16, 8));
        assert!(file.message.contains("16 px de large"));
        handle.shutdown();
    }

    #[test]
    fn export_profil_inconnu_refuse() {
        let handle = create_session().expect("session");
        small_document(&handle, "Profil", 8, 8);
        let error = handle
            .export_document_bytes(export_settings("png", 1.0, "Profil imaginaire"))
            .expect_err("profil refusé");
        assert_eq!(error.code, "invalid_profile");
        handle.shutdown();
    }

    #[test]
    fn export_profil_display_p3_accepte() {
        let handle = create_session().expect("session");
        small_document(&handle, "P3", 8, 8);
        paint_red(&handle);
        let file = handle
            .export_document_bytes(export_settings("png", 1.0, "Display P3"))
            .expect("profil Display P3");
        assert!(file.bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]));
        handle.shutdown();
    }

    #[test]
    fn export_png_embarque_le_profil_cible_et_relit_en_display_p3() {
        let handle = create_session().expect("session");
        small_document(&handle, "P3 aller-retour", 8, 8);
        paint_red(&handle);
        let srgb = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export sRGB");
        let p3 = handle
            .export_document_bytes(export_settings("png", 1.0, "Display P3"))
            .expect("export P3");
        let p3_icc =
            pixelity_color::icc_bytes(pixelity_color::ColorProfile::DisplayP3).expect("ICC P3");
        let decoded_p3 = pixelity_io::decode_image(&p3.bytes).expect("décodage P3");
        assert_eq!(
            decoded_p3.metadata.color_space.as_deref(),
            Some("Display P3")
        );
        assert_eq!(
            decoded_p3.metadata.icc_profile.as_deref(),
            Some(p3_icc.as_slice())
        );
        let decoded_srgb = pixelity_io::decode_image(&srgb.bytes).expect("décodage sRGB");
        let expected_icc =
            pixelity_color::icc_bytes(pixelity_color::ColorProfile::Srgb).expect("ICC sRGB");
        assert_eq!(
            decoded_srgb.metadata.icc_profile.as_deref(),
            Some(expected_icc.as_slice())
        );
        let back = pixelity_color::convert_icc_rgba8(
            &decoded_p3.pixels,
            &p3_icc,
            pixelity_color::ColorProfile::Srgb,
        )
        .expect("retour P3 → sRGB");
        let metrics =
            pixelity_core::compare_images(&decoded_srgb.pixels, &back).expect("métriques");
        assert!(
            metrics.delta_e_mean <= 2.0,
            "ΔE00 moyen après aller-retour ICC : {:.3}",
            metrics.delta_e_mean
        );
        handle.shutdown();
    }

    #[test]
    fn export_avec_icc_arbitraire_png_embarque_et_convertit() {
        let handle = create_session().expect("session");
        small_document(&handle, "ICC brut", 16, 16);
        paint_red(&handle);
        let p3_icc = pixelity_color::icc_bytes(ColorProfile::DisplayP3).expect("ICC P3");
        let raw = handle
            .export_document_bytes_with_icc(export_settings("png", 1.0, "sRGB"), p3_icc.clone())
            .expect("export ICC brut");
        assert!(raw.bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]));
        assert_eq!(raw.file_name, "ICC brut.png");
        assert_eq!(raw.mime_type, "image/png");
        assert_eq!((raw.width, raw.height), (16, 16));
        let decoded = pixelity_io::decode_image(&raw.bytes).expect("décodage PNG ICC brut");
        assert_eq!(
            decoded.metadata.icc_profile.as_deref(),
            Some(p3_icc.as_slice())
        );
        assert_eq!(
            decoded.metadata.color_space.as_deref(),
            Some("Display P3"),
            "profil connu fourni en brut reconnu"
        );

        // Mêmes pixels que l'export catalogue Display P3 (à la quantification
        // Little CMS près).
        let catalog = handle
            .export_document_bytes(export_settings("png", 1.0, "Display P3"))
            .expect("export catalogue Display P3");
        let decoded_catalog =
            pixelity_io::decode_image(&catalog.bytes).expect("décodage PNG catalogue");
        let diff = pixelity_core::compare_images(&decoded.pixels, &decoded_catalog.pixels)
            .expect("métriques ICC brut vs catalogue");
        println!(
            "export ICC brut vs catalogue P3 : ΔE00 moyen={:.3} p95={:.3} max={:.3}",
            diff.delta_e_mean, diff.delta_e_p95, diff.delta_e_max
        );
        assert_eq!(diff.pixels, 16 * 16);
        assert!(
            diff.delta_e_mean <= 0.1 && diff.delta_e_max <= 1.0,
            "export ICC brut vs catalogue P3 : {diff:?}"
        );

        // Aller-retour couleur : ICC brut P3 → sRGB comparé à l'export sRGB.
        let srgb = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export sRGB");
        let decoded_srgb = pixelity_io::decode_image(&srgb.bytes).expect("décodage PNG sRGB");
        let back = pixelity_color::convert_icc_rgba8(&decoded.pixels, &p3_icc, ColorProfile::Srgb)
            .expect("retour ICC P3 → sRGB");
        let roundtrip = pixelity_core::compare_images(&decoded_srgb.pixels, &back)
            .expect("métriques aller-retour");
        println!(
            "export ICC brut P3 → sRGB : ΔE00 moyen={:.3} p95={:.3} max={:.3}",
            roundtrip.delta_e_mean, roundtrip.delta_e_p95, roundtrip.delta_e_max
        );
        assert!(
            roundtrip.delta_e_mean <= 2.0,
            "ΔE00 moyen après aller-retour ICC brut : {:.3}",
            roundtrip.delta_e_mean
        );
        handle.shutdown();
    }

    #[test]
    fn export_avec_icc_arbitraire_embarque_jpeg_webp_tiff() {
        let handle = create_session().expect("session");
        small_document(&handle, "ICC formats", 16, 16);
        paint_red(&handle);
        let p3_icc = pixelity_color::icc_bytes(ColorProfile::DisplayP3).expect("ICC P3");
        for (format, mime, name) in [
            ("jpeg", "image/jpeg", "ICC formats.jpg"),
            ("webp", "image/webp", "ICC formats.webp"),
            ("tiff", "image/tiff", "ICC formats.tif"),
        ] {
            let file = handle
                .export_document_bytes_with_icc(
                    export_settings(format, 1.0, "sRGB"),
                    p3_icc.clone(),
                )
                .unwrap_or_else(|error| panic!("export {format} ICC brut : {error:?}"));
            assert_eq!(file.mime_type, mime, "format {format}");
            assert_eq!(file.file_name, name, "format {format}");
            let decoded = pixelity_io::decode_image(&file.bytes)
                .unwrap_or_else(|error| panic!("décodage {format} : {error}"));
            assert_eq!(
                decoded.metadata.icc_profile.as_deref(),
                Some(p3_icc.as_slice()),
                "ICC brut embarqué en {format}"
            );
            assert_eq!(
                decoded.metadata.color_space.as_deref(),
                Some("Display P3"),
                "profil reconnu en {format}"
            );
        }

        // keep_metadata = false : aucun ICC embarqué.
        let mut settings = export_settings("png", 1.0, "sRGB");
        settings.keep_metadata = false;
        let file = handle
            .export_document_bytes_with_icc(settings, p3_icc)
            .expect("export sans métadonnées");
        let decoded = pixelity_io::decode_image(&file.bytes).expect("décodage PNG");
        assert_eq!(decoded.metadata.icc_profile, None);
        handle.shutdown();
    }

    #[test]
    fn export_avec_icc_invalide_et_regles_de_format() {
        let handle = create_session().expect("session");
        small_document(&handle, "ICC invalide", 8, 8);
        paint_red(&handle);
        for format in ["png", "jpeg", "webp", "tiff"] {
            let error = handle
                .export_document_bytes_with_icc(
                    export_settings(format, 1.0, "sRGB"),
                    b"pas un icc".to_vec(),
                )
                .expect_err("ICC invalide refusé");
            assert_eq!(error.code, "icc_parse", "format {format}");
        }
        let p3_icc = pixelity_color::icc_bytes(ColorProfile::DisplayP3).expect("ICC P3");
        // Formats non pris en charge : même règle que l'export standard.
        for format in ["pdf", "heic", "inconnu"] {
            let error = handle
                .export_document_bytes_with_icc(
                    export_settings(format, 1.0, "sRGB"),
                    p3_icc.clone(),
                )
                .expect_err("format refusé");
            assert_eq!(error.code, "unsupported_format", "format {format}");
        }
        // SVG : mêmes règles que l'export standard.
        let svg = handle
            .export_document_bytes_with_icc(export_settings("svg", 1.0, "sRGB"), p3_icc)
            .expect("export SVG");
        assert_eq!(svg.mime_type, "image/svg+xml");
        assert!(String::from_utf8(svg.bytes)
            .expect("UTF-8")
            .contains("<svg "));
        handle.shutdown();
    }

    #[test]
    fn export_sans_document_refuse() {
        let handle = create_session().expect("session");
        handle.close_document().expect("fermeture");
        let error = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect_err("aucun document");
        assert_eq!(error.code, "no_document");
        assert_eq!(error.message, "Aucun document ouvert.");
        handle.shutdown();
    }

    #[test]
    fn sauvegarde_native_et_reouverture() {
        let handle = create_session().expect("session");
        small_document(&handle, "Sauvegarde", 16, 16);
        paint_red(&handle);
        handle
            .add_layer(LayerKindDto::Raster, "Calque".to_string())
            .expect("calque");
        handle
            .set_number("tool:draw".to_string(), "size".to_string(), 12.0)
            .expect("contrôle");
        let bytes = handle.save_native_document().expect("archive .pixelity");
        assert!(bytes.starts_with(&[0x50, 0x4B, 0x03, 0x04]));

        let imported = create_session().expect("session");
        imported
            .open_document_bytes(bytes, "sauvegarde.pixelity".to_string())
            .expect("ouverture .pixelity");
        let snapshot = imported.snapshot();
        let document = snapshot.document.expect("document");
        assert_eq!(document.name, "Sauvegarde");
        assert_eq!((document.width, document.height), (16, 16));
        assert_eq!(snapshot.layers.len(), 2);
        assert!(snapshot
            .controls
            .iter()
            .any(|control| control.owner_id == "tool:draw" && control.control_id == "size"));
        handle.shutdown();
        imported.shutdown();
    }

    #[test]
    fn calque_de_remplissage_cree_modifie_et_annule_via_le_pont() {
        let handle = create_session().expect("session");
        small_document(&handle, "Remplissage", 32, 24);
        let fill = FillDto {
            kind: "linear".to_string(),
            color_argb: None,
            start: Some(Vec2Dto { x: 0.0, y: 0.0 }),
            end: Some(Vec2Dto { x: 32.0, y: 24.0 }),
            center: None,
            radius: 0.0,
            stops: vec![
                GradientStopDto {
                    offset: 0.0,
                    color_argb: 0xFFFF5000,
                },
                GradientStopDto {
                    offset: 1.0,
                    color_argb: 0xFF2040E0,
                },
            ],
        };
        let mask = VectorDataDto {
            shape: None,
            path: VectorPathDto {
                subpaths: vec![SubpathDto {
                    nodes: vec![
                        PathNodeDto {
                            point: Vec2Dto { x: 4.0, y: 4.0 },
                            in_handle: None,
                            out_handle: None,
                            smooth: false,
                        },
                        PathNodeDto {
                            point: Vec2Dto { x: 28.0, y: 4.0 },
                            in_handle: None,
                            out_handle: None,
                            smooth: false,
                        },
                        PathNodeDto {
                            point: Vec2Dto { x: 28.0, y: 20.0 },
                            in_handle: None,
                            out_handle: None,
                            smooth: false,
                        },
                        PathNodeDto {
                            point: Vec2Dto { x: 4.0, y: 20.0 },
                            in_handle: None,
                            out_handle: None,
                            smooth: false,
                        },
                    ],
                    closed: true,
                }],
            },
            fill: None,
            stroke: None,
            fill_rule: "evenodd".to_string(),
            fills: Vec::new(),
            strokes: Vec::new(),
        };
        handle
            .add_fill_layer(fill, Some(mask), Some("Dégradé".to_string()))
            .expect("ajout remplissage");
        let snapshot = handle.snapshot();
        let layer = snapshot.layers.first().expect("calque");
        assert_eq!(layer.kind, LayerKindDto::Fill);
        assert_eq!(layer.name, "Dégradé");
        assert_eq!(
            layer.fill.as_ref().map(|fill| fill.kind.as_str()),
            Some("linear")
        );
        assert_eq!(
            layer
                .vector_mask
                .as_ref()
                .map(|mask| mask.fill_rule.as_str()),
            Some("evenodd")
        );

        let solid = FillDto {
            kind: "solid".to_string(),
            color_argb: Some(0xFF1EB45A),
            start: None,
            end: None,
            center: None,
            radius: 0.0,
            stops: Vec::new(),
        };
        handle
            .set_layer_fill(layer.id.clone(), Some(solid.clone()))
            .expect("remplissage uni");
        let updated = handle.snapshot().layers[0].clone();
        assert_eq!(updated.fill, Some(solid));
        handle
            .set_layer_vector_mask(layer.id.clone(), None)
            .expect("masque retiré");
        assert!(handle.snapshot().layers[0].vector_mask.is_none());
        handle.undo().expect("annulation");
        assert!(handle.snapshot().layers[0].vector_mask.is_some());
        handle.shutdown();
    }

    #[test]
    fn semantique_de_calque_modifiee_via_le_pont() {
        let handle = create_session().expect("session");
        small_document(&handle, "Sémantique", 16, 16);
        paint_red(&handle);
        let id = handle.snapshot().layers[0].id.clone();
        handle
            .set_layer_fill_opacity(id.clone(), 0.45)
            .expect("opacité de remplissage");
        handle
            .set_layer_clipping(id.clone(), true)
            .expect("écrêtage");
        handle
            .set_layer_mask_settings(id.clone(), 0.7, 2.5, true, false, true)
            .expect("masque");
        let layer = handle.snapshot().layers[0].clone();
        assert!((layer.fill_opacity - 0.45).abs() < 1e-6);
        assert!(layer.clipping);
        assert!((layer.mask_density - 0.7).abs() < 1e-6);
        assert!((layer.mask_feather - 2.5).abs() < 1e-6);
        assert!(layer.mask_inverted);
        assert!(!layer.mask_linked);
        assert!(layer.mask_disabled);
        handle.undo().expect("undo masque");
        let restored = handle.snapshot().layers[0].clone();
        assert!(!restored.mask_disabled);
        assert!((restored.mask_density - 1.0).abs() < 1e-6);
        // Les valeurs non finies retombent sur les défauts sans erreur.
        handle
            .set_layer_mask_settings(id.clone(), f64::NAN, f64::INFINITY, false, true, false)
            .expect("défauts");
        let sanitized = handle.snapshot().layers[0].clone();
        assert!((sanitized.mask_density - 1.0).abs() < 1e-6);
        assert_eq!(sanitized.mask_feather, 0.0);
        handle.shutdown();
    }

    #[test]
    fn champs_psd_de_calque_et_icc_persistes_via_le_pont() {
        let mut layer =
            pixelity_core::Layer::new("l-psd", "Calque PSD", pixelity_core::LayerKind::Raster)
                .with_mask_settings(0.6, 1.5, true);
        layer.fill_opacity = 0.75;
        layer.clipping = true;
        layer.mask_linked = false;
        layer.mask_disabled = true;
        layer.lock_transparency = true;
        layer.lock_position = true;
        let archive = SessionArchive {
            schema_version: 1,
            document: Some(pixelity_core::Document {
                name: "Champs PSD".to_string(),
                width: 8,
                height: 8,
                resolution: 72.0,
                color_space: "sRGB".to_string(),
                bit_depth: 8,
                icc_profile: Some(vec![0, 1, 2, 3, 255]),
                dirty: false,
                seed: 1,
            }),
            layers: vec![layer],
            selected_layer: Some("l-psd".to_string()),
            content: pixelity_core::ContentMap::new(),
            applied_adjustments: Vec::new(),
            controls: pixelity_core::ControlStore::new(),
            source_width: 8,
            source_height: 8,
            crop: None,
            selection: None,
            preview_bypass: false,
        };
        let bytes = pixelity_io::write_pixelity(&archive).expect("archive");
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(bytes, "champs-psd.pixelity".to_string())
            .expect("ouverture");
        let snapshot = handle.snapshot();
        let dto = snapshot.layers.first().expect("calque");
        assert_eq!(dto.fill_opacity, 0.75);
        assert!(dto.clipping);
        assert_eq!(dto.mask_density, 0.6);
        assert_eq!(dto.mask_feather, 1.5);
        assert!(dto.mask_inverted);
        assert!(!dto.mask_linked);
        assert!(dto.mask_disabled);
        assert!(dto.lock_transparency);
        assert!(dto.lock_position);
        let saved = handle.save_native_document().expect("sauvegarde");
        let decoded = pixelity_io::read_pixelity(&saved).expect("relecture");
        assert_eq!(
            decoded.document.expect("document").icc_profile,
            Some(vec![0, 1, 2, 3, 255])
        );
        let layer = &decoded.layers[0];
        assert_eq!(layer.fill_opacity, 0.75);
        assert!(layer.clipping);
        assert_eq!(layer.mask_density, 0.6);
        assert_eq!(layer.mask_feather, 1.5);
        assert!(layer.mask_inverted);
        assert!(!layer.mask_linked);
        assert!(layer.mask_disabled);
        assert!(layer.lock_transparency);
        assert!(layer.lock_position);
        handle.shutdown();
    }

    #[test]
    fn ouverture_legacy_imgn_convertie_en_pixelite() {
        let handle = create_session().expect("session");
        small_document(&handle, "Ancien Projet", 16, 16);
        paint_red(&handle);
        let bytes = handle.save_native_document().expect("archive native");
        handle.shutdown();

        // Le convertisseur factice `.imgn` -> `.pixelity` conserve la prise en
        // charge de l'ancienne extension à l'ouverture.
        let imported = create_session().expect("session");
        imported
            .open_document_bytes(bytes, "ancien-projet.imgn".to_string())
            .expect("conversion .imgn -> .pixelity");
        let snapshot = imported.snapshot();
        let document = snapshot.document.expect("document");
        assert_eq!(document.name, "Ancien Projet");
        assert_eq!((document.width, document.height), (16, 16));
        assert_eq!(snapshot.layers.len(), 1);
        imported.shutdown();
    }

    #[test]
    fn import_png_construit_document_et_calque() {
        let pixels = vec![255u8; 8 * 6 * 4];
        let png = pixelity_io::encode_image(
            8,
            6,
            &pixels,
            &EncodeOptions {
                format: ImageFormat::Png,
                ..EncodeOptions::default()
            },
        )
        .expect("PNG encodé");
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(png, "photo.png".to_string())
            .expect("import PNG");
        let snapshot = handle.snapshot();
        let document = snapshot.document.expect("document");
        assert_eq!(document.name, "photo");
        assert_eq!((document.width, document.height), (8, 6));
        assert_eq!(snapshot.layers.len(), 1);
        assert_eq!(snapshot.layers[0].name, "Image");
        assert_eq!(snapshot.layers[0].subtitle.as_deref(), Some("8 × 6 px"));
        assert_eq!(snapshot.selected_layer.as_deref(), Some("l-1"));
        assert_eq!(
            snapshot.history.last().expect("historique").label,
            "Ouverture — photo"
        );
        handle.shutdown();
    }

    #[test]
    fn import_png_ajoute_un_calque_pixel_centre_dans_le_document() {
        let handle = create_cpu_session().expect("session CPU");
        small_document(&handle, "Import", 100, 100);
        let pixels = vec![255u8; 40 * 20 * 4];
        let png = pixelity_io::encode_image(
            40,
            20,
            &pixels,
            &EncodeOptions {
                format: ImageFormat::Png,
                ..EncodeOptions::default()
            },
        )
        .expect("PNG encodé");
        let before = handle.snapshot().layers.len();
        handle
            .import_layer(png, "logo.png".to_string())
            .expect("import PNG");
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.layers.len(), before + 1);
        let layer = &snapshot.layers[0];
        assert_eq!(layer.name, "logo");
        assert_eq!(layer.kind, LayerKindDto::Raster);
        assert_eq!(layer.subtitle.as_deref(), Some("40 × 20 px"));
        assert_eq!(layer.width, 40);
        assert_eq!(layer.height, 20);
        assert_eq!(layer.transform.e, 30.0);
        assert_eq!(layer.transform.f, 40.0);
        assert_eq!(snapshot.selected_layer.as_deref(), Some(layer.id.as_str()));
        assert_eq!(
            snapshot.history.last().expect("historique").label,
            "Importer — logo"
        );
        assert_eq!(
            snapshot.history.last().expect("historique").icon,
            "file_upload_outlined"
        );
        let thumbnail = handle
            .layer_thumbnail(layer.id.clone(), 64)
            .expect("vignette");
        assert!(!thumbnail.is_empty());
        handle.shutdown();
    }

    #[test]
    fn import_svg_ajoute_un_calque_vectoriel_centre() {
        let handle = create_cpu_session().expect("session CPU");
        small_document(&handle, "Import", 100, 100);
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20" viewBox="0 0 40 20">
            <rect width="40" height="20" fill="#ff0000"/>
        </svg>"##;
        handle
            .import_layer(svg.to_vec(), "logo.svg".to_string())
            .expect("import SVG");
        let snapshot = handle.snapshot();
        let layer = &snapshot.layers[0];
        assert_eq!(layer.name, "logo");
        assert_eq!(layer.kind, LayerKindDto::Vector);
        let vector = layer.vector.as_ref().expect("données vectorielles");
        assert_eq!(
            vector.fill.as_ref().and_then(|fill| fill.color_argb),
            Some(0xFFFF0000)
        );
        assert_eq!(vector.path.subpaths.len(), 1);
        let nodes = &vector.path.subpaths[0].nodes;
        assert_eq!(nodes[0].point.x, 30.0);
        assert_eq!(nodes[0].point.y, 40.0);
        assert_eq!(nodes[2].point.x, 70.0);
        assert_eq!(nodes[2].point.y, 60.0);
        assert_eq!(snapshot.selected_layer.as_deref(), Some(layer.id.as_str()));
        handle.shutdown();
    }

    #[test]
    fn import_svg_degrades_cree_un_groupe_vectoriel_multicolore() {
        let handle = create_cpu_session().expect("session CPU");
        small_document(&handle, "Import", 100, 100);
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 362 362">
            <defs>
                <linearGradient id="fond" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="0" y2="362">
                    <stop offset="0" stop-color="#009100"/>
                    <stop offset="0.06" stop-color="#009700"/>
                    <stop offset="1" stop-color="#92F200"/>
                </linearGradient>
                <linearGradient id="plume" gradientUnits="userSpaceOnUse" x1="0" y1="85" x2="0" y2="306">
                    <stop offset="0" stop-color="#F2F9F2"/>
                    <stop offset="1" stop-color="#D5F5D4"/>
                </linearGradient>
            </defs>
            <rect width="362" height="362" fill="url(#fond)"/>
            <path fill="url(#plume)" d="M298 54 L66 312 L298 312 Z"/>
        </svg>"##;
        handle
            .import_layer(svg.to_vec(), "icone-plume.svg".to_string())
            .expect("import SVG dégradés");
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.layers[0].name, "icone-plume");
        assert_eq!(snapshot.layers[0].kind, LayerKindDto::Group);
        assert_eq!(snapshot.layers[0].depth, 0);
        // Le premier plan (plume) est au-dessus du fond (rectangle).
        let plume = &snapshot.layers[1];
        let background = &snapshot.layers[2];
        assert_eq!(plume.name, "Tracé");
        assert_eq!(plume.kind, LayerKindDto::Vector);
        assert_eq!(plume.depth, 1);
        assert_eq!(background.name, "Rectangle");
        assert_eq!(background.kind, LayerKindDto::Vector);
        assert_eq!(background.depth, 1);
        assert_eq!(snapshot.selected_layer.as_deref(), Some(plume.id.as_str()));
        assert_eq!(
            snapshot.history.last().expect("historique").label,
            "Importer — icone-plume"
        );

        let plume_fill = plume
            .vector
            .as_ref()
            .and_then(|vector| vector.fill.as_ref())
            .expect("dégradé plume");
        assert_eq!(plume_fill.kind, "linear");
        let plume_stops = &plume_fill.stops;
        assert_eq!(plume_stops.len(), 2);
        assert_eq!(plume_stops[0].color_argb, 0xFFF2F9F2);
        assert_eq!(plume_stops[1].color_argb, 0xFFD5F5D4);
        assert!((plume_fill.start.as_ref().unwrap().y - 8500.0 / 362.0).abs() < 0.05);
        assert!((plume_fill.end.as_ref().unwrap().y - 30600.0 / 362.0).abs() < 0.05);

        let background_fill = background
            .vector
            .as_ref()
            .and_then(|vector| vector.fill.as_ref())
            .expect("dégradé fond");
        assert_eq!(background_fill.kind, "linear");
        let background_stops = &background_fill.stops;
        assert_eq!(background_stops.len(), 3);
        assert_eq!(background_stops[0].color_argb, 0xFF009100);
        assert_eq!(background_stops[1].color_argb, 0xFF009700);
        assert_eq!(background_stops[2].color_argb, 0xFF92F200);
        assert!((background_fill.start.as_ref().unwrap().y).abs() < 0.05);
        assert!((background_fill.end.as_ref().unwrap().y - 100.0).abs() < 0.05);

        // Vérifie que la couleur est bien rastérisée (fond vert, pas noir).
        let frame = handle
            .request_viewport(ViewportRequestDto {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0,
                out_width: 100,
                out_height: 100,
            })
            .expect("frame");
        let offset = (5 * 100 + 5) * 4;
        assert!(
            frame.pixels[offset + 1] > 100 && frame.pixels[offset + 2] < 40,
            "pixel de fond inattendu : {:?}",
            &frame.pixels[offset..offset + 4]
        );
        handle.shutdown();
    }

    #[test]
    fn ouvrir_un_svg_depuis_l_accueil_cree_le_document_vectoriel_multicolore() {
        let handle = create_cpu_session().expect("session CPU");
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 362 362">
            <defs>
                <linearGradient id="fond" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="0" y2="362">
                    <stop offset="0" stop-color="#009100"/>
                    <stop offset="1" stop-color="#92F200"/>
                </linearGradient>
                <linearGradient id="plume" gradientUnits="userSpaceOnUse" x1="0" y1="85" x2="0" y2="306">
                    <stop offset="0" stop-color="#F2F9F2"/>
                    <stop offset="1" stop-color="#D5F5D4"/>
                </linearGradient>
            </defs>
            <rect width="362" height="362" fill="url(#fond)"/>
            <path fill="url(#plume)" d="M298 54 L66 312 L298 312 Z"/>
        </svg>"##;
        handle
            .open_document_bytes(svg.to_vec(), "icone-plume.svg".to_string())
            .expect("ouverture SVG");
        let snapshot = handle.snapshot();
        let document = snapshot.document.expect("document");
        assert_eq!(document.name, "icone-plume");
        assert_eq!((document.width, document.height), (512, 512));
        assert_eq!(snapshot.layers.len(), 3);
        assert_eq!(snapshot.layers[0].name, "icone-plume");
        assert_eq!(snapshot.layers[0].kind, LayerKindDto::Group);
        assert_eq!(snapshot.layers[1].name, "Tracé");
        assert_eq!(snapshot.layers[2].name, "Rectangle");
        assert_eq!(snapshot.layers[1].kind, LayerKindDto::Vector);
        assert_eq!(snapshot.layers[2].kind, LayerKindDto::Vector);
        assert_eq!(
            snapshot.layers[1]
                .vector
                .as_ref()
                .and_then(|vector| vector.fill.as_ref())
                .map(|fill| fill.kind.as_str()),
            Some("linear")
        );
        assert_eq!(
            snapshot.layers[2]
                .vector
                .as_ref()
                .and_then(|vector| vector.fill.as_ref())
                .map(|fill| fill.kind.as_str()),
            Some("linear")
        );
        assert_eq!(
            snapshot.selected_layer.as_deref(),
            Some(snapshot.layers[1].id.as_str())
        );
        assert_eq!(
            snapshot.history.last().expect("historique").label,
            "Ouverture — icone-plume"
        );
        assert_eq!(snapshot.recents[0].name, "icone-plume");
        handle.shutdown();
    }

    #[test]
    fn rouvrir_un_recent_restaure_l_archive_reelle() {
        let handle = create_cpu_session().expect("session CPU");
        small_document(&handle, "Mon Projet", 48, 32);
        handle
            .add_layer(LayerKindDto::Vector, "Vecteur".to_string())
            .expect("calque");
        let bytes = handle.save_native_document().expect("archive");
        handle.shutdown();

        let handle = create_cpu_session().expect("session CPU");
        handle
            .open_document_bytes(bytes, "Mon Projet.pixelity".to_string())
            .expect("ouverture projet");
        let real = handle
            .snapshot()
            .recents
            .into_iter()
            .find(|recent| recent.name == "Mon Projet")
            .expect("récent du projet");
        small_document(&handle, "Autre Projet", 16, 16);
        assert_eq!(
            handle
                .snapshot()
                .document
                .map(|document| document.name)
                .as_deref(),
            Some("Autre Projet")
        );

        handle.open_recent(real).expect("réouverture projet");
        let snapshot = handle.snapshot();
        assert_eq!(
            snapshot
                .document
                .as_ref()
                .map(|document| document.name.as_str()),
            Some("Mon Projet")
        );
        assert!(snapshot
            .layers
            .iter()
            .any(|layer| layer.name.starts_with("Vecteur") && layer.kind == LayerKindDto::Vector));
        assert_eq!(
            snapshot.history.last().expect("historique").label,
            "Ouverture — Mon Projet"
        );
        handle.shutdown();
    }

    #[test]
    fn import_layer_refuse_sans_document_et_fichier_vide() {
        let handle = create_cpu_session().expect("session CPU");
        let error = handle
            .import_layer(Vec::new(), "vide.png".to_string())
            .expect_err("fichier vide");
        assert_eq!(error.code, "empty_import");
        handle.close_document().expect("fermeture");
        let error = handle
            .import_layer(vec![1, 2, 3], "photo.png".to_string())
            .expect_err("sans document");
        assert_eq!(error.code, "no_document");
        handle.shutdown();
    }

    #[test]
    fn import_octets_invalides_erreur_typee() {
        let handle = create_session().expect("session");
        let error = handle
            .open_document_bytes(vec![0, 1, 2, 3], "mystere.bin".to_string())
            .expect_err("octets invalides");
        assert!(
            error.code == "unsupported_format" || error.code == "invalid_image",
            "code inattendu : {}",
            error.code
        );
        assert!(!error.message.is_empty());
        handle.shutdown();
    }

    fn unique_temp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("pixelity-m6-{tag}-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn autosave_wal_reprise_et_reset() {
        let directory = unique_temp_dir("wal");
        let handle = create_session().expect("session");
        handle
            .set_storage_dir(directory.to_string_lossy().to_string())
            .expect("stockage");
        small_document(&handle, "WAL", 12, 12);
        handle
            .add_layer(LayerKindDto::Raster, "Calque".to_string())
            .expect("modification");
        handle.flush_autosave().expect("flush autosave");
        assert!(directory.join("autosave.pixelity.wal").exists());

        let recovered = create_session().expect("session");
        recovered
            .set_storage_dir(directory.to_string_lossy().to_string())
            .expect("stockage");
        assert!(recovered.recover_autosave().expect("reprise"));
        let snapshot = recovered.snapshot();
        assert_eq!(snapshot.document.as_ref().expect("document").name, "WAL");
        assert_eq!(snapshot.layers.len(), 2);

        recovered.reset_autosave().expect("reset journal");
        let after_reset = create_session().expect("session");
        after_reset
            .set_storage_dir(directory.to_string_lossy().to_string())
            .expect("stockage");
        assert!(!after_reset.recover_autosave().expect("reprise vide"));

        handle.shutdown();
        recovered.shutdown();
        after_reset.shutdown();
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn preferences_persistees_et_restaurees_au_redemarrage() {
        let directory = unique_temp_dir("preferences");
        let handle = create_session().expect("session");
        handle
            .set_storage_dir(directory.to_string_lossy().to_string())
            .expect("stockage");
        handle.set_language("Español".to_string()).expect("langue");
        handle.set_theme_name("Clair".to_string()).expect("thème");
        handle.set_autosave(false).expect("autosave");
        handle.set_autosave_seconds(30).expect("intervalle");
        handle.set_undo_depth(45).expect("historique");
        handle
            .set_interpolation("Bilinéaire".to_string())
            .expect("interpolation");
        handle.set_brush_cursor(false).expect("curseur");
        handle
            .set_tool_rail_side("Droite".to_string())
            .expect("rail");
        handle.set_compact_panels(true).expect("panneaux");
        assert!(directory.join("preferences.json").exists());
        handle.shutdown();

        let restarted = create_session().expect("session");
        restarted
            .set_storage_dir(directory.to_string_lossy().to_string())
            .expect("stockage");
        let snapshot = restarted.snapshot();
        assert_eq!(snapshot.preferences.language, "Español");
        assert_eq!(snapshot.preferences.theme_name, "Clair");
        assert!(!snapshot.preferences.autosave);
        assert_eq!(snapshot.preferences.autosave_seconds, 30);
        assert_eq!(snapshot.undo_depth, 45);
        assert_eq!(snapshot.preferences.interpolation, "Bilinéaire");
        assert!(!snapshot.preferences.brush_cursor);
        assert_eq!(snapshot.preferences.tool_rail_side, "Droite");
        assert!(snapshot.preferences.compact_panels);
        restarted.shutdown();
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn enregistrement_n_ecrit_pas_de_wal_qui_ecraserait_l_emplacement() {
        let directory = unique_temp_dir("saved-no-wal");
        let handle = create_session().expect("session");
        handle
            .set_storage_dir(directory.to_string_lossy().to_string())
            .expect("stockage");
        small_document(&handle, "Projet Enregistre", 16, 16);
        handle.flush_autosave().expect("wal temporaire");
        let location = "content://documents/Projet Enregistre.pixelity".to_string();
        handle.save_native_document().expect("sauvegarde");
        handle.reset_autosave().expect("reset autosave");
        handle
            .set_document_location(Some(location.clone()))
            .expect("emplacement");
        handle
            .flush_autosave()
            .expect("flush sans nouvelle archive");
        handle.shutdown();

        let restarted = create_session().expect("session");
        restarted
            .set_storage_dir(directory.to_string_lossy().to_string())
            .expect("stockage");
        assert!(!restarted.recover_autosave().expect("aucune reprise WAL"));
        let snapshot = restarted.snapshot();
        let recent = snapshot
            .recents
            .iter()
            .find(|recent| recent.name == "Projet Enregistre")
            .expect("récent enregistré");
        assert_eq!(recent.location.as_deref(), Some(location.as_str()));
        assert!(!recent.temporary);
        restarted.shutdown();
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn reprise_wal_preserve_emplacement_d_un_projet_enregistre() {
        let directory = unique_temp_dir("saved-wal-location");
        let handle = create_session().expect("session");
        handle
            .set_storage_dir(directory.to_string_lossy().to_string())
            .expect("stockage");
        small_document(&handle, "Projet Modifie", 16, 16);
        let location = "content://documents/Projet Modifie.pixelity".to_string();
        handle.save_native_document().expect("sauvegarde");
        handle.reset_autosave().expect("reset autosave");
        handle
            .set_document_location(Some(location.clone()))
            .expect("emplacement");
        handle
            .add_layer(LayerKindDto::Raster, "Calque ajoute".to_string())
            .expect("modification");
        handle.flush_autosave().expect("flush WAL");
        handle.shutdown();

        let restarted = create_session().expect("session");
        restarted
            .set_storage_dir(directory.to_string_lossy().to_string())
            .expect("stockage");
        assert!(restarted.recover_autosave().expect("reprise WAL"));
        let snapshot = restarted.snapshot();
        assert_eq!(
            snapshot.document_location.as_deref(),
            Some(location.as_str())
        );
        let document = snapshot.document.as_ref().expect("document repris");
        assert_eq!(document.name, "Projet Modifie");
        let recent = snapshot
            .recents
            .iter()
            .find(|recent| recent.name == "Projet Modifie")
            .expect("récent repris");
        assert_eq!(recent.location.as_deref(), Some(location.as_str()));
        assert!(!recent.temporary);
        restarted.shutdown();
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn autosave_sans_wal_renvoie_false() {
        let directory = unique_temp_dir("vide");
        let handle = create_session().expect("session");
        assert!(!handle.recover_autosave().expect("aucun stockage"));
        handle
            .set_storage_dir(directory.to_string_lossy().to_string())
            .expect("stockage");
        assert!(!handle.recover_autosave().expect("aucun WAL"));
        handle.reset_autosave().expect("reset sans WAL");
        handle.shutdown();
        let _ = std::fs::remove_dir_all(&directory);
    }
    // --- M7 : vecteur, texte et styles de calque --------------------------

    use crate::api::dto::{
        DropShadowDto, FillDto, GradientStopDto, PathNodeDto, PathStrokeDto, ShapeGeometryDto,
        StyleStrokeDto, SubpathDto, Vec2Dto, VectorPathDto,
    };

    fn m7_node(x: f32, y: f32) -> PathNodeDto {
        PathNodeDto {
            point: Vec2Dto { x, y },
            in_handle: Some(Vec2Dto { x: -2.0, y: 1.0 }),
            out_handle: Some(Vec2Dto { x: 2.0, y: -1.0 }),
            smooth: true,
        }
    }

    fn m7_vector_dto() -> VectorDataDto {
        VectorDataDto {
            shape: Some(ShapeGeometryDto {
                kind: "roundedRectangle".to_string(),
                x: 10.0,
                y: 20.0,
                width: 60.0,
                height: 40.0,
                corner_radius: 6.0,
                sides: 5,
                inner_ratio: 0.5,
            }),
            path: VectorPathDto {
                subpaths: vec![SubpathDto {
                    nodes: vec![
                        m7_node(10.0, 20.0),
                        PathNodeDto {
                            point: Vec2Dto { x: 70.0, y: 20.0 },
                            in_handle: None,
                            out_handle: None,
                            smooth: false,
                        },
                    ],
                    closed: true,
                }],
            },
            fill: Some(FillDto {
                kind: "linear".to_string(),
                color_argb: None,
                start: Some(Vec2Dto { x: 10.0, y: 20.0 }),
                end: Some(Vec2Dto { x: 70.0, y: 60.0 }),
                center: None,
                radius: 0.0,
                stops: vec![
                    GradientStopDto {
                        offset: 0.0,
                        color_argb: 0xFFFF0000,
                    },
                    GradientStopDto {
                        offset: 1.0,
                        color_argb: 0x800000FF,
                    },
                ],
            }),
            stroke: Some(PathStrokeDto {
                color_argb: 0xFF102030,
                width: 2.5,
                cap: "round".to_string(),
                join: "bevel".to_string(),
                dash: vec![4.0, 2.0],
                gradient: None,
                opacity: 1.0,
            }),
            fill_rule: "evenodd".to_string(),
            fills: Vec::new(),
            strokes: Vec::new(),
        }
    }

    fn m7_text_dto() -> TextDataDto {
        TextDataDto {
            content: "Bonjour le monde".to_string(),
            font_family: "Archivo".to_string(),
            font_size: 48.0,
            font_weight: 600,
            color_argb: 0xFFF2E6D8,
            align: "center".to_string(),
            tracking: 0.05,
            line_height: 1.3,
            ligatures: false,
            x: 12.0,
            y: 24.0,
            box_width: 300.0,
            box_height: 160.0,
            overflow: "clip".to_string(),
            italic: false,
            kerning: 0.0,
            baseline_shift: 0.0,
            horizontal_scale: 1.0,
            vertical_scale: 1.0,
            underline: false,
            strikethrough: false,
            space_before: 0.0,
            space_after: 0.0,
            first_line_indent: 0.0,
            start_indent: 0.0,
            end_indent: 0.0,
            hyphenation: false,
            direction: "ltr".to_string(),
            origin: "paragraph".to_string(),
            point_origin: None,
            character_runs: Vec::new(),
            paragraph_runs: Vec::new(),
            path_layer_id: Some("l-vector".to_string()),
            path_offset: 0.25,
            path_flip: true,
            path_spacing: 0.1,
        }
    }

    fn m7_style_dto() -> LayerStyleDto {
        LayerStyleDto {
            stroke: Some(StyleStrokeDto {
                color_argb: 0xFF804020,
                width: 3.0,
                position: "outside".to_string(),
            }),
            shadows: vec![DropShadowDto {
                color_argb: 0x80000000,
                offset_x: 2.0,
                offset_y: 4.0,
                blur: 8.0,
                spread: 1.0,
            }],
            fill: Some(FillDto {
                kind: "solid".to_string(),
                color_argb: Some(0x80AABBCC),
                start: None,
                end: None,
                center: None,
                radius: 0.0,
                stops: Vec::new(),
            }),
            strokes: Vec::new(),
            inner_shadows: Vec::new(),
            outer_glow: None,
            inner_glow: None,
            bevel: None,
            satin: None,
        }
    }

    #[test]
    fn m7_vecteur_ajout_mise_a_jour_et_erreurs_typees() {
        let handle = create_session().expect("session");
        small_document(&handle, "Vecteur", 128, 96);
        let revision = handle.snapshot().render_revision;
        handle
            .add_vector_layer(m7_vector_dto(), Some("Logo".to_string()))
            .expect("ajout vectoriel");
        let snapshot = handle.snapshot();
        assert!(snapshot.render_revision > revision);
        let layer = snapshot
            .layers
            .iter()
            .find(|layer| layer.name == "Logo")
            .expect("calque Logo");
        assert_eq!(layer.kind, LayerKindDto::Vector);
        assert_eq!(layer.subtitle.as_deref(), Some("Vecteur"));
        assert_eq!(layer.vector, Some(m7_vector_dto()));
        assert_eq!(snapshot.selected_layer.as_deref(), Some(layer.id.as_str()));
        assert_eq!(snapshot.history.last().unwrap().label, "Forme — Logo");
        assert_eq!(snapshot.history.last().unwrap().icon, "category_outlined");
        let id = layer.id.clone();

        let updated = VectorDataDto {
            shape: None,
            path: VectorPathDto {
                subpaths: vec![
                    SubpathDto {
                        nodes: vec![m7_node(0.0, 0.0), m7_node(10.0, 10.0)],
                        closed: false,
                    },
                    SubpathDto {
                        nodes: vec![m7_node(20.0, 20.0)],
                        closed: true,
                    },
                ],
            },
            fill: Some(FillDto {
                kind: "radial".to_string(),
                color_argb: None,
                start: None,
                end: None,
                center: Some(Vec2Dto { x: 50.0, y: 50.0 }),
                radius: 25.0,
                stops: vec![GradientStopDto {
                    offset: 0.5,
                    color_argb: 0xFFFFFFFF,
                }],
            }),
            stroke: None,
            fill_rule: "nonzero".to_string(),
            fills: Vec::new(),
            strokes: Vec::new(),
        };
        handle
            .update_vector_layer(id.clone(), updated.clone())
            .expect("mise à jour vectorielle");
        let layer = handle
            .snapshot()
            .layers
            .into_iter()
            .find(|layer| layer.id == id)
            .unwrap();
        assert_eq!(layer.vector, Some(updated));
        assert_eq!(layer.subtitle.as_deref(), Some("Tracé · 2 sous-tracé(s)"));
        assert_eq!(
            handle.snapshot().history.last().unwrap().label,
            "Modifier le tracé — Logo"
        );

        // Erreurs typées des opérations booléennes (avant tout calcul).
        let error = handle
            .boolean_vector_layers(id.clone(), id.clone(), "mystere".to_string())
            .expect_err("opération inconnue");
        assert_eq!(error.code, "invalid_operation");
        let error = handle
            .boolean_vector_layers(id.clone(), "l-404".to_string(), "union".to_string())
            .expect_err("calque absent");
        assert_eq!(error.code, "layer_not_found");
        handle
            .add_layer(LayerKindDto::Group, "Groupe".to_string())
            .expect("groupe");
        let group_id = handle.snapshot().selected_layer.unwrap();
        let error = handle
            .boolean_vector_layers(group_id, id.clone(), "union".to_string())
            .expect_err("calque non vectoriel ni pixel");
        assert_eq!(error.code, "not_boolean_layer");
        // Un calque `Vector` créé par `AddLayer` n'a pas de données vectorielles.
        handle
            .add_layer(LayerKindDto::Vector, "Vide".to_string())
            .expect("calque vectoriel vide");
        let empty_id = handle.snapshot().selected_layer.unwrap();
        let error = handle
            .boolean_vector_layers(empty_id, id.clone(), "union".to_string())
            .expect_err("données vectorielles absentes");
        assert_eq!(error.code, "missing_vector_data");
        handle.shutdown();
    }

    #[test]
    fn m7_texte_ajout_mise_a_jour_et_styles() {
        let handle = create_session().expect("session");
        small_document(&handle, "Texte", 128, 96);
        handle.add_text_layer(m7_text_dto()).expect("ajout texte");
        let snapshot = handle.snapshot();
        let layer = snapshot
            .layers
            .iter()
            .find(|layer| layer.kind == LayerKindDto::Text)
            .expect("calque texte");
        assert_eq!(layer.name, "Texte — Bonjour le monde");
        assert_eq!(layer.subtitle.as_deref(), Some("Archivo · 48 px"));
        assert_eq!(layer.text, Some(m7_text_dto()));
        assert_eq!(snapshot.selected_layer.as_deref(), Some(layer.id.as_str()));
        assert_eq!(snapshot.history.last().unwrap().label, "Texte — Archivo");
        assert_eq!(snapshot.history.last().unwrap().icon, "title");
        let text_id = layer.id.clone();

        let mut updated = m7_text_dto();
        updated.content = "Nouveau\ncontenu".to_string();
        updated.font_family = "Inter".to_string();
        updated.font_size = 24.0;
        updated.align = "right".to_string();
        updated.box_width = 240.0;
        updated.path_layer_id = None;
        updated.path_flip = false;
        handle
            .update_text_layer(text_id.clone(), updated.clone())
            .expect("mise à jour texte");
        let layer = handle
            .snapshot()
            .layers
            .into_iter()
            .find(|layer| layer.id == text_id)
            .unwrap();
        assert_eq!(layer.name, "Texte — Nouveau contenu");
        assert_eq!(layer.subtitle.as_deref(), Some("Inter · 24 px"));
        assert_eq!(layer.text, Some(updated));
        assert_eq!(
            handle.snapshot().history.last().unwrap().label,
            "Modifier le texte — Texte — Nouveau contenu"
        );

        // Style posé, lu, puis effacé (normalisé à None).
        handle
            .set_layer_style(text_id.clone(), Some(m7_style_dto()))
            .expect("style");
        let layer = handle
            .snapshot()
            .layers
            .into_iter()
            .find(|layer| layer.id == text_id)
            .unwrap();
        assert_eq!(layer.styles, Some(m7_style_dto()));
        assert_eq!(
            handle.snapshot().history.last().unwrap().label,
            "Style de calque — Texte — Nouveau contenu"
        );
        assert_eq!(
            handle.snapshot().history.last().unwrap().icon,
            "auto_awesome"
        );
        handle
            .set_layer_style(
                text_id.clone(),
                Some(LayerStyleDto {
                    stroke: None,
                    strokes: Vec::new(),
                    shadows: Vec::new(),
                    fill: None,
                    inner_shadows: Vec::new(),
                    outer_glow: None,
                    inner_glow: None,
                    bevel: None,
                    satin: None,
                }),
            )
            .expect("style vide");
        let layer = handle
            .snapshot()
            .layers
            .into_iter()
            .find(|layer| layer.id == text_id)
            .unwrap();
        assert_eq!(layer.styles, None);
        handle
            .set_layer_style(text_id.clone(), Some(m7_style_dto()))
            .expect("style");
        handle
            .set_layer_style(text_id.clone(), None)
            .expect("effacement");
        assert_eq!(
            handle
                .snapshot()
                .layers
                .into_iter()
                .find(|layer| layer.id == text_id)
                .unwrap()
                .styles,
            None
        );
        handle.shutdown();
    }

    #[test]
    fn m7_operations_booleennes_rectangles() {
        // Dépend du moteur vectoriel réel (`pixelity_render_cpu::boolean_operation`
        // est un squelette dans ce worktree : le test échoue localement sur
        // l'assertion de tracé non vide).
        let handle = create_session().expect("session");
        small_document(&handle, "Booléen", 128, 128);
        let rect_path = |x: f32, y: f32, w: f32, h: f32| VectorPathDto {
            subpaths: vec![SubpathDto {
                nodes: vec![
                    PathNodeDto {
                        point: Vec2Dto { x, y },
                        in_handle: None,
                        out_handle: None,
                        smooth: false,
                    },
                    PathNodeDto {
                        point: Vec2Dto { x: x + w, y },
                        in_handle: None,
                        out_handle: None,
                        smooth: false,
                    },
                    PathNodeDto {
                        point: Vec2Dto { x: x + w, y: y + h },
                        in_handle: None,
                        out_handle: None,
                        smooth: false,
                    },
                    PathNodeDto {
                        point: Vec2Dto { x, y: y + h },
                        in_handle: None,
                        out_handle: None,
                        smooth: false,
                    },
                ],
                closed: true,
            }],
        };
        let rect_dto = |path: VectorPathDto| VectorDataDto {
            shape: Some(ShapeGeometryDto {
                kind: "rectangle".to_string(),
                x: 0.0,
                y: 0.0,
                width: 64.0,
                height: 64.0,
                corner_radius: 0.0,
                sides: 5,
                inner_ratio: 0.5,
            }),
            path,
            fill: Some(FillDto {
                kind: "solid".to_string(),
                color_argb: Some(0xFF336699),
                start: None,
                end: None,
                center: None,
                radius: 0.0,
                stops: Vec::new(),
            }),
            stroke: None,
            fill_rule: "nonzero".to_string(),
            fills: Vec::new(),
            strokes: Vec::new(),
        };
        handle
            .add_vector_layer(rect_dto(rect_path(0.0, 0.0, 40.0, 40.0)), None)
            .expect("base");
        let base_id = handle.snapshot().selected_layer.unwrap();
        handle
            .add_vector_layer(rect_dto(rect_path(20.0, 20.0, 40.0, 40.0)), None)
            .expect("autre");
        let other_id = handle.snapshot().selected_layer.unwrap();
        handle
            .boolean_vector_layers(base_id.clone(), other_id.clone(), "union".to_string())
            .expect("union");
        let snapshot = handle.snapshot();
        assert!(snapshot.layers.iter().all(|layer| layer.id != other_id));
        let base = snapshot
            .layers
            .iter()
            .find(|layer| layer.id == base_id)
            .expect("base");
        let vector = base.vector.as_ref().expect("vectoriel");
        assert!(vector.shape.is_none());
        assert!(
            !vector.path.subpaths.is_empty(),
            "l'union de deux rectangles doit produire un tracé non vide"
        );
        assert_eq!(snapshot.selected_layer.as_deref(), Some(base_id.as_str()));
        assert_eq!(snapshot.history.last().unwrap().label, "Union — Rectangle");
        assert_eq!(snapshot.history.last().unwrap().icon, "join_full");
        handle.shutdown();
    }

    #[test]
    fn m7_booleen_respecte_transformations_et_repere_local() {
        let handle = create_session().expect("session");
        small_document(&handle, "Booléen transformé", 256, 256);
        let rect_dto = |x: f32, y: f32, w: f32, h: f32| VectorDataDto {
            shape: Some(ShapeGeometryDto {
                kind: "rectangle".to_string(),
                x,
                y,
                width: w,
                height: h,
                corner_radius: 0.0,
                sides: 5,
                inner_ratio: 0.5,
            }),
            path: VectorPathDto {
                subpaths: Vec::new(),
            },
            fill: Some(FillDto {
                kind: "solid".to_string(),
                color_argb: Some(0xFF336699),
                start: None,
                end: None,
                center: None,
                radius: 0.0,
                stops: Vec::new(),
            }),
            stroke: None,
            fill_rule: "nonzero".to_string(),
            fills: Vec::new(),
            strokes: Vec::new(),
        };
        handle
            .add_vector_layer(rect_dto(0.0, 0.0, 40.0, 40.0), Some("Base".to_string()))
            .expect("base");
        let base_id = handle.snapshot().selected_layer.unwrap();
        handle
            .add_vector_layer(rect_dto(0.0, 0.0, 40.0, 40.0), Some("Autre".to_string()))
            .expect("autre");
        let other_id = handle.snapshot().selected_layer.unwrap();
        // La base est visuellement en (100, 100), l'autre en (90, 100) : la
        // base − l'autre ne laisse que la bande x=130..140 en document, soit
        // x=30..40 dans le repère local de la base.
        handle
            .set_layer_transform(
                base_id.clone(),
                TransformDto {
                    a: 1.0,
                    b: 0.0,
                    c: 0.0,
                    d: 1.0,
                    e: 100.0,
                    f: 100.0,
                },
            )
            .expect("transform base");
        handle
            .set_layer_transform(
                other_id.clone(),
                TransformDto {
                    a: 1.0,
                    b: 0.0,
                    c: 0.0,
                    d: 1.0,
                    e: 90.0,
                    f: 100.0,
                },
            )
            .expect("transform autre");
        handle
            .boolean_vector_layers(base_id.clone(), other_id.clone(), "subtract".to_string())
            .expect("soustraction");
        let snapshot = handle.snapshot();
        let base = snapshot
            .layers
            .iter()
            .find(|layer| layer.id == base_id)
            .expect("base");
        assert_eq!(base.transform.e, 100.0);
        assert_eq!(base.transform.f, 100.0);
        let vector = base.vector.as_ref().expect("vectoriel");
        assert!(vector.shape.is_none());
        assert_eq!(vector.fill_rule, "nonzero");
        let nodes: Vec<Vec2Dto> = vector
            .path
            .subpaths
            .iter()
            .flat_map(|subpath| subpath.nodes.iter().map(|node| node.point))
            .collect();
        assert!(!nodes.is_empty());
        let min_x = nodes.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
        let max_x = nodes.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
        let min_y = nodes.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let max_y = nodes.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        assert!((min_x - 30.0).abs() < 0.5, "min_x={min_x}");
        assert!((max_x - 40.0).abs() < 0.5, "max_x={max_x}");
        assert!(min_y.abs() < 0.5, "min_y={min_y}");
        assert!((max_y - 40.0).abs() < 0.5, "max_y={max_y}");
        handle.shutdown();
    }

    fn rgba_at(frame: &FrameDto, width: u32, x: u32, y: u32) -> [u8; 4] {
        let offset = ((y * width + x) * 4) as usize;
        [
            frame.pixels[offset],
            frame.pixels[offset + 1],
            frame.pixels[offset + 2],
            frame.pixels[offset + 3],
        ]
    }

    fn transparent_png(width: u32, height: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> Vec<u8> {
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for y in y0..y1 {
            for x in x0..x1 {
                let offset = ((y * width + x) * 4) as usize;
                pixels[offset] = 20;
                pixels[offset + 1] = 80;
                pixels[offset + 2] = 240;
                pixels[offset + 3] = 255;
            }
        }
        pixelity_io::encode_image(
            width,
            height,
            &pixels,
            &pixelity_io::EncodeOptions {
                format: pixelity_io::ImageFormat::Png,
                ..pixelity_io::EncodeOptions::default()
            },
        )
        .expect("PNG")
    }

    fn viewport_full(size: u32) -> ViewportRequestDto {
        ViewportRequestDto {
            x: 0.0,
            y: 0.0,
            width: size as f64,
            height: size as f64,
            out_width: size,
            out_height: size,
        }
    }

    #[test]
    fn booleen_entre_deux_calques_pixel_applique_les_quatre_operations() {
        let cases = [
            ("union", ([0, 0, 0, 255], [0, 0, 0, 255], [0, 0, 0, 255])),
            ("subtract", ([0, 0, 0, 255], [0, 0, 0, 0], [0, 0, 0, 0])),
            ("intersect", ([0, 0, 0, 0], [0, 0, 0, 255], [0, 0, 0, 0])),
            ("exclude", ([0, 0, 0, 255], [0, 0, 0, 0], [0, 0, 0, 255])),
        ];
        for (operation, expected) in cases {
            let handle = create_cpu_session().expect("session CPU");
            small_document(&handle, "Pixels", 64, 64);
            let png_base = transparent_png(64, 64, 8, 8, 40, 40);
            handle
                .import_layer(png_base, "base.png".to_string())
                .expect("base pixel");
            let base_id = handle.snapshot().selected_layer.unwrap();
            let png_top = transparent_png(64, 64, 24, 24, 56, 56);
            handle
                .import_layer(png_top, "haut.png".to_string())
                .expect("haut pixel");
            let other_id = handle.snapshot().selected_layer.unwrap();
            handle
                .boolean_vector_layers(base_id.clone(), other_id.clone(), operation.to_string())
                .expect("booléen pixels");
            let snapshot = handle.snapshot();
            assert!(snapshot.layers.iter().all(|l| l.id != other_id));
            let base = snapshot.layers.iter().find(|l| l.id == base_id).unwrap();
            assert_eq!(base.kind, LayerKindDto::Raster);
            let frame = handle.request_viewport(viewport_full(64)).expect("frame");
            let a = rgba_at(&frame, 64, 12, 12);
            let overlap = rgba_at(&frame, 64, 30, 30);
            let b = rgba_at(&frame, 64, 50, 50);
            assert_eq!(
                (a[3], overlap[3], b[3]),
                (expected.0[3], expected.1[3], expected.2[3]),
                "{operation}"
            );
            if operation == "union" {
                assert_eq!((a[0], a[1], a[2]), (20, 80, 240));
            }
            handle.shutdown();
        }
    }

    #[test]
    fn booleen_vecteur_au_dessus_pixel_en_dessous_union_trame_le_vecteur() {
        let handle = create_cpu_session().expect("session CPU");
        small_document(&handle, "Mixte", 64, 64);
        let base_id = handle.snapshot().layers[0].id.clone();
        let mut rect = m7_vector_dto();
        rect.shape = Some(ShapeGeometryDto {
            kind: "rectangle".to_string(),
            x: 4.0,
            y: 4.0,
            width: 24.0,
            height: 24.0,
            corner_radius: 0.0,
            sides: 5,
            inner_ratio: 0.5,
        });
        rect.path = VectorPathDto {
            subpaths: Vec::new(),
        };
        rect.fill = Some(FillDto {
            kind: "solid".to_string(),
            color_argb: Some(0xFFFF0000),
            start: None,
            end: None,
            center: None,
            radius: 0.0,
            stops: Vec::new(),
        });
        rect.stroke = None;
        handle
            .add_vector_layer(rect, Some("Rouge".to_string()))
            .expect("vecteur");
        let other_id = handle.snapshot().selected_layer.unwrap();
        handle
            .boolean_vector_layers(base_id.clone(), other_id.clone(), "union".to_string())
            .expect("union");
        let snapshot = handle.snapshot();
        assert!(snapshot.layers.iter().all(|l| l.id != other_id));
        let base = snapshot.layers.iter().find(|l| l.id == base_id).unwrap();
        assert_eq!(base.kind, LayerKindDto::Raster);
        assert_eq!(snapshot.selected_layer.as_deref(), Some(base_id.as_str()));
        let frame = handle.request_viewport(viewport_full(64)).expect("frame");
        assert_eq!(rgba_at(&frame, 64, 12, 12), [255, 0, 0, 255]);
        assert_eq!(rgba_at(&frame, 64, 48, 48)[3], 0);
        handle.shutdown();
    }

    #[test]
    fn booleen_vecteur_au_dessus_pixel_opaque_union_garde_le_vecteur_au_dessus() {
        let handle = create_cpu_session().expect("session CPU");
        small_document(&handle, "Ordre visuel", 64, 64);
        let png = transparent_png(64, 64, 0, 0, 64, 64);
        handle
            .import_layer(png, "fond.png".to_string())
            .expect("pixel dessous");
        let base_id = handle.snapshot().selected_layer.unwrap();
        let mut rect = m7_vector_dto();
        rect.shape = Some(ShapeGeometryDto {
            kind: "rectangle".to_string(),
            x: 4.0,
            y: 4.0,
            width: 24.0,
            height: 24.0,
            corner_radius: 0.0,
            sides: 5,
            inner_ratio: 0.5,
        });
        rect.path = VectorPathDto {
            subpaths: Vec::new(),
        };
        rect.fill = Some(FillDto {
            kind: "solid".to_string(),
            color_argb: Some(0xFFFF0000),
            start: None,
            end: None,
            center: None,
            radius: 0.0,
            stops: Vec::new(),
        });
        rect.stroke = None;
        handle
            .add_vector_layer(rect, Some("Dessus".to_string()))
            .expect("vecteur dessus");
        let vector_id = handle.snapshot().selected_layer.unwrap();
        handle
            .boolean_vector_layers(base_id.clone(), vector_id, "union".to_string())
            .expect("union");
        let frame = handle.request_viewport(viewport_full(64)).expect("frame");
        assert_eq!(rgba_at(&frame, 64, 12, 12), [255, 0, 0, 255]);
        assert_eq!(rgba_at(&frame, 64, 60, 60), [20, 80, 240, 255]);
        handle.shutdown();
    }

    #[test]
    fn booleen_pixel_au_dessus_vecteur_en_dessous_soustraction_coupe_le_vecteur() {
        let handle = create_cpu_session().expect("session CPU");
        small_document(&handle, "Découpe", 64, 64);
        let mut rect = m7_vector_dto();
        rect.shape = Some(ShapeGeometryDto {
            kind: "rectangle".to_string(),
            x: 4.0,
            y: 4.0,
            width: 40.0,
            height: 40.0,
            corner_radius: 0.0,
            sides: 5,
            inner_ratio: 0.5,
        });
        rect.path = VectorPathDto {
            subpaths: Vec::new(),
        };
        rect.fill = Some(FillDto {
            kind: "solid".to_string(),
            color_argb: Some(0xFFFF0000),
            start: None,
            end: None,
            center: None,
            radius: 0.0,
            stops: Vec::new(),
        });
        rect.stroke = None;
        handle
            .add_vector_layer(rect, Some("Base".to_string()))
            .expect("vecteur");
        let base_id = handle.snapshot().selected_layer.unwrap();
        let png = transparent_png(64, 64, 24, 24, 40, 40);
        handle
            .import_layer(png, "masque.png".to_string())
            .expect("pixel");
        let pixel_id = handle.snapshot().selected_layer.unwrap();
        handle
            .boolean_vector_layers(base_id.clone(), pixel_id.clone(), "subtract".to_string())
            .expect("soustraction");
        let snapshot = handle.snapshot();
        assert!(snapshot.layers.iter().all(|l| l.id != pixel_id));
        let base = snapshot.layers.iter().find(|l| l.id == base_id).unwrap();
        assert_eq!(base.kind, LayerKindDto::Vector);
        assert!(base.vector.is_some());
        let frame = handle.request_viewport(viewport_full(64)).expect("frame");
        assert_eq!(rgba_at(&frame, 64, 8, 8), [255, 0, 0, 255]);
        assert_eq!(
            rgba_at(&frame, 64, 28, 28)[3],
            0,
            "la silhouette alpha du pixel découpe le vecteur"
        );
        handle.shutdown();
    }

    #[test]
    fn booleen_pixel_au_dessus_vecteur_en_dessous_union_devient_pixel() {
        let handle = create_cpu_session().expect("session CPU");
        small_document(&handle, "Union pixel", 64, 64);
        let mut rect = m7_vector_dto();
        rect.shape = Some(ShapeGeometryDto {
            kind: "rectangle".to_string(),
            x: 4.0,
            y: 4.0,
            width: 24.0,
            height: 24.0,
            corner_radius: 0.0,
            sides: 5,
            inner_ratio: 0.5,
        });
        rect.path = VectorPathDto {
            subpaths: Vec::new(),
        };
        rect.fill = Some(FillDto {
            kind: "solid".to_string(),
            color_argb: Some(0xFFFF0000),
            start: None,
            end: None,
            center: None,
            radius: 0.0,
            stops: Vec::new(),
        });
        rect.stroke = None;
        handle
            .add_vector_layer(rect, Some("Base".to_string()))
            .expect("vecteur");
        let base_id = handle.snapshot().selected_layer.unwrap();
        let png = transparent_png(64, 64, 40, 40, 56, 56);
        handle
            .import_layer(png, "ajout.png".to_string())
            .expect("pixel");
        let pixel_id = handle.snapshot().selected_layer.unwrap();
        handle
            .boolean_vector_layers(base_id.clone(), pixel_id.clone(), "union".to_string())
            .expect("union");
        let snapshot = handle.snapshot();
        assert!(snapshot.layers.iter().all(|l| l.id != pixel_id));
        let base = snapshot.layers.iter().find(|l| l.id == base_id).unwrap();
        assert_eq!(base.kind, LayerKindDto::Raster);
        assert!(base.vector.is_none());
        let frame = handle.request_viewport(viewport_full(64)).expect("frame");
        assert_eq!(rgba_at(&frame, 64, 8, 8), [255, 0, 0, 255]);
        assert_eq!(rgba_at(&frame, 64, 48, 48), [20, 80, 240, 255]);
        handle.shutdown();
    }

    #[test]
    fn tramer_convertit_vecteur_puis_groupe_en_pixel() {
        let handle = create_cpu_session().expect("session CPU");
        small_document(&handle, "Tramer", 64, 64);
        let mut rect = m7_vector_dto();
        rect.shape = Some(ShapeGeometryDto {
            kind: "rectangle".to_string(),
            x: 4.0,
            y: 4.0,
            width: 24.0,
            height: 24.0,
            corner_radius: 0.0,
            sides: 5,
            inner_ratio: 0.5,
        });
        rect.path = VectorPathDto {
            subpaths: Vec::new(),
        };
        rect.fill = Some(FillDto {
            kind: "solid".to_string(),
            color_argb: Some(0xFFFF0000),
            start: None,
            end: None,
            center: None,
            radius: 0.0,
            stops: Vec::new(),
        });
        rect.stroke = None;
        handle
            .add_vector_layer(rect.clone(), Some("Rouge".to_string()))
            .expect("vecteur");
        let vector_id = handle.snapshot().selected_layer.unwrap();
        handle
            .tramer_layers(vec![vector_id.clone()])
            .expect("tramer vecteur");
        let snapshot = handle.snapshot();
        let layer = snapshot
            .layers
            .iter()
            .find(|layer| layer.id == vector_id)
            .expect("calque vecteur tramé");
        assert_eq!(layer.kind, LayerKindDto::Raster);
        assert!(layer.vector.is_none());
        assert_eq!(snapshot.history.last().unwrap().label, "Tramer — Rouge");
        assert_eq!(snapshot.history.last().unwrap().icon, "photo_outlined");
        let frame = handle.request_viewport(viewport_full(64)).expect("frame");
        assert_eq!(rgba_at(&frame, 64, 12, 12), [255, 0, 0, 255]);
        assert_eq!(rgba_at(&frame, 64, 48, 48)[3], 0);

        // Un groupe est composé puis remplacé par un unique calque Pixel.
        handle
            .add_vector_layer(rect, Some("Dans groupe".to_string()))
            .expect("vecteur 2");
        let child_id = handle.snapshot().selected_layer.unwrap();
        handle
            .group_layers(vec![child_id.clone()])
            .expect("grouper");
        let group_id = handle
            .snapshot()
            .layers
            .iter()
            .find(|layer| layer.kind == LayerKindDto::Group)
            .expect("groupe")
            .id
            .clone();
        handle
            .tramer_layers(vec![group_id.clone()])
            .expect("tramer groupe");
        let snapshot = handle.snapshot();
        assert!(
            snapshot.layers.iter().all(|layer| layer.id != child_id),
            "les enfants fusionnés sont retirés"
        );
        let group = snapshot
            .layers
            .iter()
            .find(|layer| layer.id == group_id)
            .expect("groupe tramé");
        assert_eq!(group.kind, LayerKindDto::Raster);
        assert_eq!(snapshot.history.last().unwrap().label, "Tramer — Groupe");
        handle.shutdown();
    }

    #[test]
    fn m7_conversion_texte_en_vecteur() {
        // Dépend du moteur texte réel (`pixelity_render_cpu::text_to_path` est un
        // squelette dans ce worktree : le test échoue localement avec
        // `text_unavailable`).
        let handle = create_session().expect("session");
        small_document(&handle, "Contour", 128, 128);
        // Erreurs typées avant le moteur texte.
        let error = handle
            .convert_text_to_vector("l-404".to_string())
            .expect_err("calque absent");
        assert_eq!(error.code, "layer_not_found");
        let error = handle
            .convert_text_to_vector("l-1".to_string())
            .expect_err("calque non texte");
        assert_eq!(error.code, "not_text_layer");

        handle.add_text_layer(m7_text_dto()).expect("texte");
        let text_id = handle.snapshot().selected_layer.unwrap();
        handle
            .convert_text_to_vector(text_id.clone())
            .expect("conversion en contour");
        let layer = handle
            .snapshot()
            .layers
            .into_iter()
            .find(|layer| layer.id == text_id)
            .expect("calque converti");
        assert_eq!(layer.kind, LayerKindDto::Vector);
        assert_eq!(layer.name, "Contour — Texte — Bonjour le monde");
        assert_eq!(layer.subtitle.as_deref(), Some("Contour vectoriel"));
        assert!(layer.text.is_none());
        let vector = layer.vector.expect("vectoriel");
        assert!(vector.shape.is_none());
        assert!(!vector.path.subpaths.is_empty());
        assert_eq!(
            vector.fill.as_ref().map(|fill| fill.kind.as_str()),
            Some("solid")
        );
        assert_eq!(vector.fill.as_ref().unwrap().color_argb, Some(0xFFF2E6D8));
        assert_eq!(
            handle.snapshot().history.last().unwrap().label,
            "Convertir en contour — Texte — Bonjour le monde"
        );
        assert_eq!(handle.snapshot().history.last().unwrap().icon, "gesture");
        handle.shutdown();
    }

    #[test]
    fn m7_sauvegarde_pixelity_et_reouverture_des_champs_m7() {
        let handle = create_session().expect("session");
        small_document(&handle, "Archive M7", 128, 96);
        handle
            .add_vector_layer(m7_vector_dto(), Some("Logo".to_string()))
            .expect("vecteur");
        let vector_id = handle.snapshot().selected_layer.unwrap();
        handle.add_text_layer(m7_text_dto()).expect("texte");
        let text_id = handle.snapshot().selected_layer.unwrap();
        handle
            .set_layer_style(vector_id.clone(), Some(m7_style_dto()))
            .expect("style");
        handle
            .set_layer_style(
                "l-1".to_string(),
                Some(LayerStyleDto {
                    stroke: None,
                    strokes: Vec::new(),
                    shadows: vec![DropShadowDto {
                        color_argb: 0x40000000,
                        offset_x: 1.0,
                        offset_y: 2.0,
                        blur: 3.0,
                        spread: 0.5,
                    }],
                    fill: None,
                    inner_shadows: Vec::new(),
                    outer_glow: None,
                    inner_glow: None,
                    bevel: None,
                    satin: None,
                }),
            )
            .expect("style raster");

        let bytes = handle.save_native_document().expect("sauvegarde");
        assert!(bytes.starts_with(&[0x50, 0x4B, 0x03, 0x04]));

        let other = create_session().expect("session 2");
        other
            .open_document_bytes(bytes, "archive.pixelity".to_string())
            .expect("ouverture");
        let snapshot = other.snapshot();
        assert_eq!(snapshot.document.as_ref().unwrap().name, "Archive M7");
        let vector = snapshot
            .layers
            .iter()
            .find(|layer| layer.id == vector_id)
            .expect("vecteur restauré");
        assert_eq!(vector.kind, LayerKindDto::Vector);
        assert_eq!(vector.vector, Some(m7_vector_dto()));
        assert_eq!(vector.styles, Some(m7_style_dto()));
        let text = snapshot
            .layers
            .iter()
            .find(|layer| layer.id == text_id)
            .expect("texte restauré");
        assert_eq!(text.kind, LayerKindDto::Text);
        assert_eq!(text.text, Some(m7_text_dto()));
        let raster = snapshot
            .layers
            .iter()
            .find(|layer| layer.id == "l-1")
            .expect("raster");
        assert_eq!(raster.styles.as_ref().unwrap().shadows.len(), 1);
        assert_eq!(
            raster.styles.as_ref().unwrap().shadows[0].color_argb,
            0x40000000
        );
        handle.shutdown();
        other.shutdown();
    }

    #[test]
    fn m8_actions_automatiques_via_le_pont() {
        let handle = create_session().expect("session");
        small_document(&handle, "Auto M8", 64, 48);
        paint_red(&handle);

        // AIM-03 : amélioration non destructive en une entrée d'historique.
        let applied_before = handle.snapshot().applied_adjustments.len();
        handle.auto_enhance(0.7, true).expect("amélioration auto");
        let snapshot = handle.snapshot();
        assert_eq!(
            snapshot.history.last().unwrap().label,
            "Amélioration automatique — Auto M8"
        );
        assert!(snapshot.applied_adjustments.len() > applied_before);
        handle.undo().expect("annuler amélioration");
        assert_eq!(handle.snapshot().applied_adjustments.len(), applied_before);

        // AIM-02 : masque éditable, refus typés sans mutation.
        let selected = "l-1".to_string();
        handle
            .remove_background(selected.clone(), 0.1, true, 1.0, false)
            .expect("détourage");
        assert!(
            handle
                .snapshot()
                .layers
                .iter()
                .find(|layer| layer.id == selected)
                .unwrap()
                .has_mask
        );
        let history_after_mask = handle.snapshot().history.len();
        handle
            .toggle_layer_lock(selected.clone())
            .expect("verrouiller");
        let error = handle
            .remove_background(selected.clone(), 0.1, true, 1.0, false)
            .expect_err("calque verrouillé");
        assert_eq!(error.code, "layer_locked");
        assert_eq!(handle.snapshot().history.len(), history_after_mask);
        handle
            .toggle_layer_lock(selected.clone())
            .expect("déverrouiller");
        let error = handle
            .remove_background("l-404".to_string(), 0.1, true, 1.0, false)
            .expect_err("calque absent");
        assert_eq!(error.code, "layer_not_found");

        let text_handle = create_session().expect("session texte");
        let error = text_handle
            .remove_background("l-title".to_string(), 0.1, true, 1.0, false)
            .expect_err("calque texte refusé");
        assert_eq!(error.code, "not_raster_layer");
        text_handle.shutdown();

        // AIM-05 : recadrage automatique non destructif et annulable.
        handle
            .auto_crop(None, true, "1:1".to_string())
            .expect("recadrage auto");
        let snapshot = handle.snapshot();
        assert!(snapshot.crop.is_some());
        assert_eq!(
            snapshot.history.last().unwrap().label,
            "Recadrage automatique — Auto M8"
        );
        let crop = snapshot.crop.unwrap();
        assert_eq!(snapshot.document.as_ref().unwrap().width, crop.width);
        assert_eq!(snapshot.document.as_ref().unwrap().height, crop.height);
        assert_eq!(crop.width, crop.height);
        handle.undo().expect("annuler recadrage auto");
        let snapshot = handle.snapshot();
        assert!(snapshot.crop.is_none());
        assert_eq!(snapshot.document.as_ref().unwrap().width, 64);
        assert_eq!(snapshot.document.as_ref().unwrap().height, 48);

        // AIM-01 : super-résolution, refus serveur et garde 100 MP.
        handle
            .super_resolution(2.0, false, true, "Local (recommandé)".to_string())
            .expect("super-résolution");
        let snapshot = handle.snapshot();
        assert_eq!(
            snapshot.history.last().unwrap().label,
            "Super résolution ×2 — Auto M8"
        );
        assert_eq!(snapshot.document.as_ref().unwrap().width, 128);
        assert_eq!(snapshot.document.as_ref().unwrap().height, 96);
        handle.undo().expect("annuler super-résolution");
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.document.as_ref().unwrap().width, 64);
        assert_eq!(snapshot.document.as_ref().unwrap().height, 48);

        let error = handle
            .super_resolution(2.0, true, true, "Serveur".to_string())
            .expect_err("serveur refusé");
        assert_eq!(error.code, "super_resolution_server_unavailable");
        assert_eq!(handle.snapshot().document.as_ref().unwrap().width, 64);

        let big = create_session().expect("session grande");
        small_document(&big, "Grand", 6000, 5000);
        let error = big
            .super_resolution(2.0, true, true, "Local".to_string())
            .expect_err("garde-fou 100 MP");
        assert_eq!(error.code, "super_resolution_too_large");
        assert_eq!(big.snapshot().document.as_ref().unwrap().width, 6000);
        big.shutdown();
        handle.shutdown();
    }

    #[test]
    fn m8_effets_pile_commandes_et_dto() {
        let handle = create_session().expect("session");
        small_document(&handle, "Effets M8", 32, 32);
        paint_red(&handle);

        let error = handle
            .add_effect("l-1".to_string(), "inconnu".to_string())
            .expect_err("effet inconnu");
        assert_eq!(error.code, "effect_not_found");

        handle
            .add_effect("l-1".to_string(), "posterize".to_string())
            .expect("ajout");
        let snapshot = handle.snapshot();
        let layer = snapshot
            .layers
            .iter()
            .find(|layer| layer.id == "l-1")
            .expect("calque");
        assert_eq!(layer.effects.len(), 1);
        let first_id = layer.effects[0].id.clone();
        assert_eq!(layer.effects[0].effect_id, "posterize");
        assert!(layer.effects[0].enabled);

        handle
            .set_number(format!("effect:{first_id}"), "levels".to_string(), 3.0)
            .expect("contrôle");
        handle
            .add_effect("l-1".to_string(), "gaussian".to_string())
            .expect("second effet");
        let second_id = handle.snapshot().layers[0].effects[1].id.clone();
        handle
            .move_effect("l-1".to_string(), first_id.clone(), 1)
            .expect("réordonnancement");
        assert_eq!(handle.snapshot().layers[0].effects[1].id, first_id);
        handle
            .toggle_effect("l-1".to_string(), second_id.clone())
            .expect("désactivation");
        assert!(!handle.snapshot().layers[0].effects[0].enabled);
        handle
            .remove_effect("l-1".to_string(), second_id)
            .expect("suppression");
        assert_eq!(handle.snapshot().layers[0].effects.len(), 1);
        handle
            .rasterize_effects("l-1".to_string())
            .expect("rastériser");
        let snapshot = handle.snapshot();
        assert!(snapshot.layers[0].effects.is_empty());
        assert!(snapshot
            .controls
            .iter()
            .all(|entry| !entry.owner_id.starts_with("effect:")));
        handle.shutdown();
    }
    #[test]
    fn sans_surface_native_attache_retombe_sur_request_viewport() {
        let handle = create_cpu_session().expect("session");
        // Sur hôte (ou Android sans registre JNI), l'attache est refusée sans
        // erreur et le chemin de repli existant reste intact.
        assert!(!handle
            .attach_viewport_surface(7, 64, 64)
            .expect("attache refusée proprement"));
        assert!(!handle
            .resize_viewport_surface(32, 32)
            .expect("redimensionnement sans surface"));
        let present = handle
            .present_viewport(viewport_32())
            .expect("signal de présentation");
        assert!(!present.presented);
        assert_eq!(
            present.fallback_reason.as_deref(),
            Some("surface_not_attached")
        );
        handle
            .detach_viewport_surface()
            .expect("détachement idempotent");

        small_document(&handle, "Repli surface", 32, 32);
        let frame = handle
            .request_viewport(viewport_32())
            .expect("frame de repli");
        assert_eq!(frame.width, 32);
        assert_eq!(frame.height, 32);
        assert_eq!(frame.pixels.len(), 32 * 32 * 4);
        handle.shutdown();
    }

    #[test]
    fn present_viewport_retourne_un_signal_leger_sans_pixels() {
        struct PresentingRenderer;
        impl pixelity_app::ports::Renderer for PresentingRenderer {
            fn render_viewport(
                &mut self,
                _document: &pixelity_core::DocModel,
                _request: &RenderRequest,
            ) -> pixelity_app::ports::PortResult<pixelity_app::ports::Frame> {
                panic!("le chemin readback ne doit pas être appelé en présentation directe");
            }
            fn render_document(
                &mut self,
                _document: &pixelity_core::DocModel,
            ) -> pixelity_app::ports::PortResult<pixelity_app::ports::Frame> {
                unreachable!("non utilisé")
            }
            fn supports_direct_presentation(&self) -> bool {
                true
            }
            fn has_viewport_surface(&self) -> bool {
                true
            }
            fn present_viewport(
                &mut self,
                document: &pixelity_core::DocModel,
                _request: &RenderRequest,
            ) -> pixelity_app::ports::PortResult<pixelity_app::ports::ViewportPresent> {
                Ok(ViewportPresent::Presented {
                    width: 32,
                    height: 32,
                    revision: document.revision,
                })
            }
        }
        let selected = crate::renderer::select_renderer(
            &RendererConfig {
                preference: crate::renderer::RendererPreference::Gpu,
                gpu_feature_enabled: true,
                gpu_platform_supported: true,
            },
            Box::new(pixelity_render_cpu::CpuRenderer::new()),
            Some(Box::new(|| {
                Ok(crate::renderer::GpuRendererInit {
                    renderer: Box::new(PresentingRenderer),
                    adapter_name: Some("Mock GPU".to_string()),
                    device_backend: Some("vulkan".to_string()),
                    capabilities: Default::default(),
                })
            })),
        );
        let handle = create_session_with_renderer(selected).expect("session");
        small_document(&handle, "Présentation", 32, 32);
        *handle
            .attached_surface
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(AttachedSurfaceState {
            surface_id: 1,
            width: 32,
            height: 32,
        });
        let generation = handle.snapshot().generation;
        let present = handle
            .present_viewport(viewport_32())
            .expect("signal présenté");
        assert!(present.presented);
        assert_eq!(present.width, 32);
        assert_eq!(present.height, 32);
        assert!(present.revision > 0);
        assert_eq!(present.generation, generation);
        assert!(present.fallback_reason.is_none());
        handle.shutdown();
    }
}
