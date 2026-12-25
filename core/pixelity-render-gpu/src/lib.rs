//! Pixelity — rendu GPU temps réel (wgpu), viewport interactif.
//!
//! Adaptateur GPU de M9 : il implémente le port
//! [`pixelity_app::ports::Renderer`] au-dessus de `wgpu` (Vulkan, Metal, GLES en
//! repli, DX12). Le rendu headless (readback) reste le chemin par défaut côté
//! hôte (tests, macOS, export) ; sur Android, une surface de présentation
//! optionnelle porte la présentation zéro-copie sans lecture CPU des pixels,
//! utilisée strictement en mode strict (aucun repli CPU/readback).
//!
//! ## API d'intégration
//!
//! - **Constructeur** : [`GpuRenderer::new`] (options par défaut, tous les
//!   backends natifs) ou [`GpuRenderer::with_options`] avec [`GpuOptions`].
//!   Retourne [`GpuError`].
//! - **Indisponibilité GPU** : si aucun adaptateur n'est trouvé ou si la
//!   création du périphérique échoue, l'erreur est
//!   [`GpuError::NoAdapter`] / [`GpuError::DeviceRequest`] et
//!   [`GpuError::is_unavailable`] vaut `true`. Côté hôte, l'intégrateur peut
//!   alors retomber sur `pixelity_render_cpu::CpuRenderer` ou `NullRenderer` ;
//!   sur Android en mode strict zéro-copie, le repli CPU est interdit et
//!   l'erreur typée remonte jusqu'à l'interface. Via le port `Renderer`, ces
//!   erreurs deviennent des `SessionError` de code `gpu_unavailable`.
//! - **Capacités** : [`GpuRenderer::capabilities`] expose le backend,
//!   l'adaptateur, la dimension maximale de texture, le format intermédiaire et
//!   les modes de fusion disponibles (les 27 du catalogue).
//! - **Format** : les entrées sont des `TileGrid` RGBA8 sRGB droits ; `Frame`
//!   contient du RGBA8 sRGB **non prémultiplié**, ligne par ligne, identique à
//!   la sortie CPU. La composition interne se fait en linéaire prémultiplié
//!   (`Rgba16Float` si l'adaptateur sait y rendre, sinon `Rgba8Unorm`).
//! - **Viewport** : [`pixelity_core::Viewport`] (pan/zoom) et
//!   `DocModel::view` (recadrage/redressement) sont appliqués dans le shader
//!   de composition.
//! - **Canevas résident et mipmaps** : [`GpuRenderer::render_viewport_cached`]
//!   compose le document une fois à sa résolution dans une texture linéaire
//!   prémultipliée résidente avec chaîne de mipmaps GPU, puis sert les frames
//!   suivantes (pan/zoom/rotation, [`DisplayOptions`]) en une seule passe
//!   d'affichage : filtrage nearest/bilinéaire/trilinéaire ([`DisplayFilter`])
//!   et damier de transparence optionnel. Les changements de caméra sans
//!   dirty-rect passent par ce chemin ; `render_document`, `try_render_viewport`
//!   et l'export restent sur le chemin composition/readback historique.
//! - **Cache incrémental** : checkpoints de préfixe/suffixe bornés en mémoire
//!   (LRU), comparaison structurelle par pointeurs `Arc` et uniformes,
//!   grille de chunks alignée sur [`CACHE_CHUNK_SIZE`] (512 px) et mises à
//!   jour scissorées des seuls chunks sales quand le contexte et la frame
//!   précédente sont réutilisables. Le readback reste plein cadre.
//! - **Présentation directe** : [`GpuRenderer::render_viewport_cached`] peut
//!   être présenté sur une `wgpu::Surface` Android zéro-copie via
//!   `present_viewport` (sans readback) ; le chemin headless reste le repli
//!   côté hôte uniquement. Sur Android strict, une erreur GPU reste typée et
//!   le renderer GPU conservé (aucun repli CPU). Les frames de composition
//!   directe Legacy affichent la cible composée via le pipeline d'affichage
//!   partagé (damier de transparence compris) et les documents vides/transparents
//!   via un pipeline de damier dédié ; une panique de construction du canevas
//!   résident bascule sur cette composition directe Legacy.
//!
//! ## Prépass statique et fluidité des déplacements
//!
//! Les calques texte, vectoriels, stylés et à effets non destructifs réutilisent
//! la préparation CPU de `pixelity_render_cpu::CpuAssetCache` : chaque grille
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
//! groupes isolés (opacité, masque, mode de fusion), calques écrêtés
//! (`clipping`, grappes écrêtées sur l'alpha du calque de base), les 27 modes
//! de fusion (séparables et HSL), calques de réglage ponctuels (`exposure`,
//! `whiteBalance`, `levels`, `curves`, `hsl`, `vibrance`, `colorBalance`
//! / Étalonnage, `channelMixer`, `monochrome`, `colorReplace`, `invert` RVB),
//! transformations affines, opacité, masques alpha, vue de document,
//! viewport/crop et cache résident de textures par nœud/slot avec mises à jour
//! incrémentales par tuiles 256×256.
//!
//! Non pris en charge (erreur typée [`GpuError`] `gpu_unsupported` ; repli CPU
//! possible côté hôte, interdit en mode strict Android), documentés précisément :
//!
//! - **profils colorimétriques non sRGB** (`UnsupportedProfile`) : les shaders
//!   composent en linéaire sRGB ;
//! - **masque racine** (`UnsupportedFeature { feature: "root-mask" }`) ;
//! - **réglages spatiaux** (`feature: "adjustment-spatial"`) : clarté/texture,
//!   netteté, débruitage, débanding, super-résolution locale — ils nécessitent
//!   un voisinage de pixels (halo) et ne sont pas encore exprimés en shaders ;
//! - **inversion du canal alpha** (`feature: "adjustment-alpha"`) : la LUT 3D
//!   ne transporte que la couleur droite, l'alpha est préservé par contrat.
//!
//! Le readback reste plein cadre ; la composition incrémentale évite les
//! passes de composition et de résolution hors des chunks sales. Une zone sale
//! met à jour le canevas résident par chunks et ne régénère que les niveaux de
//! mips réellement échantillonnés par l'affichage courant ; les niveaux plus
//! profonds restent marqués sales et sont rattrapés paresseusement lors d'un
//! zoom arrière ou d'un changement de filtre. Les documents dépassant 4096²
//! pixels (ou la dimension maximale de l'adaptateur) retombent sur le chemin
//! historique sans canevas ; en présentation surface, cette voie Legacy
//! compose directement dans la surface et affiche le résultat via le pipeline
//! d'affichage avec damier.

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
pub use renderer::{GpuCapabilities, GpuOptions, GpuRenderer, CACHE_CHUNK_SIZE};
pub use surface::{GpuViewportSurfaceTarget, ViewportSurfaceProvider};

/// Réexport de `wgpu` pour construire [`GpuOptions`] sans dépendance directe.
pub use wgpu;

/// Rôle de l'adaptateur, utile aux tests d'architecture et aux diagnostics.
pub const ROLE: &str = "rendu temps réel wgpu";

/// Version du contrat d'adaptateur.
pub const ADAPTER_VERSION: u32 = 2;
