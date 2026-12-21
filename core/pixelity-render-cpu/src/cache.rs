//! Cache LRU des tuiles composées.
//!
//! Le cache est indexé par `(révision, tuile)`. Un changement de révision peut
//! conserver les tuiles **hors zones sales** : le renderer fait avancer la
//! révision (`sync_revision`) puis n'invalide que les rectangles touchés par
//! les commandes (`invalidate_rect`). Sans zone sale fournie, le renderer
//! repart d'un cache vide par prudence. Le budget est exprimé en octets (une
//! tuile composée = 256 Kio).
//!
//! ## Budget mémoire
//!
//! [`DEFAULT_CACHE_BUDGET`] vaut **256 Mio**, soit environ **1 024 tuiles
//! composées** de 256 × 256 px RGBA8. Ce budget est indépendant de la taille du
//! document : un canevas 12 MP ne demande que 192 tuiles 1:1 (~48 Mio), une vue
//! zoomée n'en demande que quelques-unes.
//!
//! ## Tuiles transparentes
//!
//! Une tuile composée entièrement transparente n'est **pas** matérialisée :
//! seul son identifiant est mémorisé (ensemble `empty`). Cela évite d'allouer
//! 256 Kio par tuile vide, de consommer le budget LRU et de recomposer ces
//! tuiles à chaque image. L'ensemble est versionné et invalidé exactement comme
//! les tuiles composées.

use std::collections::HashSet;

use pixelity_core::{LruCache, Rect, Tile, TileId, TILE_BYTES};

/// Budget par défaut du cache de tuiles composées (256 Mio, soit ~1 024 tuiles).
pub const DEFAULT_CACHE_BUDGET: usize = 256 * 1024 * 1024;

/// Cache de tuiles composées, borné et versionné.
#[derive(Debug)]
pub struct TileCache {
    inner: LruCache<TileId, Tile>,
    /// Tuiles connues transparentes pour la révision courante (sans pixels).
    empty: HashSet<TileId>,
    revision: Option<u64>,
    hits: u64,
    misses: u64,
}

impl Default for TileCache {
    fn default() -> Self {
        Self::new(DEFAULT_CACHE_BUDGET)
    }
}

impl TileCache {
    /// Cache vide avec un budget d'octets.
    pub fn new(budget: usize) -> Self {
        Self {
            inner: LruCache::new(budget, |_| TILE_BYTES),
            empty: HashSet::new(),
            revision: None,
            hits: 0,
            misses: 0,
        }
    }

    /// Budget courant.
    pub fn budget(&self) -> usize {
        self.inner.budget()
    }

    /// Octets utilisés par les tuiles composées (les tuiles vides ne comptent
    /// pas).
    pub fn used(&self) -> usize {
        self.inner.used()
    }

    /// Nombre de tuiles composées en cache.
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Vrai si aucune tuile composée n'est en cache (des tuiles vides peuvent
    /// être mémorisées sans occuper de budget).
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Nombre de tuiles mémorisées comme transparentes.
    pub fn empty_len(&self) -> usize {
        self.empty.len()
    }

    /// Nombre de lectures réussies depuis la dernière remise à zéro.
    pub fn hits(&self) -> u64 {
        self.hits
    }

    /// Nombre de lectures manquées depuis la dernière remise à zéro.
    pub fn misses(&self) -> u64 {
        self.misses
    }

    /// Remet les compteurs de statistiques à zéro.
    pub fn reset_stats(&mut self) {
        self.hits = 0;
        self.misses = 0;
    }

    /// Révision courante du cache.
    pub fn revision(&self) -> Option<u64> {
        self.revision
    }

    /// Vide le cache et fixe la révision.
    pub fn reset(&mut self, revision: u64) {
        self.inner.clear();
        self.empty.clear();
        self.revision = Some(revision);
    }

    /// Fait avancer la révision **sans vider le cache**.
    ///
    /// L'appelant doit invalider les zones réellement modifiées via
    /// [`TileCache::invalidate_rect`] ; utiliser [`TileCache::reset`] pour un
    /// nouveau document ou un changement global sans dirty-rect fiable.
    pub fn sync_revision(&mut self, revision: u64) {
        self.revision = Some(revision);
    }

    /// Lit une tuile si elle est en cache pour la révision donnée.
    pub fn get(&mut self, revision: u64, id: TileId) -> Option<&Tile> {
        if self.revision != Some(revision) {
            return None;
        }
        let value = self.inner.get(&id);
        if value.is_some() {
            self.hits += 1;
        } else {
            self.misses += 1;
        }
        value
    }

    /// Lit une tuile sans modifier son âge (diagnostic, échantillonnage).
    pub fn peek(&self, revision: u64, id: TileId) -> Option<&Tile> {
        if self.revision != Some(revision) {
            return None;
        }
        self.inner.peek(&id)
    }

    /// Vrai si la tuile est connue transparente pour la révision donnée.
    pub fn is_known_empty(&self, revision: u64, id: TileId) -> bool {
        self.revision == Some(revision) && self.empty.contains(&id)
    }

    /// Insère une tuile composée.
    pub fn insert(&mut self, revision: u64, id: TileId, tile: Tile) {
        if self.revision != Some(revision) {
            self.reset(revision);
        }
        self.empty.remove(&id);
        self.inner.insert(id, tile);
    }

    /// Mémorise une tuile transparente sans matérialiser ses pixels.
    pub fn mark_empty(&mut self, revision: u64, id: TileId) {
        if self.revision != Some(revision) {
            self.reset(revision);
        }
        self.inner.remove(&id);
        self.empty.insert(id);
    }

    /// Oublie une tuile composée ou vide.
    pub fn remove(&mut self, id: TileId) {
        self.inner.remove(&id);
        self.empty.remove(&id);
    }

    /// Retire les tuiles touchées par un rectangle du document.
    ///
    /// Le coût est proportionnel au nombre de tuiles en cache, pas à la
    /// surface du rectangle : un dirty-rect couvrant 12 MP reste bon marché.
    pub fn invalidate_rect(&mut self, rect: Rect) {
        if rect.is_empty() {
            return;
        }
        let mut keys = Vec::new();
        self.inner.for_each_key(|key| {
            if key.rect().intersects(&rect) {
                keys.push(*key);
            }
        });
        for key in keys {
            self.inner.remove(&key);
        }
        self.empty.retain(|key| !key.rect().intersects(&rect));
    }

    /// Tuiles composées présentes, pour les diagnostics.
    pub fn keys(&self) -> Vec<TileId> {
        let mut keys = Vec::new();
        self.inner.for_each_key(|key| keys.push(*key));
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelity_core::Rgba8;

    #[test]
    fn tuiles_vides_memoisees_sans_budget() {
        let mut cache = TileCache::new(DEFAULT_CACHE_BUDGET);
        cache.sync_revision(1);
        cache.mark_empty(1, TileId::new(0, 0));
        cache.mark_empty(1, TileId::new(1, 0));
        assert!(cache.is_known_empty(1, TileId::new(0, 0)));
        assert_eq!(cache.empty_len(), 2);
        assert_eq!(cache.used(), 0);
        assert!(cache.is_empty());
        // Une autre révision ne voit pas les mémorisations.
        assert!(!cache.is_known_empty(2, TileId::new(0, 0)));
        cache.reset(2);
        assert_eq!(cache.empty_len(), 0);
    }

    #[test]
    fn invalidation_retire_les_tuiles_vides() {
        let mut cache = TileCache::new(DEFAULT_CACHE_BUDGET);
        cache.sync_revision(1);
        cache.mark_empty(1, TileId::new(0, 0));
        cache.mark_empty(1, TileId::new(1, 0));
        cache.invalidate_rect(Rect::new(0, 0, 1, 1));
        assert!(!cache.is_known_empty(1, TileId::new(0, 0)));
        assert!(cache.is_known_empty(1, TileId::new(1, 0)));
        cache.remove(TileId::new(1, 0));
        assert_eq!(cache.empty_len(), 0);
    }

    #[test]
    fn budget_borne_et_eviction() {
        let budget = TILE_BYTES * 2;
        let mut cache = TileCache::new(budget);
        cache.sync_revision(1);
        for x in 0..4 {
            cache.insert(1, TileId::new(x, 0), Tile::filled(Rgba8::WHITE));
        }
        assert!(cache.len() <= 2);
        assert!(cache.used() <= budget);
        assert!(cache.used() <= cache.budget());
        // Une tuile vide n'évince pas les tuiles composées.
        cache.mark_empty(1, TileId::new(0, 1));
        assert!(cache.len() <= 2);
    }

    #[test]
    fn invalidation_couvre_les_tuiles_a_cheval() {
        let mut cache = TileCache::new(DEFAULT_CACHE_BUDGET);
        cache.sync_revision(1);
        for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1), (2, 0)] {
            cache.insert(1, TileId::new(x, y), Tile::filled(Rgba8::WHITE));
        }
        // Un rectangle sur la couture (255, 255) touche les quatre tuiles du
        // coin, mais pas la colonne 2.
        cache.invalidate_rect(Rect::new(255, 255, 2, 2));
        assert!(cache.peek(1, TileId::new(0, 0)).is_none());
        assert!(cache.peek(1, TileId::new(1, 0)).is_none());
        assert!(cache.peek(1, TileId::new(0, 1)).is_none());
        assert!(cache.peek(1, TileId::new(1, 1)).is_none());
        assert!(cache.peek(1, TileId::new(2, 0)).is_some());
    }

    #[test]
    fn invalidation_d_un_rectangle_hors_bornes_reste_bornee() {
        let mut cache = TileCache::new(DEFAULT_CACHE_BUDGET);
        cache.sync_revision(1);
        cache.insert(1, TileId::new(0, 0), Tile::filled(Rgba8::WHITE));
        cache.mark_empty(1, TileId::new(1, 1));
        // Le coût suit le nombre de tuiles mémorisées, pas la surface.
        cache.invalidate_rect(Rect::new(0, 0, i32::MAX, i32::MAX));
        assert!(cache.is_empty());
        assert_eq!(cache.empty_len(), 0);
    }

    #[test]
    fn les_statistiques_comptent_les_acces() {
        let mut cache = TileCache::new(DEFAULT_CACHE_BUDGET);
        cache.sync_revision(1);
        cache.insert(1, TileId::new(0, 0), Tile::filled(Rgba8::WHITE));
        assert!(cache.get(1, TileId::new(0, 0)).is_some());
        assert!(cache.get(1, TileId::new(9, 9)).is_none());
        assert_eq!((cache.hits(), cache.misses()), (1, 1));
        cache.reset_stats();
        assert_eq!((cache.hits(), cache.misses()), (0, 0));
    }
}
