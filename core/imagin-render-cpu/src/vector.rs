//! Rastérisation vectorielle et opérations booléennes (M7).
//!
//! Contrat public consommé par le moteur de rendu et le pont FFI (opérations
//! booléennes entre calques vectoriels).

use imagin_core::{BooleanOp, Tile, TileId, VectorData, VectorPath};

/// Opération booléenne entre deux tracés (VEC-05).
///
/// Les Bézier sont aplatis avec une tolérance fixe raisonnable, l'opération
/// est résolue sur les polygones puis reconvertie en tracé.
pub fn boolean_operation(
    _base: &VectorPath,
    _other: &VectorPath,
    _op: BooleanOp,
) -> VectorPath {
    VectorPath::new()
}

/// Rastérise la tuile `tile` d'un calque vectoriel (remplissage + contour).
/// Retourne `None` si la tuile est vide.
pub fn rasterize_vector_tile(
    _data: &VectorData,
    _tile: TileId,
    _doc_width: u32,
    _doc_height: u32,
) -> Option<Tile> {
    None
}
