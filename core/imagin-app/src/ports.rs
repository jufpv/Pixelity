//! Ports de l'architecture hexagonale.
//!
//! M2 fige les traits ; les adaptateurs concrets (codecs, ICC, rendu, ML)
//! arrivent aux jalons M3 à M8. Aucun de ces traits ne dépend d'un système ou
//! d'une bibliothèque tierce : ils décrivent le besoin du domaine.

use crate::session::SessionError;
use imagin_core::Document;

/// Résultat d'un port.
pub type PortResult<T> = Result<T, SessionError>;

/// Rectangle en pixels du document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    /// Abscisse.
    pub x: u32,
    /// Ordonnée.
    pub y: u32,
    /// Largeur.
    pub width: u32,
    /// Hauteur.
    pub height: u32,
}

/// Image décodée, en RGBA 8 bits prémultiplié (M2) ou linéaire f32 (M5).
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
    /// Largeur.
    pub width: u32,
    /// Hauteur.
    pub height: u32,
    /// Pixels RGBA.
    pub pixels: Vec<u8>,
    /// Régions modifiées depuis la frame précédente.
    pub dirty: Vec<Rect>,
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

/// Rendu de composition.
pub trait Renderer {
    /// Compose le document pour le viewport demandé.
    fn render(&self, document: &Document, viewport: Rect) -> PortResult<Frame>;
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

/// Horloge injectable (tests déterministes).
pub trait Clock {
    /// Millisecondes monotones.
    fn now_ms(&self) -> u64;
}
