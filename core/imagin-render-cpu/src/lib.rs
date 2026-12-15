//! ImagIN — rendu CPU déterministe (référence, viewport, goldens, export).
//!
//! L'adaptateur implémente le port [`imagin_app::ports::Renderer`] au-dessus du
//! compositeur pur de `imagin_core::render` :
//!
//! - composition **parallèle par tuile** (`rayon`) — le résultat est identique
//!   au rendu séquentiel, tuile par tuile, sans accumulation flottante ;
//! - **cache LRU** des tuiles composées, borné par un budget d'octets
//!   (`256 Mio` par défaut, soit ~1 024 tuiles de 256 Kio) ; les tuiles
//!   transparentes ne sont mémorisées que par leur identifiant ;
//! - **dirty-rect** : seules les tuiles touchées par une commande sont
//!   recomposées ;
//! - **viewport** : rééchantillonnage parallèle au plus proche voisin des
//!   tuiles composées, borné par la taille de sortie.
//!
//! La vérité colorimétrique reste dans `imagin-core` ; ce crate n'ajoute que
//! l'ordonnancement et la mémoire.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod cache;
pub mod fonts;
pub mod renderer;
pub mod styles;
pub mod text;
pub mod vector;

pub use cache::{TileCache, DEFAULT_CACHE_BUDGET};
pub use renderer::{CpuRenderer, RenderStats};
pub use styles::apply_styles_to_grid;
pub use text::{
    bundled_font_count, rasterize_text_tile, text_bounds, text_to_path, FontRegistry, TextError,
};
pub use vector::{boolean_operation, rasterize_vector_tile};

/// Rôle de l'adaptateur, utile aux tests d'architecture et aux diagnostics.
pub const ROLE: &str = "rendu de référence déterministe";

/// Version du contrat d'adaptateur.
pub const ADAPTER_VERSION: u32 = 2;
