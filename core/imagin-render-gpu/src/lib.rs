//! ImagIN — rendu GPU temps réel (wgpu), viewport interactif.
//!
//! Adaptateur GPU headless de M9 : il implémente le port
//! [`imagin_app::ports::Renderer`] au-dessus de `wgpu` (Vulkan, Metal, GLES en
//! repli, DX12) sans dépendre d'une surface de fenêtre.
//!
//! ## API d'intégration
//!
//! - **Constructeur** : [`GpuRenderer::new`] (options par défaut, tous les
//!   backends natifs) ou [`GpuRenderer::with_options`] avec [`GpuOptions`].
//!   Retourne [`GpuError`].
//! - **Indisponibilité GPU** : si aucun adaptateur n'est trouvé ou si la
//!   création du périphérique échoue, l'erreur est
//!   [`GpuError::NoAdapter`] / [`GpuError::DeviceRequest`] et
//!   [`GpuError::is_unavailable`] vaut `true`. L'intégrateur peut alors
//!   retomber sur `imagin_render_cpu::CpuRenderer` ou `NullRenderer`.
//!   Via le port `Renderer`, ces erreurs deviennent des `SessionError` de code
//!   `gpu_unavailable`.
//! - **Capacités** : [`GpuRenderer::capabilities`] expose le backend,
//!   l'adaptateur, la dimension maximale de texture, le format intermédiaire et
//!   les modes de fusion disponibles.
//! - **Format** : les entrées sont des `TileGrid` RGBA8 sRGB droits ; `Frame`
//!   contient du RGBA8 sRGB **non prémultiplié**, ligne par ligne, identique à
//!   la sortie CPU. La composition interne se fait en linéaire prémultiplié
//!   (`Rgba16Float` si l'adaptateur sait y rendre, sinon `Rgba8Unorm`).
//! - **Viewport** : [`imagin_core::Viewport`] (pan/zoom) et
//!   `DocModel::view` (recadrage/redressement) sont appliqués dans le shader
//!   de composition ; `dirty` est toujours renvoyé plein cadre (pas de
//!   composition incrémentale GPU à ce jalon).
//!
//! ## Périmètre GPU actuel
//!
//! Pris en charge : calques raster (contenu `TileGrid`), groupes traversants
//! non isolés, transformations affines, opacité, masques alpha, vue de
//! document, viewport/crop, mode Normal/Traversant, cache de textures par
//! `Arc<TileGrid>`.
//!
//! Non pris en charge (erreur typée [`GpuError`] `gpu_unsupported`, repli CPU
//! conseillé) : isolation de groupe (opacité < 1, masque ou fusion de groupe),
//! modes de fusion autres que Normal/Traversant, calques texte/vectoriels/
//! stylés/effets/réglages, profils colorimétriques non sRGB. Le cache de
//! pipelines ([`pipeline`]) est structuré pour ajouter des modes de fusion
//! sans changer les passes de rendu.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod error;
mod pipeline;
mod renderer;
mod shaders;
mod texture;

pub use error::GpuError;
pub use renderer::{GpuCapabilities, GpuOptions, GpuRenderer};

/// Réexport de `wgpu` pour construire [`GpuOptions`] sans dépendance directe.
pub use wgpu;

/// Rôle de l'adaptateur, utile aux tests d'architecture et aux diagnostics.
pub const ROLE: &str = "rendu temps réel wgpu";

/// Version du contrat d'adaptateur.
pub const ADAPTER_VERSION: u32 = 2;
