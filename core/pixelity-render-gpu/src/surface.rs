//! Surface de présentation optionnelle (`wgpu::Surface`) et sélection de sa
//! configuration.
//!
//! Le crate reste intégralement sûr (`#![forbid(unsafe_code)]`) : la conversion
//! JNI/NDK du handle natif Android est confinée à `pixelity-ffi`. Ici, le
//! fournisseur de handle est un trait objet dont l'implémentation garantit la
//! validité du handle tant qu'elle vit ; `wgpu::Instance::create_surface` le
//! conserve avec la surface.

use std::any::Any;

use pixelity_app::ports::ViewportSurfaceTarget;
use wgpu::rwh::{DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle};
use wgpu::TextureFormat;

/// Latence maximale de présentation demandée (deux images en vol au plus).
///
/// Vulkan interprète cette valeur comme `images de swapchain = latence + 1`,
/// ce qui borne la file à trois tampons au maximum tout en laissant au CPU et
/// au GPU une marge de pipelining suffisante pour le viewport interactif.
pub(crate) const SURFACE_MAX_FRAME_LATENCY: u32 = 2;

/// Fournisseur de handles de fenêtre bruts pour créer une `wgpu::Surface`.
///
/// L'implémentation doit garder le handle natif vivant (référence acquise)
/// pendant toute la durée de vie du fournisseur ; `wgpu` conserve le
/// fournisseur avec la surface créée.
pub trait ViewportSurfaceProvider: Send + Sync {
    /// Handle d'affichage associé à la fenêtre (Android : handle vide).
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError>;

    /// Handle de fenêtre natif (Android : `ANativeWindow`).
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError>;
}

/// Cible opaque de surface transmise du pont FFI vers l'adaptateur GPU.
///
/// Le pont construit cette cible autour de son fournisseur natif ; le port
/// `Renderer` la transporte en type effacé jusque sur le thread de session.
pub struct GpuViewportSurfaceTarget {
    provider: Box<dyn ViewportSurfaceProvider>,
}

impl GpuViewportSurfaceTarget {
    /// Enveloppe un fournisseur de handle de fenêtre natif.
    pub fn new(provider: Box<dyn ViewportSurfaceProvider>) -> Self {
        Self { provider }
    }
}

impl ViewportSurfaceTarget for GpuViewportSurfaceTarget {
    fn into_any(self: Box<Self>) -> Box<dyn Any + Send> {
        self
    }
}

impl std::fmt::Debug for GpuViewportSurfaceTarget {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GpuViewportSurfaceTarget")
            .finish_non_exhaustive()
    }
}

/// Adaptateur sûr entre [`ViewportSurfaceProvider`] et les traits
/// `raw-window-handle` attendus par `wgpu`.
pub(crate) struct ProviderWindow {
    provider: Box<dyn ViewportSurfaceProvider>,
}

impl ProviderWindow {
    /// Déballe la cible opaque issue du pont FFI.
    pub(crate) fn from_target(target: Box<dyn ViewportSurfaceTarget>) -> Option<Self> {
        let target = target.into_any();
        let target = target.downcast::<GpuViewportSurfaceTarget>().ok()?;
        Some(Self {
            provider: target.provider,
        })
    }
}

impl HasDisplayHandle for ProviderWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.provider.display_handle()
    }
}

impl HasWindowHandle for ProviderWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.provider.window_handle()
    }
}

/// Choisit le format sRGB de surface parmi `Rgba8UnormSrgb` et
/// `Bgra8UnormSrgb` selon les capacités exposées par l'adaptateur.
///
/// La passe d'affichage (canevas résident ou cible composée Legacy) et la
/// passe de damier écrivent dans une cible sRGB : le format doit donc être
/// sRGB pour que l'encodage matériel reste identique au chemin headless
/// (`Rgba8UnormSrgb`/`Rgba8Unorm` prémultiplié).
pub(crate) fn select_surface_format(formats: &[TextureFormat]) -> Option<TextureFormat> {
    [TextureFormat::Rgba8UnormSrgb, TextureFormat::Bgra8UnormSrgb]
        .into_iter()
        .find(|candidate| formats.contains(candidate))
}

/// Choisit un mode de présentation vsync : `Fifo` s'il est exposé (latence la
/// plus faible garantie sans déchirure), sinon `AutoVsync`, sinon le premier
/// mode disponible.
pub(crate) fn select_present_mode(modes: &[wgpu::PresentMode]) -> wgpu::PresentMode {
    if modes.contains(&wgpu::PresentMode::Fifo) {
        return wgpu::PresentMode::Fifo;
    }
    if modes.is_empty() || modes.contains(&wgpu::PresentMode::AutoVsync) {
        return wgpu::PresentMode::AutoVsync;
    }
    modes[0]
}

/// Choisit un mode alpha opaque si la surface le permet (le viewport est
/// composé par-dessus le canevas Flutter).
pub(crate) fn select_alpha_mode(modes: &[wgpu::CompositeAlphaMode]) -> wgpu::CompositeAlphaMode {
    modes
        .iter()
        .copied()
        .find(|mode| matches!(mode, wgpu::CompositeAlphaMode::Opaque))
        .unwrap_or(wgpu::CompositeAlphaMode::Auto)
}

/// Construit la configuration de surface pour une taille physique donnée.
///
/// Retourne `None` si aucun format sRGB `Rgba8UnormSrgb`/`Bgra8UnormSrgb`
/// n'est disponible : l'appelant laisse alors la surface désactivée (le chemin
/// headless reste disponible côté hôte ; en mode strict Android, l'absence de
/// surface valide remonte une erreur typée).
pub(crate) fn configure_surface(
    capabilities: &wgpu::SurfaceCapabilities,
    width: u32,
    height: u32,
) -> Option<wgpu::SurfaceConfiguration> {
    if width == 0 || height == 0 {
        return None;
    }
    let format = select_surface_format(&capabilities.formats)?;
    Some(wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        color_space: wgpu::SurfaceColorSpace::Auto,
        width,
        height,
        present_mode: select_present_mode(&capabilities.present_modes),
        desired_maximum_frame_latency: SURFACE_MAX_FRAME_LATENCY,
        alpha_mode: select_alpha_mode(&capabilities.alpha_modes),
        view_formats: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capabilities(
        formats: Vec<TextureFormat>,
        present_modes: Vec<wgpu::PresentMode>,
    ) -> wgpu::SurfaceCapabilities {
        wgpu::SurfaceCapabilities {
            formats,
            present_modes,
            alpha_modes: vec![wgpu::CompositeAlphaMode::Opaque],
            ..Default::default()
        }
    }

    #[test]
    fn choisit_rgba_srgb_en_priorite_puis_bgra_srgb() {
        assert_eq!(
            select_surface_format(&[TextureFormat::Bgra8UnormSrgb, TextureFormat::Rgba8UnormSrgb,]),
            Some(TextureFormat::Rgba8UnormSrgb)
        );
        assert_eq!(
            select_surface_format(&[TextureFormat::Bgra8UnormSrgb]),
            Some(TextureFormat::Bgra8UnormSrgb)
        );
    }

    #[test]
    fn refuse_un_format_non_srgb() {
        assert_eq!(
            select_surface_format(&[
                TextureFormat::Bgra8Unorm,
                TextureFormat::Rgba8Unorm,
                TextureFormat::Rgba16Float,
            ]),
            None
        );
        assert_eq!(select_surface_format(&[]), None);
    }

    #[test]
    fn choisit_fifo_puis_retombe_sur_auto_vsync() {
        assert_eq!(
            select_present_mode(&[wgpu::PresentMode::Immediate, wgpu::PresentMode::Fifo]),
            wgpu::PresentMode::Fifo
        );
        assert_eq!(
            select_present_mode(&[wgpu::PresentMode::AutoVsync]),
            wgpu::PresentMode::AutoVsync
        );
        assert_eq!(select_present_mode(&[]), wgpu::PresentMode::AutoVsync);
    }

    #[test]
    fn configure_la_surface_en_srgb_avec_latence_bornee() {
        let caps = capabilities(
            vec![TextureFormat::Bgra8UnormSrgb],
            vec![wgpu::PresentMode::Fifo],
        );
        let config = configure_surface(&caps, 720, 1280).expect("configuration");
        assert_eq!(config.format, TextureFormat::Bgra8UnormSrgb);
        assert_eq!(config.present_mode, wgpu::PresentMode::Fifo);
        assert_eq!(config.width, 720);
        assert_eq!(config.height, 1280);
        assert_eq!(
            config.desired_maximum_frame_latency,
            SURFACE_MAX_FRAME_LATENCY
        );
        assert_eq!(config.usage, wgpu::TextureUsages::RENDER_ATTACHMENT);
    }

    #[test]
    fn configure_refuse_dimensions_nulles_ou_format_non_srgb() {
        let caps = capabilities(vec![TextureFormat::Bgra8UnormSrgb], Vec::new());
        assert!(configure_surface(&caps, 0, 10).is_none());
        assert!(configure_surface(&caps, 10, 0).is_none());
        let caps = capabilities(vec![TextureFormat::Rgba16Float], Vec::new());
        assert!(configure_surface(&caps, 10, 10).is_none());
    }

    #[test]
    fn alpha_opaque_privilegie() {
        assert_eq!(
            select_alpha_mode(&[
                wgpu::CompositeAlphaMode::PreMultiplied,
                wgpu::CompositeAlphaMode::Opaque,
            ]),
            wgpu::CompositeAlphaMode::Opaque
        );
        assert_eq!(
            select_alpha_mode(&[wgpu::CompositeAlphaMode::Inherit]),
            wgpu::CompositeAlphaMode::Auto
        );
    }
}
