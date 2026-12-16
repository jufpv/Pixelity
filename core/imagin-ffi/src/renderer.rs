//! Sélection runtime du renderer (GPU vs CPU), repli automatique et
//! diagnostic M9.
//!
//! Invariants :
//!
//! - le CPU (`imagin_render_cpu::CpuRenderer`) est **toujours** présent et
//!   reste la vérité pour l'export, l'archive, l'histogramme et le document ;
//! - le GPU (`imagin_render_gpu::GpuRenderer`, derrière la feature optionnelle
//!   `gpu`) ne sert que le **viewport interactif** ;
//! - toute indisponibilité ou erreur GPU (feature absente, plateforme non
//!   supportée, initialisation en échec, panique, erreur de rendu) bascule sur
//!   le CPU sans jamais faire échouer la session ;
//! - le diagnostic (backend actif, repli, raison, adaptateur, capacités) est
//!   partagé et relu à chaud par le pont FFI et l'instantané.

use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex};

use imagin_app::ports::{
    Frame, PortResult, RenderRequest, Renderer, RendererCapabilities, RendererDiagnostics,
    ViewportPresent, ViewportSurfaceTarget,
};
use imagin_core::DocModel;
use imagin_render_cpu::CpuRenderer;

/// Marqueur texte compilé dans la bibliothèque pour les contrôles de
/// packaging Android (`tools/build_apk.sh`) : distingue un build avec la
/// feature `gpu` (wgpu) d'un build strictement CPU.
pub const RENDERER_BUILD_MARKER: &str = if cfg!(feature = "gpu") {
    "IMAGIN_FFI_GPU_WGPU"
} else {
    "IMAGIN_FFI_CPU_ONLY"
};

/// Variable d'environnement : `auto` (défaut), `cpu`/`off`/`software`,
/// `gpu`/`wgpu`. Une valeur inconnue retombe prudemment sur `auto`.
pub const RENDERER_ENV: &str = "IMAGIN_RENDERER";

/// Variable d'environnement : `1`/`true`/`yes`/`on` force le CPU même si
/// `IMAGIN_RENDERER=gpu` est présent.
pub const DISABLE_GPU_ENV: &str = "IMAGIN_DISABLE_GPU";

/// Préférence de sélection demandée à l'exécution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RendererPreference {
    /// Tente le GPU puis retombe sur le CPU.
    Auto,
    /// Force le CPU (aucune tentative GPU).
    Cpu,
    /// Demande explicitement le GPU ; un échec retombe quand même sur le CPU.
    Gpu,
}

impl RendererPreference {
    /// Libellé stable exposé dans le diagnostic Dart.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Cpu => "cpu",
            Self::Gpu => "gpu",
        }
    }

    /// Parse une valeur de préférence (insensible à la casse et aux espaces).
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => Some(Self::Auto),
            "cpu" | "off" | "software" | "none" => Some(Self::Cpu),
            "gpu" | "wgpu" | "hardware" => Some(Self::Gpu),
            _ => None,
        }
    }
}

/// Configuration de sélection résolue depuis la feature, la plateforme et
/// l'environnement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RendererConfig {
    /// Préférence demandée.
    pub preference: RendererPreference,
    /// La feature Cargo `gpu` est compilée dans ce binaire.
    pub gpu_feature_enabled: bool,
    /// La plateforme cible dispose d'un backend wgpu exploitable.
    pub gpu_platform_supported: bool,
}

impl RendererConfig {
    /// Lit la configuration réelle (environnement + feature + plateforme).
    pub fn from_env() -> Self {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Variante injectable de [`RendererConfig::from_env`] (tests sans
    /// mutation de l'environnement global).
    pub fn from_lookup<F>(lookup: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let raw = lookup(RENDERER_ENV);
        let mut preference = raw
            .as_deref()
            .and_then(RendererPreference::parse)
            .unwrap_or(RendererPreference::Auto);
        if lookup(DISABLE_GPU_ENV)
            .as_deref()
            .is_some_and(env_flag_truthy)
        {
            preference = RendererPreference::Cpu;
        }
        Self {
            preference,
            gpu_feature_enabled: cfg!(feature = "gpu"),
            gpu_platform_supported: platform_supports_gpu(),
        }
    }

    /// Configuration CPU seule (tests, outils hors session).
    pub fn cpu_only() -> Self {
        Self {
            preference: RendererPreference::Cpu,
            gpu_feature_enabled: cfg!(feature = "gpu"),
            gpu_platform_supported: platform_supports_gpu(),
        }
    }
}

fn env_flag_truthy(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

/// Vrai si la plateforme cible peut héberger wgpu (desktop et mobile natifs).
///
/// Le web n'est pas supporté par le moteur GPU natif et reste sur le CPU.
pub fn platform_supports_gpu() -> bool {
    cfg!(any(
        target_os = "android",
        target_os = "macos",
        target_os = "windows",
        target_os = "linux",
        target_os = "ios"
    ))
}

/// Résultat d'une initialisation GPU réussie.
pub struct GpuRendererInit {
    /// Renderer GPU implémentant le port `Renderer`.
    pub renderer: Box<dyn Renderer>,
    /// Adaptateur wgpu (diagnostic).
    pub adapter_name: Option<String>,
    /// Backend graphique (`metal`, `vulkan`…).
    pub device_backend: Option<String>,
    /// Capacités déclarées par l'adaptateur.
    pub capabilities: RendererCapabilities,
}

/// Fabrique GPU injectable (production ou mock de test).
pub type GpuRendererFactory = Box<dyn FnOnce() -> Result<GpuRendererInit, String> + Send>;

/// Renderer sélectionné et diagnostic partagé.
pub struct SelectedRenderer {
    /// Renderer effectif (wrapper avec repli CPU intégré).
    pub renderer: Box<dyn Renderer>,
    /// Diagnostic vivant, mis à jour si le GPU échoue au rendu.
    pub diagnostics: Arc<Mutex<RendererDiagnostics>>,
    /// Configuration de sélection résolue.
    pub config: RendererConfig,
}

impl SelectedRenderer {
    /// Copie cohérente du diagnostic courant.
    pub fn diagnostics_snapshot(&self) -> RendererDiagnostics {
        self.diagnostics
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Accès partagé au diagnostic (pour l'instantané FFI).
    pub fn diagnostics_handle(&self) -> Arc<Mutex<RendererDiagnostics>> {
        Arc::clone(&self.diagnostics)
    }
}

/// Wrapper de rendu : GPU pour le viewport quand disponible, CPU en repli et
/// **toujours** pour le document (export, archive, histogramme).
pub struct FallbackRenderer {
    cpu: Box<dyn Renderer>,
    gpu: Option<Box<dyn Renderer>>,
    diagnostics: Arc<Mutex<RendererDiagnostics>>,
}

impl FallbackRenderer {
    fn new(
        cpu: Box<dyn Renderer>,
        gpu: Option<Box<dyn Renderer>>,
        diagnostics: Arc<Mutex<RendererDiagnostics>>,
    ) -> Self {
        Self {
            cpu,
            gpu,
            diagnostics,
        }
    }

    fn mark_fallback(&mut self, reason: String) {
        self.gpu = None;
        let mut guard = self
            .diagnostics
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = RendererDiagnostics::cpu_fallback(reason, true);
    }
}

impl Renderer for FallbackRenderer {
    fn render_viewport(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
    ) -> PortResult<Frame> {
        if let Some(gpu) = self.gpu.as_mut() {
            let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
                gpu.render_viewport(document, request)
            }));
            match outcome {
                Ok(Ok(frame)) => return Ok(frame),
                Ok(Err(error)) => {
                    self.mark_fallback(format!(
                        "runtime_error: {} ({})",
                        error.code, error.message
                    ));
                }
                Err(_) => {
                    self.mark_fallback("runtime_panic".to_string());
                }
            }
        }
        self.cpu.render_viewport(document, request)
    }

    fn set_moving_layer(&mut self, layer_id: Option<&str>) {
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.set_moving_layer(layer_id);
        }
        self.cpu.set_moving_layer(layer_id);
    }

    fn supports_direct_presentation(&self) -> bool {
        self.gpu
            .as_ref()
            .is_some_and(|gpu| gpu.supports_direct_presentation())
    }

    fn attach_viewport_surface(
        &mut self,
        target: Box<dyn ViewportSurfaceTarget>,
        width: u32,
        height: u32,
    ) -> PortResult<bool> {
        let Some(gpu) = self.gpu.as_mut() else {
            return Ok(false);
        };
        let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
            gpu.attach_viewport_surface(target, width, height)
        }));
        match outcome {
            Ok(Ok(attached)) => Ok(attached),
            // Échec d'attache non fatal : le GPU reste actif pour le chemin
            // headless de repli (`request_viewport`).
            Ok(Err(_)) => Ok(false),
            Err(_) => {
                self.mark_fallback("surface_attach_panic".to_string());
                Ok(false)
            }
        }
    }

    fn resize_viewport_surface(&mut self, width: u32, height: u32) -> PortResult<bool> {
        let Some(gpu) = self.gpu.as_mut() else {
            return Ok(false);
        };
        let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
            gpu.resize_viewport_surface(width, height)
        }));
        match outcome {
            Ok(Ok(resized)) => Ok(resized),
            Ok(Err(_)) => Ok(false),
            Err(_) => {
                self.mark_fallback("surface_resize_panic".to_string());
                Ok(false)
            }
        }
    }

    fn detach_viewport_surface(&mut self) {
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.detach_viewport_surface();
        }
    }

    fn has_viewport_surface(&self) -> bool {
        self.gpu
            .as_ref()
            .is_some_and(|gpu| gpu.has_viewport_surface())
    }

    fn present_viewport(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
    ) -> PortResult<ViewportPresent> {
        if let Some(gpu) = self.gpu.as_mut() {
            let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
                gpu.present_viewport(document, request)
            }));
            match outcome {
                Ok(Ok(present)) => return Ok(present),
                Ok(Err(error)) => {
                    let reason = format!("present_error: {} ({})", error.code, error.message);
                    self.mark_fallback(reason.clone());
                    return Ok(ViewportPresent::Fallback { reason });
                }
                Err(_) => {
                    self.mark_fallback("present_panic".to_string());
                    return Ok(ViewportPresent::Fallback {
                        reason: "present_panic".to_string(),
                    });
                }
            }
        }
        Ok(ViewportPresent::Fallback {
            reason: "gpu_unavailable".to_string(),
        })
    }

    fn set_premultiplied_output(&mut self, enabled: bool) {
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.set_premultiplied_output(enabled);
        }
        // Le CPU conserve le contrat historique RGBA8 droit.
        self.cpu.set_premultiplied_output(false);
    }

    fn render_document(&mut self, document: &DocModel) -> PortResult<Frame> {
        // Le CPU est la vérité export/document, même quand le viewport est GPU.
        self.cpu.render_document(document)
    }

    fn diagnostics(&self) -> RendererDiagnostics {
        self.diagnostics
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

fn cpu_selection(
    cpu: Box<dyn Renderer>,
    diagnostics: RendererDiagnostics,
    config: RendererConfig,
) -> SelectedRenderer {
    let diagnostics = Arc::new(Mutex::new(diagnostics));
    let renderer = FallbackRenderer::new(cpu, None, Arc::clone(&diagnostics));
    SelectedRenderer {
        renderer: Box::new(renderer),
        diagnostics,
        config,
    }
}

/// Sélectionne le renderer selon la configuration, avec repli CPU sûr.
///
/// `cpu` est toujours consommé et conservé (vérité document + repli). Le GPU
/// n'est tenté que si la feature est compilée, la plateforme supportée et la
/// préférence n'est pas `cpu`. Toute panique ou erreur d'initialisation GPU
/// est convertie en diagnostic de repli.
pub fn select_renderer(
    config: &RendererConfig,
    cpu: Box<dyn Renderer>,
    gpu_factory: Option<GpuRendererFactory>,
) -> SelectedRenderer {
    if config.preference == RendererPreference::Cpu {
        return cpu_selection(cpu, RendererDiagnostics::cpu(), config.clone());
    }

    if !config.gpu_feature_enabled {
        return cpu_selection(
            cpu,
            RendererDiagnostics::cpu_fallback("gpu_feature_disabled", false),
            config.clone(),
        );
    }
    if !config.gpu_platform_supported {
        return cpu_selection(
            cpu,
            RendererDiagnostics::cpu_fallback("gpu_platform_unsupported", false),
            config.clone(),
        );
    }
    let Some(factory) = gpu_factory else {
        return cpu_selection(
            cpu,
            RendererDiagnostics::cpu_fallback("gpu_factory_unavailable", false),
            config.clone(),
        );
    };

    let outcome = std::panic::catch_unwind(AssertUnwindSafe(factory));
    match outcome {
        Ok(Ok(init)) => {
            let diagnostics = Arc::new(Mutex::new(RendererDiagnostics::gpu(
                init.adapter_name,
                init.device_backend,
                init.capabilities,
            )));
            let renderer =
                FallbackRenderer::new(cpu, Some(init.renderer), Arc::clone(&diagnostics));
            SelectedRenderer {
                renderer: Box::new(renderer),
                diagnostics,
                config: config.clone(),
            }
        }
        Ok(Err(reason)) => cpu_selection(
            cpu,
            RendererDiagnostics::cpu_fallback(format!("gpu_init_failed: {reason}"), true),
            config.clone(),
        ),
        Err(_) => cpu_selection(
            cpu,
            RendererDiagnostics::cpu_fallback("gpu_init_panic", true),
            config.clone(),
        ),
    }
}

/// Fabrique GPU de production.
///
/// Sans la feature `gpu`, aucune fabrique n'est fournie : la sélection
/// retombe sur le CPU avec `gpu_feature_disabled`. Avec la feature, le contrat
/// attendu de `imagin-render-gpu` est :
///
/// - `GpuRenderer::new() -> Result<GpuRenderer, GpuInitError>` ;
/// - `GpuRenderer: imagin_app::ports::Renderer + Send` ;
/// - surcharge optionnelle de `Renderer::diagnostics()` pour exposer
///   l'adaptateur et les capacités.
///
/// La construction est isolée dans `catch_unwind` pour qu'un backend wgpu
/// headless qui paniquerait à l'initialisation ne fasse jamais tomber
/// l'application.
pub fn production_gpu_factory() -> Option<GpuRendererFactory> {
    #[cfg(feature = "gpu")]
    {
        Some(Box::new(|| {
            let gpu = imagin_render_gpu::GpuRenderer::new()
                .map_err(|error| format!("{error:?} ({RENDERER_BUILD_MARKER})"))?;
            let renderer: Box<dyn Renderer> = Box::new(gpu);
            let trait_diagnostics = renderer.diagnostics();
            Ok(GpuRendererInit {
                renderer,
                adapter_name: trait_diagnostics.adapter_name,
                device_backend: trait_diagnostics.device_backend,
                capabilities: trait_diagnostics.capabilities,
            })
        }))
    }
    #[cfg(not(feature = "gpu"))]
    {
        None
    }
}

/// Construit le renderer de production : CPU toujours présent, GPU tenté selon
/// feature/environnement/plateforme, repli automatique et diagnostic partagé.
pub fn create_production_renderer() -> SelectedRenderer {
    let config = RendererConfig::from_env();
    let cpu = Box::new(CpuRenderer::new());
    select_renderer(&config, cpu, production_gpu_factory())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    use imagin_app::ports::{RendererBackend, RendererCapabilities};
    use imagin_app::{SessionCommand, SessionState};
    use imagin_core::{NewDocumentSpec, Rect, Viewport};

    use super::*;

    #[derive(Clone)]
    struct MockRenderer {
        tag: u8,
        fail: Arc<Mutex<bool>>,
        panic_render: bool,
        viewport_calls: Arc<AtomicUsize>,
        document_calls: Arc<AtomicUsize>,
    }

    impl MockRenderer {
        fn new(tag: u8) -> Self {
            Self {
                tag,
                fail: Arc::new(Mutex::new(false)),
                panic_render: false,
                viewport_calls: Arc::new(AtomicUsize::new(0)),
                document_calls: Arc::new(AtomicUsize::new(0)),
            }
        }

        fn failing(tag: u8) -> Self {
            let mock = Self::new(tag);
            *mock.fail.lock().unwrap() = true;
            mock
        }

        fn panicking(tag: u8) -> Self {
            Self {
                panic_render: true,
                ..Self::new(tag)
            }
        }
    }

    impl Renderer for MockRenderer {
        fn render_viewport(
            &mut self,
            document: &DocModel,
            request: &RenderRequest,
        ) -> PortResult<Frame> {
            self.viewport_calls.fetch_add(1, Ordering::SeqCst);
            if self.panic_render {
                panic!("mock GPU panic");
            }
            if *self.fail.lock().unwrap() {
                return Err(imagin_app::SessionError::new(
                    "mock_gpu_error",
                    "échec GPU simulé",
                ));
            }
            let (width, height) = request.viewport.output_size();
            Ok(Frame {
                width,
                height,
                pixels: vec![self.tag; width as usize * height as usize * 4],
                revision: document.revision,
                dirty: vec![Rect::from_size(width, height)],
                premultiplied: false,
            })
        }

        fn render_document(&mut self, document: &DocModel) -> PortResult<Frame> {
            self.document_calls.fetch_add(1, Ordering::SeqCst);
            Ok(Frame {
                width: 1,
                height: 1,
                pixels: vec![self.tag; 4],
                revision: document.revision,
                dirty: Vec::new(),
                premultiplied: false,
            })
        }
    }

    fn model() -> DocModel {
        let mut state = SessionState::seeded();
        state
            .apply(SessionCommand::CreateDocument(NewDocumentSpec::square(
                "GPU test", 32,
            )))
            .expect("document de test");
        state.document_model()
    }

    fn request() -> RenderRequest {
        RenderRequest {
            viewport: Viewport {
                x: 0.0,
                y: 0.0,
                width: 32.0,
                height: 32.0,
                out_width: 4,
                out_height: 4,
            },
            dirty: Vec::new(),
        }
    }

    fn config(preference: RendererPreference, feature: bool, platform: bool) -> RendererConfig {
        RendererConfig {
            preference,
            gpu_feature_enabled: feature,
            gpu_platform_supported: platform,
        }
    }

    fn gpu_init(tag: u8) -> Result<GpuRendererInit, String> {
        Ok(GpuRendererInit {
            renderer: Box::new(MockRenderer::new(tag)),
            adapter_name: Some("Mock GPU".to_string()),
            device_backend: Some("vulkan".to_string()),
            capabilities: RendererCapabilities {
                max_texture_dimension_2d: 8192,
                supports_compute: true,
                supports_external_surface: true,
            },
        })
    }

    #[test]
    fn environnement_par_defaut_et_variantes() {
        let none = RendererConfig::from_lookup(|_| None);
        assert_eq!(none.preference, RendererPreference::Auto);

        let cpu = RendererConfig::from_lookup(|key| match key {
            RENDERER_ENV => Some(" CPU ".to_string()),
            _ => None,
        });
        assert_eq!(cpu.preference, RendererPreference::Cpu);

        let gpu = RendererConfig::from_lookup(|key| match key {
            RENDERER_ENV => Some("gpu".to_string()),
            _ => None,
        });
        assert_eq!(gpu.preference, RendererPreference::Gpu);

        let disabled = RendererConfig::from_lookup(|key| match key {
            RENDERER_ENV => Some("gpu".to_string()),
            DISABLE_GPU_ENV => Some("true".to_string()),
            _ => None,
        });
        assert_eq!(disabled.preference, RendererPreference::Cpu);

        let invalid = RendererConfig::from_lookup(|key| match key {
            RENDERER_ENV => Some("inconnu".to_string()),
            _ => None,
        });
        assert_eq!(invalid.preference, RendererPreference::Auto);
    }

    #[test]
    fn cpu_force_ne_tente_pas_le_gpu() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_factory = Arc::clone(&calls);
        let selected = select_renderer(
            &config(RendererPreference::Cpu, true, true),
            Box::new(MockRenderer::new(0xCC)),
            Some(Box::new(move || {
                calls_factory.fetch_add(1, Ordering::SeqCst);
                gpu_init(0xAA)
            })),
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let diagnostic = selected.diagnostics_snapshot();
        assert_eq!(diagnostic.active_backend, RendererBackend::Cpu);
        assert!(!diagnostic.gpu_attempted);
        assert!(!diagnostic.fallback_active);
        assert_eq!(diagnostic.fallback_reason, None);
    }

    #[test]
    fn feature_absente_retombe_sur_cpu_avec_raison() {
        let selected = select_renderer(
            &config(RendererPreference::Auto, false, true),
            Box::new(MockRenderer::new(0xCC)),
            Some(Box::new(|| gpu_init(0xAA))),
        );
        let diagnostic = selected.diagnostics_snapshot();
        assert_eq!(diagnostic.active_backend, RendererBackend::Cpu);
        assert!(!diagnostic.gpu_available);
        assert!(!diagnostic.gpu_attempted);
        assert!(diagnostic.fallback_active);
        assert_eq!(
            diagnostic.fallback_reason.as_deref(),
            Some("gpu_feature_disabled")
        );
    }

    #[test]
    fn plateforme_non_supportee_retombe_sur_cpu() {
        let selected = select_renderer(
            &config(RendererPreference::Gpu, true, false),
            Box::new(MockRenderer::new(0xCC)),
            Some(Box::new(|| gpu_init(0xAA))),
        );
        let diagnostic = selected.diagnostics_snapshot();
        assert_eq!(diagnostic.active_backend, RendererBackend::Cpu);
        assert_eq!(
            diagnostic.fallback_reason.as_deref(),
            Some("gpu_platform_unsupported")
        );
    }

    #[test]
    fn gpu_disponible_sert_le_viewport_et_le_cpu_reste_verite_document() {
        let selected = select_renderer(
            &config(RendererPreference::Auto, true, true),
            Box::new(MockRenderer::new(0xCC)),
            Some(Box::new(|| gpu_init(0xAA))),
        );
        let diagnostic = selected.diagnostics_snapshot();
        assert_eq!(diagnostic.active_backend, RendererBackend::Gpu);
        assert!(diagnostic.gpu_available);
        assert!(diagnostic.gpu_attempted);
        assert!(!diagnostic.fallback_active);
        assert_eq!(diagnostic.adapter_name.as_deref(), Some("Mock GPU"));
        assert_eq!(diagnostic.device_backend.as_deref(), Some("vulkan"));
        assert_eq!(diagnostic.capabilities.max_texture_dimension_2d, 8192);
        assert!(diagnostic.capabilities.supports_compute);
        assert!(diagnostic.capabilities.supports_external_surface);

        let mut renderer = selected.renderer;
        let document = model();
        let viewport = renderer
            .render_viewport(&document, &request())
            .expect("viewport GPU");
        assert_eq!(viewport.pixels[0], 0xAA);
        let full = renderer.render_document(&document).expect("document CPU");
        assert_eq!(full.pixels[0], 0xCC);
        assert_eq!(renderer.diagnostics().active_backend, RendererBackend::Gpu);
    }

    #[test]
    fn echec_init_gpu_retombe_sur_cpu_sans_erreur() {
        let selected = select_renderer(
            &config(RendererPreference::Gpu, true, true),
            Box::new(MockRenderer::new(0xCC)),
            Some(Box::new(|| Err("NoAdapter".to_string()))),
        );
        let diagnostic = selected.diagnostics_snapshot();
        assert_eq!(diagnostic.active_backend, RendererBackend::Cpu);
        assert!(diagnostic.gpu_attempted);
        assert!(!diagnostic.gpu_available);
        assert!(diagnostic.fallback_active);
        assert!(diagnostic
            .fallback_reason
            .as_deref()
            .unwrap()
            .contains("gpu_init_failed"));
        let mut renderer = selected.renderer;
        let frame = renderer
            .render_viewport(&model(), &request())
            .expect("repli CPU");
        assert_eq!(frame.pixels[0], 0xCC);
    }

    #[test]
    fn panique_init_gpu_retombe_sur_cpu() {
        let selected = select_renderer(
            &config(RendererPreference::Auto, true, true),
            Box::new(MockRenderer::new(0xCC)),
            Some(Box::new(|| panic!("init panic"))),
        );
        let diagnostic = selected.diagnostics_snapshot();
        assert_eq!(diagnostic.active_backend, RendererBackend::Cpu);
        assert_eq!(
            diagnostic.fallback_reason.as_deref(),
            Some("gpu_init_panic")
        );
        let mut renderer = selected.renderer;
        let frame = renderer
            .render_viewport(&model(), &request())
            .expect("repli CPU après panique d'init");
        assert_eq!(frame.pixels[0], 0xCC);
    }

    #[test]
    fn erreur_rendu_gpu_bascule_sur_cpu_et_met_a_jour_le_diagnostic() {
        let gpu = MockRenderer::failing(0xAA);
        let gpu_calls = Arc::clone(&gpu.viewport_calls);
        let selected = select_renderer(
            &config(RendererPreference::Auto, true, true),
            Box::new(MockRenderer::new(0xCC)),
            Some(Box::new(move || {
                Ok(GpuRendererInit {
                    renderer: Box::new(gpu),
                    adapter_name: Some("Mock GPU".to_string()),
                    device_backend: None,
                    capabilities: RendererCapabilities::default(),
                })
            })),
        );
        assert_eq!(
            selected.diagnostics_snapshot().active_backend,
            RendererBackend::Gpu
        );
        let mut renderer = selected.renderer;
        let document = model();
        let frame = renderer
            .render_viewport(&document, &request())
            .expect("repli CPU transparent");
        assert_eq!(frame.pixels[0], 0xCC);
        let diagnostic = renderer.diagnostics();
        assert_eq!(diagnostic.active_backend, RendererBackend::Cpu);
        assert!(diagnostic.fallback_active);
        assert!(!diagnostic.gpu_available);
        assert!(diagnostic
            .fallback_reason
            .as_deref()
            .unwrap()
            .contains("runtime_error"));
        // La seconde frame ne rappelle plus le GPU.
        let _ = renderer
            .render_viewport(&document, &request())
            .expect("frame suivante CPU");
        assert_eq!(gpu_calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn panique_rendu_gpu_bascule_sur_cpu() {
        let selected = select_renderer(
            &config(RendererPreference::Auto, true, true),
            Box::new(MockRenderer::new(0xCC)),
            Some(Box::new(|| {
                Ok(GpuRendererInit {
                    renderer: Box::new(MockRenderer::panicking(0xAA)),
                    adapter_name: None,
                    device_backend: None,
                    capabilities: RendererCapabilities::default(),
                })
            })),
        );
        let mut renderer = selected.renderer;
        let frame = renderer
            .render_viewport(&model(), &request())
            .expect("repli CPU après panique de rendu");
        assert_eq!(frame.pixels[0], 0xCC);
        assert_eq!(
            renderer.diagnostics().fallback_reason.as_deref(),
            Some("runtime_panic")
        );
    }
    struct DummySurfaceTarget;
    impl ViewportSurfaceTarget for DummySurfaceTarget {
        fn into_any(self: Box<Self>) -> Box<dyn std::any::Any + Send> {
            self
        }
    }

    #[test]
    fn surface_non_supportee_retombe_sur_headless_sans_desactiver_le_gpu() {
        let selected = select_renderer(
            &config(RendererPreference::Auto, true, true),
            Box::new(MockRenderer::new(0xCC)),
            Some(Box::new(|| gpu_init(0xAA))),
        );
        let mut renderer = selected.renderer;
        assert!(!renderer
            .attach_viewport_surface(Box::new(DummySurfaceTarget), 32, 32)
            .expect("attache refusée"));
        assert!(!renderer.has_viewport_surface());
        let document = model();
        let present = renderer
            .present_viewport(&document, &request())
            .expect("signal de repli");
        assert!(!present.is_presented());
        assert_eq!(present.fallback_reason(), Some("surface_unsupported"));
        // Le GPU reste actif pour le chemin headless existant.
        let frame = renderer
            .render_viewport(&document, &request())
            .expect("frame headless GPU");
        assert_eq!(frame.pixels[0], 0xAA);
        assert_eq!(renderer.diagnostics().active_backend, RendererBackend::Gpu);
    }
}
