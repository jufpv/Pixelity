//! Cœur métier de Pixelity : domaine pur, sans OS, sans GPU, sans horloge.
//!
//! Ce crate ne connaît ni Flutter, ni le système de fichiers. Il décrit le
//! document, son arbre de calques, les tuiles, la composition déterministe,
//! l'historique, les valeurs de contrôles et les calculs qui peuvent être
//! testés sans interface.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod adjustment_descriptors;
pub mod adjustments;
pub mod auto_retouch;
pub mod blend;
pub mod color;
pub mod controls;
pub mod crop;
pub mod document;
pub mod effects;
pub mod error;
pub mod export;
pub mod geom;
pub mod geometry;
pub mod histogram;
pub mod layer;
pub mod math;
pub mod metrics;
pub mod paint;
pub mod pixel;
pub mod preview;
pub mod raster;
pub mod render;
pub mod retouch;
pub mod selection;
pub mod styles;
pub mod text;
pub mod tile;
pub mod tree;
pub mod undo;
pub mod vector;
mod warp_mesh;

pub use adjustments::{
    curve_eval, descriptor, AdjustmentDescriptor, AdjustmentOp, ControlDescriptor, ControlKind,
    CurveInterpolation, DESCRIPTORS,
};
pub use blend::{composite, BlendMode};
pub use color::{linear_to_srgb_u8, srgb_u8_to_linear, ColorProfile, LinRgba, Rgba8};
pub use controls::{ControlStore, ControlValue};
pub use crop::CropSpec;
pub use document::{Document, NewDocumentSpec, RecentDocument};
pub use error::CoreError;
pub use export::ExportSettings;
pub use geom::{Affine, Rect};
pub use geometry::{layer_frame_in, LayerFrame, ResolvedVector};
pub use histogram::Histogram;
pub use layer::{
    AdjustmentInfo, AppliedAdjustment, EffectInstance, HistoryEntry, Layer, LayerKind,
};
pub use metrics::{compare as compare_images, delta_e00, srgb_to_lab, ImageMetrics};
pub use paint::{BrushSettings, PaintStroke, PointerSample};
pub use pixel::{
    FloodFillRequest, PaintStrokeRequest, PixelResolver, PixelStrokeRequest, PixelStrokeSession,
    RasterWarpRequest, RetouchStrokeRequest,
};
pub use preview::Preview;
pub use render::{
    compose_document, compose_document_prepared, compose_document_with_assets, compose_tile,
    compose_tile_prepared, compose_tile_with_assets, prepare_effect_assets, resample_nearest,
    Frame, Viewport,
};
pub use styles::{
    Bevel, DropShadow, Glow, InnerShadow, LayerStyle, Satin, StrokePosition, StyleStroke,
};
pub use text::{
    TextAlign, TextCharacterRun, TextCharacterStyle, TextData, TextDirection, TextOrigin,
    TextOverflow, TextParagraphRun, TextParagraphStyle, TextRange,
};
pub use tile::{DirtyRegion, LruCache, Tile, TileGrid, TileId, TILE_BYTES, TILE_SIZE};
pub use tree::{ContentMap, DocModel, LayerContent, LayerNode, NodeId, NodeKind};
pub use undo::{DocHistory, Snapshot};
pub use vector::{
    BooleanOp, Fill, FillRule, GradientStop, LineCap, LineJoin, PathNode, PathStroke,
    ShapeGeometry, ShapeKind, Subpath, Vec2, VectorData, VectorPath,
};

/// Version du modèle de domaine sérialisable (format natif, M6).
pub const MODEL_VERSION: &str = "0.2";
