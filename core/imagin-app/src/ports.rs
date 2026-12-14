//! Ports de l'architecture hexagonale.
//!
//! M2 fige les traits ; les adaptateurs concrets (codecs, ICC, rendu, ML)
//! arrivent aux jalons M3 à M8. Aucun de ces traits ne dépend d'un système ou
//! d'une bibliothèque tierce : ils décrivent le besoin du domaine.

use imagin_core::{DocModel, Document, Rect, Viewport};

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
    /// Pixels RGBA8 sRGB non prémultipliés.
    pub pixels: Vec<u8>,
    /// Révision du document composé.
    pub revision: u64,
    /// Régions modifiées depuis la frame précédente (coordonnées écran).
    pub dirty: Vec<Rect>,
}

/// Demande de rendu d'un viewport.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderRequest {
    /// Fenêtre du document et taille de sortie.
    pub viewport: Viewport,
    /// Zones du document modifiées depuis la dernière frame.
    pub dirty: Vec<Rect>,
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

    /// Compose le document entier à l'échelle 1:1 (export, goldens).
    ///
    /// L'implémentation par défaut est séquentielle et suffit aux cas hors
    /// performance ; les adaptateurs peuvent la paralléliser.
    fn render_document(&mut self, document: &DocModel) -> PortResult<Frame> {
        let frame = imagin_core::compose_document(document);
        Ok(Frame {
            width: frame.width,
            height: frame.height,
            pixels: frame.pixels,
            revision: frame.revision,
            dirty: vec![Rect::from_size(frame.width, frame.height)],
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
        })
    }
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
/// Implémenté par l'adaptateur `imagin-io` (WAL à trames vérifiées par CRC) et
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
