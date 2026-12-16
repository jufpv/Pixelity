//! ImagIN — rendu GPU temps réel (wgpu), viewport interactif.
//!
//! Adaptateur GPU de M9 : il implémente le port
//! [`imagin_app::ports::Renderer`] au-dessus de `wgpu` (Vulkan, Metal, GLES en
//! repli, DX12). Le rendu headless (readback) reste le chemin par défaut ; une
//! surface de présentation optionnelle permet la présentation zéro-copie
//! Android sans lecture CPU des pixels.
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
//!   les modes de fusion disponibles (les 27 du catalogue).
//! - **Format** : les entrées sont des `TileGrid` RGBA8 sRGB droits ; `Frame`
//!   contient du RGBA8 sRGB **non prémultiplié**, ligne par ligne, identique à
//!   la sortie CPU. La composition interne se fait en linéaire prémultiplié
//!   (`Rgba16Float` si l'adaptateur sait y rendre, sinon `Rgba8Unorm`).
//! - **Viewport** : [`imagin_core::Viewport`] (pan/zoom) et
//!   `DocModel::view` (recadrage/redressement) sont appliqués dans le shader
//!   de composition ; `dirty` est toujours renvoyé plein cadre (pas de
//!   composition incrémentale GPU à ce jalon).
//! - **Canevas résident et mipmaps** : [`GpuRenderer::render_viewport_cached`]
//!   compose le document une fois à sa résolution dans une texture linéaire
//!   prémultipliée résidente avec chaîne de mipmaps GPU, puis sert les frames
//!   suivantes (pan/zoom/rotation, [`DisplayOptions`]) en une seule passe
//!   d'affichage : filtrage nearest/bilinéaire/trilinéaire ([`DisplayFilter`])
//!   et damier de transparence optionnel. Le port `Renderer::render_viewport`
//!   passe par ce chemin ; `render_document`, `try_render_viewport` et
//!   l'export restent sur le chemin composition/readback historique.
//!   Un changement de contenu, de révision, de vue, de profil ou une zone sale
//!   reconstruit le canevas et toute sa chaîne de mips ; les compteurs
//!   `canvas_cache_builds`, `canvas_cache_hits`, `canvas_mip_updates` et
//!   `canvas_cache_drops` exposent le diagnostic.
//!
//! ## Prépass statique et fluidité des déplacements
//!
//! Les calques texte, vectoriels, stylés et à effets non destructifs réutilisent
//! la préparation CPU de `imagin_render_cpu::CpuAssetCache` : chaque grille
//! finale est rastérisée/prépassée **une seule fois** puis uploadée comme
//! texture GPU. Une translation, une rotation, un changement d'opacité, de
//! masque, de fusion ou d'ordre ne modifie que les uniformes de la frame ;
//! aucune recomposition CPU plein cadre n'a lieu pendant le mouvement. Les
//! réglages ponctuels utilisent une LUT 3D calculée une fois par opérateur
//! (`AdjustmentOp::apply_pixel`) et mise en cache.
//!
//! ## Périmètre GPU actuel
//!
//! Pris en charge : calques raster, texte, vectoriels, stylés et à effets,
//! groupes isolés (opacité, masque, mode de fusion), les 27 modes de fusion
//! (séparables et HSL), calques de réglage ponctuels (`exposure`,
//! `whiteBalance`, `levels`, `curves`, `hsl`, `vibrance`, `colorBalance`
//! / Étalonnage, `channelMixer`, `monochrome`, `colorReplace`, `invert` RVB),
//! transformations affines, opacité, masques alpha, vue de document,
//! viewport/crop et cache de textures par `Arc<TileGrid>`.
//!
//! Non pris en charge (erreur typée [`GpuError`] `gpu_unsupported`, repli CPU
//! conseillé), documentés précisément :
//!
//! - **profils colorimétriques non sRGB** (`UnsupportedProfile`) : les shaders
//!   composent en linéaire sRGB ;
//! - **masque racine** (`UnsupportedFeature { feature: "root-mask" }`) ;
//! - **réglages spatiaux** (`feature: "adjustment-spatial"`) : clarté/texture,
//!   netteté, débruitage, débanding, super-résolution locale — ils nécessitent
//!   un voisinage de pixels (halo) et ne sont pas encore exprimés en shaders ;
//! - **inversion du canal alpha** (`feature: "adjustment-alpha"`) : la LUT 3D
//!   ne transporte que la couleur droite, l'alpha est préservé par contrat ;
//! - **dirty-rect / composition incrémentale GPU** : le readback est plein
//!   cadre à chaque frame, la fluidité vient du fait que seuls des quads
//!   plein écran GPU sont rejoués (aucune rasterisation ni prépass CPU). Une
//!   zone sale non vide reconstruit tout le canevas résident et régénère la
//!   chaîne complète de mips (pas encore de mise à jour partielle par région
//!   de mip). Les documents dépassant 4096² pixels ou la dimension maximale
//!   de texture retombent sur le chemin historique sans canevas résident.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod canvas_cache;
mod error;
mod lut;
mod pipeline;
mod renderer;
mod shaders;
mod surface;
mod texture;

pub use canvas_cache::{DisplayFilter, DisplayOptions};
pub use error::GpuError;
pub use renderer::{GpuCapabilities, GpuOptions, GpuRenderer};
pub use surface::{GpuViewportSurfaceTarget, ViewportSurfaceProvider};

/// Réexport de `wgpu` pour construire [`GpuOptions`] sans dépendance directe.
pub use wgpu;

/// Rôle de l'adaptateur, utile aux tests d'architecture et aux diagnostics.
pub const ROLE: &str = "rendu temps réel wgpu";

/// Version du contrat d'adaptateur.
pub const ADAPTER_VERSION: u32 = 2;
