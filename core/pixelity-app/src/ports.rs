//! Ports de l'architecture hexagonale.
//!
//! M2 fige les traits ; les adaptateurs concrets (codecs, ICC, rendu, ML)
//! arrivent aux jalons M3 à M8. Aucun de ces traits ne dépend d'un système ou
//! d'une bibliothèque tierce : ils décrivent le besoin du domaine.

use std::any::Any;

use pixelity_core::{
    BooleanOp, DocModel, Document, FillRule, Rect, TextData, TileGrid, VectorData, VectorPath,
    Viewport,
};

use crate::archive::SessionArchive;
use crate::session::SessionError;

/// Résultat d'un port.
pub type PortResult<T> = Result<T, SessionError>;

/// Image décodée, en RGBA 8 bits (M6) ou linéaire f32 (M5).
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedImage {
    /// Largeur.
    pub width: u32,
    /// Hauteur.
    pub height: u32,
    /// Pixels RGBA, ligne par ligne.
    pub pixels: Vec<u8>,
}

/// Image composée transmise à l'interface.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Largeur en pixels écran.
    pub width: u32,
    /// Hauteur en pixels écran.
    pub height: u32,
    /// Pixels RGBA8 sRGB ; droits par défaut, ou prémultipliés quand
    /// [`Frame::premultiplied`] est vrai.
    pub pixels: Vec<u8>,
    /// Révision du document composé.
    pub revision: u64,
    /// Régions modifiées depuis la frame précédente (coordonnées écran).
    pub dirty: Vec<Rect>,
    /// Vrai si [`Frame::pixels`] sont déjà RGBA8 sRGB prémultipliés (chemin
    /// GPU qui résout directement en prémultiplié). Les frames CPU restent
    /// droites (`false`).
    pub premultiplied: bool,
}

/// Demande de rendu d'un viewport.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderRequest {
    /// Fenêtre du document et taille de sortie.
    pub viewport: Viewport,
    /// Zones du document modifiées depuis la dernière frame.
    pub dirty: Vec<Rect>,
}

/// Backend actif d'un renderer (diagnostic M9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RendererBackend {
    /// Renderer neutre de test (frame transparente).
    Null,
    /// Renderer CPU déterministe (vérité export/document, repli sûr).
    Cpu,
    /// Renderer GPU temps réel (viewport interactif).
    Gpu,
}

impl RendererBackend {
    /// Libellé stable exposé aux diagnostics et au pont FFI.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Cpu => "cpu",
            Self::Gpu => "gpu",
        }
    }
}

/// Capacités déclarées par l'adaptateur de rendu (diagnostic M9).
///
/// Toutes les valeurs ont un défaut sûr : un adaptateur qui ne les expose pas
/// reste utilisable (mode CPU, aucune surface externe).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RendererCapabilities {
    /// Dimension maximale d'une texture 2D, en pixels (`0` si inconnue).
    pub max_texture_dimension_2d: u32,
    /// Passe compute disponible.
    pub supports_compute: bool,
    /// Présentation vers une surface externe (Android zéro-copie) disponible.
    pub supports_external_surface: bool,
}

/// Diagnostic du moteur de rendu courant (M9).
///
/// Cet état est rétrocompatible : les renderers existants qui n'implémentent
/// pas [`Renderer::diagnostics`] sont décrits comme un renderer CPU sans
/// capacités déclarées. Le wrapper de repli de l'application le met à jour à
/// chaud lorsqu'une erreur GPU force le passage au CPU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RendererDiagnostics {
    /// Backend réellement utilisé pour le rendu.
    pub active_backend: RendererBackend,
    /// Vrai si un renderer GPU est initialisé et actif.
    pub gpu_available: bool,
    /// Vrai si une tentative d'initialisation GPU a été effectuée.
    pub gpu_attempted: bool,
    /// Vrai si le CPU est actif alors que le GPU était demandé ou attendu.
    pub fallback_active: bool,
    /// Raison du repli ou de l'indisponibilité GPU (stable, affichable).
    pub fallback_reason: Option<String>,
    /// Nom de l'adaptateur GPU (diagnostic, si exposé).
    pub adapter_name: Option<String>,
    /// Backend graphique (`metal`, `vulkan`…, si exposé).
    pub device_backend: Option<String>,
    /// Capacités déclarées.
    pub capabilities: RendererCapabilities,
}

impl RendererDiagnostics {
    /// Diagnostic par défaut d'un renderer CPU sans GPU.
    pub fn cpu() -> Self {
        Self {
            active_backend: RendererBackend::Cpu,
            gpu_available: false,
            gpu_attempted: false,
            fallback_active: false,
            fallback_reason: None,
            adapter_name: None,
            device_backend: None,
            capabilities: RendererCapabilities::default(),
        }
    }

    /// Diagnostic d'un renderer GPU initialisé et actif.
    pub fn gpu(
        adapter_name: Option<String>,
        device_backend: Option<String>,
        capabilities: RendererCapabilities,
    ) -> Self {
        Self {
            active_backend: RendererBackend::Gpu,
            gpu_available: true,
            gpu_attempted: true,
            fallback_active: false,
            fallback_reason: None,
            adapter_name,
            device_backend,
            capabilities,
        }
    }

    /// Diagnostic d'un repli CPU : GPU tenté puis indisponible ou en échec.
    pub fn cpu_fallback(reason: impl Into<String>, gpu_attempted: bool) -> Self {
        Self {
            active_backend: RendererBackend::Cpu,
            gpu_available: false,
            gpu_attempted,
            fallback_active: true,
            fallback_reason: Some(reason.into()),
            adapter_name: None,
            device_backend: None,
            capabilities: RendererCapabilities::default(),
        }
    }

    /// Applique une raison de repli sans changer le backend déjà actif.
    pub fn with_fallback_reason(mut self, reason: impl Into<String>) -> Self {
        self.fallback_reason = Some(reason.into());
        self
    }
}

/// Cible opaque de surface de présentation (viewport zéro-copie).
///
/// La plateforme (Android : `Surface` JNI -> `ANativeWindow`) construit une
/// cible qui encapsule le handle natif et le garde vivant. Le domaine ignore
/// le type concret : l'adaptateur de rendu le récupère par downcast.
pub trait ViewportSurfaceTarget: Send {
    /// Restitue la cible sous forme de type effacé.
    fn into_any(self: Box<Self>) -> Box<dyn Any + Send>;
}

/// Résultat d'une demande de présentation directe du viewport.
///
/// En mode présenté, aucune copie de pixels ne traverse le pont FFI. En cas de
/// repli, l'appelant utilise le chemin existant `render_viewport` (readback
/// hors écran puis `FrameDto`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewportPresent {
    /// Image composée puis présentée directement sur la surface attachée.
    Presented {
        /// Largeur rendue en pixels.
        width: u32,
        /// Hauteur rendue en pixels.
        height: u32,
        /// Révision du document composé.
        revision: u64,
    },
    /// Présentation directe indisponible ou échouée ; utiliser `render_viewport`.
    Fallback {
        /// Raison stable et lisible (diagnostic).
        reason: String,
    },
}

impl ViewportPresent {
    /// Vrai si la frame a été présentée directement sur la surface.
    pub fn is_presented(&self) -> bool {
        matches!(self, Self::Presented { .. })
    }

    /// Raison du repli, si la présentation directe n'a pas eu lieu.
    pub fn fallback_reason(&self) -> Option<&str> {
        match self {
            Self::Fallback { reason } => Some(reason),
            Self::Presented { .. } => None,
        }
    }
}

/// Moteur géométrique injecté dans la session (adaptateur CPU pur).
///
/// `pixelity-app` ne dépend que d'`pixelity-core` : les opérations qui exigent
/// `i_overlay` ou le moteur de texte sont fournies par ce port, injecté par
/// l'adaptateur FFI. Toutes les mutations géométriques de la session passent
/// par ce point unique, ce qui garantit la cohérence entre les commandes.
pub trait GeometryKernel: Send + Sync {
    /// Booléen entre deux tracés avec leurs règles de remplissage respectives.
    fn boolean_paths(
        &self,
        base: &VectorPath,
        base_rule: FillRule,
        other: &VectorPath,
        other_rule: FillRule,
        op: BooleanOp,
    ) -> PortResult<VectorPath>;

    /// Fusion des sous-tracés d'un même calque en un tracé unifié.
    fn merge_subpaths(
        &self,
        path: &VectorPath,
        fill_rule: FillRule,
        op: BooleanOp,
    ) -> PortResult<VectorPath>;

    /// Conversion d'un texte en contour vectoriel.
    fn text_to_path(
        &self,
        text: &TextData,
        path_target: Option<&VectorPath>,
    ) -> PortResult<VectorPath>;

    /// Rastérise un calque vectoriel (remplissage et contour) dans une grille
    /// de tuiles aux dimensions du document, en repère local du calque.
    fn rasterize_vector(
        &self,
        _data: &VectorData,
        _width: u32,
        _height: u32,
    ) -> PortResult<TileGrid> {
        Err(SessionError::new(
            "geometry_unavailable",
            "Rastérisation vectorielle indisponible sans adaptateur géométrique.",
        ))
    }

    /// Compose un modèle isolé (calque ou groupe) en RGBA8 non prémultiplié.
    ///
    /// Utilisé par « Tramer » pour convertir en pixels les calques vectoriels,
    /// texte, groupes ou réglages sans dupliquer le moteur de rendu.
    fn render_model(&self, _model: &DocModel) -> PortResult<Frame> {
        Err(SessionError::new(
            "render_unavailable",
            "Rendu d'un calque isolé indisponible sans adaptateur de rendu.",
        ))
    }
}

/// Implémentation par défaut : aucune opération géométrique avancée.
///
/// Les sessions pures (tests de domaine) restent utilisables ; toute commande
/// nécessitant un booléen, une fusion ou une conversion texte renvoie une
/// erreur typée `geometry_unavailable` tant qu'aucun adaptateur n'est injecté.
#[derive(Clone, Copy, Debug, Default)]
pub struct UnsupportedGeometryKernel;

impl GeometryKernel for UnsupportedGeometryKernel {
    fn boolean_paths(
        &self,
        _base: &VectorPath,
        _base_rule: FillRule,
        _other: &VectorPath,
        _other_rule: FillRule,
        _op: BooleanOp,
    ) -> PortResult<VectorPath> {
        Err(SessionError::new(
            "geometry_unavailable",
            "Opération booléenne indisponible sans adaptateur géométrique.",
        ))
    }

    fn merge_subpaths(
        &self,
        _path: &VectorPath,
        _fill_rule: FillRule,
        _op: BooleanOp,
    ) -> PortResult<VectorPath> {
        Err(SessionError::new(
            "geometry_unavailable",
            "Fusion de tracés indisponible sans adaptateur géométrique.",
        ))
    }

    fn text_to_path(
        &self,
        _text: &TextData,
        _path_target: Option<&VectorPath>,
    ) -> PortResult<VectorPath> {
        Err(SessionError::new(
            "text_unavailable",
            "Conversion du texte en contour indisponible sans adaptateur géométrique.",
        ))
    }
}

/// Rendu de composition.
///
/// Le renderer est possédé par le thread de session : `&mut self` autorise un
/// cache interne (tuiles composées, LRU) sans verrou.
pub trait Renderer: Send {
    /// Compose la fenêtre demandée.
    fn render_viewport(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
    ) -> PortResult<Frame>;

    /// Signale le calque en cours de déplacement Disposition (optimisation
    /// des passes GPU par cache du fond statique). Optionnel.
    fn set_moving_layer(&mut self, _layer_id: Option<&str>) {}

    /// Demande au renderer de produire des frames viewport déjà prémultipliées
    /// (RGBA8 sRGB prémultiplié, `Frame::premultiplied = true`). Optionnel :
    /// les renderers qui ne l'implémentent pas continuent de produire des
    /// frames droites, prémultipliées par le pont si nécessaire.
    fn set_premultiplied_output(&mut self, _enabled: bool) {}

    /// Compose le document entier à l'échelle 1:1 (export, goldens).
    ///
    /// L'implémentation par défaut est séquentielle et suffit aux cas hors
    /// performance ; les adaptateurs peuvent la paralléliser.
    fn render_document(&mut self, document: &DocModel) -> PortResult<Frame> {
        let frame = pixelity_core::compose_document(document);
        Ok(Frame {
            width: frame.width,
            height: frame.height,
            pixels: frame.pixels,
            revision: frame.revision,
            dirty: vec![Rect::from_size(frame.width, frame.height)],
            premultiplied: false,
        })
    }

    /// Diagnostic du renderer (M9).
    ///
    /// Méthode fournie par défaut pour rester rétrocompatible avec les
    /// adaptateurs existants : un renderer sans diagnostic détaillé est décrit
    /// comme CPU sans capacités déclarées. Le renderer GPU et le wrapper de
    /// repli la surchargent pour exposer le backend réel et les capacités.
    fn diagnostics(&self) -> RendererDiagnostics {
        RendererDiagnostics::cpu()
    }

    /// Vrai si l'adaptateur sait présenter un viewport sur une surface.
    fn supports_direct_presentation(&self) -> bool {
        false
    }

    /// Attache la cible de surface de présentation directe.
    ///
    /// Retourne `Ok(true)` si la surface est configurée et prête à présenter ;
    /// `Ok(false)` si l'adaptateur ne la prend pas en charge (l'appelant reste
    /// sur le chemin `render_viewport` avec readback). L'implémentation par
    /// défaut refuse proprement.
    fn attach_viewport_surface(
        &mut self,
        _target: Box<dyn ViewportSurfaceTarget>,
        _width: u32,
        _height: u32,
    ) -> PortResult<bool> {
        Ok(false)
    }

    /// Reconfigure la surface de présentation directe à une nouvelle taille.
    fn resize_viewport_surface(&mut self, _width: u32, _height: u32) -> PortResult<bool> {
        Ok(false)
    }

    /// Détache et libère la surface de présentation directe.
    fn detach_viewport_surface(&mut self) {}

    /// Vrai si une surface de présentation directe est actuellement attachée.
    fn has_viewport_surface(&self) -> bool {
        false
    }

    /// Compose la vue et la présente directement sur la surface attachée.
    ///
    /// Ne produit aucune copie de pixels. En cas d'échec transitoire ou
    /// d'absence de surface, retourne [`ViewportPresent::Fallback`] pour que
    /// l'appelant utilise le chemin `render_viewport`.
    fn present_viewport(
        &mut self,
        _document: &DocModel,
        _request: &RenderRequest,
    ) -> PortResult<ViewportPresent> {
        Ok(ViewportPresent::Fallback {
            reason: "surface_unsupported".to_string(),
        })
    }
}

/// Renderer neutre : renvoie une frame transparente.
///
/// Utilisé par les tests d'acteur et par les plateformes sans moteur de rendu
/// (web, macOS sans build natif) afin de ne jamais bloquer la session.
#[derive(Clone, Copy, Debug, Default)]
pub struct NullRenderer;

impl Renderer for NullRenderer {
    fn render_viewport(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
    ) -> PortResult<Frame> {
        let (width, height) = request.viewport.output_size();
        Ok(Frame {
            width,
            height,
            pixels: vec![0; width as usize * height as usize * 4],
            revision: document.revision,
            dirty: vec![Rect::from_size(width, height)],
            premultiplied: false,
        })
    }

    fn diagnostics(&self) -> RendererDiagnostics {
        RendererDiagnostics {
            active_backend: RendererBackend::Null,
            ..RendererDiagnostics::cpu()
        }
    }
}

/// Type de surface Android utilisable pour le chemin zéro-copie (M9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternalSurfaceKind {
    /// `SurfaceTexture` enregistrée via `TextureRegistry` Flutter.
    SurfaceTexture,
    /// `ImageReader` fournissant un `Image`/`HardwareBuffer` importable.
    ImageReader,
    /// `AHardwareBuffer`/`NativeWindow` externe (`VK_KHR_android_surface`).
    HardwareBuffer,
}

impl ExternalSurfaceKind {
    /// Libellé stable pour le diagnostic et le pont Dart/Kotlin.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SurfaceTexture => "surface_texture",
            Self::ImageReader => "image_reader",
            Self::HardwareBuffer => "hardware_buffer",
        }
    }
}

/// Descripteur d'une surface externe enregistrée côté plateforme.
///
/// Le chemin zéro-copie M9 (Android `SurfaceTexture`/`ImageReader` via
/// `TextureRegistry`, import Vulkan externe) transmet ce descripteur au moteur
/// GPU. Toute plateforme ou build sans support renvoie une erreur typée et
/// l'application reste sur le chemin de copie CPU/Flutter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalSurfaceDescriptor {
    /// Identifiant de texture Flutter (`TextureRegistry`).
    pub texture_id: i64,
    /// Largeur de la surface en pixels.
    pub width: u32,
    /// Hauteur de la surface en pixels.
    pub height: u32,
    /// Type de surface enregistrée.
    pub kind: ExternalSurfaceKind,
    /// Import Vulkan externe (`VK_ANDROID_external_memory_android_hardware_buffer`)
    /// déclaré disponible.
    pub vulkan_external_memory: bool,
}

/// Port de présentation zéro-copie du viewport (M9, Android d'abord).
///
/// L'implémentation complète (JNI/NDK + wgpu Vulkan externe) n'est pas
/// testable sur hôte : le plugin Kotlin/Dart et les capacités de
/// diagnostic sont livrés ici. Le CPU reste la vérité export/document.
pub trait ZeroCopySurface: Send {
    /// Décrit la surface enregistrée et ses capacités.
    fn descriptor(&self) -> ExternalSurfaceDescriptor;
    /// Attache la surface au moteur de rendu (import externe ou copie GPU).
    fn attach(&mut self) -> PortResult<()>;
    /// Présente la frame composée et demande la trame Flutter suivante.
    fn present(&mut self, frame_sequence: u64) -> PortResult<()>;
    /// Détache et libère la surface.
    fn detach(&mut self) -> PortResult<()>;
}

/// Profil ICC opaque.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IccProfile {
    /// Octets du profil.
    pub bytes: Vec<u8>,
}

/// Chargement et enregistrement de documents.
pub trait DocumentStore {
    /// Charge un document depuis une source opaque.
    fn load(&self, source: &str) -> PortResult<Document>;
    /// Enregistre un document vers une cible opaque.
    fn save(&self, document: &Document, target: &str) -> PortResult<()>;
}

/// Décodage et encodage d'images.
pub trait ImageCodec {
    /// Décode des octets.
    fn decode(&self, bytes: &[u8]) -> PortResult<DecodedImage>;
    /// Encode une image dans un format nommé.
    fn encode(&self, image: &DecodedImage, format: &str) -> PortResult<Vec<u8>>;
}

/// Gestion colorimétrique.
pub trait ColorEngine {
    /// Convertit une image vers un profil.
    fn transform(&self, image: &mut DecodedImage, profile: &IccProfile) -> PortResult<()>;
}

/// Inférence locale (super-résolution, segmentation).
pub trait MlEngine {
    /// Agrandit une image par un facteur entier.
    fn upscale(&self, image: &DecodedImage, factor: u8) -> PortResult<DecodedImage>;
}

/// Presse-papiers de la plateforme.
pub trait Clipboard {
    /// Lit une image, si présente.
    fn read_image(&self) -> Option<DecodedImage>;
    /// Écrit une image.
    fn write_image(&self, image: &DecodedImage);
}

/// Cache de vignettes.
pub trait ThumbnailStore {
    /// Enregistre la vignette PNG d'un document.
    fn put(&self, document_id: &str, png: &[u8]) -> PortResult<()>;
}

/// Journal d'autosave / reprise après crash (M6).
///
/// Implémenté par l'adaptateur `pixelity-io` (WAL à trames vérifiées par CRC) et
/// branché sur l'acteur de session. `record` est appelé après chaque lot de
/// commandes appliqué avec succès ; l'archive fournie est un instantané
/// complet et l'adaptateur décide de son encodage/persistance.
pub trait DocumentJournal: Send {
    /// Enregistre l'archive au numéro de génération donné.
    fn record(&mut self, generation: u64, archive: &SessionArchive) -> PortResult<()>;
}

/// Horloge injectable (tests déterministes).
pub trait Clock {
    /// Millisecondes monotones.
    fn now_ms(&self) -> u64;
}
