//! DTO plats échangés avec Dart.
//!
//! Aucun DTO ne contient de type propriétaire d'une autre crate : tout est
//! défini ici pour que `flutter_rust_bridge` génère des classes Dart simples.
//! Les enums sont volontairement C-style (pas de variante porteuse de données)
//! afin d'éviter la dépendance `freezed`.

/// Nature d'un calque.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerKindDto {
    /// Calque pixel.
    Raster,
    /// Groupe de calques.
    Group,
    /// Calque texte.
    Text,
    /// Calque vectoriel.
    Vector,
    /// Calque de réglage non destructif.
    Adjustment,
    /// Calque de remplissage (couleur unie ou dégradé, forme vectorielle).
    Fill,
}

/// Nature du changement diffusé par un événement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKindDto {
    /// Document créé, ouvert ou fermé.
    Document,
    /// Arbre de calques modifié.
    Layers,
    /// Historique modifié.
    History,
    /// Préférences d'affichage.
    View,
    /// Outil actif modifié.
    Tool,
    /// Préférences persistantes modifiées.
    Preferences,
    /// Valeurs de contrôles modifiées.
    Controls,
    /// Pile de réglages modifiée.
    Adjustments,
    /// Pixels peints, recadrage ou transformation de calque modifiés.
    Content,
    /// Sélection active modifiée.
    Selection,
}

/// Document ouvert dans la session.
#[derive(Clone, Debug, PartialEq)]
pub struct DocumentDto {
    /// Nom affiché, sans extension.
    pub name: String,
    /// Largeur en pixels.
    pub width: u32,
    /// Hauteur en pixels.
    pub height: u32,
    /// Résolution en points par pouce.
    pub resolution: f32,
    /// Espace colorimétrique de travail.
    pub color_space: String,
    /// Profondeur de bits déclarée.
    pub bit_depth: u8,
    /// Vrai dès qu'une commande a modifié le document.
    pub dirty: bool,
    /// Graine de l'aperçu provisoire.
    pub seed: u32,
}

/// Transformation affine d'un calque.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransformDto {
    /// Coefficient `x·x`.
    pub a: f32,
    /// Coefficient `x·y`.
    pub b: f32,
    /// Coefficient `y·x`.
    pub c: f32,
    /// Coefficient `y·y`.
    pub d: f32,
    /// Translation horizontale.
    pub e: f32,
    /// Translation verticale.
    pub f: f32,
}

/// Point flottant en coordonnées document.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointDto {
    /// Abscisse.
    pub x: f32,
    /// Ordonnée.
    pub y: f32,
}

/// Résumé de la sélection active.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectionInfoDto {
    /// Boîte englobante de la sélection.
    pub bounds: RectDto,
    /// Couverture moyenne `[0, 1]`.
    pub coverage: f64,
    /// Contours fermés de la sélection (un polygone par contour).
    pub outline: Vec<Vec<PointDto>>,
}

/// Recadrage non destructif actif.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropInfoDto {
    /// Coin haut-gauche de la fenêtre dans le document source.
    pub x: f32,
    /// Ordonnée du coin haut-gauche.
    pub y: f32,
    /// Largeur de sortie.
    pub width: u32,
    /// Hauteur de sortie.
    pub height: u32,
    /// Angle de redressement en degrés.
    pub angle_degrees: f32,
}

/// Instance d'effet non destructif attachée à un calque (M8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectInstanceDto {
    /// Identifiant unique d'instance (contrôles sous `effect:<id>`).
    pub id: String,
    /// Identifiant catalogue de l'effet (`gaussian`, `posterize`…).
    pub effect_id: String,
    /// Activation ; un effet désactivé est une identité exacte.
    pub enabled: bool,
}

/// Calque tel qu'affiché dans le panneau.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerDto {
    /// Identifiant stable.
    pub id: String,
    /// Nom affiché.
    pub name: String,
    /// Nature du calque.
    pub kind: LayerKindDto,
    /// Opacité `[0, 1]`.
    pub opacity: f32,
    /// Opacité de remplissage distincte `[0, 1]`.
    pub fill_opacity: f32,
    /// Mode de fusion.
    pub blend: String,
    /// Visibilité.
    pub visible: bool,
    /// Verrouillage global.
    pub locked: bool,
    /// Verrouillage de la transparence.
    pub lock_transparency: bool,
    /// Verrouillage de la position.
    pub lock_position: bool,
    /// Présence d'un masque.
    pub has_mask: bool,
    /// Calque écrêté au calque de base inférieur.
    pub clipping: bool,
    /// Densité du masque `[0, 1]`.
    pub mask_density: f32,
    /// Plume du masque en pixels.
    pub mask_feather: f32,
    /// Masque inversé.
    pub mask_inverted: bool,
    /// Masque lié au calque.
    pub mask_linked: bool,
    /// Masque désactivé.
    pub mask_disabled: bool,
    /// Profondeur d'indentation dans le panneau.
    pub depth: u32,
    /// Sous-titre affiché (taille, police, résumé de réglage…).
    pub subtitle: Option<String>,
    /// État déplié d'un groupe.
    pub expanded: bool,
    /// Transformation du calque.
    pub transform: TransformDto,
    /// Données vectorielles (calque `Vector`, M7).
    pub vector: Option<VectorDataDto>,
    /// Données texte (calque `Text`, M7).
    pub text: Option<TextDataDto>,
    /// Style de calque non destructif (M7).
    pub styles: Option<LayerStyleDto>,
    /// Contenu d'un calque de remplissage (couleur unie ou dégradé).
    pub fill: Option<FillDto>,
    /// Masque vectoriel attaché au calque.
    pub vector_mask: Option<VectorDataDto>,
    /// Pile ordonnée d'effets non destructifs (M8), vide par défaut.
    pub effects: Vec<EffectInstanceDto>,
    /// Abscisse de la boîte englobante du contenu (repère local du calque).
    pub bounds_x: i32,
    /// Ordonnée de la boîte englobante du contenu (repère local du calque).
    pub bounds_y: i32,
    /// Largeur de la boîte englobante du contenu (0 si calque vide).
    pub width: u32,
    /// Hauteur de la boîte englobante du contenu (0 si calque vide).
    pub height: u32,
}

/// Point flottant en coordonnées document (M7).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2Dto {
    /// Abscisse.
    pub x: f32,
    /// Ordonnée.
    pub y: f32,
}

/// Nœud d'un tracé de Bézier (M7).
#[derive(Clone, Debug, PartialEq)]
pub struct PathNodeDto {
    /// Point d'ancrage.
    pub point: Vec2Dto,
    /// Poignée entrante relative à l'ancre.
    pub in_handle: Option<Vec2Dto>,
    /// Poignée sortante relative à l'ancre.
    pub out_handle: Option<Vec2Dto>,
    /// Nœud lisse (poignées colinéaires).
    pub smooth: bool,
}

/// Sous-tracé ouvert ou fermé (M7).
#[derive(Clone, Debug, PartialEq)]
pub struct SubpathDto {
    /// Nœuds dans l'ordre du tracé.
    pub nodes: Vec<PathNodeDto>,
    /// Vrai si le dernier nœud se referme sur le premier.
    pub closed: bool,
}

/// Tracé vectoriel composé de sous-tracés (M7).
#[derive(Clone, Debug, PartialEq)]
pub struct VectorPathDto {
    /// Sous-tracés.
    pub subpaths: Vec<SubpathDto>,
}

/// Géométrie d'une forme prête à l'emploi (M7).
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeGeometryDto {
    /// Nature stable (`rectangle`, `ellipse`, `star`…).
    pub kind: String,
    /// Coin haut-gauche de la boîte englobante.
    pub x: f32,
    /// Ordonnée du coin haut-gauche.
    pub y: f32,
    /// Largeur de la boîte englobante.
    pub width: f32,
    /// Hauteur de la boîte englobante.
    pub height: f32,
    /// Rayon d'arrondi (rectangle arrondi).
    pub corner_radius: f32,
    /// Nombre de côtés/branches (polygone, étoile).
    pub sides: u32,
    /// Rapport du rayon interne (étoile).
    pub inner_ratio: f32,
}

/// Arrêt de dégradé (M7).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientStopDto {
    /// Position `[0, 1]`.
    pub offset: f32,
    /// Couleur ARGB (`0xAARRGGBB`).
    pub color_argb: u32,
}

/// Remplissage d'un tracé ou d'un style (M7).
///
/// `kind` vaut `solid`, `linear` ou `radial`. Pour `solid`, seule
/// `color_argb` est utilisée ; pour `linear`, `start`/`end`/`stops` ; pour
/// `radial`, `center`/`radius`/`stops`.
#[derive(Clone, Debug, PartialEq)]
pub struct FillDto {
    /// Nature du remplissage (`solid`, `linear`, `radial`).
    pub kind: String,
    /// Couleur ARGB pour un remplissage uni.
    pub color_argb: Option<u32>,
    /// Début du vecteur de dégradé linéaire.
    pub start: Option<Vec2Dto>,
    /// Fin du vecteur de dégradé linéaire.
    pub end: Option<Vec2Dto>,
    /// Centre du dégradé radial.
    pub center: Option<Vec2Dto>,
    /// Rayon du dégradé radial.
    pub radius: f32,
    /// Arrêts de dégradé.
    pub stops: Vec<GradientStopDto>,
}

/// Contour d'un tracé vectoriel (M7).
#[derive(Clone, Debug, PartialEq)]
pub struct PathStrokeDto {
    /// Couleur ARGB (`0xAARRGGBB`).
    pub color_argb: u32,
    /// Épaisseur en pixels.
    pub width: f32,
    /// Extrémité (`butt`, `round`, `square`).
    pub cap: String,
    /// Jonction (`miter`, `round`, `bevel`).
    pub join: String,
    /// Motif de tirets en pixels (vide = continu).
    pub dash: Vec<f32>,
    /// Dégradé optionnel du contour (sinon `color_argb` est utilisé).
    pub gradient: Option<FillDto>,
    /// Opacité du contour dans `[0, 1]` (défaut `1.0`).
    pub opacity: f32,
}

/// Données d'un calque vectoriel (M7).
#[derive(Clone, Debug, PartialEq)]
pub struct VectorDataDto {
    /// Forme paramétrique d'origine, si présente.
    pub shape: Option<ShapeGeometryDto>,
    /// Tracé résolu.
    pub path: VectorPathDto,
    /// Remplissage, `None` = aucun.
    pub fill: Option<FillDto>,
    /// Contour, `None` = aucun.
    pub stroke: Option<PathStrokeDto>,
    /// Remplissages multiples empilés (prioritaires sur `fill` s'ils sont non
    /// vides).
    pub fills: Vec<FillDto>,
    /// Contours multiples empilés (prioritaires sur `stroke` s'ils sont non
    /// vides).
    pub strokes: Vec<PathStrokeDto>,
    /// Règle de remplissage (`nonzero` ou `evenodd`).
    pub fill_rule: String,
}

/// Ombre portée externe d'un style de calque (M7).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropShadowDto {
    /// Couleur ARGB (`0xAARRGGBB`).
    pub color_argb: u32,
    /// Décalage horizontal en pixels.
    pub offset_x: f32,
    /// Décalage vertical en pixels.
    pub offset_y: f32,
    /// Rayon de flou en pixels.
    pub blur: f32,
    /// Dilatation de la silhouette avant flou.
    pub spread: f32,
}

/// Contour d'un style de calque (M7).
#[derive(Clone, Debug, PartialEq)]
pub struct StyleStrokeDto {
    /// Couleur ARGB (`0xAARRGGBB`).
    pub color_argb: u32,
    /// Épaisseur en pixels.
    pub width: f32,
    /// Position (`outside`, `center`, `inside`).
    pub position: String,
}

/// Ombre interne d'un style de calque (PP.5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InnerShadowDto {
    /// Couleur ARGB (`0xAARRGGBB`).
    pub color_argb: u32,
    /// Décalage horizontal en pixels.
    pub offset_x: f32,
    /// Décalage vertical en pixels.
    pub offset_y: f32,
    /// Rayon de flou en pixels.
    pub blur: f32,
    /// Choke : étend l'ombre vers l'intérieur.
    pub spread: f32,
}

/// Lueur externe ou interne d'un style de calque (PP.5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlowDto {
    /// Couleur ARGB (`0xAARRGGBB`).
    pub color_argb: u32,
    /// Rayon de flou en pixels.
    pub blur: f32,
    /// Dilatation (positive) ou contraction (négative) avant flou.
    pub spread: f32,
}

/// Biseau / relief directionnel d'un style de calque (PP.5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BevelDto {
    /// Profondeur du biseau en pixels.
    pub size: f32,
    /// Angle de la lumière en degrés.
    pub angle_degrees: f32,
    /// Altitude de la lumière en degrés (`0..=90`).
    pub altitude: f32,
    /// Adoucissement supplémentaire en pixels.
    pub soften: f32,
    /// Couleur de la face éclairée (ARGB).
    pub highlight_color_argb: u32,
    /// Couleur de la face ombrée (ARGB).
    pub shadow_color_argb: u32,
}

/// Satin d'un style de calque (PP.5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SatinDto {
    /// Couleur ARGB (`0xAARRGGBB`).
    pub color_argb: u32,
    /// Angle de l'axe du motif en degrés.
    pub angle_degrees: f32,
    /// Décalage du motif en pixels.
    pub distance: f32,
    /// Largeur caractéristique des bandes en pixels.
    pub size: f32,
    /// Rayon de flou en pixels.
    pub blur: f32,
}

/// Style de calque non destructif (M7 + PP.5).
#[derive(Clone, Debug, PartialEq)]
pub struct LayerStyleDto {
    /// Contour historique (premier contour de la liste effective).
    pub stroke: Option<StyleStrokeDto>,
    /// Contours multiples empilés.
    pub strokes: Vec<StyleStrokeDto>,
    /// Ombres portées.
    pub shadows: Vec<DropShadowDto>,
    /// Remplissage par-dessus la silhouette.
    pub fill: Option<FillDto>,
    /// Ombres internes.
    pub inner_shadows: Vec<InnerShadowDto>,
    /// Lueur externe.
    pub outer_glow: Option<GlowDto>,
    /// Lueur interne.
    pub inner_glow: Option<GlowDto>,
    /// Biseau / relief.
    pub bevel: Option<BevelDto>,
    /// Satin.
    pub satin: Option<SatinDto>,
}

/// Paramètres d'un calque texte (M7).
#[derive(Clone, Debug, PartialEq)]
pub struct TextDataDto {
    /// Contenu textuel.
    pub content: String,
    /// Famille de police.
    pub font_family: String,
    /// Corps en pixels.
    pub font_size: f32,
    /// Graisse (`300` … `900`).
    pub font_weight: u32,
    /// Couleur ARGB (`0xAARRGGBB`).
    pub color_argb: u32,
    /// Alignement (`left`, `center`, `right`, `justify`).
    pub align: String,
    /// Interlettrage en em.
    pub tracking: f32,
    /// Interligne en em.
    pub line_height: f32,
    /// Active les ligatures typographiques.
    pub ligatures: bool,
    /// Abscisse de la boîte dans le repère du calque.
    pub x: f32,
    /// Ordonnée de la boîte dans le repère du calque.
    pub y: f32,
    /// Largeur délimitée de la boîte texte.
    pub box_width: f32,
    /// Hauteur délimitée de la boîte texte.
    pub box_height: f32,
    /// Débordement vertical (`clip` ou `visible`).
    pub overflow: String,
    /// Italique (style de base).
    pub italic: bool,
    /// Crénage en em (style de base).
    pub kerning: f32,
    /// Décalage de ligne de base en pixels (style de base).
    pub baseline_shift: f32,
    /// Échelle horizontale des glyphes (style de base).
    pub horizontal_scale: f32,
    /// Échelle verticale des glyphes (style de base).
    pub vertical_scale: f32,
    /// Souligné (style de base).
    pub underline: bool,
    /// Barré (style de base).
    pub strikethrough: bool,
    /// Espace avant paragraphe en pixels.
    pub space_before: f32,
    /// Espace après paragraphe en pixels.
    pub space_after: f32,
    /// Retrait de première ligne en pixels.
    pub first_line_indent: f32,
    /// Retrait de début en pixels.
    pub start_indent: f32,
    /// Retrait de fin en pixels.
    pub end_indent: f32,
    /// Césure automatique (propriété PSD conservée).
    pub hyphenation: bool,
    /// Sens de base (`ltr` ou `rtl`).
    pub direction: String,
    /// Origine sémantique PSD (`point` ou `paragraph`).
    pub origin: String,
    /// Ancre d'origine d'un texte ponctuel converti.
    pub point_origin: Option<Vec2Dto>,
    /// Surcharges de style de caractère par plage UTF-16.
    pub character_runs: Vec<TextCharacterStyleRunDto>,
    /// Surcharges de style de paragraphe par plage UTF-16.
    pub paragraph_runs: Vec<TextParagraphStyleRunDto>,
    /// Calque vectoriel portant le tracé (texte sur tracé).
    pub path_layer_id: Option<String>,
    /// Départ le long du tracé `[0, 1]`.
    pub path_offset: f32,
    /// Inverse le sens de lecture le long du tracé.
    pub path_flip: bool,
    /// Espacement supplémentaire entre glyphes sur tracé (en em).
    pub path_spacing: f32,
}

/// Plage de texte en unités UTF-16 (convention PSD).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextRangeDto {
    /// Début de plage.
    pub start: u32,
    /// Longueur de plage.
    pub length: u32,
}

/// Style de caractère d'une plage de texte.
#[derive(Clone, Debug, PartialEq)]
pub struct TextCharacterStyleDto {
    /// Famille de police.
    pub font_family: String,
    /// Corps en pixels.
    pub font_size: f32,
    /// Graisse.
    pub font_weight: u32,
    /// Italique.
    pub italic: bool,
    /// Couleur ARGB.
    pub color_argb: u32,
    /// Interlettrage en em.
    pub tracking: f32,
    /// Crénage en em.
    pub kerning: f32,
    /// Décalage de ligne de base en pixels.
    pub baseline_shift: f32,
    /// Échelle horizontale.
    pub horizontal_scale: f32,
    /// Échelle verticale.
    pub vertical_scale: f32,
    /// Ligatures.
    pub ligatures: bool,
    /// Souligné.
    pub underline: bool,
    /// Barré.
    pub strikethrough: bool,
}

/// Surcharge de style de caractère sur une plage.
#[derive(Clone, Debug, PartialEq)]
pub struct TextCharacterStyleRunDto {
    /// Plage couverte.
    pub range: TextRangeDto,
    /// Style appliqué.
    pub style: TextCharacterStyleDto,
}

/// Style de paragraphe d'une plage de texte.
#[derive(Clone, Debug, PartialEq)]
pub struct TextParagraphStyleDto {
    /// Alignement (`left`, `center`, `right`, `justify`).
    pub align: String,
    /// Interligne en em.
    pub line_height: f32,
    /// Espace avant en pixels.
    pub space_before: f32,
    /// Espace après en pixels.
    pub space_after: f32,
    /// Retrait de première ligne en pixels.
    pub first_line_indent: f32,
    /// Retrait de début en pixels.
    pub start_indent: f32,
    /// Retrait de fin en pixels.
    pub end_indent: f32,
    /// Césure automatique.
    pub hyphenation: bool,
    /// Sens de base (`ltr` ou `rtl`).
    pub direction: String,
}

/// Surcharge de style de paragraphe sur une plage.
#[derive(Clone, Debug, PartialEq)]
pub struct TextParagraphStyleRunDto {
    /// Plage couverte.
    pub range: TextRangeDto,
    /// Style appliqué.
    pub style: TextParagraphStyleDto,
}

/// Entrée de la liste des documents récents.
#[derive(Clone, Debug, PartialEq)]
pub struct RecentDocumentDto {
    /// Nom du document.
    pub name: String,
    /// Taille affichée (« 2480 × 3508 px »).
    pub size: String,
    /// Ancienneté affichée (« hier », « lundi »…).
    pub age: String,
    /// Graine de l'aperçu.
    pub seed: u32,
    /// Emplacement système (URI/chemin), absent pour un projet temporaire.
    pub location: Option<String>,
    /// Vrai si le projet n'est pas encore enregistré dans le système.
    pub temporary: bool,
}

/// Entrée de l'historique (annulation / rétablissement).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntryDto {
    /// Libellé affiché.
    pub label: String,
    /// Nom d'icône stable, résolu côté Flutter.
    pub icon: String,
}

/// Métadonnées d'un réglage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdjustmentInfoDto {
    /// Identifiant du réglage (`exposure`, `colorBalance`…).
    pub id: String,
    /// Nom affiché.
    pub name: String,
    /// Catégorie affichée.
    pub category: String,
    /// Résumé affiché.
    pub summary: String,
}

/// Réglage appliqué à la pile du document.
#[derive(Clone, Debug, PartialEq)]
pub struct AppliedAdjustmentDto {
    /// Identifiant d'instance.
    pub instance_id: String,
    /// Métadonnées du réglage.
    pub info: AdjustmentInfoDto,
    /// Activation.
    pub enabled: bool,
}

/// Aperçu provisoire du canevas.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PreviewDto {
    /// Exposition cumulée, en IL.
    pub exposure: f64,
    /// Contraste cumulé `[-1, 1]`.
    pub contrast: f64,
    /// Saturation cumulée `[-1, 1]`.
    pub saturation: f64,
    /// Température normalisée `[-1, 1]`.
    pub temperature: f64,
}

/// Préférences persistantes de l'application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreferencesDto {
    /// Enregistrement automatique.
    pub autosave: bool,
    /// Période d'enregistrement automatique, en secondes.
    pub autosave_seconds: u32,
    /// Langue de l'interface.
    pub language: String,
    /// Nom du thème.
    pub theme_name: String,
    /// Interpolation d'affichage.
    pub interpolation: String,
    /// Curseur de pinceau.
    pub brush_cursor: bool,
    /// Côté du rail d'outils.
    pub tool_rail_side: String,
    /// Panneaux compacts.
    pub compact_panels: bool,
}

/// Valeur numérique de contrôle fournie avec un réglage appliqué (M5).
#[derive(Clone, Debug, PartialEq)]
pub struct ControlNumberDto {
    /// Identifiant du contrôle dans le descripteur.
    pub control_id: String,
    /// Valeur numérique explicite.
    pub value: f64,
}

/// Valeur de choix de contrôle fournie avec un réglage appliqué (M5).
#[derive(Clone, Debug, PartialEq)]
pub struct ControlChoiceDto {
    /// Identifiant du contrôle dans le descripteur.
    pub control_id: String,
    /// Libellé de l'option choisie.
    pub value: String,
}

/// Histogramme 256 classes par canal (M5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistogramDto {
    /// Canal rouge.
    pub red: Vec<u32>,
    /// Canal vert.
    pub green: Vec<u32>,
    /// Canal bleu.
    pub blue: Vec<u32>,
    /// Luminance relative (Rec. 709).
    pub luma: Vec<u32>,
}

/// Dérogation explicite d'un contrôle.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlEntryDto {
    /// Propriétaire (`adj:<id>`, `tool:<id>`…).
    pub owner_id: String,
    /// Identifiant du contrôle dans le descripteur.
    pub control_id: String,
    /// Valeur numérique explicite.
    pub number: Option<f64>,
    /// Valeur de choix explicite.
    pub choice: Option<String>,
}

/// Diagnostic du moteur de rendu exposé à Dart (M9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RendererDiagnosticsDto {
    /// Backend actif : `cpu`, `gpu` ou `null`.
    pub active_backend: String,
    /// Préférence résolue : `auto`, `cpu` ou `gpu`.
    pub preference: String,
    /// La feature Cargo `gpu` est compilée dans la bibliothèque native.
    pub gpu_feature_enabled: bool,
    /// La plateforme cible supporte un backend GPU natif.
    pub gpu_platform_supported: bool,
    /// Un renderer GPU est initialisé et actif.
    pub gpu_available: bool,
    /// Une tentative d'initialisation GPU a été effectuée.
    pub gpu_attempted: bool,
    /// Le CPU est actif alors que le GPU était demandé ou attendu.
    pub fallback_active: bool,
    /// Raison stable du repli ou de l'indisponibilité GPU.
    pub fallback_reason: Option<String>,
    /// Adaptateur GPU (diagnostic).
    pub adapter_name: Option<String>,
    /// Backend graphique (`metal`, `vulkan`…).
    pub device_backend: Option<String>,
    /// Dimension maximale de texture 2D (`0` si inconnue).
    pub max_texture_dimension_2d: u32,
    /// Passe compute disponible.
    pub supports_compute: bool,
    /// Surface externe zéro-copie (Android) disponible.
    pub supports_external_surface: bool,
    /// Chemin zéro-copie Android activé sur cette plateforme.
    pub zero_copy_available: bool,
}

impl Default for RendererDiagnosticsDto {
    fn default() -> Self {
        Self {
            active_backend: "cpu".to_string(),
            preference: "auto".to_string(),
            gpu_feature_enabled: false,
            gpu_platform_supported: false,
            gpu_available: false,
            gpu_attempted: false,
            fallback_active: false,
            fallback_reason: None,
            adapter_name: None,
            device_backend: None,
            max_texture_dimension_2d: 0,
            supports_compute: false,
            supports_external_surface: false,
            zero_copy_available: false,
        }
    }
}

/// Instantané complet et immuable de la session.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionSnapshotDto {
    /// Numéro de génération, strictement croissant.
    pub generation: u64,
    /// Document ouvert, s'il y en a un.
    pub document: Option<DocumentDto>,
    /// Calques, dans l'ordre d'affichage du panneau.
    pub layers: Vec<LayerDto>,
    /// Calque sélectionné (peut être absent).
    pub selected_layer: Option<String>,
    /// Emplacement système du document courant (absent si temporaire).
    pub document_location: Option<String>,
    /// Documents récents.
    pub recents: Vec<RecentDocumentDto>,
    /// Outil actif.
    pub active_tool: String,
    /// Règles affichées.
    pub show_rulers: bool,
    /// Grille affichée.
    pub show_grid: bool,
    /// Repères affichés.
    pub show_guides: bool,
    /// Magnétisme actif.
    pub snap_enabled: bool,
    /// Espace de travail.
    pub workspace: String,
    /// Réglages appliqués.
    pub applied_adjustments: Vec<AppliedAdjustmentDto>,
    /// Entrées d'historique.
    pub history: Vec<HistoryEntryDto>,
    /// Index courant de l'historique (`-1` si vide).
    pub history_index: i64,
    /// Annulation possible.
    pub can_undo: bool,
    /// Rétablissement possible.
    pub can_redo: bool,
    /// Aperçu provisoire du canevas.
    pub preview: PreviewDto,
    /// Préférences.
    pub preferences: PreferencesDto,
    /// Profondeur d'historique.
    pub undo_depth: u32,
    /// Dérogations de contrôles.
    pub controls: Vec<ControlEntryDto>,
    /// Révision de contenu (rendu) de la session.
    pub render_revision: u64,
    /// Sélection active, si elle n'est pas vide.
    pub selection: Option<SelectionInfoDto>,
    /// Recadrage non destructif actif.
    pub crop: Option<CropInfoDto>,
    /// Vrai si l'aperçu contourne les réglages (avant/après M5).
    pub preview_bypass: bool,
    /// Diagnostic du moteur de rendu de la session (M9).
    pub renderer: RendererDiagnosticsDto,
}

/// Événement diffusé après application d'un lot de commandes.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionEventDto {
    /// Génération de l'instantané.
    pub generation: u64,
    /// Nature du dernier changement du lot.
    pub kind: EventKindDto,
    /// Instantané complet.
    pub snapshot: SessionSnapshotDto,
}

/// Spécification de création d'un document.
#[derive(Clone, Debug, PartialEq)]
pub struct NewDocumentSpecDto {
    /// Nom du document.
    pub name: String,
    /// Largeur en pixels.
    pub width: u32,
    /// Hauteur en pixels.
    pub height: u32,
    /// Résolution en points par pouce.
    pub resolution: f32,
    /// Espace colorimétrique.
    pub color_space: String,
    /// Profondeur de bits.
    pub bit_depth: u8,
    /// Fond : `Transparent`, `Blanc`, `Noir` ou `Couleur personnalisée`.
    pub background: String,
}

/// Paramètres d'export choisis dans l'interface.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportSettingsDto {
    /// Format (`png`, `jpeg`, `webp`…).
    pub format: String,
    /// Qualité `[0, 1]`.
    pub quality: f64,
    /// Échelle `[0.01, 4]`.
    pub scale: f64,
    /// Profil colorimétrique de sortie.
    pub profile: String,
    /// Conserver les métadonnées.
    pub keep_metadata: bool,
    /// Conserver la transparence.
    pub transparent: bool,
}

/// Fichier encodé produit par un export réel (M6).
#[derive(Clone, Debug, PartialEq)]
pub struct ExportFileDto {
    /// Octets encodés dans le format demandé.
    pub bytes: Vec<u8>,
    /// Nom de fichier proposé (extension canonique).
    pub file_name: String,
    /// Type MIME du fichier encodé.
    pub mime_type: String,
    /// Message affiché à l'utilisateur.
    pub message: String,
    /// Largeur effective en pixels.
    pub width: u32,
    /// Hauteur effective en pixels.
    pub height: u32,
    /// Avertissements de compatibilité (ex. calques aplatis en proxys PSD).
    pub warnings: Vec<String>,
}

/// Entrée du rapport d'import PSD (P3.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsdImportIssueDto {
    /// Fonctionnalité PSD concernée (`texte`, `vecteur`, `image_fusionnée`…).
    pub feature: String,
    /// Nom du calque concerné (vide pour un élément global).
    pub layer_name: String,
    /// Action appliquée (`native`, `approximated`, `converted_destructive`, `ignored`, `unsupported`).
    pub action: String,
    /// Message lisible.
    pub message: String,
    /// Gravité (`info`, `warning`, `error`).
    pub severity: String,
}

/// Rapport structuré d'import PSD (P3.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsdImportReportDto {
    /// Nom du fichier source.
    pub file_name: String,
    /// Version PSD (1) ou PSB (2).
    pub version: u16,
    /// Largeur du document importé.
    pub width: u32,
    /// Hauteur du document importé.
    pub height: u32,
    /// Profondeur en bits par canal du PSD source.
    pub bit_depth: u16,
    /// Mode couleur PSD source.
    pub color_mode: u16,
    /// Nombre de calques lus (hors marqueurs de fin de groupe).
    pub layers_read: u32,
    /// Nombre de groupes lus.
    pub groups_read: u32,
    /// Vrai si l'image fusionnée a servi de repli.
    pub composite_used: bool,
    /// Éléments natifs, approximés, convertis ou non pris en charge.
    pub issues: Vec<PsdImportIssueDto>,
    /// Politique appliquée (`strict`, `visual`, `automatic`).
    pub policy: String,
    /// Vrai si les conversions destructives ont été autorisées.
    pub destructive_allowed: bool,
    /// Le PSD source reste intact après import.
    pub source_intact: bool,
}

/// Rectangle en coordonnées entières.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RectDto {
    /// Abscisse du coin haut-gauche.
    pub x: i32,
    /// Ordonnée du coin haut-gauche.
    pub y: i32,
    /// Largeur en pixels.
    pub width: i32,
    /// Hauteur en pixels.
    pub height: i32,
}

/// Fenêtre du document demandée au moteur de rendu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportRequestDto {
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

/// Frame composée du viewport.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameDto {
    /// Largeur en pixels écran.
    pub width: u32,
    /// Hauteur en pixels écran.
    pub height: u32,
    /// Pixels RGBA8 sRGB ligne par ligne : droits par défaut, ou prémultipliés
    /// quand [`FrameDto::premultiplied`] est vrai.
    pub pixels: Vec<u8>,
    /// Révision du document composé.
    pub revision: u64,
    /// Génération de la session au moment du rendu.
    pub generation: u64,
    /// Régions modifiées depuis la frame précédente (coordonnées écran).
    pub dirty: Vec<RectDto>,
    /// Région couverte par `pixels` quand la frame ne transporte qu'une mise
    /// à jour partielle ; `None` quand `pixels` couvre toute la frame.
    pub region: Option<RectDto>,
    /// Vrai si `pixels` sont déjà RGBA8 sRGB **prémultipliés** (frames du
    /// moteur GPU) ; faux pour le contrat historique RGBA8 sRGB droit (frames
    /// CPU). Le client peut alors appeler `decodeImageFromPixels` directement
    /// sans conversion O(n) côté Dart.
    pub premultiplied: bool,
}

/// Résultat léger d'une demande de présentation directe du viewport
/// (chemin zéro-copie Android).
///
/// Aucun pixel n'est transporté. Si `presented` est faux, le client appelle
/// le chemin de repli existant `request_viewport` pour obtenir un `FrameDto`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewportPresentDto {
    /// Vrai si la frame a été composée et présentée sur la surface attachée.
    pub presented: bool,
    /// Largeur rendue en pixels (0 si non présentée).
    pub width: u32,
    /// Hauteur rendue en pixels (0 si non présentée).
    pub height: u32,
    /// Révision du document composé (0 si non présentée).
    pub revision: u64,
    /// Génération de session au moment de la demande.
    pub generation: u64,
    /// Raison du repli si `presented` est faux (`surface_not_attached`…).
    pub fallback_reason: Option<String>,
}

/// Erreur typée traversant le pont FFI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PixelityError {
    /// Code stable (`no_document`, `layer_not_found`…).
    pub code: String,
    /// Message affichable à l'utilisateur.
    pub message: String,
    /// Détail technique optionnel.
    pub detail: Option<String>,
}
