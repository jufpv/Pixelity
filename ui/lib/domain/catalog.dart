import 'package:material_ui/material_ui.dart';

import 'controls.dart';
import 'models.dart';

/// Catalogue de l'interface : outils, réglages, effets, pinceaux, formes,
/// exposés sous forme de descripteurs.
///
/// Les descripteurs restent côté Flutter en M2 (la session Rust ne manipule que
/// les valeurs) ; leur génération depuis le cœur est prévue avec les réglages en
/// M5 (voir docs/ARCHITECTURE.md §9).

/// Couleur par défaut d'un outil qui propose une couleur (l'ancienne couleur
/// d'avant-plan globale est remplacée par des réglages `tool:<id>/color`).
const int defaultToolColor = 0xFFF2E6D8;
const double defaultToolColorValue = 0xFFF2E6D8;

// ---------------------------------------------------------------------------
// Outils
// ---------------------------------------------------------------------------

const _mode4 = ControlSpec(
  id: 'mode',
  label: 'Mode',
  kind: ControlKind.choice,
  options: ['Nouveau', 'Ajouter', 'Soustraire', 'Intersection'],
  defaultChoice: 'Nouveau',
);
const _feather = ControlSpec(
  id: 'feather',
  label: 'Contour progressif',
  kind: ControlKind.slider,
  min: 0,
  max: 250,
  defaultValue: 0,
  step: 1,
  unit: 'px',
);
const _growRadius = ControlSpec(
  id: 'growRadius',
  label: 'Rayon de modification',
  kind: ControlKind.slider,
  min: 1,
  max: 100,
  defaultValue: 10,
  step: 1,
  unit: 'px',
);

/// Actions communes de modification de la sélection active (SEL-07).
const List<ControlSpec> _selectionActions = [
  ControlSpec(
    id: 'invert',
    label: 'Inverser la sélection',
    kind: ControlKind.action,
    icon: Icons.swap_horiz,
  ),
  ControlSpec(
    id: 'grow',
    label: 'Dilater la sélection',
    kind: ControlKind.action,
    icon: Icons.open_in_full,
  ),
  ControlSpec(
    id: 'shrink',
    label: 'Contracter la sélection',
    kind: ControlKind.action,
    icon: Icons.close_fullscreen,
  ),
  ControlSpec(
    id: 'featherSelection',
    label: 'Adoucir la sélection',
    kind: ControlKind.action,
    icon: Icons.blur_on,
  ),
  ControlSpec(
    id: 'mask',
    label: 'Masquer le calque par la sélection',
    kind: ControlKind.action,
    icon: Icons.masks_outlined,
  ),
  ControlSpec(
    id: 'clearSelection',
    label: 'Effacer la sélection',
    kind: ControlKind.action,
    icon: Icons.deselect,
  ),
];

/// Outil de sélection de pixels : forme Rectangle ou Couleur, avec trois
/// modes (=, +, -) pour chaque forme.
const String selectToolId = 'select';
const _selectShape = ControlSpec(
  id: 'shape',
  label: 'Forme',
  kind: ControlKind.choice,
  options: ['Rectangle', 'Couleur'],
  optionIcons: {'Rectangle': Icons.crop_square, 'Couleur': Icons.invert_colors},
  hideLabel: true,
  defaultChoice: 'Rectangle',
);
const _selectMode = ControlSpec(
  id: 'mode',
  label: 'Mode',
  kind: ControlKind.choice,
  options: ['Nouveau', 'Ajouter', 'Soustraire'],
  optionIcons: {
    'Nouveau': Icons.drag_handle,
    'Ajouter': Icons.add,
    'Soustraire': Icons.remove,
  },
  iconOnlyOptions: {'Nouveau', 'Ajouter', 'Soustraire'},
  hideLabel: true,
  defaultChoice: 'Nouveau',
);
const Map<String, String> legacySelectionTools = {
  'selectRect': 'Rectangle',
  'selectEllipse': 'Ellipse',
  'lasso': 'Lasso',
  'polygon': 'Lasso polygonal',
};

/// Outil de sélection de calques par clic ou lasso rectangulaire.
const String layerSelectToolId = 'layerSelect';

/// Pilule principale supérieure : Sélection de calque.
const List<String> primaryLayerSelectionToolIds = [layerSelectToolId];

/// Seconde pilule principale : Sélection de pixels (forme Rectangle ou
/// Couleur intégrée).
const List<String> primarySelectionToolIds = [selectToolId];

/// Outils épinglés dans les pilules principales, dans cet ordre : Sélection
/// de calque puis Sélection de pixels. La Main n'a pas de bouton : c'est le
/// mode racine quand on revient en arrière.
const List<String> primaryToolIds = [
  ...primaryLayerSelectionToolIds,
  ...primarySelectionToolIds,
];

/// Outils épinglés en haut du rail d'outils : Disposition puis Recadrage,
/// chacun dans sa propre pilule. L'outil Booléens vit dans sa propre pilule,
/// réservée aux calques vectoriels.
const List<String> topRightToolIds = ['arrange', 'crop'];

/// Outils historiques conservés pour compatibilité mais retirés des rails :
/// leurs variantes sont fusionnées dans des outils à modes (`draw`,
/// `select`). La Déformation est de nouveau un outil racine.
const Set<String> hiddenRailToolIds = <String>{
  'fill',
  'detailBrush',
  'patch',
  'wand',
};

/// Polices OFL disponibles pour les calques texte (M7).
const List<String> textFontFamilies = <String>[
  'Inter',
  'Roboto',
  'Open Sans',
  'Lato',
  'Montserrat',
  'Poppins',
  'Nunito',
  'Raleway',
  'Merriweather',
  'Playfair Display',
  'Source Serif 4',
  'Libre Baskerville',
  'JetBrains Mono',
  'Fira Code',
  'IBM Plex Mono',
  'Space Grotesk',
  'Work Sans',
  'DM Sans',
  'Oswald',
  'Bebas Neue',
];

/// Libellés d'alignement du panneau Texte et valeurs du modèle.
const List<String> textAlignOptions = <String>[
  'Gauche',
  'Centré',
  'Droite',
  'Justifié',
];
const Map<String, String> textAlignValues = <String, String>{
  'Gauche': 'left',
  'Centré': 'center',
  'Droite': 'right',
  'Justifié': 'justify',
};

const List<ToolSpec> tools = [
  ToolSpec(
    id: 'hand',
    name: 'Main',
    group: 'Vue',
    icon: Icons.pan_tool_outlined,
    shortcut: 'H',
  ),
  ToolSpec(
    id: layerSelectToolId,
    name: 'Sélection de calque',
    group: 'Sélection',
    icon: Icons.ads_click,
    options: [_selectMode],
  ),
  ToolSpec(
    id: 'arrange',
    name: 'Disposition',
    group: 'Sélection',
    icon: Icons.open_with,
    shortcut: 'V',
    options: [
      ControlSpec(
        id: 'align',
        label: 'Aligner',
        kind: ControlKind.action,
        icon: Icons.format_align_center,
        iconOnly: true,
      ),
      ControlSpec(
        id: 'distribute',
        label: 'Répartir',
        kind: ControlKind.action,
        icon: Icons.horizontal_distribute,
        iconOnly: true,
      ),
      ControlSpec(
        id: 'flipH',
        label: 'Miroir horizontal',
        kind: ControlKind.action,
        icon: Icons.flip,
        iconOnly: true,
      ),
      ControlSpec(
        id: 'flipV',
        label: 'Miroir vertical',
        kind: ControlKind.action,
        icon: Icons.swap_vert,
        iconOnly: true,
      ),
      ControlSpec(
        id: 'rotate90',
        label: 'Rotation 90°',
        kind: ControlKind.action,
        icon: Icons.rotate_90_degrees_cw,
        iconOnly: true,
      ),
      ControlSpec(
        id: 'resetTransform',
        label: 'Réinitialiser la transformation',
        kind: ControlKind.action,
        icon: Icons.restart_alt,
        iconOnly: true,
      ),
    ],
  ),
  ToolSpec(
    id: selectToolId,
    name: 'Sélection',
    group: 'Sélection',
    icon: Icons.crop_square,
    shortcut: 'M',
    options: [
      _selectShape,
      _selectMode,
      ControlSpec(
        id: 'invert',
        label: 'Inverser la sélection',
        kind: ControlKind.action,
        icon: Icons.swap_horiz,
      ),
      ControlSpec(
        id: 'clearSelection',
        label: 'Effacer la sélection',
        kind: ControlKind.action,
        icon: Icons.deselect,
      ),
    ],
  ),
  ToolSpec(
    id: 'wand',
    name: 'Sélection par couleur',
    group: 'Sélection',
    icon: Icons.invert_colors,
    shortcut: 'W',
    options: [
      ControlSpec(
        id: 'tolerance',
        label: 'Tolérance / plage',
        kind: ControlKind.slider,
        icon: Icons.tune,
        min: 0,
        max: 100,
        defaultValue: 15,
        step: 1,
        unit: '%',
      ),
      ControlSpec(
        id: 'contiguous',
        label: 'Contigu',
        kind: ControlKind.toggle,
        icon: Icons.join_inner,
        defaultValue: 1,
      ),
      ControlSpec(
        id: 'smoothness',
        label: 'Adoucissement',
        kind: ControlKind.slider,
        icon: Icons.blur_on,
        min: 0,
        max: 100,
        defaultValue: 20,
        step: 1,
        unit: '%',
      ),
      ControlSpec(
        id: 'sampleAll',
        label: 'Échantillonner tous les calques',
        kind: ControlKind.toggle,
        icon: Icons.layers_outlined,
        defaultValue: 0,
      ),
      _feather,
      _mode4,
      _growRadius,
      ..._selectionActions,
    ],
  ),
  ToolSpec(
    id: 'draw',
    name: 'Dessin',
    group: 'Peinture',
    icon: Icons.brush,
    shortcut: 'B',
    options: [
      ControlSpec(
        id: 'mode',
        optionIcons: {
          'Peinture': Icons.brush,
          'Estompe': Icons.blur_on,
          'Netteté': Icons.details,
          'Adoucir': Icons.blur_circular,
          'Exposition': Icons.brightness_high,
          'Saturer': Icons.palette,
          'Clonage': Icons.content_copy,
          'Réparation': Icons.healing,
          'Remplissage': Icons.format_color_fill,
          'Gomme': Icons.cleaning_services_outlined,
        },
        label: 'Mode',
        kind: ControlKind.choice,
        icon: Icons.brush,
        options: [
          'Peinture',
          'Estompe',
          'Netteté',
          'Adoucir',
          'Exposition',
          'Saturer',
          'Clonage',
          'Réparation',
          'Remplissage',
          'Gomme',
        ],
        hideLabel: true,
        defaultChoice: 'Peinture',
      ),
      ControlSpec(
        id: 'color',
        label: 'Couleur',
        kind: ControlKind.color,
        icon: Icons.format_color_fill,
        defaultValue: defaultToolColorValue,
      ),
      ControlSpec(
        id: 'size',
        label: 'Taille',
        kind: ControlKind.slider,
        icon: Icons.line_weight,
        min: 1,
        max: 500,
        defaultValue: 40,
        step: 1,
        unit: 'px',
      ),
      ControlSpec(
        id: 'hardness',
        label: 'Dureté',
        kind: ControlKind.slider,
        icon: Icons.blur_on,
        min: 0,
        max: 1,
        defaultValue: 0.7,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'opacity',
        label: 'Opacité',
        kind: ControlKind.slider,
        icon: Icons.opacity,
        min: 0,
        max: 1,
        defaultValue: 1,
        step: 0.01,
        unit: '%',
      ),
      // Tolérance du mode Remplissage : pilotée par le geste dans le canevas
      // (distance radiale au point d appui), donc conservée dans le catalogue
      // sans être affichée dans la pilule.
      ControlSpec(
        id: 'tolerance',
        label: 'Tolérance',
        kind: ControlKind.slider,
        icon: Icons.tune,
        min: 0,
        max: 100,
        defaultValue: 12,
        step: 1,
        unit: '%',
      ),
      ControlSpec(
        id: 'flow',
        label: 'Flux',
        kind: ControlKind.slider,
        icon: Icons.water_drop_outlined,
        min: 0,
        max: 1,
        defaultValue: 0.8,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'smoothing',
        label: 'Stabilisation',
        kind: ControlKind.slider,
        icon: Icons.blur_circular,
        min: 0,
        max: 1,
        defaultValue: 0.2,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'spacing',
        label: 'Espacement',
        kind: ControlKind.slider,
        icon: Icons.drag_handle,
        min: 0.01,
        max: 1,
        defaultValue: 0.08,
        step: 0.01,
        unit: '%',
      ),
    ],
  ),
  ToolSpec(
    id: 'photo',
    name: 'Photo',
    group: 'Photo',
    icon: Icons.photo_outlined,
    options: [
      ControlSpec(
        id: 'effects',
        label: 'Effets',
        kind: ControlKind.action,
        icon: Icons.auto_awesome,
        iconOnly: true,
      ),
      ControlSpec(
        id: 'styles',
        label: 'Styles',
        kind: ControlKind.action,
        icon: Icons.style_outlined,
        iconOnly: true,
      ),
      ControlSpec(
        id: 'automatic',
        label: 'Automatique',
        kind: ControlKind.action,
        icon: Icons.auto_fix_high,
        iconOnly: true,
      ),
      ControlSpec(
        id: 'settings',
        label: 'Réglages',
        kind: ControlKind.action,
        icon: Icons.tune,
        iconOnly: true,
      ),
    ],
  ),
  ToolSpec(
    id: 'patch',
    name: 'Tampon & réparation',
    group: 'Retouche',
    icon: Icons.healing,
    shortcut: 'S',
    options: [
      ControlSpec(
        id: 'mode',
        optionIcons: {
          'Clonage': Icons.content_copy,
          'Objet': Icons.auto_fix_high,
          'Réparation': Icons.healing,
          'Correcteur': Icons.edit,
        },
        label: 'Type',
        kind: ControlKind.choice,
        icon: Icons.healing,
        options: ['Clonage', 'Objet', 'Réparation', 'Correcteur'],
        defaultChoice: 'Réparation',
      ),
      ControlSpec(
        id: 'size',
        label: 'Taille',
        kind: ControlKind.slider,
        icon: Icons.line_weight,
        min: 1,
        max: 300,
        defaultValue: 50,
        step: 1,
        unit: 'px',
      ),
      ControlSpec(
        id: 'hardness',
        label: 'Dureté',
        kind: ControlKind.slider,
        icon: Icons.blur_on,
        min: 0,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'aligned',
        label: 'Aligné',
        kind: ControlKind.toggle,
        icon: Icons.straighten,
        defaultValue: 1,
      ),
      ControlSpec(
        id: 'sampleAll',
        label: 'Échantillonner tous les calques',
        kind: ControlKind.toggle,
        icon: Icons.layers_outlined,
        defaultValue: 0,
      ),
    ],
  ),
  ToolSpec(
    id: 'detailBrush',
    name: 'Saturer',
    group: 'Retouche',
    icon: Icons.palette,
    shortcut: 'R',
    options: [
      ControlSpec(
        id: 'size',
        label: 'Taille',
        kind: ControlKind.slider,
        icon: Icons.line_weight,
        min: 1,
        max: 300,
        defaultValue: 60,
        step: 1,
        unit: 'px',
      ),
      ControlSpec(
        id: 'strength',
        label: 'Force',
        kind: ControlKind.slider,
        icon: Icons.water_drop_outlined,
        min: 0,
        max: 1,
        defaultValue: 0.4,
        step: 0.01,
        unit: '%',
      ),
    ],
  ),
  ToolSpec(
    id: 'warp',
    name: 'Déformation',
    group: 'Retouche',
    icon: Icons.waves,
    shortcut: 'F',
    options: [
      ControlSpec(
        id: 'size',
        label: 'Taille',
        kind: ControlKind.slider,
        icon: Icons.line_weight,
        min: 10,
        max: 500,
        defaultValue: 150,
        step: 1,
        unit: 'px',
      ),
      ControlSpec(
        id: 'strength',
        label: 'Force',
        kind: ControlKind.slider,
        icon: Icons.water_drop_outlined,
        min: 0,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'mode',
        optionIcons: {
          'Pousser': Icons.arrow_forward,
          'Tirer': Icons.arrow_back,
          'Contracter': Icons.unfold_less,
          'Expanser': Icons.unfold_more,
          'Tourner': Icons.rotate_right,
        },
        label: 'Sens',
        kind: ControlKind.choice,
        icon: Icons.waves,
        options: ['Pousser', 'Tirer', 'Contracter', 'Expanser', 'Tourner'],
        defaultChoice: 'Pousser',
      ),
    ],
  ),
  ToolSpec(
    id: 'crop',
    name: 'Rognage',
    group: 'Sélection',
    icon: Icons.crop,
    shortcut: 'C',
    options: [
      ControlSpec(
        id: 'ratio',
        label: 'Proportions',
        kind: ControlKind.choice,
        icon: Icons.crop,
        options: ['Original', 'Libre', '1:1', '4:3', '3:2', '16:9', '9:16'],
        optionIcons: {
          'Libre': Icons.crop_free,
          'Original': Icons.crop_original,
        },
        iconOnlyOptions: {'Libre', 'Original'},
        defaultChoice: 'Libre',
      ),
    ],
  ),
  ToolSpec(
    id: 'fill',
    name: 'Remplissage',
    group: 'Peinture',
    icon: Icons.format_color_fill,
    shortcut: 'N',
    options: [
      ControlSpec(
        id: 'color',
        label: 'Couleur',
        kind: ControlKind.color,
        icon: Icons.format_color_fill,
        defaultValue: defaultToolColorValue,
      ),
      ControlSpec(
        id: 'tolerance',
        label: 'Tolérance',
        kind: ControlKind.slider,
        icon: Icons.tune,
        min: 0,
        max: 100,
        defaultValue: 12,
        step: 1,
        unit: '%',
      ),
      ControlSpec(
        id: 'opacity',
        label: 'Opacité',
        kind: ControlKind.slider,
        icon: Icons.opacity,
        min: 0,
        max: 1,
        defaultValue: 1,
        step: 0.01,
        unit: '%',
      ),
    ],
  ),
  ToolSpec(
    id: 'pen',
    name: 'Plume',
    group: 'Vecteur',
    icon: Icons.draw,
    shortcut: 'P',
    options: [
      ControlSpec(
        id: 'mode',
        label: 'Mode',
        kind: ControlKind.choice,
        icon: Icons.draw,
        options: ['Forme', 'Tracé', 'Pixels'],
      ),
      ControlSpec(
        id: 'fill',
        label: 'Remplissage',
        kind: ControlKind.color,
        icon: Icons.format_color_fill,
        defaultValue: 0x00000000,
      ),
      ControlSpec(
        id: 'stroke',
        label: 'Contour',
        kind: ControlKind.color,
        icon: Icons.border_color,
        defaultValue: defaultToolColorValue,
      ),
      ControlSpec(
        id: 'strokeWidth',
        label: 'Épaisseur',
        kind: ControlKind.slider,
        icon: Icons.line_weight,
        min: 0,
        max: 100,
        defaultValue: 0,
        step: 1,
        unit: 'px',
      ),
    ],
  ),
  ToolSpec(
    id: 'text',
    name: 'Texte',
    group: 'Texte',
    icon: Icons.title,
    shortcut: 'T',
    options: [
      ControlSpec(
        id: 'color',
        label: 'Couleur',
        kind: ControlKind.color,
        defaultValue: defaultToolColorValue,
      ),
      ControlSpec(
        id: 'font',
        label: 'Police',
        kind: ControlKind.choice,
        options: textFontFamilies,
      ),
      ControlSpec(
        id: 'size',
        label: 'Corps',
        kind: ControlKind.slider,
        min: 6,
        max: 400,
        defaultValue: 48,
        step: 1,
        unit: 'px',
      ),
      ControlSpec(
        id: 'weight',
        label: 'Graisse',
        kind: ControlKind.choice,
        options: ['Light', 'Regular', 'Medium', 'Semibold', 'Bold', 'Black'],
      ),
      ControlSpec(
        id: 'tracking',
        label: 'Interlettrage',
        kind: ControlKind.slider,
        min: -0.1,
        max: 0.5,
        defaultValue: 0,
        step: 0.001,
        unit: 'em',
      ),
      ControlSpec(
        id: 'lineHeight',
        label: 'Interligne',
        kind: ControlKind.slider,
        min: 0.8,
        max: 2.4,
        defaultValue: 1.2,
        step: 0.01,
        unit: 'em',
      ),
      ControlSpec(
        id: 'align',
        label: 'Alignement',
        kind: ControlKind.choice,
        options: textAlignOptions,
      ),
    ],
  ),
];

/// Outil du catalogue portant [id], ou `null` s'il est inconnu.
ToolSpec? toolById(String id) {
  for (final tool in tools) {
    if (tool.id == id) return tool;
  }
  return null;
}

/// Identifiant de propriétaire des réglages d'un outil.
String toolOwnerId(String id) => 'tool:$id';

/// Vrai si [id] fait partie des outils épinglés dans la pilule de gauche.
bool isPrimaryTool(String id) => primaryToolIds.contains(id);

// ---------------------------------------------------------------------------
// Modes de fusion
// ---------------------------------------------------------------------------

const List<String> blendModes = [
  'Normal',
  'Obscurcir',
  'Produit',
  'Densité couleur -',
  'Densité linéaire -',
  'Couleur plus sombre',
  'Éclaircir',
  'Superposition',
  'Densité couleur +',
  'Densité linéaire +',
  'Couleur plus claire',
  'Incrustation',
  'Lumière douce',
  'Lumière crue',
  'Lumière vive',
  'Lumière linéaire',
  'Lumière ponctuelle',
  'Mélange maximal',
  'Différence',
  'Exclusion',
  'Soustraction',
  'Division',
  'Teinte',
  'Saturation',
  'Couleur',
  'Luminosité',
  'Traversant',
];

// ---------------------------------------------------------------------------
// Réglages
// ---------------------------------------------------------------------------

const List<AdjustmentSpec> adjustments = [
  AdjustmentSpec(
    id: 'exposure',
    name: 'Exposition',
    category: 'Lumière et couleur',
    summary: 'Luminosité globale, contraste et point noir',
    controls: [
      ControlSpec(
        id: 'exposure',
        label: 'Exposition',
        kind: ControlKind.slider,
        min: -4,
        max: 4,
        defaultValue: 0,
        step: 0.01,
        unit: 'EV',
      ),
      ControlSpec(
        id: 'brightness',
        label: 'Luminosité',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'contrast',
        label: 'Contraste',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'blackPoint',
        label: 'Point noir',
        kind: ControlKind.slider,
        min: -0.5,
        max: 0.5,
        defaultValue: 0,
        step: 0.01,
      ),
      ControlSpec(
        id: 'recovery',
        label: 'Récupération',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'preserveLuminance',
        label: 'Préserver la luminance',
        kind: ControlKind.toggle,
        defaultValue: 1,
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'whiteBalance',
    name: 'Balance des blancs',
    category: 'Lumière et couleur',
    summary: 'Température, teinte et point gris',
    controls: [
      ControlSpec(
        id: 'temperature',
        label: 'Température',
        kind: ControlKind.slider,
        min: 2000,
        max: 11000,
        defaultValue: 6500,
        step: 10,
        unit: 'K',
      ),
      ControlSpec(
        id: 'tint',
        label: 'Teinte',
        kind: ControlKind.slider,
        min: -100,
        max: 100,
        defaultValue: 0,
        step: 1,
      ),
      ControlSpec(
        id: 'grayPoint',
        label: 'Définir le point gris',
        kind: ControlKind.action,
      ),
      ControlSpec(
        id: 'auto',
        label: 'Balance automatique',
        kind: ControlKind.action,
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'levels',
    name: 'Niveaux',
    category: 'Lumière et couleur',
    controls: [
      ControlSpec(
        id: 'channel',
        label: 'Canal',
        kind: ControlKind.choice,
        options: ['RVBA', 'Rouge', 'Vert', 'Bleu'],
      ),
      ControlSpec(
        id: 'inBlack',
        label: 'Entrée noire',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0,
        step: 0.003,
      ),
      ControlSpec(
        id: 'gamma',
        label: 'Gamma',
        kind: ControlKind.slider,
        min: 0.1,
        max: 4,
        defaultValue: 1,
        step: 0.01,
      ),
      ControlSpec(
        id: 'inWhite',
        label: 'Entrée blanche',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 1,
        step: 0.003,
      ),
      ControlSpec(
        id: 'outBlack',
        label: 'Sortie noire',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0,
        step: 0.003,
      ),
      ControlSpec(
        id: 'outWhite',
        label: 'Sortie blanche',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 1,
        step: 0.003,
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'curves',
    name: 'Courbes',
    category: 'Lumière et couleur',
    summary: 'Courbe tonale par canal',
    controls: [
      ControlSpec(
        id: 'channel',
        label: 'Canal',
        kind: ControlKind.choice,
        options: ['RVB', 'Rouge', 'Vert', 'Bleu'],
      ),
      ControlSpec(
        id: 'strength',
        label: 'Courbe en S',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'blackPoint',
        label: 'Point noir',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0,
        step: 0.003,
      ),
      ControlSpec(
        id: 'whitePoint',
        label: 'Point blanc',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 1,
        step: 0.003,
      ),
      ControlSpec(
        id: 'interpolation',
        label: 'Interpolation',
        kind: ControlKind.choice,
        options: ['Monotone', 'Catmull-Rom', 'Linéaire'],
      ),
      ControlSpec(id: 'smooth', label: 'Lisser', kind: ControlKind.action),
    ],
  ),
  AdjustmentSpec(
    id: 'clarity',
    name: 'Clarté et texture',
    category: 'Lumière et couleur',
    summary: 'Micro-contraste par plage tonale',
    controls: [
      ControlSpec(
        id: 'clarity',
        label: 'Clarté',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'texture',
        label: 'Texture',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'range',
        label: 'Plage',
        kind: ControlKind.choice,
        options: ['Tons moyens', 'Ombres', 'Hautes lumières', 'Tout'],
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'hsl',
    name: 'Teinte, saturation, luminance',
    category: 'Couleur',
    summary: 'Huit bandes de couleur',
    controls: [
      ControlSpec(
        id: 'band',
        label: 'Bande',
        kind: ControlKind.choice,
        options: [
          'Rouge',
          'Orange',
          'Jaune',
          'Vert',
          'Cyan',
          'Bleu',
          'Violet',
          'Magenta',
        ],
      ),
      ControlSpec(
        id: 'hue',
        label: 'Teinte',
        kind: ControlKind.slider,
        min: -180,
        max: 180,
        defaultValue: 0,
        step: 1,
        unit: '°',
      ),
      ControlSpec(
        id: 'saturation',
        label: 'Saturation',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'luminance',
        label: 'Luminance',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'overlap',
        label: 'Chevauchement des bandes',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'vibrance',
    name: 'Vibrance',
    category: 'Couleur',
    controls: [
      ControlSpec(
        id: 'vibrance',
        label: 'Vibrance',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'saturation',
        label: 'Saturation',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'skinProtect',
        label: 'Protéger les tons de peau',
        kind: ControlKind.toggle,
        defaultValue: 1,
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'colorBalance',
    name: 'Étalonnage',
    category: 'Couleur',
    summary: 'Roues lift / gamma / gain',
    controls: [
      ControlSpec(
        id: 'range',
        label: 'Plage',
        kind: ControlKind.choice,
        options: ['Ombres', 'Tons moyens', 'Hautes lumières'],
      ),
      ControlSpec(
        id: 'hue',
        label: 'Teinte',
        kind: ControlKind.slider,
        min: 0,
        max: 360,
        defaultValue: 180,
        step: 1,
        unit: '°',
      ),
      ControlSpec(
        id: 'amount',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'preserveLuminosity',
        label: 'Préserver la luminosité',
        kind: ControlKind.toggle,
        defaultValue: 1,
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'channelMixer',
    name: 'Mélangeur de canaux',
    category: 'Couleur',
    controls: [
      ControlSpec(
        id: 'output',
        label: 'Canal de sortie',
        kind: ControlKind.choice,
        options: ['Rouge', 'Vert', 'Bleu'],
      ),
      ControlSpec(
        id: 'red',
        label: 'Rouge',
        kind: ControlKind.slider,
        min: -2,
        max: 2,
        defaultValue: 1,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'green',
        label: 'Vert',
        kind: ControlKind.slider,
        min: -2,
        max: 2,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'blue',
        label: 'Bleu',
        kind: ControlKind.slider,
        min: -2,
        max: 2,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'monochrome',
        label: 'Monochrome',
        kind: ControlKind.toggle,
        defaultValue: 0,
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'monochrome',
    name: 'Noir et blanc',
    category: 'Couleur',
    controls: [
      ControlSpec(
        id: 'red',
        label: 'Rouge',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'green',
        label: 'Vert',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'blue',
        label: 'Bleu',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'tone',
        label: 'Virage',
        kind: ControlKind.color,
        defaultValue: 0xFF808080,
      ),
      ControlSpec(
        id: 'toning',
        label: 'Intensité du virage',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0,
        step: 0.01,
        unit: '%',
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'colorReplace',
    name: 'Remplacement de couleur',
    category: 'Couleur',
    controls: [
      ControlSpec(
        id: 'target',
        label: 'Couleur cible',
        kind: ControlKind.color,
      ),
      ControlSpec(
        id: 'replacement',
        label: 'Remplacement',
        kind: ControlKind.color,
      ),
      ControlSpec(
        id: 'tolerance',
        label: 'Tolérance',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.2,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'softness',
        label: 'Adoucissement',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.3,
        step: 0.01,
        unit: '%',
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'invert',
    name: 'Inversion',
    category: 'Couleur',
    controls: [
      ControlSpec(
        id: 'channel',
        label: 'Canal',
        kind: ControlKind.choice,
        options: ['RVB', 'Rouge', 'Vert', 'Bleu', 'Alpha'],
      ),
      ControlSpec(
        id: 'blend',
        label: 'Mode de fusion',
        kind: ControlKind.choice,
        options: blendModes,
      ),
      ControlSpec(
        id: 'opacity',
        label: 'Opacité',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 1,
        step: 0.01,
        unit: '%',
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'posterize',
    name: 'Postérisation',
    category: 'Couleur',
    summary: 'Réduction du nombre de niveaux par canal',
    controls: [
      ControlSpec(
        id: 'levels',
        label: 'Niveaux',
        kind: ControlKind.slider,
        min: 2,
        max: 255,
        defaultValue: 4,
        step: 1,
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'threshold',
    name: 'Seuil',
    category: 'Lumière et couleur',
    summary: 'Binarisation selon la luminance',
    controls: [
      ControlSpec(
        id: 'threshold',
        label: 'Seuil',
        kind: ControlKind.slider,
        min: 1,
        max: 255,
        defaultValue: 128,
        step: 1,
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'lut',
    name: 'LUT',
    category: 'Couleur',
    controls: [
      ControlSpec(
        id: 'file',
        label: 'Fichier .cube / .3dl',
        kind: ControlKind.action,
      ),
      ControlSpec(
        id: 'intensity',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 1,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'interpolation',
        label: 'Interpolation',
        kind: ControlKind.choice,
        options: ['Trilinéaire', 'Tétraédrique'],
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'sharpen',
    name: 'Netteté',
    category: 'Détail',
    controls: [
      ControlSpec(
        id: 'amount',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: 0,
        max: 2,
        defaultValue: 0.4,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'radius',
        label: 'Rayon',
        kind: ControlKind.slider,
        min: 0.2,
        max: 50,
        defaultValue: 1.2,
        step: 0.1,
        unit: 'px',
      ),
      ControlSpec(
        id: 'threshold',
        label: 'Seuil',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.05,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'halo',
        label: 'Réduire les halos',
        kind: ControlKind.toggle,
        defaultValue: 1,
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'denoise',
    name: 'Débruitage',
    category: 'Détail',
    controls: [
      ControlSpec(
        id: 'luminance',
        label: 'Bruit de luminance',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.2,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'chroma',
        label: 'Bruit de couleur',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.3,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'detail',
        label: 'Préserver les détails',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.7,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'engine',
        label: 'Moteur',
        kind: ControlKind.choice,
        options: ['Rapide', 'Qualité', 'IA locale'],
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'deband',
    name: 'Débanding',
    category: 'Détail',
    controls: [
      ControlSpec(
        id: 'strength',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'preserveDetail',
        label: 'Préserver les détails',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.6,
        step: 0.01,
        unit: '%',
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'colorMatch',
    name: 'Correspondance de couleurs',
    category: 'Automatique',
    controls: [
      ControlSpec(
        id: 'source',
        label: 'Image source',
        kind: ControlKind.action,
      ),
      ControlSpec(
        id: 'strength',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.7,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'method',
        label: 'Méthode',
        kind: ControlKind.choice,
        options: ['Statistiques', 'Histogramme', 'Points de contrôle'],
      ),
    ],
  ),
  AdjustmentSpec(
    id: 'superResolution',
    name: 'Super résolution',
    category: 'Automatique',
    controls: [
      ControlSpec(
        id: 'factor',
        label: 'Facteur',
        kind: ControlKind.choice,
        options: ['×1,5', '×2', '×3', '×4'],
      ),
      ControlSpec(
        id: 'denoise',
        label: 'Réduire le bruit',
        kind: ControlKind.toggle,
        defaultValue: 1,
      ),
      ControlSpec(
        id: 'face',
        label: 'Améliorer les visages',
        kind: ControlKind.toggle,
        defaultValue: 1,
      ),
      ControlSpec(
        id: 'engine',
        label: 'Moteur',
        kind: ControlKind.choice,
        options: ['Local (recommandé)', 'Serveur'],
      ),
    ],
  ),
];

// ---------------------------------------------------------------------------
// Presets de réglages
// ---------------------------------------------------------------------------

/// Preset de réglage : un réglage du catalogue et des surcharges de contrôles
/// appliquées en une seule commande (`applyAdjustmentWithControls`).
class AdjustmentPreset {
  const AdjustmentPreset({
    required this.id,
    required this.name,
    required this.group,
    required this.description,
    required this.adjustmentId,
    this.numbers = const {},
    this.choices = const {},
  });

  final String id;
  final String name;
  final String group;
  final String description;
  final String adjustmentId;
  final Map<String, num> numbers;
  final Map<String, String> choices;

  AdjustmentSpec get spec =>
      adjustments.firstWhere((a) => a.id == adjustmentId);
}

/// Presets fournis avec l'application (ambiances et rendus courants).
const List<AdjustmentPreset> adjustmentPresets = [
  AdjustmentPreset(
    id: 'chaud',
    name: 'Chaleureux',
    group: 'Ambiance',
    description: 'Balance des blancs réchauffée, teinte légèrement rosée',
    adjustmentId: 'whiteBalance',
    numbers: {'temperature': 7800, 'tint': 6},
  ),
  AdjustmentPreset(
    id: 'froid',
    name: 'Glacial',
    group: 'Ambiance',
    description: 'Balance des blancs refroidie, teinte légèrement verte',
    adjustmentId: 'whiteBalance',
    numbers: {'temperature': 5200, 'tint': -5},
  ),
  AdjustmentPreset(
    id: 'vif',
    name: 'Éclatant',
    group: 'Couleur',
    description: 'Vibrance et saturation renforcées',
    adjustmentId: 'vibrance',
    numbers: {'vibrance': 0.45, 'saturation': 0.12, 'skinProtect': 1},
  ),
  AdjustmentPreset(
    id: 'noirEtBlanc',
    name: 'Monochrome',
    group: 'Noir et blanc',
    description: 'Conversion en noir et blanc avec contraste par canal',
    adjustmentId: 'monochrome',
    numbers: {'red': 0.12, 'green': 0.04, 'blue': -0.1, 'toning': 0.15},
  ),
  AdjustmentPreset(
    id: 'doux',
    name: 'Doux',
    group: 'Ambiance',
    description: 'Clarté et texture atténuées pour un rendu feutré',
    adjustmentId: 'clarity',
    numbers: {'clarity': -0.3, 'texture': -0.15},
    choices: {'range': 'Tout'},
  ),
  AdjustmentPreset(
    id: 'cinema',
    name: 'Cinéma',
    group: 'Ambiance',
    description: 'Courbe en S modérée et points noir/blanc resserrés',
    adjustmentId: 'curves',
    numbers: {'strength': 0.35, 'blackPoint': 0.015, 'whitePoint': 0.985},
    choices: {'channel': 'RVB', 'interpolation': 'Monotone'},
  ),
];

// ---------------------------------------------------------------------------
// Effets
// ---------------------------------------------------------------------------

const List<EffectSpec> effects = [
  EffectSpec(
    id: 'gaussian',
    name: 'Flou gaussien',
    category: 'Flou',
    controls: [
      ControlSpec(
        id: 'radius',
        label: 'Rayon',
        kind: ControlKind.slider,
        min: 0,
        max: 200,
        defaultValue: 12,
        step: 1,
        unit: 'px',
      ),
      ControlSpec(
        id: 'quality',
        label: 'Qualité',
        kind: ControlKind.choice,
        options: ['Brouillon', 'Normale', 'Haute'],
        defaultChoice: 'Normale',
      ),
    ],
  ),
  EffectSpec(
    id: 'motion',
    name: 'Flou de mouvement',
    category: 'Flou',
    controls: [
      ControlSpec(
        id: 'angle',
        label: 'Angle',
        kind: ControlKind.slider,
        min: -180,
        max: 180,
        defaultValue: 0,
        step: 1,
        unit: '°',
      ),
      ControlSpec(
        id: 'distance',
        label: 'Distance',
        kind: ControlKind.slider,
        min: 0,
        max: 200,
        defaultValue: 20,
        step: 1,
        unit: 'px',
      ),
    ],
  ),
  EffectSpec(
    id: 'radial',
    name: 'Flou radial',
    category: 'Flou',
    controls: [
      ControlSpec(
        id: 'centerX',
        label: 'Centre X',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'centerY',
        label: 'Centre Y',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'amount',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: 0,
        max: 100,
        defaultValue: 18,
        step: 1,
      ),
    ],
  ),
  EffectSpec(
    id: 'zoom',
    name: 'Flou de zoom',
    category: 'Flou',
    controls: [
      ControlSpec(
        id: 'centerX',
        label: 'Centre X',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'centerY',
        label: 'Centre Y',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'amount',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: 0,
        max: 100,
        defaultValue: 22,
        step: 1,
      ),
    ],
  ),
  EffectSpec(
    id: 'bokeh',
    name: 'Bokeh',
    category: 'Flou',
    controls: [
      ControlSpec(
        id: 'radius',
        label: 'Rayon',
        kind: ControlKind.slider,
        min: 0,
        max: 100,
        defaultValue: 14,
        step: 1,
        unit: 'px',
      ),
      ControlSpec(
        id: 'blades',
        label: 'Diaphragme',
        kind: ControlKind.slider,
        min: 3,
        max: 12,
        defaultValue: 6,
        step: 1,
      ),
      ControlSpec(
        id: 'rotation',
        label: 'Rotation',
        kind: ControlKind.slider,
        min: 0,
        max: 360,
        defaultValue: 0,
        step: 1,
        unit: '°',
      ),
    ],
  ),
  EffectSpec(
    id: 'lens',
    name: 'Flou d\'objectif',
    category: 'Flou',
    controls: [
      ControlSpec(
        id: 'radius',
        label: 'Rayon',
        kind: ControlKind.slider,
        min: 0,
        max: 80,
        defaultValue: 10,
        step: 1,
        unit: 'px',
      ),
      ControlSpec(
        id: 'highlights',
        label: 'Hautes lumières',
        kind: ControlKind.slider,
        min: 1,
        max: 4,
        defaultValue: 2,
        step: 0.1,
      ),
    ],
  ),
  EffectSpec(
    id: 'bump',
    name: 'Bosselage',
    category: 'Distorsion',
    controls: [
      ControlSpec(
        id: 'amount',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: 0,
        max: 100,
        defaultValue: 30,
        step: 1,
      ),
      ControlSpec(
        id: 'scale',
        label: 'Échelle',
        kind: ControlKind.slider,
        min: 1,
        max: 100,
        defaultValue: 24,
        step: 1,
      ),
    ],
  ),
  EffectSpec(
    id: 'pinch',
    name: 'Contraction',
    category: 'Distorsion',
    controls: [
      ControlSpec(
        id: 'amount',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0.3,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'centerX',
        label: 'Centre X',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'centerY',
        label: 'Centre Y',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
    ],
  ),
  EffectSpec(
    id: 'twirl',
    name: 'Tourbillon',
    category: 'Distorsion',
    controls: [
      ControlSpec(
        id: 'angle',
        label: 'Angle',
        kind: ControlKind.slider,
        min: -720,
        max: 720,
        defaultValue: 180,
        step: 1,
        unit: '°',
      ),
      ControlSpec(
        id: 'radius',
        label: 'Rayon',
        kind: ControlKind.slider,
        min: 10,
        max: 100,
        defaultValue: 45,
        step: 1,
      ),
    ],
  ),
  EffectSpec(
    id: 'glass',
    name: 'Verre',
    category: 'Distorsion',
    controls: [
      ControlSpec(
        id: 'scale',
        label: 'Motif',
        kind: ControlKind.slider,
        min: 1,
        max: 100,
        defaultValue: 18,
        step: 1,
      ),
      ControlSpec(
        id: 'refraction',
        label: 'Réfraction',
        kind: ControlKind.slider,
        min: 0,
        max: 5,
        defaultValue: 1.4,
        step: 0.01,
      ),
    ],
  ),
  EffectSpec(
    id: 'ripple',
    name: 'Ondulation',
    category: 'Distorsion',
    controls: [
      ControlSpec(
        id: 'amplitude',
        label: 'Amplitude',
        kind: ControlKind.slider,
        min: 0,
        max: 100,
        defaultValue: 12,
        step: 1,
      ),
      ControlSpec(
        id: 'wavelength',
        label: 'Longueur d\'onde',
        kind: ControlKind.slider,
        min: 2,
        max: 200,
        defaultValue: 40,
        step: 1,
      ),
      ControlSpec(
        id: 'phase',
        label: 'Phase',
        kind: ControlKind.slider,
        min: 0,
        max: 360,
        defaultValue: 0,
        step: 1,
        unit: '°',
      ),
    ],
  ),
  EffectSpec(
    id: 'displace',
    name: 'Déplacement',
    category: 'Distorsion',
    controls: [
      ControlSpec(
        id: 'map',
        label: 'Carte de déplacement',
        kind: ControlKind.action,
      ),
      ControlSpec(
        id: 'scale',
        label: 'Échelle',
        kind: ControlKind.slider,
        min: 0,
        max: 200,
        defaultValue: 32,
        step: 1,
      ),
    ],
  ),
  EffectSpec(
    id: 'unsharp',
    name: 'Masque de netteté',
    category: 'Netteté',
    controls: [
      ControlSpec(
        id: 'amount',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: 0,
        max: 3,
        defaultValue: 0.6,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'radius',
        label: 'Rayon',
        kind: ControlKind.slider,
        min: 0.2,
        max: 40,
        defaultValue: 2,
        step: 0.1,
        unit: 'px',
      ),
    ],
  ),
  EffectSpec(
    id: 'edges',
    name: 'Accentuation des bords',
    category: 'Netteté',
    controls: [
      ControlSpec(
        id: 'amount',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: 0,
        max: 100,
        defaultValue: 25,
        step: 1,
        unit: '%',
      ),
    ],
  ),
  EffectSpec(
    id: 'vintage',
    name: 'Vintage',
    category: 'Couleur',
    controls: [
      ControlSpec(
        id: 'fade',
        label: 'Délavage',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.3,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'grain',
        label: 'Grain',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.2,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'tint',
        label: 'Virage',
        kind: ControlKind.color,
        defaultValue: 0xFFB98A5A,
      ),
    ],
  ),
  EffectSpec(
    id: 'crossProcess',
    name: 'Traitement croisé',
    category: 'Couleur',
    controls: [
      ControlSpec(
        id: 'strength',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.7,
        step: 0.01,
        unit: '%',
      ),
    ],
  ),
  EffectSpec(
    id: 'bleach',
    name: 'Passage au blanc',
    category: 'Couleur',
    controls: [
      ControlSpec(
        id: 'strength',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'preserveColor',
        label: 'Préserver la couleur',
        kind: ControlKind.toggle,
      ),
    ],
  ),
  EffectSpec(
    id: 'sepia',
    name: 'Sépia',
    category: 'Couleur',
    controls: [
      ControlSpec(
        id: 'intensity',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.8,
        step: 0.01,
        unit: '%',
      ),
    ],
  ),
  EffectSpec(
    id: 'tile',
    name: 'Tuilage',
    category: 'Tuilage',
    controls: [
      ControlSpec(
        id: 'tileSize',
        label: 'Taille',
        kind: ControlKind.slider,
        min: 8,
        max: 400,
        defaultValue: 96,
        step: 1,
        unit: 'px',
      ),
      ControlSpec(
        id: 'offset',
        label: 'Décalage',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'mirror',
        label: 'Miroir',
        kind: ControlKind.toggle,
        defaultValue: 1,
      ),
    ],
  ),
  EffectSpec(
    id: 'kaleidoscope',
    name: 'Kaléidoscope',
    category: 'Tuilage',
    controls: [
      ControlSpec(
        id: 'segments',
        label: 'Segments',
        kind: ControlKind.slider,
        min: 2,
        max: 24,
        defaultValue: 6,
        step: 1,
      ),
      ControlSpec(
        id: 'rotation',
        label: 'Rotation',
        kind: ControlKind.slider,
        min: 0,
        max: 360,
        defaultValue: 0,
        step: 1,
        unit: '°',
      ),
    ],
  ),
  EffectSpec(
    id: 'offset',
    name: 'Décalage',
    category: 'Tuilage',
    controls: [
      ControlSpec(
        id: 'x',
        label: 'Horizontal',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'y',
        label: 'Vertical',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
    ],
  ),
  EffectSpec(
    id: 'posterize',
    name: 'Postérisation',
    category: 'Stylisation',
    controls: [
      ControlSpec(
        id: 'levels',
        label: 'Niveaux',
        kind: ControlKind.slider,
        min: 2,
        max: 64,
        defaultValue: 8,
        step: 1,
      ),
    ],
  ),
  EffectSpec(
    id: 'comic',
    name: 'Bande dessinée',
    category: 'Stylisation',
    controls: [
      ControlSpec(
        id: 'edges',
        label: 'Contours',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'colors',
        label: 'Aplat',
        kind: ControlKind.slider,
        min: 2,
        max: 16,
        defaultValue: 6,
        step: 1,
      ),
    ],
  ),
  EffectSpec(
    id: 'oil',
    name: 'Peinture à l\'huile',
    category: 'Stylisation',
    controls: [
      ControlSpec(
        id: 'radius',
        label: 'Rayon',
        kind: ControlKind.slider,
        min: 1,
        max: 20,
        defaultValue: 5,
        step: 1,
      ),
      ControlSpec(
        id: 'sharpness',
        label: 'Netteté',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.4,
        step: 0.01,
        unit: '%',
      ),
    ],
  ),
  EffectSpec(
    id: 'crystallize',
    name: 'Cristallisation',
    category: 'Stylisation',
    controls: [
      ControlSpec(
        id: 'size',
        label: 'Taille des cristaux',
        kind: ControlKind.slider,
        min: 2,
        max: 200,
        defaultValue: 24,
        step: 1,
        unit: 'px',
      ),
    ],
  ),
  EffectSpec(
    id: 'halftoneDots',
    name: 'Demi-teintes (points)',
    category: 'Demi-teintes',
    controls: [
      ControlSpec(
        id: 'dotSize',
        label: 'Taille des points',
        kind: ControlKind.slider,
        min: 2,
        max: 60,
        defaultValue: 10,
        step: 1,
        unit: 'px',
      ),
      ControlSpec(
        id: 'angle',
        label: 'Angle',
        kind: ControlKind.slider,
        min: 0,
        max: 90,
        defaultValue: 45,
        step: 1,
        unit: '°',
      ),
      ControlSpec(
        id: 'contrast',
        label: 'Contraste',
        kind: ControlKind.slider,
        min: 0,
        max: 2,
        defaultValue: 1,
        step: 0.01,
      ),
    ],
  ),
  EffectSpec(
    id: 'halftoneLines',
    name: 'Demi-teintes (lignes)',
    category: 'Demi-teintes',
    controls: [
      ControlSpec(
        id: 'spacing',
        label: 'Espacement',
        kind: ControlKind.slider,
        min: 2,
        max: 60,
        defaultValue: 8,
        step: 1,
        unit: 'px',
      ),
      ControlSpec(
        id: 'angle',
        label: 'Angle',
        kind: ControlKind.slider,
        min: 0,
        max: 180,
        defaultValue: 30,
        step: 1,
        unit: '°',
      ),
    ],
  ),
  EffectSpec(
    id: 'clouds',
    name: 'Nuages',
    category: 'Générateurs',
    controls: [
      ControlSpec(
        id: 'scale',
        label: 'Échelle',
        kind: ControlKind.slider,
        min: 1,
        max: 16,
        defaultValue: 4,
        step: 0.1,
      ),
      ControlSpec(
        id: 'seed',
        label: 'Graine',
        kind: ControlKind.slider,
        min: 0,
        max: 999,
        defaultValue: 42,
        step: 1,
      ),
      ControlSpec(
        id: 'colorA',
        label: 'Couleur A',
        kind: ControlKind.color,
        defaultValue: 0xFF2B3040,
      ),
      ControlSpec(
        id: 'colorB',
        label: 'Couleur B',
        kind: ControlKind.color,
        defaultValue: 0xFF7C5CFF,
      ),
    ],
  ),
  EffectSpec(
    id: 'noise',
    name: 'Bruit',
    category: 'Générateurs',
    controls: [
      ControlSpec(
        id: 'amount',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.25,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'monochrome',
        label: 'Monochrome',
        kind: ControlKind.toggle,
        defaultValue: 1,
      ),
      ControlSpec(
        id: 'gaussian',
        label: 'Distribution gaussienne',
        kind: ControlKind.toggle,
        defaultValue: 0,
      ),
    ],
  ),
  EffectSpec(
    id: 'vignette',
    name: 'Vignettage',
    category: 'Autres',
    controls: [
      ControlSpec(
        id: 'amount',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: -1,
        max: 1,
        defaultValue: 0.4,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'radius',
        label: 'Rayon',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.6,
        step: 0.01,
        unit: '%',
      ),
      ControlSpec(
        id: 'softness',
        label: 'Douceur',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 0.5,
        step: 0.01,
        unit: '%',
      ),
    ],
  ),
  EffectSpec(
    id: 'glow',
    name: 'Lueur',
    category: 'Autres',
    controls: [
      ControlSpec(
        id: 'radius',
        label: 'Rayon',
        kind: ControlKind.slider,
        min: 0,
        max: 100,
        defaultValue: 20,
        step: 1,
        unit: 'px',
      ),
      ControlSpec(
        id: 'intensity',
        label: 'Intensité',
        kind: ControlKind.slider,
        min: 0,
        max: 3,
        defaultValue: 0.8,
        step: 0.01,
        unit: '%',
      ),
    ],
  ),
];

/// Effet du catalogue portant [id], ou `null` s'il est inconnu (par exemple un
/// document contenant un effet plus récent que l'application).
EffectSpec? effectById(String id) {
  for (final effect in effects) {
    if (effect.id == id) return effect;
  }
  return null;
}

/// Preset d'effet : un effet du catalogue et des surcharges de contrôles
/// propres à Pixelity (EFF-10, aucun preset propriétaire).
class EffectPreset {
  const EffectPreset({
    required this.id,
    required this.name,
    required this.group,
    required this.description,
    required this.effectId,
    this.numbers = const {},
    this.choices = const {},
  });

  final String id;
  final String name;
  final String group;
  final String description;
  final String effectId;
  final Map<String, num> numbers;
  final Map<String, String> choices;

  EffectSpec get spec => effectById(effectId)!;
}

/// Presets d'effets fournis avec l'application (créations propres Pixelity).
const List<EffectPreset> effectPresets = [
  EffectPreset(
    id: 'portrait-doux',
    name: 'Portrait doux',
    group: 'Flou',
    description:
        'Flou gaussien léger pour adoucir la peau sans effacer les traits',
    effectId: 'gaussian',
    numbers: {'radius': 6},
    choices: {'quality': 'Haute'},
  ),
  EffectPreset(
    id: 'arriere-plan-flou',
    name: 'Arrière-plan flou',
    group: 'Flou',
    description: 'Flou gaussien marqué pour détacher le sujet',
    effectId: 'gaussian',
    numbers: {'radius': 28},
    choices: {'quality': 'Normale'},
  ),
  EffectPreset(
    id: 'filé-rapide',
    name: 'Filé rapide',
    group: 'Flou',
    description: 'Flou de mouvement horizontal court',
    effectId: 'motion',
    numbers: {'angle': 0, 'distance': 40},
  ),
  EffectPreset(
    id: 'vintage-85',
    name: 'Vintage 85',
    group: 'Couleur',
    description: 'Délavage et grain discrets avec virage chaud',
    effectId: 'vintage',
    numbers: {'fade': 0.45, 'grain': 0.35, 'tint': 0xFFB98A5A},
  ),
  EffectPreset(
    id: 'sepia-argente',
    name: 'Sépia argenté',
    group: 'Couleur',
    description: 'Virage sépia prononcé',
    effectId: 'sepia',
    numbers: {'intensity': 0.85},
  ),
  EffectPreset(
    id: 'aplats-bd',
    name: 'Aplats BD',
    group: 'Stylisation',
    description: 'Contours marqués et palette réduite',
    effectId: 'comic',
    numbers: {'edges': 0.7, 'colors': 5},
  ),
  EffectPreset(
    id: 'lueur-douce',
    name: 'Lueur douce',
    group: 'Autres',
    description: 'Halo lumineux large et modéré',
    effectId: 'glow',
    numbers: {'radius': 32, 'intensity': 1.2},
  ),
  EffectPreset(
    id: 'vignettage-photo',
    name: 'Vignettage photo',
    group: 'Autres',
    description: 'Assombrissement progressif des coins',
    effectId: 'vignette',
    numbers: {'amount': 0.45, 'radius': 0.55, 'softness': 0.6},
  ),
];

/// Presets disponibles pour l'effet [effectId].
List<EffectPreset> effectPresetsFor(String effectId) =>
    effectPresets.where((p) => p.effectId == effectId).toList();

// ---------------------------------------------------------------------------
// Pinceaux, formes, presets, formats
// ---------------------------------------------------------------------------

const List<BrushSpec> brushes = [
  BrushSpec(name: 'Douce ronde', family: 'Général', hardness: 0.1, size: 80),
  BrushSpec(name: 'Ronde nette', family: 'Général', hardness: 0.95, size: 24),
  BrushSpec(
    name: 'Crayon graphite',
    family: 'Dessin',
    hardness: 0.7,
    flow: 0.4,
    spacing: 0.04,
  ),
  BrushSpec(
    name: 'Encre technique',
    family: 'Dessin',
    hardness: 1,
    flow: 0.95,
    spacing: 0.02,
  ),
  BrushSpec(
    name: 'Aquarelle',
    family: 'Peinture',
    hardness: 0.05,
    flow: 0.25,
    size: 110,
  ),
  BrushSpec(
    name: 'Huile épaisse',
    family: 'Peinture',
    hardness: 0.4,
    flow: 0.7,
    size: 90,
  ),
  BrushSpec(
    name: 'Pastel sec',
    family: 'Peinture',
    hardness: 0.3,
    flow: 0.5,
    size: 70,
  ),
  BrushSpec(
    name: 'Aérographe',
    family: 'Airbrush',
    hardness: 0,
    flow: 0.12,
    size: 200,
  ),
  BrushSpec(name: 'Éclaboussure', family: 'Effets', spacing: 0.3, size: 160),
  BrushSpec(name: 'Feuillage', family: 'Formes', spacing: 0.2, size: 120),
];

const List<String> brushFamilies = [
  'Général',
  'Dessin',
  'Peinture',
  'Airbrush',
  'Effets',
  'Formes',
  'Gomme',
];

const List<DocumentPreset> documentPresets = [
  DocumentPreset('Photo 12 Mpx', 4032, 3024, 72, 'Photo'),
  DocumentPreset('Photo 24 Mpx', 6000, 4000, 72, 'Photo'),
  DocumentPreset('Carré Instagram', 1080, 1080, 72, 'Réseaux'),
  DocumentPreset('Story 9:16', 1080, 1920, 72, 'Réseaux'),
  DocumentPreset('Bannière 16:9', 1920, 1080, 72, 'Réseaux'),
  DocumentPreset('A4 300 dpi', 2480, 3508, 300, 'Impression'),
  DocumentPreset('A3 300 dpi', 3508, 4961, 300, 'Impression'),
  DocumentPreset('Écran 2560', 2560, 1440, 72, 'Écran'),
];

const List<String> colorProfiles = [
  'sRGB',
  'Display P3',
  'Adobe RGB',
  'ProPhoto RGB',
  'Niveaux de gris',
];
const List<String> backgrounds = [
  'Transparent',
  'Blanc',
  'Noir',
  'Couleur personnalisée',
];

const List<ExportFormat> exportFormats = [
  ExportFormat('png', 'PNG', 'png'),
  ExportFormat('jpeg', 'JPEG', 'jpg'),
  ExportFormat('webp', 'WebP', 'webp'),
  ExportFormat('tiff', 'TIFF', 'tif'),
  ExportFormat('heic', 'HEIC', 'heic', experimental: true),
  ExportFormat('psd', 'PSD', 'psd'),
  ExportFormat('pdf', 'PDF', 'pdf', experimental: true),
  ExportFormat('svg', 'SVG', 'svg'),
];

const List<ExportPreset> exportPresets = [
  ExportPreset('Original', 0),
  ExportPreset('Web 2×', 3840),
  ExportPreset('Web 1×', 1920),
  ExportPreset('Vignette', 640),
  ExportPreset('Carré', 1080),
];

const List<String> workspacePresets = [
  'Édition photo',
  'Design graphique',
  'Peinture',
  'Retouche',
  'Vecteur',
];
