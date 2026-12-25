//! Composition CPU déterministe par tuile.
//!
//! Le rendu est une fonction pure `DocModel × TileId → Tile` : aucun état, pas
//! d'horloge, pas de parallélisme. `pixelity-render-cpu` parallélise les tuiles
//! avec `rayon` et met les résultats en cache ; les goldens appellent
//! directement [`compose_document`].
//!
//! ## Ordre et formules
//!
//! - L'arbre est parcouru **du bas vers le haut** (les enfants d'un groupe sont
//!   stockés du haut vers le bas comme dans le panneau).
//! - Un groupe est composé **isolément** dès qu'il porte une opacité, un
//!   masque ou un mode de fusion autre que `Normal`/`Traversant` ; sinon ses
//!   enfants sont composés directement sur le fond (source-over associatif).
//! - Chaque calque applique, dans cet ordre : masque, opacité, mode de fusion.
//! - Le résultat est converti en sRGB 8 bits **non prémultiplié** ; une tuile
//!   entièrement transparente n'est pas matérialisée.
//!
//! La géométrie M4 applique d'abord la vue du document (recadrage et
//! redressement), puis la transformation du calque. Une transformation
//! combinée qui reste une translation entière conserve l'échantillonnage exact
//! au pixel (comportement M3) ; toute autre transformation (échelle, rotation,
//! miroir, translation fractionnaire) passe par un **échantillonnage
//! bilinéaire** en linéaire prémultiplié. Les masques suivent la même
//! transformation que le calque ; les masques de groupe sont lus aux
//! coordonnées source.
//!
//! ## Masques vectoriels
//!
//! Pour un calque non-Fill, `vector_mask` est rastérisé par l'adaptateur en
//! une grille de couverture locale (tracé rempli, alpha anti-aliasé en canal
//! rouge) transmise via [`EffectTileSource::masks`]. Il s'applique avec les
//! mêmes paramètres que le masque bitmap (`mask_density`, `mask_feather`,
//! `mask_inverted`, `mask_disabled`). Si le calque porte aussi un masque
//! bitmap, les deux couvertures brutes sont **multipliées** avant l'application
//! des paramètres PSD. Un calque `Fill` conserve son comportement : son
//! `vector_mask` est sa forme, pas un masque séparé.
//!
//! ## Profil colorimétrique (M5)
//!
//! Les tuiles stockent toujours des `Rgba8` dans le profil du document
//! (`DocModel::profile`). Chaque échantillon est interprété via
//! [`Rgba8::to_linear_premultiplied_in`] vers l'espace de travail linéaire
//! sRGB D65, y compris dans `sample_bilinear` (les quatre coins sont convertis
//! avant l'interpolation). La composition (fusions, réglages) se fait dans cet
//! espace, et la sortie de la tuile reste encodée en sRGB via
//! [`Rgba8::from_linear_premultiplied`] pour l'affichage. Pour
//! `ColorProfile::Srgb`, la conversion est l'identité historique : les goldens
//! M3/M4 restent bit à bit identiques.
//!
//! ## Calques de réglage (M5)
//!
//! Un nœud [`NodeKind::Adjustment`] dont l'opérateur est présent et non
//! neutre ([`crate::adjustments::AdjustmentOp`]) s'applique au tampon
//! `LinRgba` déjà accumulé par les calques situés **en dessous** (parcours
//! bas → haut) : dans la tuile courante, `op.apply_buffer` est évalué sur une
//! copie du tampon, puis chaque pixel est mélangé de l'original vers l'ajusté
//! selon `facteur = opacité × masque`.
//!
//! La formule retenue est la suivante, pour un pixel d'alpha `a > 0` :
//!
//! - en mode `Normal` (ou `PassThrough`), mélange linéaire prémultiplié
//!   `out = original + (ajusté − original) × facteur`, l'alpha de sortie
//!   restant exactement celui de l'original ; exception : si l'opérateur
//!   modifie lui-même l'alpha (`invert` canal `Alpha`), le mélange porte aussi
//!   sur l'alpha et la cible prémultipliée est celle de l'ajusté ;
//! - pour les autres modes, la fonction de fusion `B` est appliquée aux
//!   couleurs **droites** linéaires (`B(original/a, ajusté/a)`), puis le
//!   résultat est prémultiplié par l'alpha de sortie et mélangé à l'original
//!   selon le même facteur (alpha d'origine conservé, sauf opérateur qui
//!   modifie l'alpha, où l'alpha cible est celui de l'ajusté).
//!
//! Les pixels d'alpha nul restent strictement transparents : un calque de
//! réglage seul (ou appliqué à une zone vide) ne crée donc jamais de pixel.
//! Un opérateur absent ou neutre ne modifie rien et n'alloue pas de copie du
//! tampon, ce qui préserve le chemin chaud M3/M4. Le masque du calque de
//! réglage est lu dans l'espace local du calque (transformation et vue
//! comprises), avec le même échantillonnage exact/bilinéaire que les masques
//! raster.
//!
//! Les opérations spatiales (`clarity`, `sharpen`, `denoise`, `deband`,
//! `superResolution` local) utilisent le contrat [`AdjustmentOp::tile_halo`] :
//! les calques situés en dessous sont recomposés sur un tampon étendu du halo
//! (borné au canevas), l'opérateur est évalué par
//! [`AdjustmentOp::apply_buffer_at`] à l'origine document du tampon étendu,
//! puis l'intérieur de la tuile est mélangé dans le tampon accumulé. Le rendu
//! multi-tuiles est ainsi identique au plein buffer, y compris le tramage
//! TPDF global de `deband` ; les opérations ponctuelles ou neutres gardent le
//! chemin direct sans tampon étendu.
//!
//! ## Effets non destructifs par calque (M8)
//!
//! La pile [`LayerNode::effects`] de chaque calque est évaluée **avant**
//! l'opacité, le masque, la transformation et le mode de fusion. Par défaut,
//! [`prepare_effect_assets`] calcule une **prépass par calque** sur la grille
//! source complète, puis la grille transformée alimente le compositeur de
//! tuiles existant. L'adaptateur CPU peut fournir une [`EffectTileSource`]
//! paresseuse via [`compose_tile_with_effect_source`] : les effets à halo fini
//! sont alors évalués par tuile (avec halo et cache par calque/tuile), sans
//! prépass plein calque, et le résultat reste identique au plein buffer (aux
//! arrondis flottants près, ≤ 1 niveau sur les bords de tuile). Une pile vide
//! ou entièrement désactivée ne déclenche aucune prépass : le chemin chaud
//! M3/M4 est conservé. `compose_tile_prepared` permet à l'adaptateur CPU de
//! fournir des grilles déjà préparées (styles, texte, vecteurs et effets) avec
//! son cache propre.
//!
//! ## Opacité de remplissage PSD (PP.3)
//!
//! `fill_opacity` atténue **uniquement le contenu de base** du calque : il est
//! intégré à la grille de contenu avant les styles et les effets non
//! destructifs, qui s'appliquent ensuite à pleine force. Les adaptateurs qui
//! préparent des assets (styles, vecteurs, texte, effets) appliquent donc
//! `fill_opacity` à la grille de base et signalent les nœuds concernés
//! ([`EffectTileSource::fill_opacity_applied`] ou ensemble retourné par la
//! préparation interne) afin que le compositeur ne multiplie pas une seconde
//! fois le facteur. Un calque raster sans style ni effet, lu directement depuis
//! `node.content`, conserve le chemin historique : le compositeur applique
//! `fill_opacity` au moment de la composition. Dans tous les cas l'alpha du
//! contenu de base (y compris pour l'écrêtage) reflète le contenu atténué,
//! tandis que les styles/effets gardent leur pleine intensité.
//!
//! [`AdjustmentOp::tile_halo`]: crate::adjustments::AdjustmentOp::tile_halo
//! [`AdjustmentOp::apply_buffer_at`]: crate::adjustments::AdjustmentOp::apply_buffer_at
//! [`crate::adjustments::AdjustmentOp`]: crate::adjustments::AdjustmentOp

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::blend::{composite, BlendMode};
use crate::color::{ColorProfile, LinRgba, Rgba8};
use crate::effects::{apply_effect_stack, has_active_effects};
use crate::geom::{Affine, Rect};
use crate::tile::{Tile, TileGrid, TileId, TILE_PIXELS, TILE_SIZE};
use crate::tree::{DocModel, LayerNode, NodeId, NodeKind};

/// Frame composée, prête pour l'affichage ou la comparaison.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Largeur en pixels de sortie.
    pub width: u32,
    /// Hauteur en pixels de sortie.
    pub height: u32,
    /// Pixels RGBA8 sRGB non prémultipliés, ligne par ligne.
    pub pixels: Vec<u8>,
    /// Révision du document composé.
    pub revision: u64,
}

/// Fenêtre demandée pour un rendu de viewport.
///
/// `x`, `y`, `width`, `height` sont en pixels du document (fractionnaires pour
/// un zoom continu) ; `out_width`/`out_height` bornent le coût de sortie à la
/// taille de l'écran.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    /// Abscisse du coin haut-gauche dans le document.
    pub x: f64,
    /// Ordonnée du coin haut-gauche dans le document.
    pub y: f64,
    /// Largeur demandée en pixels du document.
    pub width: f64,
    /// Hauteur demandée en pixels du document.
    pub height: f64,
    /// Largeur de sortie en pixels écran.
    pub out_width: u32,
    /// Hauteur de sortie en pixels écran.
    pub out_height: u32,
}

impl Viewport {
    /// Fenêtre couvrant tout le document à une taille de sortie donnée.
    pub fn fit(width: u32, height: u32, out_width: u32, out_height: u32) -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: width as f64,
            height: height as f64,
            out_width,
            out_height,
        }
    }

    /// Taille de sortie effective (au moins un pixel).
    pub fn output_size(&self) -> (u32, u32) {
        (self.out_width.max(1), self.out_height.max(1))
    }

    /// Facteur d'échantillonnage horizontal (pixels du document par pixel de
    /// sortie).
    pub fn step_x(&self) -> f64 {
        if self.width <= 0.0 {
            1.0
        } else {
            self.width / self.output_size().0 as f64
        }
    }

    /// Facteur d'échantillonnage vertical.
    pub fn step_y(&self) -> f64 {
        if self.height <= 0.0 {
            1.0
        } else {
            self.height / self.output_size().1 as f64
        }
    }

    /// Rectangle entier du document couvert, arrondi vers l'extérieur.
    pub fn doc_rect(&self) -> Rect {
        let x0 = self.x.floor() as i32;
        let y0 = self.y.floor() as i32;
        let x1 = (self.x + self.width).ceil() as i32;
        let y1 = (self.y + self.height).ceil() as i32;
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }
}

/// Prépare les grilles de contenu issues des effets non destructifs.
///
/// `base_assets` associe éventuellement un identifiant de nœud à une grille
/// déjà préparée (vecteur, texte, calque stylé). La fonction retourne une
/// copie de cette carte où chaque calque portant une pile d'effets active est
/// remplacé par le résultat de [`apply_effect_stack`] appliqué à sa grille de
/// contenu (ou à une grille vide si le calque n'a pas de tuile, ce qui permet
/// aux générateurs comme `clouds` de produire leur champ). Les calques sans
/// effet actif sont laissés inchangés ; le résultat ne modifie jamais
/// `base_assets` ni le contenu du document.
pub fn prepare_effect_assets(
    doc: &DocModel,
    base_assets: Option<&BTreeMap<NodeId, Arc<TileGrid>>>,
) -> BTreeMap<NodeId, Arc<TileGrid>> {
    prepare_effect_assets_tracked(doc, base_assets).0
}

/// Variante interne de [`prepare_effect_assets`] retournant aussi l'ensemble
/// des nœuds dont la grille a déjà intégré `fill_opacity` (avant effets).
fn prepare_effect_assets_tracked(
    doc: &DocModel,
    base_assets: Option<&BTreeMap<NodeId, Arc<TileGrid>>>,
) -> (BTreeMap<NodeId, Arc<TileGrid>>, BTreeSet<NodeId>) {
    let mut assets = base_assets.cloned().unwrap_or_default();
    let mut fill_attenuated = BTreeSet::new();
    if doc.source_width == 0 || doc.source_height == 0 {
        return (assets, fill_attenuated);
    }
    collect_effect_assets(&doc.root, doc, &mut assets, &mut fill_attenuated);
    (assets, fill_attenuated)
}

/// Atténue l'alpha d'une grille de contenu de base (sans changer les
/// couleurs droites) par `factor`, borné à `[0, 1]`.
///
/// Sémantique PSD `fill_opacity` : le facteur est appliqué à la grille de
/// contenu **avant** les styles et les effets de calque. Les pixels d'alpha
/// nul restent absents de la grille creuse ; une grille non bornée conserve
/// sa nature et ses bornes de contenu.
pub fn attenuate_grid_alpha(grid: &TileGrid, factor: f32) -> TileGrid {
    let factor = if factor.is_finite() {
        factor.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if factor >= 1.0 {
        return grid.clone();
    }
    let mut out = if grid.is_unbounded() {
        TileGrid::new_unbounded()
    } else {
        TileGrid::new(grid.width(), grid.height())
    };
    if factor <= 0.0 {
        return out;
    }
    for (id, tile) in grid.iter_tiles() {
        let source = tile.as_bytes();
        let mut next = Tile::transparent();
        let mut any = false;
        {
            let destination = next.as_bytes_mut();
            for (src, dst) in source.chunks_exact(4).zip(destination.chunks_exact_mut(4)) {
                let alpha = ((src[3] as f32) * factor).round().clamp(0.0, 255.0) as u8;
                if alpha == 0 {
                    continue;
                }
                dst[0] = src[0];
                dst[1] = src[1];
                dst[2] = src[2];
                dst[3] = alpha;
                any = true;
            }
        }
        if any {
            out.set_tile(id, Arc::new(next));
        }
    }
    if grid.is_unbounded() {
        let bounds = grid.content_rect();
        out.set_content_bounds((!bounds.is_empty()).then_some(bounds));
    }
    out
}

fn collect_effect_assets(
    node: &LayerNode,
    doc: &DocModel,
    assets: &mut BTreeMap<NodeId, Arc<TileGrid>>,
    fill_attenuated: &mut BTreeSet<NodeId>,
) {
    if matches!(
        node.kind,
        NodeKind::Raster | NodeKind::Vector | NodeKind::Text
    ) && has_active_effects(&node.effects)
    {
        let raw_base = assets
            .get(&node.id)
            .cloned()
            .or_else(|| node.content.tiles().cloned())
            .unwrap_or_else(|| Arc::new(TileGrid::new(doc.source_width, doc.source_height)));
        let fill_opacity = node.fill_opacity.clamp(0.0, 1.0);
        let base = if fill_opacity < 1.0 {
            Arc::new(attenuate_grid_alpha(&raw_base, fill_opacity))
        } else {
            raw_base
        };
        let transformed = apply_effect_stack(
            &node.effects,
            &doc.effect_controls,
            &base,
            doc.source_width,
            doc.source_height,
        );
        assets.insert(node.id.clone(), Arc::new(transformed));
        fill_attenuated.insert(node.id.clone());
    }
    for child in &node.children {
        collect_effect_assets(child, doc, assets, fill_attenuated);
    }
}

/// Compose une tuile du document.
///
/// Retourne `None` si la tuile est entièrement transparente (aucune source
/// visible dans cette zone). Les tuiles de bord sont complétées de transparent.
/// Les effets de calque sont appliqués en prépass (voir [`prepare_effect_assets`]).
pub fn compose_tile(doc: &DocModel, tile: TileId) -> Option<Tile> {
    let (prepared, fill_attenuated) = prepare_effect_assets_tracked(doc, None);
    compose_tile_inner(
        doc,
        tile,
        Some(&prepared),
        None,
        None,
        Some(&fill_attenuated),
    )
}

/// Compose une tuile du document avec des contenus préparés par l'adaptateur
/// (calques vectoriels, texte et calques stylés).
///
/// `assets` associe un identifiant de nœud à sa grille de tuiles rastérisée ;
/// elle est consultée en priorité sur le contenu raster du nœud. Les effets
/// non destructifs du nœud sont appliqués par-dessus cette grille avant
/// composition (opacité, masque, transformation, fusion).
pub fn compose_tile_with_assets(
    doc: &DocModel,
    tile: TileId,
    assets: &BTreeMap<NodeId, Arc<TileGrid>>,
) -> Option<Tile> {
    let (prepared, fill_attenuated) = prepare_effect_assets_tracked(doc, Some(assets));
    compose_tile_inner(
        doc,
        tile,
        Some(&prepared),
        None,
        None,
        Some(&fill_attenuated),
    )
}

/// Compose une tuile à partir de grilles **déjà préparées** (effets compris).
///
/// Utilisé par l'adaptateur CPU qui met en cache les grilles finales par
/// calque : le compositeur n'applique aucune prépass supplémentaire et lit
/// directement `assets` (une entrée absente retombe sur le contenu raster).
pub fn compose_tile_prepared(
    doc: &DocModel,
    tile: TileId,
    assets: &BTreeMap<NodeId, Arc<TileGrid>>,
) -> Option<Tile> {
    compose_tile_inner(doc, tile, Some(assets), None, None, None)
}

/// Variante de [`compose_tile_prepared`] avec transformations grille → local
/// par calque (assets vectoriels pré-transformés dans l'espace source).
pub fn compose_tile_prepared_with_source_space(
    doc: &DocModel,
    tile: TileId,
    assets: &BTreeMap<NodeId, Arc<TileGrid>>,
    source_space: &BTreeSet<NodeId>,
) -> Option<Tile> {
    compose_tile_inner(doc, tile, Some(assets), None, Some(source_space), None)
}

/// Source paresseuse de tuiles de calques portant des effets non destructifs.
///
/// L'adaptateur CPU fournit les grilles de base (contenu stylé, sans effets)
/// dans `assets` et évalue les effets **par tuile** avec leur halo à la
/// demande. Le compositeur n'effectue alors aucune prépass plein calque pour
/// ces calques.
pub trait EffectTileSource: Sync {
    /// Vrai si le nœud identifié est pris en charge par cette source (effets
    /// évalués par tuile) ; sinon le compositeur lit la grille de `assets`
    /// telle quelle.
    fn has_effects(&self, node_id: &NodeId) -> bool;

    /// Tuile finale `tile` du calque `node_id` après application de ses effets
    /// sur `base`. `None` signifie tuile transparente.
    fn effect_tile(&self, node_id: &NodeId, base: &TileGrid, tile: TileId) -> Option<Arc<Tile>>;

    /// Masques vectoriels déjà rastérisés (et combinés au masque bitmap
    /// éventuel), par identifiant de nœud. `None` par défaut : seuls les
    /// masques bitmap du modèle sont appliqués.
    fn masks(&self) -> Option<&BTreeMap<NodeId, Arc<TileGrid>>> {
        None
    }

    /// Vrai si la grille fournie dans `assets` pour ce nœud a déjà intégré
    /// `fill_opacity` (appliqué au contenu de base avant styles/effets).
    /// Par défaut `false` : le compositeur applique alors `fill_opacity` au
    /// moment de la composition (calques raster lus directement).
    fn fill_opacity_applied(&self, _node_id: &NodeId) -> bool {
        false
    }
}

/// Compose une tuile avec des grilles préparées et une source paresseuse
/// d'effets par tuile (voir [`EffectTileSource`]).
pub fn compose_tile_with_effect_source(
    doc: &DocModel,
    tile: TileId,
    assets: &BTreeMap<NodeId, Arc<TileGrid>>,
    effect_source: &dyn EffectTileSource,
) -> Option<Tile> {
    compose_tile_inner(doc, tile, Some(assets), Some(effect_source), None, None)
}

/// Variante de [`compose_tile_with_effect_source`] avec transformations
/// grille → local par calque (assets vectoriels pré-transformés).
pub fn compose_tile_with_effect_source_and_source_space(
    doc: &DocModel,
    tile: TileId,
    assets: &BTreeMap<NodeId, Arc<TileGrid>>,
    source_space: &BTreeSet<NodeId>,
    effect_source: &dyn EffectTileSource,
) -> Option<Tile> {
    compose_tile_inner(
        doc,
        tile,
        Some(assets),
        Some(effect_source),
        Some(source_space),
        None,
    )
}

fn compose_tile_inner(
    doc: &DocModel,
    tile: TileId,
    assets: Option<&BTreeMap<NodeId, Arc<TileGrid>>>,
    effect_source: Option<&dyn EffectTileSource>,
    source_space: Option<&BTreeSet<NodeId>>,
    fill_attenuated: Option<&BTreeSet<NodeId>>,
) -> Option<Tile> {
    let mut buffer = vec![LinRgba::TRANSPARENT; TILE_PIXELS];
    let canvas = Rect::from_size(doc.width, doc.height);
    let area = tile.rect().intersection(&canvas);
    if area.is_empty() {
        return None;
    }

    let masks = effect_source.and_then(EffectTileSource::masks);
    let mut ctx = TileContext {
        rect: tile.rect(),
        width: TILE_SIZE as usize,
        height: TILE_SIZE as usize,
        canvas,
        source: doc.source_rect(),
        view: doc.view,
        profile: doc.profile,
        any_source: false,
        assets,
        masks,
        effect_source,
        source_space,
        fill_attenuated,
    };
    composite_children(
        &doc.root.children,
        &mut buffer,
        &mut ctx,
        doc.root.opacity,
        MaskRef::from_node(&doc.root, masks),
        doc.root.visible,
        doc.root.transform,
        None,
    );

    if !ctx.any_source {
        return None;
    }

    let mut output = Tile::transparent();
    for (index, pixel) in buffer.iter().enumerate() {
        if pixel.a <= 0.0 {
            continue;
        }
        let color = Rgba8::from_linear_premultiplied(*pixel);
        let local_x = (index % TILE_SIZE as usize) as u32;
        let local_y = (index / TILE_SIZE as usize) as u32;
        output.set(local_x, local_y, color);
    }
    Some(output)
}

/// Compose tout le document à l'échelle 1:1 (référence, goldens, export).
///
/// Fonction séquentielle volontairement simple : les mesures de performance et
/// le viewport passent par `pixelity-render-cpu`.
pub fn compose_document(doc: &DocModel) -> Frame {
    let (prepared, fill_attenuated) = prepare_effect_assets_tracked(doc, None);
    compose_document_with_fill_attenuated(doc, &prepared, Some(&fill_attenuated))
}

/// Compose tout le document à l'échelle 1:1 avec des contenus préparés
/// (calques vectoriels, texte et styles), comme [`compose_tile_with_assets`].
pub fn compose_document_with_assets(
    doc: &DocModel,
    assets: &BTreeMap<NodeId, Arc<TileGrid>>,
) -> Frame {
    let (prepared, fill_attenuated) = prepare_effect_assets_tracked(doc, Some(assets));
    compose_document_with_fill_attenuated(doc, &prepared, Some(&fill_attenuated))
}

/// Compose tout le document à partir de grilles déjà préparées (effets
/// compris), sans recalculer les prépass.
pub fn compose_document_prepared(
    doc: &DocModel,
    assets: &BTreeMap<NodeId, Arc<TileGrid>>,
) -> Frame {
    compose_document_with_fill_attenuated(doc, assets, None)
}

fn compose_document_with_fill_attenuated(
    doc: &DocModel,
    assets: &BTreeMap<NodeId, Arc<TileGrid>>,
    fill_attenuated: Option<&BTreeSet<NodeId>>,
) -> Frame {
    let width = doc.width;
    let height = doc.height;
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let columns = width.div_ceil(TILE_SIZE);
    let rows = height.div_ceil(TILE_SIZE);
    for row in 0..rows {
        for column in 0..columns {
            let id = TileId::new(column, row);
            let Some(tile) = compose_tile_inner(doc, id, Some(assets), None, None, fill_attenuated)
            else {
                continue;
            };
            let x0 = column * TILE_SIZE;
            let y0 = row * TILE_SIZE;
            let usable_width = (width - x0).min(TILE_SIZE);
            let usable_height = (height - y0).min(TILE_SIZE);
            for local_y in 0..usable_height {
                let destination = ((y0 + local_y) as usize * width as usize + x0 as usize) * 4;
                let source = (local_y * TILE_SIZE) as usize * 4;
                let length = usable_width as usize * 4;
                pixels[destination..destination + length]
                    .copy_from_slice(&tile.as_bytes()[source..source + length]);
            }
        }
    }
    Frame {
        width,
        height,
        pixels,
        revision: doc.revision,
    }
}

/// Rééchantillonne une frame par plus proche voisin.
///
/// Utilisé pour produire une sortie de viewport à partir des tuiles composées
/// à la résolution du document. Le filtre bilinéaire et les mipmaps sont des
/// optimisations de M9 ; M3 reste déterministe et sans halo.
pub fn resample_nearest(
    source: &[u8],
    source_width: u32,
    source_height: u32,
    out_width: u32,
    out_height: u32,
) -> Vec<u8> {
    let out_width = out_width.max(1);
    let out_height = out_height.max(1);
    if source_width == out_width && source_height == out_height {
        return source.to_vec();
    }
    let mut out = vec![0u8; out_width as usize * out_height as usize * 4];
    for y in 0..out_height {
        let sy = ((y as u64 * source_height as u64) / out_height as u64)
            .min(source_height.saturating_sub(1) as u64) as u32;
        for x in 0..out_width {
            let sx = ((x as u64 * source_width as u64) / out_width as u64)
                .min(source_width.saturating_sub(1) as u64) as u32;
            let src = ((sy * source_width + sx) as usize) * 4;
            let dst = ((y * out_width + x) as usize) * 4;
            out[dst..dst + 4].copy_from_slice(&source[src..src + 4]);
        }
    }
    out
}

struct TileContext<'a> {
    /// Rectangle document couvert par le tampon de travail (une tuile 256² ou
    /// un tampon étendu de halo, borné au canevas).
    rect: Rect,
    width: usize,
    height: usize,
    canvas: Rect,
    source: Rect,
    view: Affine,
    profile: ColorProfile,
    any_source: bool,
    assets: Option<&'a BTreeMap<NodeId, Arc<TileGrid>>>,
    masks: Option<&'a BTreeMap<NodeId, Arc<TileGrid>>>,
    effect_source: Option<&'a dyn EffectTileSource>,
    source_space: Option<&'a BTreeSet<NodeId>>,
    /// Nœuds dont l'asset a déjà intégré `fill_opacity` (préparation core).
    fill_attenuated: Option<&'a BTreeSet<NodeId>>,
}

impl TileContext<'_> {
    /// Vrai si la grille préparée du nœud a déjà subi `fill_opacity`.
    fn fill_opacity_applied(&self, node_id: &NodeId) -> bool {
        self.fill_attenuated
            .is_some_and(|nodes| nodes.contains(node_id))
            || self
                .effect_source
                .is_some_and(|source| source.fill_opacity_applied(node_id))
    }
}

/// Accès uniforme aux tuiles d'un calque : grille préparée ordinaire ou
/// évaluation paresseuse des effets par tuile.
struct TileReader<'a> {
    grid: &'a TileGrid,
    effect: Option<(&'a NodeId, &'a dyn EffectTileSource)>,
}

impl TileReader<'_> {
    fn width(&self) -> u32 {
        self.grid.width()
    }

    fn height(&self) -> u32 {
        self.grid.height()
    }

    fn is_unbounded(&self) -> bool {
        self.grid.is_unbounded()
    }

    fn is_empty(&self) -> bool {
        self.effect.is_none() && self.grid.is_empty()
    }

    fn tile(&self, id: TileId) -> Option<Arc<Tile>> {
        match self.effect {
            Some((node_id, source)) => source.effect_tile(node_id, self.grid, id),
            None => self.grid.tile(id).cloned(),
        }
    }
}

/// Centre d'un pixel de sortie ramené en coordonnées source par la vue.
#[inline]
fn view_point(view: Affine, identity: bool, x: i32, y: i32) -> (f32, f32) {
    let point_x = x as f32 + 0.5;
    let point_y = y as f32 + 0.5;
    if identity {
        (point_x, point_y)
    } else {
        view.apply(point_x, point_y)
    }
}

/// Vrai si un point continu appartient au canevas source `[0, w] × [0, h]`.
#[inline]
fn inside_source(source: Rect, x: f32, y: f32) -> bool {
    x >= 0.0 && y >= 0.0 && x < source.width as f32 && y < source.height as f32
}

/// Cellule bilinéaire : indices du coin haut-gauche et fractions par axe.
///
/// Les pixels d'indice `i` ont leur centre en `i + 0.5`, d'où le décalage de
/// `0.5` avant le plancher.
#[inline]
fn bilinear_cell(x: f32, y: f32) -> Option<(i64, i64, f32, f32)> {
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let fx = x - 0.5;
    let fy = y - 0.5;
    let i0 = fx.floor();
    let j0 = fy.floor();
    Some((i0 as i64, j0 as i64, fx - i0, fy - j0))
}

/// Pixel linéaire prémultiplié d'une grille dans le profil du document,
/// transparent hors bornes.
#[inline]
fn linear_pixel(tiles: &TileReader<'_>, x: i64, y: i64, profile: ColorProfile) -> LinRgba {
    if x < i32::MIN as i64 || x > i32::MAX as i64 || y < i32::MIN as i64 || y > i32::MAX as i64 {
        return LinRgba::TRANSPARENT;
    }
    if !tiles.is_unbounded()
        && (x < 0 || y < 0 || x >= tiles.width() as i64 || y >= tiles.height() as i64)
    {
        return LinRgba::TRANSPARENT;
    }
    let x = x as i32;
    let y = y as i32;
    let id = TileId::of_pixel_signed(x, y);
    let (local_x, local_y) = TileId::local_pixel(x, y);
    match tiles.tile(id) {
        Some(tile) => tile
            .get(local_x, local_y)
            .to_linear_premultiplied_in(profile),
        None => LinRgba::TRANSPARENT,
    }
}

/// Échantillon bilinéaire d'une grille de tuiles en linéaire prémultiplié.
///
/// Les quatre coins sont d'abord décodés du profil du document vers l'espace
/// de travail linéaire sRGB, puis interpolés en prémultiplié.
/// Hors bornes vaut transparent prémultiplié : les bords d'un calque
/// transformé se fondent donc vers la transparence sans bande opaque.
fn sample_bilinear(tiles: &TileReader<'_>, x: f32, y: f32, profile: ColorProfile) -> LinRgba {
    let Some((i0, j0, tx, ty)) = bilinear_cell(x, y) else {
        return LinRgba::TRANSPARENT;
    };
    let top =
        linear_pixel(tiles, i0, j0, profile).lerp(linear_pixel(tiles, i0 + 1, j0, profile), tx);
    let bottom = linear_pixel(tiles, i0, j0 + 1, profile)
        .lerp(linear_pixel(tiles, i0 + 1, j0 + 1, profile), tx);
    top.lerp(bottom, ty)
}

/// Valeur d'un masque au pixel entier (canal rouge, `[0, 1]`).
#[inline]
fn mask_exact(mask: &crate::tile::TileGrid, x: i32, y: i32) -> f32 {
    mask.get(x, y).r as f32 * (1.0 / 255.0)
}

/// Valeur d'un masque aux coordonnées continues (bilinéaire, hors bornes 0).
fn mask_bilinear(mask: &crate::tile::TileGrid, x: f32, y: f32) -> f32 {
    let Some((i0, j0, tx, ty)) = bilinear_cell(x, y) else {
        return 0.0;
    };
    let value = |ix: i64, iy: i64| -> f32 {
        if ix < 0 || iy < 0 || ix >= mask.width() as i64 || iy >= mask.height() as i64 {
            0.0
        } else {
            mask.get(ix as i32, iy as i32).r as f32 * (1.0 / 255.0)
        }
    };
    let top = value(i0, j0) + (value(i0 + 1, j0) - value(i0, j0)) * tx;
    let bottom = value(i0, j0 + 1) + (value(i0 + 1, j0 + 1) - value(i0, j0 + 1)) * tx;
    top + (bottom - top) * ty
}

/// Masque lu à des coordonnées locales déjà transformées, avec les
/// paramètres PSD (densité, inversion, plume).
#[derive(Clone, Copy)]
struct MaskRef<'a> {
    grid: &'a crate::tile::TileGrid,
    density: f32,
    feather: f32,
    inverted: bool,
}

impl<'a> MaskRef<'a> {
    fn from_node(
        node: &'a LayerNode,
        prepared: Option<&'a BTreeMap<NodeId, Arc<TileGrid>>>,
    ) -> Option<Self> {
        node.effective_mask(prepared).map(|grid| Self {
            grid,
            density: node.mask_density.clamp(0.0, 1.0),
            feather: if node.mask_feather.is_finite() {
                node.mask_feather.max(0.0)
            } else {
                0.0
            },
            inverted: node.mask_inverted,
        })
    }

    #[inline]
    fn apply_params(&self, raw: f32) -> f32 {
        let value = if self.inverted { 1.0 - raw } else { raw };
        (1.0 - self.density + self.density * value).clamp(0.0, 1.0)
    }

    /// Échantillonne la grille brute (avec plume éventuelle) puis applique
    /// inversion et densité.
    fn sample(&self, exact: bool, x: f32, y: f32) -> f32 {
        if self.feather <= 0.0 {
            let raw = if exact {
                mask_exact(self.grid, x.floor() as i32, y.floor() as i32)
            } else {
                mask_bilinear(self.grid, x, y)
            };
            return self.apply_params(raw);
        }
        let r = self.feather;
        let weights = [1.0f32, 2.0, 1.0];
        let mut sum = 0.0;
        for (iy, wy) in weights.iter().enumerate() {
            for (ix, wx) in weights.iter().enumerate() {
                let dx = (ix as i32 - 1) as f32 * r;
                let dy = (iy as i32 - 1) as f32 * r;
                sum += wx * wy * mask_bilinear(self.grid, x + dx, y + dy);
            }
        }
        self.apply_params(sum / 16.0)
    }

    /// Variante pour le chemin chaud : la tuile du masque est déjà chargée
    /// (absence de tuile = valeur brute 0), la plume utilise l'échantillonnage
    /// bilinéaire complet.
    #[inline]
    fn sample_raw_tile(
        &self,
        tile: Option<&Tile>,
        local_x: u32,
        local_y: u32,
        x: f32,
        y: f32,
    ) -> f32 {
        if self.feather <= 0.0 {
            let raw = tile.map_or(0.0, |tile| {
                tile.get(local_x, local_y).r as f32 * (1.0 / 255.0)
            });
            self.apply_params(raw)
        } else {
            self.sample(false, x, y)
        }
    }
}

/// Coordonnées locales d'un point source sous l'inverse d'une transformation.
#[inline]
fn local_point(inverse: Affine, x: f32, y: f32) -> (f32, f32) {
    if inverse.is_identity() {
        (x, y)
    } else {
        inverse.apply(x, y)
    }
}

/// Chemin chaud M3/M4 d'un calque raster (lecture exacte au pixel, tuiles et
/// masques mis en cache par ligne).
///
/// La const générique `SRGB` spécialise le décodage des pixels : pour sRGB, la
/// boucle appelle directement `to_linear_premultiplied` (chemin historique,
/// sans branche de profil par pixel) et conserve le budget de composition ;
/// pour les autres profils, chaque pixel passe par le profil du document.
#[inline]
fn clip_alpha(clip_mask: Option<&[LinRgba]>, index: usize) -> f32 {
    clip_mask.map_or(1.0, |mask| mask[index].a.clamp(0.0, 1.0))
}

#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn composite_raster_fast<const SRGB: bool>(
    tiles: &TileReader<'_>,
    buffer: &mut [LinRgba],
    rect: Rect,
    tile_rect: Rect,
    buffer_width: usize,
    opacity: f32,
    mask: Option<MaskRef<'_>>,
    parent: Option<MaskRef<'_>>,
    profile: ColorProfile,
    use_normal: bool,
    blend: BlendMode,
    clip_mask: Option<&[LinRgba]>,
) {
    for y in rect.y..rect.bottom() {
        let local_y = (y - tile_rect.y) as u32;
        let source_local_y = y as u32 % TILE_SIZE;
        let row = local_y as usize * buffer_width;
        let mut cached: Option<(TileId, Arc<Tile>)> = None;
        let mut mask_cached: Option<(TileId, Option<&Tile>)> = None;
        let mut parent_cached: Option<(TileId, Option<&Tile>)> = None;
        for x in rect.x..rect.right() {
            let local_x = (x - tile_rect.x) as u32;
            let doc_tile = TileId::of_pixel(x as u32, y as u32);
            let source_local_x = x as u32 % TILE_SIZE;

            let index = row + local_x as usize;
            let mut factor = opacity * clip_alpha(clip_mask, index);
            let pixel_x = x as f32 + 0.5;
            let pixel_y = y as f32 + 0.5;
            if let Some(mask_ref) = mask {
                if mask_ref.feather <= 0.0 {
                    if mask_cached.map(|(id, _)| id) != Some(doc_tile) {
                        mask_cached =
                            Some((doc_tile, mask_ref.grid.tile(doc_tile).map(|tile| &**tile)));
                    }
                    let tile = mask_cached.and_then(|(_, tile)| tile);
                    factor *= mask_ref.sample_raw_tile(
                        tile,
                        source_local_x,
                        source_local_y,
                        pixel_x,
                        pixel_y,
                    );
                } else {
                    factor *= mask_ref.sample(false, pixel_x, pixel_y);
                }
            }
            if let Some(parent_mask) = parent {
                if parent_mask.feather <= 0.0 {
                    if parent_cached.map(|(id, _)| id) != Some(doc_tile) {
                        parent_cached = Some((
                            doc_tile,
                            parent_mask.grid.tile(doc_tile).map(|tile| &**tile),
                        ));
                    }
                    let tile = parent_cached.and_then(|(_, tile)| tile);
                    factor *= parent_mask.sample_raw_tile(
                        tile,
                        source_local_x,
                        source_local_y,
                        pixel_x,
                        pixel_y,
                    );
                } else {
                    factor *= parent_mask.sample(false, pixel_x, pixel_y);
                }
            }
            if factor <= 0.0 {
                continue;
            }
            if cached.as_ref().map(|(id, _)| *id) != Some(doc_tile) {
                cached = tiles.tile(doc_tile).map(|tile| (doc_tile, tile));
            }
            let Some((_, tile)) = &cached else {
                continue;
            };
            let color = tile.get(source_local_x, source_local_y);
            if color.a == 0 {
                continue;
            }
            let source = if SRGB {
                color.to_linear_premultiplied()
            } else {
                color.to_linear_premultiplied_in(profile)
            };
            let source = if factor >= 1.0 {
                source
            } else {
                source.with_alpha(factor)
            };
            let backdrop = buffer[index];
            buffer[index] = if use_normal {
                normal(backdrop, source)
            } else {
                composite(backdrop, source, blend)
            };
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn composite_children(
    children: &[LayerNode],
    buffer: &mut [LinRgba],
    ctx: &mut TileContext<'_>,
    parent_opacity: f32,
    parent_mask: Option<MaskRef<'_>>,
    parent_visible: bool,
    parent_transform: Affine,
    clip_mask: Option<&[LinRgba]>,
) {
    if !parent_visible || parent_opacity <= 0.0 {
        return;
    }
    let mut index = children.len();
    while index > 0 {
        index -= 1;
        let child = &children[index];
        let mut cluster_start = index;
        if !child.clipping {
            while cluster_start > 0 && children[cluster_start - 1].clipping {
                cluster_start -= 1;
            }
        }
        if cluster_start < index {
            // Groupe écrêté : le calque de base est rendu normalement, puis
            // les calques écrêtés au-dessus sont composés avec l'alpha de la
            // base comme facteur de masque (sémantique PSD).
            let mut base_alpha = vec![LinRgba::TRANSPARENT; ctx.width * ctx.height];
            composite_node(
                child,
                &mut base_alpha,
                ctx,
                parent_opacity,
                parent_mask,
                parent_transform,
                None,
            );
            composite_node(
                child,
                buffer,
                ctx,
                parent_opacity,
                parent_mask,
                parent_transform,
                clip_mask,
            );
            for clipped_index in (cluster_start..index).rev() {
                composite_node(
                    &children[clipped_index],
                    buffer,
                    ctx,
                    parent_opacity,
                    parent_mask,
                    parent_transform,
                    Some(&base_alpha),
                );
            }
            index = cluster_start;
            continue;
        }
        if let NodeKind::Adjustment = child.kind {
            if let Some(op) = child.adjustment.as_ref() {
                if !op.is_neutral() && op.tile_halo() > 0 {
                    // Recopie du tampon accumulé par les calques situés en
                    // dessous sur une zone étendue du halo, puis opérateur
                    // évalué à l'origine document du tampon étendu.
                    composite_adjustment_with_halo(
                        child,
                        op,
                        &children[index + 1..],
                        buffer,
                        ctx,
                        parent_opacity,
                        parent_mask,
                        parent_transform,
                        clip_mask,
                    );
                    continue;
                }
            }
        }
        composite_node(
            child,
            buffer,
            ctx,
            parent_opacity,
            parent_mask,
            parent_transform,
            clip_mask,
        );
    }
}

/// Applique un calque de réglage spatial sur un tampon étendu du halo de
/// l'opérateur, borné au canevas, puis mélange uniquement l'intérieur de la
/// tuile dans le tampon accumulé.
#[allow(clippy::too_many_arguments)]
fn composite_adjustment_with_halo(
    node: &LayerNode,
    op: &crate::adjustments::AdjustmentOp,
    lower: &[LayerNode],
    buffer: &mut [LinRgba],
    ctx: &mut TileContext<'_>,
    parent_opacity: f32,
    parent_mask: Option<MaskRef<'_>>,
    parent_transform: Affine,
    clip_mask: Option<&[LinRgba]>,
) {
    if !node.visible || node.opacity <= 0.0 {
        return;
    }
    let opacity = (node.opacity * parent_opacity).clamp(0.0, 1.0);
    let total_transform = parent_transform * node.transform;
    let tile_rect = ctx.rect;
    let rect = tile_rect.intersection(&ctx.canvas);
    if rect.is_empty() {
        return;
    }
    let halo = op.tile_halo() as i32;
    let extended = Rect::new(
        tile_rect.x - halo,
        tile_rect.y - halo,
        tile_rect.width + halo * 2,
        tile_rect.height + halo * 2,
    )
    .intersection(&ctx.canvas);
    if extended.is_empty() {
        return;
    }
    let ext_width = extended.width as usize;
    let ext_height = extended.height as usize;
    let mut ext_buffer = vec![LinRgba::TRANSPARENT; ext_width * ext_height];
    let mut ext_ctx = TileContext {
        rect: extended,
        width: ext_width,
        height: ext_height,
        canvas: ctx.canvas,
        source: ctx.source,
        view: ctx.view,
        profile: ctx.profile,
        any_source: false,
        assets: ctx.assets,
        masks: ctx.masks,
        effect_source: ctx.effect_source,
        source_space: ctx.source_space,
        fill_attenuated: ctx.fill_attenuated,
    };
    composite_children(
        lower,
        &mut ext_buffer,
        &mut ext_ctx,
        parent_opacity,
        parent_mask,
        true,
        parent_transform,
        clip_mask,
    );
    if !ext_ctx.any_source {
        return;
    }
    op.apply_buffer_at(
        &mut ext_buffer,
        extended.width as u32,
        extended.height as u32,
        extended.x.max(0) as u32,
        extended.y.max(0) as u32,
    );

    let view = ctx.view;
    let view_identity = view.is_identity();
    let view_integer = view.is_integer_translation();
    let inverse = total_transform.inverse().unwrap_or(Affine::IDENTITY);
    let combined = inverse * view;
    let combined_identity = combined.is_identity();
    let combined_exact = combined.is_integer_translation();
    let parent_inverse = parent_transform.inverse().unwrap_or(Affine::IDENTITY);
    let parent_exact = view_integer && parent_inverse.is_integer_translation();
    let mask_grid = MaskRef::from_node(node, ctx.masks);
    let blend = if node.blend == BlendMode::PassThrough {
        BlendMode::Normal
    } else {
        node.blend
    };
    let buffer_width = ctx.width;
    for y in rect.y..rect.bottom() {
        let local_y = (y - tile_rect.y) as usize;
        let row = local_y * buffer_width;
        let ext_row = (y - extended.y) as usize * ext_width;
        for x in rect.x..rect.right() {
            let local_x = (x - tile_rect.x) as usize;
            let index = row + local_x;
            let original = buffer[index];
            if original.a <= 0.0 {
                continue;
            }
            let mut factor = opacity * clip_alpha(clip_mask, index);
            if let Some(mask) = mask_grid {
                let (mask_x, mask_y) = if combined_identity {
                    (x as f32, y as f32)
                } else {
                    combined.apply(x as f32 + 0.5, y as f32 + 0.5)
                };
                factor *= mask.sample(combined_exact, mask_x, mask_y);
            }
            if let Some(parent_grid) = parent_mask {
                let (source_x, source_y) = view_point(view, view_identity, x, y);
                let (mask_x, mask_y) = local_point(parent_inverse, source_x, source_y);
                factor *= parent_grid.sample(parent_exact, mask_x, mask_y);
            }
            if factor <= 0.0 {
                continue;
            }
            let factor = factor.clamp(0.0, 1.0);
            let source = ext_buffer[ext_row + (x - extended.x) as usize];
            buffer[index] = blend_adjustment_pixel(original, source, factor, blend);
        }
    }
}

/// Mélange un pixel ajusté dans le tampon accumulé (formule commune aux
/// réglages sans halo et avec halo).
#[inline]
fn blend_adjustment_pixel(
    original: LinRgba,
    source: LinRgba,
    factor: f32,
    blend: BlendMode,
) -> LinRgba {
    let alpha_changes = source.a != original.a;
    let target_alpha = if alpha_changes {
        source.a.clamp(0.0, 1.0)
    } else {
        original.a
    };
    let target = if matches!(blend, BlendMode::Normal) {
        LinRgba {
            r: source.r.clamp(0.0, target_alpha),
            g: source.g.clamp(0.0, target_alpha),
            b: source.b.clamp(0.0, target_alpha),
            a: target_alpha,
        }
    } else {
        let blended = blend.blend(original.straight(), source.straight());
        LinRgba {
            r: (blended[0] * target_alpha).clamp(0.0, target_alpha),
            g: (blended[1] * target_alpha).clamp(0.0, target_alpha),
            b: (blended[2] * target_alpha).clamp(0.0, target_alpha),
            a: target_alpha,
        }
    };
    let mixed = original.lerp(target, factor);
    let alpha = mixed.a.clamp(0.0, 1.0);
    LinRgba {
        r: mixed.r.clamp(0.0, alpha),
        g: mixed.g.clamp(0.0, alpha),
        b: mixed.b.clamp(0.0, alpha),
        a: alpha,
    }
}

#[allow(clippy::too_many_arguments)]
fn composite_node(
    node: &LayerNode,
    buffer: &mut [LinRgba],
    ctx: &mut TileContext<'_>,
    parent_opacity: f32,
    parent_mask: Option<MaskRef<'_>>,
    parent_transform: Affine,
    clip_mask: Option<&[LinRgba]>,
) {
    if !node.visible || node.opacity <= 0.0 {
        return;
    }
    let opacity = (node.opacity * parent_opacity).clamp(0.0, 1.0);
    // Transformation cumulée espace local du nœud → source.
    let total_transform = parent_transform * node.transform;
    match node.kind {
        NodeKind::Raster | NodeKind::Vector | NodeKind::Text | NodeKind::Fill => {
            let assets = ctx.assets;
            let asset = assets.and_then(|assets| assets.get(&node.id));
            let content_pre_attenuated = asset.is_some() && ctx.fill_opacity_applied(&node.id);
            let grid = match asset {
                Some(tiles) => tiles,
                None => {
                    let Some(tiles) = node.content.tiles() else {
                        return;
                    };
                    tiles
                }
            };
            let effect = ctx
                .effect_source
                .filter(|source| source.has_effects(&node.id))
                .map(|source| (&node.id, source));
            let tiles = TileReader {
                grid: grid.as_ref(),
                effect,
            };
            if tiles.is_empty() {
                return;
            }
            ctx.any_source = true;
            let tile_rect = ctx.rect;
            let buffer_width = ctx.width;
            let rect = tile_rect.intersection(&ctx.canvas);
            let blend = node.blend;
            let use_normal = matches!(blend, BlendMode::Normal | BlendMode::PassThrough);
            // `fill_opacity` est déjà intégré aux assets préparés (appliqué au
            // contenu de base avant styles/effets) ; pour une lecture directe
            // de `node.content`, il reste appliqué ici.
            let fill_factor = if content_pre_attenuated {
                1.0
            } else {
                node.fill_opacity.clamp(0.0, 1.0)
            };
            let content_opacity = (opacity * fill_factor).clamp(0.0, 1.0);
            let view = ctx.view;
            let view_identity = view.is_identity();
            let view_integer = view.is_integer_translation();
            // Sortie → contenu : inverse de la transformation cumulée du
            // calque (groupes compris), composée après la vue du document.
            // Pour un asset vectoriel déjà rastérisé dans le repère source, la
            // grille se lit directement avec la vue du document.
            let source_space = ctx
                .source_space
                .is_some_and(|nodes| nodes.contains(&node.id));
            let content_inverse = if source_space {
                Affine::IDENTITY
            } else {
                total_transform.inverse().unwrap_or(Affine::IDENTITY)
            };
            let combined = content_inverse * view;
            let combined_identity = combined.is_identity();
            let exact = combined.is_integer_translation();
            let grid_unbounded = tiles.is_unbounded();
            let grid_width = tiles.width() as i32;
            let grid_height = tiles.height() as i32;
            let mask = MaskRef::from_node(node, ctx.masks);
            let parent = parent_mask;
            let parent_inverse = parent_transform.inverse().unwrap_or(Affine::IDENTITY);
            let parent_exact = view_integer && parent_inverse.is_integer_translation();
            let source_canvas = ctx.source;
            let profile = ctx.profile;
            let srgb_profile = profile == ColorProfile::Srgb;

            // Chemin chaud M3/M4 : document non recadré, calque sans
            // transformation (ni groupe parent transformé). La boucle reste
            // celle de M3 (lecture exacte au pixel, tuile source et masque mises
            // en cache par ligne), ce qui préserve les goldens au pixel près et
            // le budget de composition.
            if view_identity
                && combined_identity
                && (parent.is_none() || parent_transform.is_identity())
                && (mask.is_none() || !source_space)
            {
                if srgb_profile {
                    composite_raster_fast::<true>(
                        &tiles,
                        buffer,
                        rect,
                        tile_rect,
                        buffer_width,
                        content_opacity,
                        mask,
                        parent,
                        profile,
                        use_normal,
                        blend,
                        clip_mask,
                    );
                } else {
                    composite_raster_fast::<false>(
                        &tiles,
                        buffer,
                        rect,
                        tile_rect,
                        buffer_width,
                        content_opacity,
                        mask,
                        parent,
                        profile,
                        use_normal,
                        blend,
                        clip_mask,
                    );
                }
                return;
            }

            for y in rect.y..rect.bottom() {
                let local_y = (y - tile_rect.y) as u32;
                let row = local_y as usize * buffer_width;
                // Une tuile (source ou masque) est réutilisée pour tout un
                // segment horizontal : un seul accès à la carte par tuile.
                let mut cached: Option<(TileId, Arc<Tile>)> = None;
                let mut mask_cached: Option<(TileId, Option<&Tile>)> = None;
                let mut parent_cached: Option<(TileId, Option<&Tile>)> = None;
                for x in rect.x..rect.right() {
                    let local_x = (x - tile_rect.x) as u32;
                    let index = row + local_x as usize;
                    let (source_x, source_y) = view_point(view, view_identity, x, y);
                    if !view_identity && !inside_source(source_canvas, source_x, source_y) {
                        continue;
                    }

                    let mut factor = content_opacity * clip_alpha(clip_mask, index);
                    if let Some(parent_mask) = parent {
                        let (local_x, local_y) = local_point(parent_inverse, source_x, source_y);
                        if parent_exact && parent_mask.feather <= 0.0 {
                            let mask_x = local_x.floor() as i32;
                            let mask_y = local_y.floor() as i32;
                            if mask_x < 0 || mask_y < 0 {
                                factor *= parent_mask.apply_params(0.0);
                            } else {
                                let mask_tile = TileId::of_pixel(mask_x as u32, mask_y as u32);
                                if parent_cached.map(|(id, _)| id) != Some(mask_tile) {
                                    parent_cached = Some((
                                        mask_tile,
                                        parent_mask.grid.tile(mask_tile).map(|tile| &**tile),
                                    ));
                                }
                                let tile = parent_cached.and_then(|(_, tile)| tile);
                                factor *= parent_mask.sample_raw_tile(
                                    tile,
                                    mask_x as u32 % TILE_SIZE,
                                    mask_y as u32 % TILE_SIZE,
                                    local_x,
                                    local_y,
                                );
                            }
                        } else {
                            factor *= parent_mask.sample(false, local_x, local_y);
                        }
                    }
                    if factor <= 0.0 {
                        continue;
                    }

                    if exact {
                        let (content_x, content_y) = if combined_identity {
                            (x, y)
                        } else {
                            let (fx, fy) = combined.apply(x as f32 + 0.5, y as f32 + 0.5);
                            (fx.floor() as i32, fy.floor() as i32)
                        };
                        if !grid_unbounded
                            && (content_x < 0
                                || content_y < 0
                                || content_x >= grid_width
                                || content_y >= grid_height)
                        {
                            continue;
                        }
                        let (content_local_x, content_local_y) =
                            TileId::local_pixel(content_x, content_y);
                        if let Some(mask_ref) = mask {
                            if mask_ref.feather <= 0.0 {
                                let mask_tile = TileId::of_pixel_signed(content_x, content_y);
                                if mask_cached.map(|(id, _)| id) != Some(mask_tile) {
                                    mask_cached = Some((
                                        mask_tile,
                                        mask_ref.grid.tile(mask_tile).map(|tile| &**tile),
                                    ));
                                }
                                let tile = mask_cached.and_then(|(_, tile)| tile);
                                factor *= mask_ref.sample_raw_tile(
                                    tile,
                                    content_local_x,
                                    content_local_y,
                                    content_x as f32 + 0.5,
                                    content_y as f32 + 0.5,
                                );
                            } else {
                                factor *= mask_ref.sample(
                                    false,
                                    content_x as f32 + 0.5,
                                    content_y as f32 + 0.5,
                                );
                            }
                            if factor <= 0.0 {
                                continue;
                            }
                        }
                        let source_tile = TileId::of_pixel_signed(content_x, content_y);
                        if cached.as_ref().map(|(id, _)| *id) != Some(source_tile) {
                            cached = tiles.tile(source_tile).map(|tile| (source_tile, tile));
                        }
                        let Some((_, tile)) = &cached else {
                            continue;
                        };
                        let color = tile.get(content_local_x, content_local_y);
                        if color.a == 0 {
                            continue;
                        }
                        let source = if srgb_profile {
                            color.to_linear_premultiplied()
                        } else {
                            color.to_linear_premultiplied_in(profile)
                        };
                        let source = if factor >= 1.0 {
                            source
                        } else {
                            source.with_alpha(factor)
                        };
                        let backdrop = buffer[index];
                        buffer[index] = if use_normal {
                            normal(backdrop, source)
                        } else {
                            composite(backdrop, source, blend)
                        };
                    } else {
                        let (content_x, content_y) = combined.apply(x as f32 + 0.5, y as f32 + 0.5);
                        let sampled = sample_bilinear(&tiles, content_x, content_y, profile);
                        if sampled.a <= 0.0 {
                            continue;
                        }
                        if let Some(mask_ref) = mask {
                            factor *= mask_ref.sample(false, content_x, content_y);
                            if factor <= 0.0 {
                                continue;
                            }
                        }
                        let source = if factor >= 1.0 {
                            sampled
                        } else {
                            sampled.with_alpha(factor)
                        };
                        let backdrop = buffer[index];
                        buffer[index] = if use_normal {
                            normal(backdrop, source)
                        } else {
                            composite(backdrop, source, blend)
                        };
                    }
                }
            }
        }
        NodeKind::Group => {
            let flattened = matches!(node.blend, BlendMode::Normal | BlendMode::PassThrough)
                && node.opacity >= 1.0
                && node.effective_mask(ctx.masks).is_none()
                && parent_mask.is_none();
            if flattened {
                composite_children(
                    &node.children,
                    buffer,
                    ctx,
                    opacity,
                    None,
                    node.visible,
                    total_transform,
                    clip_mask,
                );
            } else {
                let buffer_width = ctx.width;
                let buffer_height = ctx.height;
                let tile_rect = ctx.rect;
                let mut inner = vec![LinRgba::TRANSPARENT; buffer_width * buffer_height];
                composite_children(
                    &node.children,
                    &mut inner,
                    ctx,
                    1.0,
                    None,
                    node.visible,
                    total_transform,
                    clip_mask,
                );
                let view = ctx.view;
                let view_identity = view.is_identity();
                let view_integer = view.is_integer_translation();
                let node_mask = MaskRef::from_node(node, ctx.masks);
                let node_inverse = total_transform.inverse().unwrap_or(Affine::IDENTITY);
                let node_exact = view_integer && node_inverse.is_integer_translation();
                let parent_inverse = parent_transform.inverse().unwrap_or(Affine::IDENTITY);
                let parent_exact = view_integer && parent_inverse.is_integer_translation();
                let rect = tile_rect.intersection(&ctx.canvas);
                let blend = if node.blend == BlendMode::PassThrough {
                    BlendMode::Normal
                } else {
                    node.blend
                };
                for y in rect.y..rect.bottom() {
                    let local_y = (y - tile_rect.y) as u32;
                    let row = local_y as usize * buffer_width;
                    for x in rect.x..rect.right() {
                        let local_x = (x - tile_rect.x) as u32;
                        let index = row + local_x as usize;
                        // Les masques de groupe sont lus dans l'espace local du
                        // groupe (transformations de calque/groupe incluses),
                        // seule la vue du document les décale/redresse.
                        let (source_x, source_y) = view_point(view, view_identity, x, y);
                        let mut factor = opacity;
                        if let Some(mask) = node_mask {
                            let (mask_x, mask_y) = local_point(node_inverse, source_x, source_y);
                            factor *= mask.sample(node_exact, mask_x, mask_y);
                        }
                        if let Some(mask) = parent_mask {
                            let (mask_x, mask_y) = local_point(parent_inverse, source_x, source_y);
                            factor *= mask.sample(parent_exact, mask_x, mask_y);
                        }
                        let source = inner[index];
                        if source.a <= 0.0 || factor <= 0.0 {
                            continue;
                        }
                        let source = source.with_alpha(factor);
                        let backdrop = buffer[index];
                        buffer[index] = if blend == BlendMode::Normal {
                            normal(backdrop, source)
                        } else {
                            composite(backdrop, source, blend)
                        };
                    }
                }
            }
        }
        NodeKind::Adjustment => {
            // Un calque de réglage absent ou neutre ne change rien et
            // n'alloue rien : le chemin chaud M3/M4 reste intact.
            let Some(op) = node.adjustment.as_ref() else {
                return;
            };
            if op.is_neutral() || !ctx.any_source {
                return;
            }
            let view = ctx.view;
            let view_identity = view.is_identity();
            let view_integer = view.is_integer_translation();
            let inverse = total_transform.inverse().unwrap_or(Affine::IDENTITY);
            let combined = inverse * view;
            let combined_identity = combined.is_identity();
            let combined_exact = combined.is_integer_translation();
            let parent_inverse = parent_transform.inverse().unwrap_or(Affine::IDENTITY);
            let parent_exact = view_integer && parent_inverse.is_integer_translation();
            let tile_rect = ctx.rect;
            let buffer_width = ctx.width;
            let buffer_height = ctx.height;
            let rect = tile_rect.intersection(&ctx.canvas);
            let mask_grid = MaskRef::from_node(node, ctx.masks);
            let blend = if node.blend == BlendMode::PassThrough {
                BlendMode::Normal
            } else {
                node.blend
            };
            // Copie allouée uniquement pour un réglage actif ; l'opérateur
            // travaille sur le tampon courant (tuile ou tampon étendu) en
            // linéaire prémultiplié, puis seules les zones d'opacité/masque
            // non nulles sont mélangées dans le tampon accumulé.
            let mut adjusted = buffer.to_vec();
            op.apply_buffer(&mut adjusted, buffer_width as u32, buffer_height as u32);
            for y in rect.y..rect.bottom() {
                let local_y = (y - tile_rect.y) as u32;
                let row = local_y as usize * buffer_width;
                for x in rect.x..rect.right() {
                    let local_x = (x - tile_rect.x) as u32;
                    let index = row + local_x as usize;
                    let original = buffer[index];
                    // Un pixel transparent reste transparent : un calque de
                    // réglage ne crée jamais de couverture.
                    if original.a <= 0.0 {
                        continue;
                    }
                    let mut factor = opacity * clip_alpha(clip_mask, index);
                    if let Some(mask) = mask_grid {
                        let (mask_x, mask_y) = if combined_identity {
                            (x as f32, y as f32)
                        } else {
                            combined.apply(x as f32 + 0.5, y as f32 + 0.5)
                        };
                        factor *= mask.sample(combined_exact, mask_x, mask_y);
                    }
                    if let Some(parent_grid) = parent_mask {
                        let (source_x, source_y) = view_point(view, view_identity, x, y);
                        let (mask_x, mask_y) = local_point(parent_inverse, source_x, source_y);
                        factor *= parent_grid.sample(parent_exact, mask_x, mask_y);
                    }
                    if factor <= 0.0 {
                        continue;
                    }
                    let factor = factor.clamp(0.0, 1.0);
                    let source = adjusted[index];
                    buffer[index] = blend_adjustment_pixel(original, source, factor, blend);
                }
            }
        }
    }
}

/// Source-over en prémultiplié linéaire (chemin chaud, sans division).
#[inline]
fn normal(backdrop: LinRgba, source: LinRgba) -> LinRgba {
    let inverse = 1.0 - source.a;
    LinRgba {
        r: source.r + backdrop.r * inverse,
        g: source.g + backdrop.g * inverse,
        b: source.b + backdrop.b * inverse,
        a: source.a + backdrop.a * inverse,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adjustments::AdjustmentOp;
    use crate::controls::ControlStore;
    use crate::layer::{AdjustmentInfo, Layer, LayerKind};
    use crate::tree::ContentMap;
    use std::sync::Arc;

    fn model_with(layers: Vec<Layer>, content: ContentMap) -> DocModel {
        DocModel::from_layers(256, 256, &layers, &content, 1)
    }

    fn exposure_op(exposure: f64) -> AdjustmentOp {
        let info = AdjustmentInfo::new("exposure", "Exposition", "Lumière", "Test");
        let mut controls = ControlStore::new();
        controls.set_number("adj:x", "exposure", exposure);
        AdjustmentOp::resolve(&info, "adj:x", &controls)
    }

    fn render_doc(
        width: u32,
        height: u32,
        layers: &[Layer],
        content: &ContentMap,
        profile: ColorProfile,
        adjustments: &[(String, AdjustmentOp)],
        revision: u64,
    ) -> DocModel {
        DocModel::from_layers_with_render(
            width,
            height,
            width,
            height,
            Affine::IDENTITY,
            profile,
            layers,
            content,
            adjustments,
            revision,
        )
    }

    fn adjustment_layers(above: &[Layer], below: &[Layer]) -> Vec<Layer> {
        let mut layers = above.to_vec();
        layers.push(Layer::new("reglage", "Réglage", LayerKind::Adjustment));
        layers.extend_from_slice(below);
        layers
    }

    fn expected_exposure(color: Rgba8, exposure: f64, factor: f32) -> LinRgba {
        let original = color.to_linear_premultiplied_in(ColorProfile::Srgb);
        let gain = 2f64.powf(exposure) as f32;
        let adjusted = LinRgba {
            r: (original.r * gain).clamp(0.0, original.a),
            g: (original.g * gain).clamp(0.0, original.a),
            b: (original.b * gain).clamp(0.0, original.a),
            a: original.a,
        };
        original.lerp(adjusted, factor)
    }

    fn solid(width: u32, height: u32, color: Rgba8) -> Arc<crate::tile::TileGrid> {
        Arc::new(crate::tile::TileGrid::from_fn(width, height, |_, _| color))
    }

    fn pixel(frame: &Frame, x: u32, y: u32) -> Rgba8 {
        let offset = ((y * frame.width + x) as usize) * 4;
        Rgba8::new(
            frame.pixels[offset],
            frame.pixels[offset + 1],
            frame.pixels[offset + 2],
            frame.pixels[offset + 3],
        )
    }

    #[test]
    fn document_vide_est_transparent() {
        let doc = DocModel::empty(256, 256, 0);
        let frame = compose_document(&doc);
        assert_eq!(frame.pixels.len(), 256 * 256 * 4);
        assert!(frame.pixels.iter().all(|value| *value == 0));
        assert!(compose_tile(&doc, TileId::new(0, 0)).is_none());
    }

    #[test]
    fn calque_unique_opaque_conserve_la_couleur() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(256, 256, Rgba8::rgb(200, 40, 80)));
        let layers = vec![Layer::new("l", "L", crate::layer::LayerKind::Raster)];
        let doc = model_with(layers, content);
        let frame = compose_document(&doc);
        assert_eq!(pixel(&frame, 0, 0), Rgba8::rgb(200, 40, 80));
        assert_eq!(pixel(&frame, 255, 255), Rgba8::rgb(200, 40, 80));
    }

    #[test]
    fn ordre_de_peinture_du_haut_vers_le_bas() {
        let mut content = ContentMap::new();
        content.set_raster("top", solid(256, 256, Rgba8::WHITE));
        content.set_raster("bottom", solid(256, 256, Rgba8::BLACK));
        let layers = vec![
            Layer::new("top", "Haut", crate::layer::LayerKind::Raster),
            Layer::new("bottom", "Bas", crate::layer::LayerKind::Raster),
        ];
        let doc = model_with(layers, content);
        let frame = compose_document(&doc);
        assert_eq!(pixel(&frame, 10, 10), Rgba8::WHITE);
    }

    #[test]
    fn opacite_et_visibilite() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(256, 256, Rgba8::WHITE));
        let mut layer = Layer::new("l", "L", crate::layer::LayerKind::Raster);
        layer.opacity = 0.5;
        let doc = model_with(vec![layer], content);
        let frame = compose_document(&doc);
        assert_eq!(pixel(&frame, 0, 0).a, 128);

        let mut content = ContentMap::new();
        content.set_raster("l", solid(256, 256, Rgba8::WHITE));
        let mut layer = Layer::new("l", "L", crate::layer::LayerKind::Raster);
        layer.visible = false;
        let doc = model_with(vec![layer], content);
        assert!(compose_document(&doc)
            .pixels
            .iter()
            .all(|value| *value == 0));
    }

    #[test]
    fn masque_multiplie_l_alpha() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(256, 256, Rgba8::WHITE));
        let mask = Arc::new(crate::tile::TileGrid::from_fn(256, 256, |x, _| {
            if x < 128 {
                Rgba8::WHITE
            } else {
                Rgba8::BLACK
            }
        }));
        content.set_mask("l", mask);
        let layers = vec![Layer::new("l", "L", crate::layer::LayerKind::Raster)];
        let frame = compose_document(&model_with(layers, content));
        assert_eq!(pixel(&frame, 10, 10).a, 255);
        assert_eq!(pixel(&frame, 200, 10).a, 0);
    }

    #[test]
    fn masque_sparse_tuile_absente_est_transparente() {
        // Un masque de recadrage ne matérialise que les tuiles contenant du
        // blanc : les tuiles absentes doivent être traitées comme noires
        // (alpha 0), dans le chemin rapide identitaire comme dans le chemin
        // transformé.
        let mut content = ContentMap::new();
        content.set_raster("l", solid(768, 256, Rgba8::WHITE));
        let mut mask = crate::tile::TileGrid::new(768, 256);
        mask.set_tile(
            TileId::new(0, 0),
            Arc::new(crate::tile::Tile::filled(Rgba8::WHITE)),
        );
        content.set_mask("l", Arc::new(mask));

        let layer = Layer::new("l", "L", crate::layer::LayerKind::Raster);
        let doc = DocModel::from_layers(768, 256, &[layer], &content, 1);
        let frame = compose_document(&doc);
        assert_eq!(pixel(&frame, 100, 10).a, 255);
        assert_eq!(pixel(&frame, 300, 10).a, 0);
        assert_eq!(pixel(&frame, 600, 10).a, 0);

        let moved = Layer::new("l", "L", crate::layer::LayerKind::Raster)
            .with_transform(Affine::translation(1.0, 0.0));
        let doc = DocModel::from_layers(768, 256, &[moved], &content, 1);
        let frame = compose_document(&doc);
        assert_eq!(pixel(&frame, 100, 10).a, 255);
        assert_eq!(pixel(&frame, 300, 10).a, 0);
        assert_eq!(pixel(&frame, 600, 10).a, 0);
    }

    #[test]
    fn groupe_isole_applique_son_opacite_une_seule_fois() {
        // Deux calques opaques qui se recouvrent dans un groupe à 50 % : le
        // groupe isolé doit produire un aplat à 50 % d'alpha, pas deux
        // compositions successives.
        let mut content = ContentMap::new();
        content.set_raster("a", solid(256, 256, Rgba8::WHITE));
        content.set_raster("b", solid(256, 256, Rgba8::WHITE));
        let mut group = Layer::new("g", "Groupe", crate::layer::LayerKind::Group);
        group.opacity = 0.5;
        let layers = vec![
            group,
            Layer::new("a", "A", crate::layer::LayerKind::Raster).with_depth(1),
            Layer::new("b", "B", crate::layer::LayerKind::Raster).with_depth(1),
        ];
        let frame = compose_document(&model_with(layers, content));
        assert_eq!(pixel(&frame, 4, 4).a, 128);
        assert_eq!(pixel(&frame, 4, 4).r, 255);
    }

    #[test]
    fn mode_produit() {
        let mut content = ContentMap::new();
        content.set_raster("top", solid(256, 256, Rgba8::rgb(128, 128, 128)));
        content.set_raster("bottom", solid(256, 256, Rgba8::WHITE));
        let mut top = Layer::new("top", "Haut", crate::layer::LayerKind::Raster);
        top.blend = "Produit".to_string();
        let layers = vec![
            top,
            Layer::new("bottom", "Bas", crate::layer::LayerKind::Raster),
        ];
        let frame = compose_document(&model_with(layers, content));
        let value = pixel(&frame, 0, 0).r;
        // 128 sRGB ≈ 0,216 linéaire ; multiplié par 1 puis reconverti.
        assert!((127..=129).contains(&value));
    }

    #[test]
    fn translation_entieres() {
        let grid = Arc::new(crate::tile::TileGrid::from_fn(64, 64, |_, _| Rgba8::WHITE));
        let mut content = ContentMap::new();
        content.set_raster("l", grid);
        let layer = Layer::new("l", "L", crate::layer::LayerKind::Raster);
        let doc = DocModel::from_layers(256, 256, &[layer], &content, 1);
        // Sans translation, la zone 0..64 est blanche.
        let frame = compose_document(&doc);
        assert_eq!(pixel(&frame, 10, 10), Rgba8::WHITE);
        assert_eq!(pixel(&frame, 100, 100), Rgba8::TRANSPARENT);

        // Avec une translation entière, le contenu se décale sans perte.
        let mut translated = DocModel::from_layers(
            256,
            256,
            &[Layer::new("l", "L", crate::layer::LayerKind::Raster)],
            &content,
            2,
        );
        translated.root.children[0].transform = crate::geom::Affine::translation(50.0, 20.0);
        let frame = compose_document(&translated);
        assert_eq!(pixel(&frame, 60, 30), Rgba8::WHITE);
        assert_eq!(pixel(&frame, 10, 10), Rgba8::TRANSPARENT);
    }

    #[test]
    fn translation_fractionnaire_interpole() {
        // Noir en x = 0, blanc ensuite : un décalage d'un demi-pixel produit
        // exactement 50 % de noir et 50 % de blanc en linéaire.
        let grid = Arc::new(crate::tile::TileGrid::from_fn(64, 64, |x, _| {
            if x == 0 {
                Rgba8::BLACK
            } else {
                Rgba8::WHITE
            }
        }));
        let mut content = ContentMap::new();
        content.set_raster("l", grid);
        let layer = Layer::new("l", "L", crate::layer::LayerKind::Raster)
            .with_transform(Affine::translation(-0.5, 0.0));
        let doc = DocModel::from_layers(256, 256, &[layer], &content, 1);
        let frame = compose_document(&doc);
        let color = pixel(&frame, 0, 0);
        assert_eq!(color.a, 255);
        assert!((180..=196).contains(&color.r), "{color:?}");
        assert_eq!(pixel(&frame, 10, 10), Rgba8::WHITE);
    }

    #[test]
    fn echelle_double_et_bords_interpoles() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(32, 32, Rgba8::WHITE));
        let layer = Layer::new("l", "L", crate::layer::LayerKind::Raster)
            .with_transform(Affine::scale(2.0));
        let doc = DocModel::from_layers(256, 256, &[layer], &content, 1);
        let frame = compose_document(&doc);
        // Le centre de la source reste opaque et la couverture double.
        assert_eq!(pixel(&frame, 32, 32), Rgba8::WHITE);
        assert_eq!(pixel(&frame, 62, 32), Rgba8::WHITE);
        // Le coin se fond sur les deux axes, les bords sur un seul.
        let corner = pixel(&frame, 0, 0);
        assert!(
            (130..=155).contains(&corner.a),
            "coin {corner:?}, bord {:?}",
            pixel(&frame, 63, 32)
        );
        assert!((180..=200).contains(&pixel(&frame, 1, 0).a));
        assert!((180..=200).contains(&pixel(&frame, 63, 32).a));
        // Au-delà de 64 px, plus rien.
        assert_eq!(pixel(&frame, 70, 32).a, 0);
    }

    #[test]
    fn rotation_quatre_vingt_dix_degres() {
        // Bloc blanc dans le quadrant haut-gauche du contenu : une rotation
        // horaire de 90° doit le placer en haut à droite.
        let grid = Arc::new(crate::tile::TileGrid::from_fn(64, 64, |x, y| {
            if x < 32 && y < 32 {
                Rgba8::WHITE
            } else {
                Rgba8::TRANSPARENT
            }
        }));
        let mut content = ContentMap::new();
        content.set_raster("l", grid);
        let layer = Layer::new("l", "L", crate::layer::LayerKind::Raster).with_transform(
            Affine::around(32.0, 32.0, Affine::rotation(std::f32::consts::FRAC_PI_2)),
        );
        let doc = DocModel::from_layers(256, 256, &[layer], &content, 1);
        let frame = compose_document(&doc);
        assert_eq!(pixel(&frame, 48, 16), Rgba8::WHITE);
        assert_eq!(pixel(&frame, 16, 48).a, 0);
    }

    #[test]
    fn miroir_horizontal() {
        let grid = Arc::new(crate::tile::TileGrid::from_fn(64, 64, |x, _| {
            if x < 32 {
                Rgba8::BLACK
            } else {
                Rgba8::WHITE
            }
        }));
        let mut content = ContentMap::new();
        content.set_raster("l", grid);
        let layer = Layer::new("l", "L", crate::layer::LayerKind::Raster)
            .with_transform(Affine::flip(true, false, 32.0, 32.0));
        let doc = DocModel::from_layers(256, 256, &[layer], &content, 1);
        let frame = compose_document(&doc);
        assert_eq!(pixel(&frame, 10, 10), Rgba8::WHITE);
        assert_eq!(pixel(&frame, 53, 10), Rgba8::BLACK);
    }

    #[test]
    fn masque_suit_la_translation_du_calque() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(64, 64, Rgba8::WHITE));
        content.set_mask(
            "l",
            Arc::new(crate::tile::TileGrid::from_fn(64, 64, |x, _| {
                if x < 32 {
                    Rgba8::WHITE
                } else {
                    Rgba8::BLACK
                }
            })),
        );
        let layer = Layer::new("l", "L", crate::layer::LayerKind::Raster)
            .with_transform(Affine::translation(20.0, 0.0));
        let doc = DocModel::from_layers(256, 256, &[layer], &content, 1);
        let frame = compose_document(&doc);
        assert_eq!(pixel(&frame, 10, 10).a, 0);
        assert_eq!(pixel(&frame, 30, 10), Rgba8::WHITE);
        assert_eq!(pixel(&frame, 60, 10).a, 0);
    }

    #[test]
    fn vue_decalee_correspond_a_la_fenetre_source() {
        let grid = Arc::new(crate::tile::TileGrid::from_fn(128, 128, |x, y| {
            Rgba8::rgb(x as u8, y as u8, 77)
        }));
        let mut content = ContentMap::new();
        content.set_raster("l", grid);
        let layers = [Layer::new("l", "L", crate::layer::LayerKind::Raster)];

        let view = Affine::translation(32.0, 16.0);
        let doc = DocModel::from_layers_with_view(64, 64, 128, 128, view, &layers, &content, 1);
        let frame = compose_document(&doc);
        assert_eq!(pixel(&frame, 0, 0), Rgba8::rgb(32, 16, 77));
        assert_eq!(pixel(&frame, 31, 15), Rgba8::rgb(63, 31, 77));
        assert_eq!(pixel(&frame, 63, 63), Rgba8::rgb(95, 79, 77));

        // Une vue décalée vers le haut-gauche fait sortir le coin de la source.
        let outside = Affine::translation(-32.0, -16.0);
        let doc = DocModel::from_layers_with_view(64, 64, 128, 128, outside, &layers, &content, 1);
        let frame = compose_document(&doc);
        assert_eq!(pixel(&frame, 0, 0).a, 0);
        assert_eq!(pixel(&frame, 32, 16), Rgba8::rgb(0, 0, 77));
    }

    #[test]
    fn redressement_ne_panique_pas_et_reste_centre() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(128, 128, Rgba8::WHITE));
        let layers = [Layer::new("l", "L", crate::layer::LayerKind::Raster)];
        let crop = crate::crop::CropSpec::new(0.0, 0.0, 128, 128, 30.0);
        let doc = DocModel::from_layers_with_view(
            128,
            128,
            128,
            128,
            crop.output_to_source(),
            &layers,
            &content,
            1,
        );
        let frame = compose_document(&doc);
        assert_eq!((frame.width, frame.height), (128, 128));
        // Le centre de la rotation est invariant : il lit le centre de la source.
        assert_eq!(pixel(&frame, 64, 64), Rgba8::WHITE);
        // Le coin sort de la source et reste transparent.
        assert_eq!(pixel(&frame, 0, 0).a, 0);
    }

    #[test]
    fn groupe_et_masque_avec_vue_decalee() {
        let mut content = ContentMap::new();
        content.set_raster("c", solid(128, 128, Rgba8::WHITE));
        content.set_mask(
            "g",
            Arc::new(crate::tile::TileGrid::from_fn(128, 128, |x, _| {
                if x < 64 {
                    Rgba8::WHITE
                } else {
                    Rgba8::BLACK
                }
            })),
        );
        let group = Layer::new("g", "Groupe", crate::layer::LayerKind::Group);
        let child = Layer::new("c", "Enfant", crate::layer::LayerKind::Raster).with_depth(1);
        let layers = [group, child];
        let view = Affine::translation(32.0, 16.0);
        let doc = DocModel::from_layers_with_view(64, 64, 128, 128, view, &layers, &content, 1);
        let frame = compose_document(&doc);
        // Le masque de groupe est lu dans la source : x source < 64, donc
        // sortie x < 32 pour une translation de +32.
        assert_eq!(pixel(&frame, 20, 20), Rgba8::WHITE);
        assert_eq!(pixel(&frame, 40, 20).a, 0);
    }

    #[test]
    fn transformation_d_un_groupe_s_applique_aux_enfants() {
        let mut content = ContentMap::new();
        content.set_raster("a", solid(32, 32, Rgba8::WHITE));
        let mut group = Layer::new("g", "Groupe", crate::layer::LayerKind::Group)
            .with_transform(Affine::translation(40.0, 8.0));
        group.opacity = 0.5;
        let layers = vec![
            group,
            Layer::new("a", "Enfant", crate::layer::LayerKind::Raster).with_depth(1),
        ];
        let frame = compose_document(&model_with(layers, content));
        // Le groupe est isolé (opacité 0,5) et sa transformation s'applique
        // au contenu de l'enfant : alpha 128 à l'emplacement décalé.
        let moved = pixel(&frame, 45, 12);
        assert_eq!(moved.r, 255);
        assert_eq!(moved.a, 128);
        assert_eq!(pixel(&frame, 5, 12).a, 0);
        assert_eq!(pixel(&frame, 45, 60).a, 0);
    }

    #[test]
    fn transformation_d_un_groupe_deplace_son_masque() {
        let mut content = ContentMap::new();
        content.set_raster("a", solid(32, 32, Rgba8::WHITE));
        content.set_mask(
            "g",
            Arc::new(crate::tile::TileGrid::from_fn(32, 32, |x, _| {
                if x < 16 {
                    Rgba8::WHITE
                } else {
                    Rgba8::BLACK
                }
            })),
        );
        let group = Layer::new("g", "Groupe", crate::layer::LayerKind::Group)
            .with_transform(Affine::translation(40.0, 8.0));
        let layers = vec![
            group,
            Layer::new("a", "Enfant", crate::layer::LayerKind::Raster).with_depth(1),
        ];
        let frame = compose_document(&model_with(layers, content));
        assert_eq!(pixel(&frame, 45, 12).a, 255);
        assert_eq!(pixel(&frame, 65, 12).a, 0);
    }

    #[test]
    fn reechantillonnage_plus_proche_voisin() {
        let source = vec![
            1, 2, 3, 255, 4, 5, 6, 255, //
            7, 8, 9, 255, 10, 11, 12, 255,
        ];
        let out = resample_nearest(&source, 2, 2, 1, 1);
        assert_eq!(out, vec![1, 2, 3, 255]);
        let same = resample_nearest(&source, 2, 2, 2, 2);
        assert_eq!(same, source);
        assert_eq!(resample_nearest(&source, 2, 2, 4, 4).len(), 64);
    }

    #[test]
    fn viewport_geometrie() {
        let viewport = Viewport::fit(1000, 500, 500, 250);
        assert_eq!(viewport.step_x(), 2.0);
        assert_eq!(viewport.step_y(), 2.0);
        assert_eq!(viewport.doc_rect(), Rect::from_size(1000, 500));
        let fractional = Viewport {
            x: 0.5,
            y: 0.25,
            width: 10.0,
            height: 10.0,
            out_width: 20,
            out_height: 20,
        };
        assert_eq!(fractional.doc_rect(), Rect::new(0, 0, 11, 11));
        assert_eq!(fractional.output_size(), (20, 20));
    }

    // --- M5 : calques de réglage -------------------------------------------

    #[test]
    fn reglage_exposition_eclaircit_en_dessous_et_pas_au_dessus() {
        let mut content = ContentMap::new();
        let base = Rgba8::rgb(100, 100, 100);
        content.set_raster("bas", solid(256, 256, base));
        content.set_raster(
            "haut",
            Arc::new(crate::tile::TileGrid::from_fn(256, 256, |x, y| {
                if x < 64 && y < 64 {
                    Rgba8::rgb(30, 80, 200)
                } else {
                    Rgba8::TRANSPARENT
                }
            })),
        );
        let layers = adjustment_layers(
            &[Layer::new("haut", "Haut", LayerKind::Raster)],
            &[Layer::new("bas", "Bas", LayerKind::Raster)],
        );
        let adjustments = vec![("reglage".to_string(), exposure_op(1.0))];
        let doc = render_doc(
            256,
            256,
            &layers,
            &content,
            ColorProfile::Srgb,
            &adjustments,
            1,
        );
        let frame = compose_document(&doc);
        // Le calque inférieur est éclairci par le réglage situé au-dessus.
        let lower = pixel(&frame, 10, 200);
        assert_eq!(lower.a, 255);
        assert!(lower.r > base.r && lower.g > base.g && lower.b > base.b);
        // Le calque situé au-dessus n'est pas affecté.
        assert_eq!(pixel(&frame, 10, 10), Rgba8::rgb(30, 80, 200));

        // Un réglage placé sous le calque raster s'applique à un tampon vide
        // et ne modifie donc pas le calque peint au-dessus de lui.
        let under = vec![
            Layer::new("bas", "Bas", LayerKind::Raster),
            Layer::new("reglage", "Réglage", LayerKind::Adjustment),
        ];
        let doc = render_doc(
            256,
            256,
            &under,
            &content,
            ColorProfile::Srgb,
            &adjustments,
            2,
        );
        assert_eq!(pixel(&compose_document(&doc), 10, 200), base);
    }

    #[test]
    fn reglage_opacite_visibilite_absence_et_neutre() {
        let base = Rgba8::rgb(100, 100, 100);
        let mut content = ContentMap::new();
        content.set_raster("bas", solid(256, 256, base));
        let bottom = [Layer::new("bas", "Bas", LayerKind::Raster)];
        let layers = adjustment_layers(&[], &bottom);
        let reference = compose_document(&render_doc(
            256,
            256,
            &layers,
            &content,
            ColorProfile::Srgb,
            &[],
            1,
        ));

        // Opacité 0,5 : mélange linéaire moitié original / moitié ajusté.
        let mut half = adjustment_layers(&[], &bottom);
        half[0].opacity = 0.5;
        let adjustments = vec![("reglage".to_string(), exposure_op(1.0))];
        let frame = compose_document(&render_doc(
            256,
            256,
            &half,
            &content,
            ColorProfile::Srgb,
            &adjustments,
            2,
        ));
        let expected = Rgba8::from_linear_premultiplied(expected_exposure(base, 1.0, 0.5));
        let actual = pixel(&frame, 0, 0);
        for (left, right) in [
            (actual.r, expected.r),
            (actual.g, expected.g),
            (actual.b, expected.b),
            (actual.a, expected.a),
        ] {
            assert!(
                (left as i32 - right as i32).abs() <= 1,
                "{actual:?} != {expected:?}"
            );
        }
        assert_eq!(actual.a, 255);

        // Visibilité désactivée : aucun changement.
        let mut hidden = adjustment_layers(&[], &bottom);
        hidden[0].visible = false;
        let frame = compose_document(&render_doc(
            256,
            256,
            &hidden,
            &content,
            ColorProfile::Srgb,
            &adjustments,
            3,
        ));
        assert_eq!(frame.pixels, reference.pixels);

        // Absence d'opérateur résolu : aucun changement.
        let frame = compose_document(&render_doc(
            256,
            256,
            &layers,
            &content,
            ColorProfile::Srgb,
            &[],
            4,
        ));
        assert_eq!(frame.pixels, reference.pixels);

        // Opérateur neutre (exposition 0) : aucun changement.
        let neutral = vec![("reglage".to_string(), exposure_op(0.0))];
        let frame = compose_document(&render_doc(
            256,
            256,
            &layers,
            &content,
            ColorProfile::Srgb,
            &neutral,
            5,
        ));
        assert_eq!(frame.pixels, reference.pixels);
    }

    #[test]
    fn reglage_masque_binaire_et_doux() {
        let base = Rgba8::rgb(100, 100, 100);
        let mut content = ContentMap::new();
        content.set_raster("bas", solid(256, 256, base));
        let bottom = [Layer::new("bas", "Bas", LayerKind::Raster)];
        let adjustments = vec![("reglage".to_string(), exposure_op(1.0))];

        let layers = adjustment_layers(&[], &bottom);
        content.set_mask(
            "reglage",
            Arc::new(crate::tile::TileGrid::from_fn(256, 256, |x, _| {
                if x < 128 {
                    Rgba8::WHITE
                } else {
                    Rgba8::BLACK
                }
            })),
        );
        let doc = render_doc(
            256,
            256,
            &layers,
            &content,
            ColorProfile::Srgb,
            &adjustments,
            1,
        );
        let frame = compose_document(&doc);
        assert!(pixel(&frame, 10, 10).r > base.r);
        assert_eq!(pixel(&frame, 200, 10), base);

        // Masque doux constant à 50 % : le réglage est atténué de moitié.
        content.set_mask(
            "reglage",
            Arc::new(crate::tile::TileGrid::from_fn(256, 256, |_, _| {
                Rgba8::rgb(128, 128, 128)
            })),
        );
        let doc = render_doc(
            256,
            256,
            &layers,
            &content,
            ColorProfile::Srgb,
            &adjustments,
            2,
        );
        let frame = compose_document(&doc);
        let expected =
            Rgba8::from_linear_premultiplied(expected_exposure(base, 1.0, 128.0 * (1.0 / 255.0)));
        let actual = pixel(&frame, 10, 10);
        for (left, right) in [
            (actual.r, expected.r),
            (actual.g, expected.g),
            (actual.b, expected.b),
            (actual.a, expected.a),
        ] {
            assert!(
                (left as i32 - right as i32).abs() <= 1,
                "{actual:?} != {expected:?}"
            );
        }
    }

    #[test]
    fn reglage_masque_suit_transformation_et_groupe_isole() {
        let base = Rgba8::rgb(100, 100, 100);
        let mut content = ContentMap::new();
        content.set_raster("bas", solid(256, 256, base));
        content.set_mask(
            "reglage",
            Arc::new(crate::tile::TileGrid::from_fn(64, 64, |x, _| {
                if x < 32 {
                    Rgba8::WHITE
                } else {
                    Rgba8::BLACK
                }
            })),
        );
        let adjustment = Layer::new("reglage", "Réglage", LayerKind::Adjustment)
            .with_transform(Affine::translation(20.0, 0.0));
        let layers = vec![adjustment, Layer::new("bas", "Bas", LayerKind::Raster)];
        let adjustments = vec![("reglage".to_string(), exposure_op(1.0))];
        let frame = compose_document(&render_doc(
            256,
            256,
            &layers,
            &content,
            ColorProfile::Srgb,
            &adjustments,
            1,
        ));
        // Le masque est décalé de +20 px avec le calque : x local < 32.
        assert_eq!(pixel(&frame, 10, 10), base);
        assert!(pixel(&frame, 30, 10).r > base.r);
        assert_eq!(pixel(&frame, 60, 10), base);

        // Groupe isolé (opacité 0,5) : le réglage interne n'affecte que le
        // tampon du groupe, pas le calque extérieur situé en dessous.
        let mut content = ContentMap::new();
        content.set_raster(
            "dedans",
            Arc::new(crate::tile::TileGrid::from_fn(256, 256, |x, y| {
                if x < 128 && y < 128 {
                    base
                } else {
                    Rgba8::TRANSPARENT
                }
            })),
        );
        content.set_raster("dehors", solid(256, 256, Rgba8::rgb(40, 40, 40)));
        let mut group = Layer::new("g", "Groupe", LayerKind::Group);
        group.opacity = 0.5;
        let layers = vec![
            group,
            Layer::new("reglage", "Réglage", LayerKind::Adjustment).with_depth(1),
            Layer::new("dedans", "Dedans", LayerKind::Raster).with_depth(1),
            Layer::new("dehors", "Dehors", LayerKind::Raster),
        ];
        let frame = compose_document(&render_doc(
            256,
            256,
            &layers,
            &content,
            ColorProfile::Srgb,
            &adjustments,
            2,
        ));
        // Hors de la zone du groupe, le fond extérieur reste intact.
        assert_eq!(pixel(&frame, 200, 200), Rgba8::rgb(40, 40, 40));
        // Dans le groupe, le pixel est un mélange à 50 % du calque éclairci.
        let inside = pixel(&frame, 10, 10);
        assert!(inside.r > Rgba8::rgb(40, 40, 40).r);
    }

    #[test]
    fn reglage_mode_produit_borne_et_attendu() {
        let base = Rgba8::rgb(128, 128, 128);
        let mut content = ContentMap::new();
        content.set_raster("bas", solid(256, 256, base));
        let mut layers = adjustment_layers(&[], &[Layer::new("bas", "Bas", LayerKind::Raster)]);
        layers[0].blend = BlendMode::Multiply.label().to_string();
        let adjustments = vec![("reglage".to_string(), exposure_op(1.0))];
        let frame = compose_document(&render_doc(
            256,
            256,
            &layers,
            &content,
            ColorProfile::Srgb,
            &adjustments,
            1,
        ));

        let original = base.to_linear_premultiplied();
        let adjusted = LinRgba {
            r: (original.r * 2.0).clamp(0.0, original.a),
            g: (original.g * 2.0).clamp(0.0, original.a),
            b: (original.b * 2.0).clamp(0.0, original.a),
            a: original.a,
        };
        let blended = BlendMode::Multiply.blend(original.straight(), adjusted.straight());
        let target = LinRgba {
            r: blended[0] * original.a,
            g: blended[1] * original.a,
            b: blended[2] * original.a,
            a: original.a,
        };
        let expected = Rgba8::from_linear_premultiplied(original.lerp(target, 1.0));
        let actual = pixel(&frame, 10, 10);
        assert!(
            (actual.r as i32 - expected.r as i32).abs() <= 1,
            "{actual:?} != {expected:?}"
        );
        assert_eq!(actual.a, 255);
        // Produit d'une valeur linéaire par son double : plus sombre que
        // l'original (borne attendue du mode).
        assert!(actual.r < base.r, "{actual:?}");
    }

    #[test]
    fn reglage_seul_reste_transparent() {
        let layers = [Layer::new("reglage", "Réglage", LayerKind::Adjustment)];
        let adjustments = vec![("reglage".to_string(), exposure_op(2.0))];
        let doc = render_doc(
            256,
            256,
            &layers,
            &ContentMap::new(),
            ColorProfile::Srgb,
            &adjustments,
            1,
        );
        assert!(compose_tile(&doc, TileId::new(0, 0)).is_none());
        assert!(compose_document(&doc)
            .pixels
            .iter()
            .all(|value| *value == 0));
    }

    #[test]
    fn reglage_preserve_alpha_premultiplie() {
        let base = Rgba8::new(100, 100, 100, 128);
        let mut content = ContentMap::new();
        content.set_raster("bas", solid(256, 256, base));
        let layers = adjustment_layers(&[], &[Layer::new("bas", "Bas", LayerKind::Raster)]);
        let adjustments = vec![("reglage".to_string(), exposure_op(1.0))];
        let frame = compose_document(&render_doc(
            256,
            256,
            &layers,
            &content,
            ColorProfile::Srgb,
            &adjustments,
            1,
        ));
        let out = pixel(&frame, 10, 10);
        assert_eq!(out.a, 128);
        assert!(out.r > base.r && out.g > base.g && out.b > base.b);
        assert!(out.r < 255);

        // Forte exposition : les composantes sont bornées par l'alpha de
        // sortie, qui reste inchangé.
        let strong = vec![("reglage".to_string(), exposure_op(10.0))];
        let frame = compose_document(&render_doc(
            256,
            256,
            &layers,
            &content,
            ColorProfile::Srgb,
            &strong,
            2,
        ));
        assert_eq!(pixel(&frame, 10, 10), Rgba8::new(255, 255, 255, 128));
    }

    // --- M5 : profils colorimétriques --------------------------------------

    #[test]
    fn profil_srgb_identique_a_la_conversion_historique() {
        let color = Rgba8::rgb(37, 190, 83);
        let mut content = ContentMap::new();
        content.set_raster("l", solid(64, 64, color));
        let layers = [Layer::new("l", "L", LayerKind::Raster)];
        let doc = render_doc(64, 64, &layers, &content, ColorProfile::Srgb, &[], 1);
        let expected =
            Rgba8::from_linear_premultiplied(color.to_linear_premultiplied_in(ColorProfile::Srgb));
        assert_eq!(pixel(&compose_document(&doc), 8, 8), expected);
        assert_eq!(
            color.to_linear_premultiplied_in(ColorProfile::Srgb),
            color.to_linear_premultiplied()
        );
    }

    #[test]
    fn profils_non_srgb_convertissent_les_couleurs_et_preservent_les_gris() {
        let color = Rgba8::rgb(0, 255, 0);
        let layers = [Layer::new("l", "L", LayerKind::Raster)];
        let compose = |profile: ColorProfile, color: Rgba8| {
            let mut content = ContentMap::new();
            content.set_raster("l", solid(64, 64, color));
            let doc = render_doc(64, 64, &layers, &content, profile, &[], 1);
            pixel(&compose_document(&doc), 8, 8)
        };
        let srgb = compose(ColorProfile::Srgb, color);
        for profile in [ColorProfile::DisplayP3, ColorProfile::AdobeRgb] {
            let actual = compose(profile, color);
            let expected =
                Rgba8::from_linear_premultiplied(color.to_linear_premultiplied_in(profile));
            assert_eq!(actual, expected, "profil {:?}", profile);
            // Tant que les matrices de `color.rs` sont le squelette d'identité,
            // la conversion est identique à sRGB ; dès qu'elles sont livrées,
            // le vert doit différer réellement de sRGB.
            if profile.to_linear_premultiplied(color)
                != ColorProfile::Srgb.to_linear_premultiplied(color)
            {
                assert_ne!(actual, srgb, "profil {:?} doit convertir le vert", profile);
            }

            let out = compose(profile, Rgba8::rgb(128, 128, 128));
            assert_eq!(out.r, out.g, "gris altéré par {:?} : {out:?}", profile);
            assert_eq!(out.g, out.b, "gris altéré par {:?} : {out:?}", profile);
            assert_eq!(out.a, 255);
        }
    }

    #[test]
    fn profil_applique_au_chemin_bilineaire() {
        let color = Rgba8::rgb(20, 200, 120);
        // Chemin général : transformation non entière → sample_bilinear.
        let mut content = ContentMap::new();
        content.set_raster("l", solid(64, 64, color));
        let layer = Layer::new("l", "L", LayerKind::Raster).with_transform(Affine::scale(2.0));
        for profile in [
            ColorProfile::Srgb,
            ColorProfile::DisplayP3,
            ColorProfile::AdobeRgb,
        ] {
            let doc = render_doc(
                64,
                64,
                std::slice::from_ref(&layer),
                &content,
                profile,
                &[],
                1,
            );
            let frame = compose_document(&doc);
            let expected =
                Rgba8::from_linear_premultiplied(color.to_linear_premultiplied_in(profile));
            assert_eq!(pixel(&frame, 32, 32), expected, "profil {:?}", profile);
        }

        // Les quatre coins sont convertis avant l'interpolation.
        let grid = Arc::new(crate::tile::TileGrid::from_fn(2, 2, |x, y| {
            Rgba8::rgb((x * 255) as u8, (y * 255) as u8, 77)
        }));
        for profile in [
            ColorProfile::Srgb,
            ColorProfile::DisplayP3,
            ColorProfile::AdobeRgb,
        ] {
            let reader = TileReader {
                grid: grid.as_ref(),
                effect: None,
            };
            let sampled = sample_bilinear(&reader, 0.75, 0.75, profile);
            let c00 = grid.get(0, 0).to_linear_premultiplied_in(profile);
            let c10 = grid.get(1, 0).to_linear_premultiplied_in(profile);
            let c01 = grid.get(0, 1).to_linear_premultiplied_in(profile);
            let c11 = grid.get(1, 1).to_linear_premultiplied_in(profile);
            let (i0, j0, tx, ty) = bilinear_cell(0.75, 0.75).unwrap();
            assert_eq!((i0, j0), (0, 0));
            let expected = c00.lerp(c10, tx).lerp(c01.lerp(c11, tx), ty);
            for (left, right) in [
                (sampled.r, expected.r),
                (sampled.g, expected.g),
                (sampled.b, expected.b),
                (sampled.a, expected.a),
            ] {
                assert!(
                    (left - right).abs() < 1e-6,
                    "profil {:?} : {sampled:?} != {expected:?}",
                    profile
                );
            }
        }
    }

    #[test]
    fn from_layers_with_render_transmet_les_reglages_par_id() {
        let op = exposure_op(1.5);
        let layers = vec![
            Layer::new("adj-a", "A", LayerKind::Adjustment),
            Layer::new("adj-b", "B", LayerKind::Adjustment),
        ];
        let adjustments = vec![("adj-a".to_string(), op.clone())];
        let doc = render_doc(
            16,
            16,
            &layers,
            &ContentMap::new(),
            ColorProfile::Srgb,
            &adjustments,
            1,
        );
        assert_eq!(doc.find("adj-a").unwrap().adjustment.as_ref(), Some(&op));
        assert!(doc.find("adj-b").unwrap().adjustment.is_none());

        // Les constructeurs M3/M4 n'associent aucun opérateur.
        let legacy = DocModel::from_layers(16, 16, &layers, &ContentMap::new(), 1);
        assert!(legacy.find("adj-a").unwrap().adjustment.is_none());
    }

    #[test]
    fn opacite_de_remplissage_distincte_de_l_opacite() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(256, 256, Rgba8::WHITE));

        // Opacité 1 × remplissage 0,5 = alpha 0,5.
        let mut layer = Layer::new("l", "L", LayerKind::Raster).with_fill_opacity(0.5);
        let doc = model_with(vec![layer.clone()], content.clone());
        assert_eq!(pixel(&compose_document(&doc), 10, 10).a, 128);

        // Opacité 0,5 × remplissage 0,5 = alpha 0,25 (facteurs distincts et
        // multiplicatifs dans le chemin actuel sans style séparé).
        layer.opacity = 0.5;
        let doc = model_with(vec![layer], content);
        let alpha = pixel(&compose_document(&doc), 10, 10).a;
        assert!((63..=65).contains(&alpha), "alpha inattendu : {alpha}");
    }

    #[test]
    fn parametres_de_masque_densite_inversion_desactivation_et_plume() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(256, 256, Rgba8::WHITE));
        let mask = Arc::new(crate::tile::TileGrid::from_fn(256, 256, |x, _| {
            if x < 128 {
                Rgba8::WHITE
            } else {
                Rgba8::BLACK
            }
        }));
        content.set_mask("l", mask);

        // Densité 0,5 : le blanc reste opaque, le noir devient semi-transparent.
        let layer = Layer::new("l", "L", LayerKind::Raster).with_mask_settings(0.5, 0.0, false);
        let frame = compose_document(&model_with(vec![layer], content.clone()));
        assert_eq!(pixel(&frame, 10, 10).a, 255);
        assert!((127..=129).contains(&pixel(&frame, 200, 10).a));

        // Inversion : le côté noir devient opaque et le côté blanc disparaît.
        let layer = Layer::new("l", "L", LayerKind::Raster).with_mask_settings(1.0, 0.0, true);
        let frame = compose_document(&model_with(vec![layer], content.clone()));
        assert_eq!(pixel(&frame, 10, 10).a, 0);
        assert_eq!(pixel(&frame, 200, 10).a, 255);

        // Masque désactivé : le calque est entièrement visible.
        let mut layer = Layer::new("l", "L", LayerKind::Raster);
        layer.mask_disabled = true;
        let frame = compose_document(&model_with(vec![layer], content.clone()));
        assert_eq!(pixel(&frame, 200, 10).a, 255);

        // Plume : le bord du masque est adouci au lieu d'être binaire.
        let layer = Layer::new("l", "L", LayerKind::Raster).with_mask_settings(1.0, 2.0, false);
        let frame = compose_document(&model_with(vec![layer], content));
        let edge = pixel(&frame, 127, 10).a;
        assert!(edge > 0 && edge < 255, "bord plume non adouci : {edge}");
        assert_eq!(pixel(&frame, 120, 10).a, 255);
        assert_eq!(pixel(&frame, 140, 10).a, 0);
    }

    #[test]
    fn clipping_limite_les_calques_au_alpha_de_la_base() {
        let mut content = ContentMap::new();
        content.set_raster(
            "base",
            Arc::new(crate::tile::TileGrid::from_fn(256, 256, |x, _| {
                if x < 128 {
                    Rgba8::WHITE
                } else {
                    Rgba8::TRANSPARENT
                }
            })),
        );
        content.set_raster("clip", solid(256, 256, Rgba8::rgb(20, 90, 220)));

        let clipped = Layer::new("clip", "Écrêté", LayerKind::Raster).with_clipping(true);
        let base = Layer::new("base", "Base", LayerKind::Raster);
        let frame = compose_document(&model_with(
            vec![clipped.clone(), base.clone()],
            content.clone(),
        ));
        assert_eq!(pixel(&frame, 64, 64), Rgba8::rgb(20, 90, 220));
        assert_eq!(pixel(&frame, 200, 64).a, 0);

        // Sans clipping, le calque supérieur couvre tout le canevas.
        let clipped = Layer::new("clip", "Écrêté", LayerKind::Raster);
        let frame = compose_document(&model_with(vec![clipped, base], content));
        assert_eq!(pixel(&frame, 200, 64), Rgba8::rgb(20, 90, 220));
    }
}
