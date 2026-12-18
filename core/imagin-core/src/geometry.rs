//! Résolution géométrique unique des calques.
//!
//! Centralise le repère monde d'un calque (transformation propre + groupes
//! parents) et la résolution `shape`/`path` afin que rendu, bornes, booléens,
//! fusion, recadrage, export et pont FFI partagent exactement les mêmes règles.

use std::borrow::Cow;

use crate::geom::Affine;
use crate::geom::Rect;
use crate::layer::Layer;
use crate::vector::{FillRule, VectorData, VectorPath};

/// Repère d'un calque : passage local ↔ document, transformation du calque et
/// de ses groupes ancêtres comprise (même ordre que l'arbre de rendu).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerFrame {
    to_document: Affine,
    from_document: Option<Affine>,
}

impl LayerFrame {
    /// Repère identité.
    pub const IDENTITY: Self = Self {
        to_document: Affine::IDENTITY,
        from_document: Some(Affine::IDENTITY),
    };

    /// Construit un repère depuis la transformation local → document.
    pub fn from_affine(to_document: Affine) -> Self {
        Self {
            to_document,
            from_document: to_document.inverse(),
        }
    }

    /// Compose une transformation parente et une transformation locale.
    pub fn compose(parent: Self, local: Affine) -> Self {
        Self::from_affine(parent.to_document * local)
    }

    /// Transformation local → document.
    pub const fn to_document(&self) -> Affine {
        self.to_document
    }

    /// Transformation document → local, si elle est inversible.
    pub const fn from_document(&self) -> Option<Affine> {
        self.from_document
    }

    /// Vrai si le repère est l'identité.
    pub fn is_identity(&self) -> bool {
        self.to_document == Affine::IDENTITY
    }

    /// Transforme un tracé local vers le document.
    pub fn path_to_document(&self, path: &VectorPath) -> VectorPath {
        if self.is_identity() {
            path.clone()
        } else {
            path.transformed(self.to_document)
        }
    }

    /// Transforme un tracé document vers le repère local, si possible.
    pub fn path_from_document(&self, path: &VectorPath) -> Option<VectorPath> {
        let inverse = self.from_document?;
        if inverse == Affine::IDENTITY {
            Some(path.clone())
        } else {
            Some(path.transformed(inverse))
        }
    }
}

/// Frame monde d'un calque dans une liste plate ordonnée par profondeur.
pub fn layer_frame_in(layers: &[Layer], layer_id: &str) -> Option<LayerFrame> {
    let mut index = layers.iter().position(|layer| layer.id == layer_id)?;
    let mut frame = LayerFrame::from_affine(layers[index].transform);
    let mut depth = layers[index].depth;
    while depth > 0 {
        let parent = layers[..index]
            .iter()
            .rposition(|candidate| candidate.depth < depth)?;
        frame = LayerFrame::from_affine(layers[parent].transform * frame.to_document());
        depth = layers[parent].depth;
        index = parent;
    }
    Some(frame)
}

/// Vue résolue d'un calque vectoriel dans son repère monde.
#[derive(Clone, Debug)]
pub struct ResolvedVector<'a> {
    data: &'a VectorData,
    frame: LayerFrame,
}

impl<'a> ResolvedVector<'a> {
    /// Construit la vue résolue.
    pub const fn new(data: &'a VectorData, frame: LayerFrame) -> Self {
        Self { data, frame }
    }

    /// Données vectorielles locales.
    pub const fn data(&self) -> &'a VectorData {
        self.data
    }

    /// Repère local ↔ document.
    pub const fn frame(&self) -> LayerFrame {
        self.frame
    }

    /// Règle de remplissage du calque.
    pub const fn fill_rule(&self) -> FillRule {
        self.data.fill_rule
    }

    /// Tracé effectif en repère local (`path` s'il existe, sinon `shape`).
    pub fn effective_path(&self) -> Cow<'a, VectorPath> {
        self.data.effective_path()
    }

    /// Tracé effectif exprimé dans le repère document.
    pub fn path_in_document(&self) -> VectorPath {
        self.frame.path_to_document(self.effective_path().as_ref())
    }

    /// Ramène un tracé document dans le repère local du calque.
    pub fn path_from_document(&self, path: &VectorPath) -> Option<VectorPath> {
        self.frame.path_from_document(path)
    }

    /// Bornes d'encre locales (résolveur unique).
    pub fn ink_bounds(&self) -> Rect {
        self.data.ink_bounds()
    }

    /// Bornes d'encre dans le repère document.
    pub fn world_ink_bounds(&self) -> Rect {
        self.frame.to_document().transform_rect(self.ink_bounds())
    }
}
