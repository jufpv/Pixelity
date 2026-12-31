import 'package:flutter/services.dart' show LogicalKeyboardKey;
import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/blender_select_icons.dart';
import 'package:pixelity/core/floating_card.dart';
import 'package:pixelity/core/layer_select_icon.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/core/elastic_slider.dart';
import 'package:pixelity/core/eraser_icon.dart';
import 'package:pixelity/core/pen_tool_icon.dart';
import 'package:pixelity/core/smudge_icon.dart';
import 'package:pixelity/core/pill.dart';
import 'package:pixelity/core/pill_slider.dart';
import 'package:pixelity/core/pill_switch.dart';
import 'package:pixelity/features/editor/bottom_pen_controls.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/panels/adjustments_panel.dart';
import 'package:pixelity/features/editor/panels/effects_panel.dart';
import 'package:pixelity/features/editor/panels/history_panel.dart';
import 'package:pixelity/features/editor/panels/pen_properties_panel.dart';
import 'package:pixelity/features/editor/panels/layers_panel.dart';
import 'package:pixelity/features/editor/vector_tools.dart' as vector_tools;
import 'package:pixelity/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

Future<void> _openPhotoPanel(WidgetTester tester, String panelId) async {
  await tester.tap(find.byKey(const ValueKey('rail-tool-photo')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(ValueKey('rail-panel-$panelId')));
  await tester.pumpAndSettle();
}

void main() {
  testWidgets(
    'les outils sont à gauche en vertical et les calques en bas à droite',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectTool(catalog.layerSelectToolId);
      session.selectLayer('l-bg');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      final rail = tester.getRect(find.byKey(const ValueKey('editor-rail')));
      final layers = tester.getRect(
        find.byKey(const ValueKey('editor-layers-panel')),
      );
      expect(rail.left, closeTo(8, 0.5));
      expect(rail.right, closeTo(8 + 46, 0.5));
      expect(rail.width, closeTo(46, 0.5));
      expect(rail.top, closeTo(62, 0.5));
      expect(rail.bottom, closeTo(900 - 8, 0.5));
      // Sur grand écran, le panneau Calques est une colonne ancrée en bas à
      // droite, en-tête replié visible en permanence.
      expect(layers.right, closeTo(1200 - 8, 0.5));
      expect(layers.width, closeTo(300, 0.5));
      expect(layers.bottom, closeTo(900 - 8, 0.5));
      expect(layers.top, closeTo(layers.bottom - 46, 0.5));
      // La pilule d'en-tête Calques et son ajout ont été retirés.
      expect(find.byKey(const ValueKey('editor-layers-pill')), findsNothing);
      expect(find.byKey(const ValueKey('rail-panel-Calques')), findsNothing);

      // Photo est une option de l'outil Photo : le sélectionner masque les
      // calques et ouvre son panneau dans la même fenêtre flottante que la
      // couleur et le type de pinceau.
      await _openPhotoPanel(tester, 'Réglages');
      final panel = tester.getRect(
        find.byKey(const ValueKey('photo-panel-Réglages')),
      );
      expect(find.byKey(const ValueKey('editor-panel-left')), findsNothing);
      expect(panel.left, greaterThanOrEqualTo(8 - 0.5));
      expect(panel.right, lessThanOrEqualTo(1200 - 8 + 0.5));
      expect(panel.top, greaterThanOrEqualTo(62 - 0.5));
      expect(panel.bottom, lessThanOrEqualTo(900 - 8 + 0.5));
    },
  );

  testWidgets('les outils pilotent seuls le volet de détails', (tester) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 900);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);
    session.selectLayer('l-bg');

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();

    // Sur un calque raster : pilule principale, Disposition + Recadrage,
    // outils texte, pilule vectorielle permanente, sélection pixel, dessin
    // puis photo ; la pilule booléenne n'est pas proposée.
    expect(
      find.byKey(const ValueKey('rail-pill-drawing-tools')),
      findsOneWidget,
    );
    expect(
      find.byKey(const ValueKey('rail-pill-selection-tools')),
      findsOneWidget,
    );
    expect(find.byKey(const ValueKey('rail-pill-photo-tools')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-pill-image-tools')), findsNothing);
    expect(
      find.byKey(const ValueKey('rail-pill-vector-tools')),
      findsOneWidget,
    );
    expect(find.byKey(const ValueKey('rail-pill-shape-tools')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-pill-text-tools')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-pill-crop-tools')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-pill-warp-tools')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-tool-warp')), findsOneWidget);
    expect(
      find.byKey(const ValueKey('rail-pill-layer-select-tools')),
      findsOneWidget,
    );
    // La Main n'a pas de bouton ni de pilule : c'est le mode racine.
    expect(find.byKey(const ValueKey('rail-tool-hand')), findsNothing);
    expect(find.byKey(const ValueKey('rail-pill-primary-tools')), findsNothing);
    expect(find.byKey(const ValueKey('rail-pill-lower-tools')), findsNothing);
    final layerSelectButton = find.byKey(
      const ValueKey('rail-tool-layerSelect'),
    );
    expect(layerSelectButton, findsOneWidget);
    expect(find.byTooltip('Sélection de calque'), findsOneWidget);
    expect(
      find.descendant(
        of: layerSelectButton,
        matching: find.byKey(const ValueKey('layer-select-pointer-icon')),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: layerSelectButton,
        matching: find.byType(LayerSelectIcon),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: layerSelectButton,
        matching: find.byIcon(Icons.open_with),
      ),
      findsNothing,
    );
    expect(find.byKey(const ValueKey('editor-layers-pill')), findsNothing);
    expect(find.byKey(const ValueKey('layers-bottom-header')), findsOneWidget);
    expect(find.byKey(const ValueKey('layers-bottom-body')), findsNothing);
    expect(find.byKey(const ValueKey('rail-pill-colors')), findsNothing);
    // Toutes les pilules ont la même largeur (celle du rail).
    final drawingSize = tester.getSize(
      find.byKey(const ValueKey('rail-pill-drawing-tools')),
    );
    final photoSize = tester.getSize(
      find.byKey(const ValueKey('rail-pill-photo-tools')),
    );
    final cropSize = tester.getSize(
      find.byKey(const ValueKey('rail-pill-crop-tools')),
    );
    final arrangeSize = tester.getSize(
      find.byKey(const ValueKey('rail-pill-arrange-tools')),
    );
    final layerSelectSize = tester.getSize(
      find.byKey(const ValueKey('rail-pill-layer-select-tools')),
    );
    final selectionSize = tester.getSize(
      find.byKey(const ValueKey('rail-pill-selection-tools')),
    );
    final shapeSize = tester.getSize(
      find.byKey(const ValueKey('rail-pill-shape-tools')),
    );
    final warpSize = tester.getSize(
      find.byKey(const ValueKey('rail-pill-warp-tools')),
    );
    expect(drawingSize.width, 46);
    expect(photoSize.width, drawingSize.width);
    expect(cropSize.width, drawingSize.width);
    expect(arrangeSize.width, drawingSize.width);
    expect(layerSelectSize.width, drawingSize.width);
    expect(shapeSize.width, drawingSize.width);
    expect(warpSize.width, drawingSize.width);
    // Dans l'en-tête, les pilules d'outils sont verticales dans la colonne
    // de droite.
    expect(layerSelectSize.width, 46);
    expect(layerSelectSize.height, 40 + 6);
    expect(selectionSize.width, 46);
    expect(selectionSize.height, 40 + 6);
    expect(drawingSize.height, 40 + 6);
    expect(photoSize.height, 40 + 6);
    expect(arrangeSize.height, 40 + 6);
    expect(cropSize.height, 40 + 6);
    expect(shapeSize.height, 40 + 6);
    expect(warpSize.height, 40 + 6);
    // Ordre vertical à droite : Sélection de calque, Disposition, Recadrage,
    // Plume, Forme, Texte, Déformation, sélection pixel, dessin puis photo.
    final photoTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-pill-photo-tools')))
        .dy;
    final drawingTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-pill-drawing-tools')))
        .dy;
    final selectionTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-pill-selection-tools')))
        .dy;
    final warpTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-pill-warp-tools')))
        .dy;
    final vectorTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-pill-vector-tools')))
        .dy;
    final shapeTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-pill-shape-tools')))
        .dy;
    final textTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-pill-text-tools')))
        .dy;
    final cropTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-pill-crop-tools')))
        .dy;
    final arrangeTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-pill-arrange-tools')))
        .dy;
    final layerSelectTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-pill-layer-select-tools')))
        .dy;
    expect(layerSelectTop, lessThan(arrangeTop));
    expect(arrangeTop, lessThan(cropTop));
    expect(cropTop, lessThan(vectorTop));
    expect(vectorTop, lessThan(shapeTop));
    expect(shapeTop, lessThan(textTop));
    expect(textTop, lessThan(warpTop));
    expect(warpTop, lessThan(selectionTop));
    expect(selectionTop, lessThan(drawingTop));
    expect(drawingTop, lessThan(photoTop));
    // La barre d'outils est en bas ; dans l'en-tête, la pilule principale
    // occupe l'extrémité droite, après Annuler/Zoom.
    final backRect = tester.getRect(
      find.byKey(const ValueKey('editor-back-pill')),
    );
    final layerSelectRect = tester.getRect(
      find.byKey(const ValueKey('rail-pill-layer-select-tools')),
    );
    final selectionRect = tester.getRect(
      find.byKey(const ValueKey('rail-pill-selection-tools')),
    );
    final docRect = tester.getRect(
      find.byKey(const ValueKey('editor-document-pill')),
    );
    final railRect = tester.getRect(find.byKey(const ValueKey('editor-rail')));
    expect(backRect.left, closeTo(8, 0.5));
    expect(railRect.left, closeTo(8, 0.5));
    expect(railRect.right, closeTo(8 + 46, 0.5));
    expect(railRect.width, closeTo(46, 0.5));
    expect(railRect.top, closeTo(62, 0.5));
    expect(railRect.bottom, closeTo(900 - 8, 0.5));
    expect(layerSelectRect.left, closeTo(8, 0.5));
    expect(layerSelectRect.width, 46);
    expect(layerSelectRect.height, 40 + 6);
    expect(layerSelectRect.top, greaterThanOrEqualTo(railRect.top));
    expect(layerSelectRect.bottom, lessThanOrEqualTo(railRect.bottom));
    expect(layerSelectRect.center.dx, closeTo(railRect.center.dx, 1));
    final arrangeRect = tester.getRect(
      find.byKey(const ValueKey('rail-pill-arrange-tools')),
    );
    final cropRect = tester.getRect(
      find.byKey(const ValueKey('rail-pill-crop-tools')),
    );
    final drawingRect = tester.getRect(
      find.byKey(const ValueKey('rail-pill-drawing-tools')),
    );
    expect(selectionRect.center.dx, closeTo(railRect.center.dx, 1));
    expect(arrangeRect.top, greaterThan(layerSelectRect.bottom));
    expect(cropRect.top, greaterThan(arrangeRect.bottom));
    expect(selectionRect.top, greaterThan(cropRect.bottom));
    expect(drawingRect.top, greaterThan(selectionRect.bottom));
    expect(drawingRect.top - selectionRect.bottom, closeTo(6, 0.5));
    expect(cropRect.top - arrangeRect.bottom, closeTo(6, 0.5));
    expect(layerSelectRect.top, greaterThanOrEqualTo(railRect.top));
    expect(arrangeRect.top - layerSelectRect.bottom, closeTo(6, 0.5));
    expect(docRect.center.dx, lessThan(600));
    // La pilule secondaire gauche a disparu ; Réglages vit dans la pilule photo.
    final photoPill = find.byKey(const ValueKey('rail-pill-photo-tools'));
    final layerSelectPill = find.byKey(
      const ValueKey('rail-pill-layer-select-tools'),
    );
    // La Main n'a pas de bouton : Sélection de calque est seule dans la
    // pilule principale, sous forme de bouton standard.
    expect(
      find.descendant(
        of: layerSelectPill,
        matching: find.byType(PillSwitch<String>),
      ),
      findsNothing,
    );
    expect(
      find.descendant(
        of: layerSelectPill,
        matching: find.byKey(const ValueKey('rail-tool-hand')),
      ),
      findsNothing,
    );
    expect(
      find.descendant(
        of: layerSelectPill,
        matching: find.byKey(const ValueKey('rail-tool-layerSelect')),
      ),
      findsOneWidget,
    );
    // La pilule photo ne contient plus qu'un bouton Photo : Effets, Styles,
    // Automatique et Réglages sont désormais ses options.
    expect(
      find.descendant(
        of: photoPill,
        matching: find.byKey(const ValueKey('rail-tool-photo')),
      ),
      findsOneWidget,
    );
    for (final panelId in const [
      'Effets',
      'Styles',
      'Automatique',
      'Réglages',
    ]) {
      expect(
        find.byKey(ValueKey('rail-panel-$panelId')),
        findsNothing,
        reason: '$panelId doit être une option de Photo',
      );
    }
    final cropPill = find.byKey(const ValueKey('rail-pill-crop-tools'));
    final arrangePill = find.byKey(const ValueKey('rail-pill-arrange-tools'));
    expect(
      find.descendant(
        of: arrangePill,
        matching: find.byKey(const ValueKey('rail-tool-arrange')),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: arrangePill,
        matching: find.byKey(const ValueKey('rail-tool-crop')),
      ),
      findsNothing,
    );
    expect(
      find.descendant(
        of: cropPill,
        matching: find.byKey(const ValueKey('rail-tool-crop')),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: cropPill,
        matching: find.byKey(const ValueKey('rail-tool-arrange')),
      ),
      findsNothing,
    );
    expect(
      find.descendant(
        of: cropPill,
        matching: find.byWidgetPredicate(
          (widget) =>
              widget.key is ValueKey<String> &&
              (widget.key! as ValueKey<String>).value.startsWith('rail-tool-'),
        ),
      ),
      findsOneWidget,
      reason: 'la pillule Recadrage ne contient que Recadrage',
    );
    expect(
      tester.getTopLeft(find.byKey(const ValueKey('rail-tool-arrange'))).dy,
      lessThan(
        tester.getTopLeft(find.byKey(const ValueKey('rail-tool-crop'))).dy,
      ),
      reason: 'Disposition précède le Recadrage dans la colonne',
    );
    // L'outil Booléens a sa propre pilule, masquée hors calque vectoriel.
    expect(find.byKey(const ValueKey('rail-pill-boolean-tools')), findsNothing);
    expect(find.byKey(const ValueKey('rail-tool-boolean')), findsNothing);
    // Les outils pixels sont répartis en deux pilules : dessin puis photo.
    final drawingPill = find.byKey(const ValueKey('rail-pill-drawing-tools'));
    expect(
      find.descendant(
        of: drawingPill,
        matching: find.byKey(const ValueKey('rail-tool-draw')),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: photoPill,
        matching: find.byKey(const ValueKey('rail-tool-draw')),
      ),
      findsNothing,
    );
    // La Sélection par couleur est intégrée dans Sélection : pas de bouton wand.
    expect(find.byKey(const ValueKey('rail-tool-wand')), findsNothing);
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-selection-tools')),
        matching: find.byKey(const ValueKey('rail-tool-select')),
      ),
      findsOneWidget,
    );
    // Le panneau Effets est une option de Photo, plus un bouton du rail.
    expect(find.byKey(const ValueKey('rail-panel-Effets')), findsNothing);
    // La pilule dessin contient Dessin et tous ses modes ; Tampon &
    // réparation n'est plus un outil du rail.
    final drawingToolButtons =
        find
            .descendant(
              of: drawingPill,
              matching: find.byWidgetPredicate(
                (widget) =>
                    widget.key is ValueKey<String> &&
                    (widget.key! as ValueKey<String>).value.startsWith(
                      'rail-tool-',
                    ),
              ),
            )
            .evaluate()
            .toList()
          ..sort(
            (a, b) => tester
                .getTopLeft(find.byKey(a.widget.key!))
                .dy
                .compareTo(tester.getTopLeft(find.byKey(b.widget.key!)).dy),
          );
    expect(drawingToolButtons.map((element) => element.widget.key).toList(), [
      const ValueKey('rail-tool-draw'),
    ]);
    expect(find.byKey(const ValueKey('rail-tool-fill')), findsNothing);
    expect(find.byKey(const ValueKey('rail-tool-detailBrush')), findsNothing);
    expect(find.byKey(const ValueKey('rail-tool-patch')), findsNothing);
    // Les outils vectoriels restent disponibles sur un calque raster : une
    // forme crée toujours un nouveau calque vectoriel.
    expect(find.byKey(const ValueKey('rail-tool-pen')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-tool-shape')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-tool-text')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-tool-pathText')), findsNothing);
    // Les boutons inactifs ont une icône blanche ; l'outil actif (pinceau)
    // a un fond rond blanc et une icône noire.
    for (final key in const ['rail-tool-arrange', 'rail-tool-photo']) {
      final icon = tester.widget<Icon>(
        find.descendant(
          of: find.byKey(ValueKey(key)),
          matching: find.byType(Icon),
        ),
      );
      expect(icon.color, Colors.white, reason: 'icône non blanche pour $key');
    }
    final activeBrush = find.byKey(const ValueKey('rail-tool-draw'));
    final activeIcon = tester.widget<Icon>(
      find.descendant(of: activeBrush, matching: find.byType(Icon)),
    );
    expect(activeIcon.color, Colors.black);
    final activeMaterial = tester.widget<Material>(
      find.descendant(of: activeBrush, matching: find.byType(Material)),
    );
    expect(activeMaterial.color, Colors.white);
    expect(activeMaterial.shape, const CircleBorder());
    // Tous les boutons de pilule (outils et panneaux) partagent la même taille
    // et donc la même zone de clic.
    final standardButtonSize = tester.getSize(
      find.byKey(const ValueKey('rail-tool-layerSelect')),
    );
    for (final key in const [
      'rail-tool-arrange',
      'rail-tool-draw',
      'rail-tool-photo',
    ]) {
      final size = tester.getSize(find.byKey(ValueKey(key)));
      expect(
        size,
        standardButtonSize,
        reason: 'taille de bouton différente pour $key',
      );
    }
    // La Main n'a pas de bouton ; la pilule principale contient la seule
    // Sélection de calque, la suivante la seule Sélection de pixels.
    final selectionPill = find.byKey(
      const ValueKey('rail-pill-selection-tools'),
    );
    final pillById = {'layerSelect': layerSelectPill, 'select': selectionPill};
    final primaryIds = ['layerSelect', 'select'];
    expect(find.byKey(const ValueKey('rail-tool-hand')), findsNothing);
    expect(find.byKey(const ValueKey('rail-tool-wand')), findsNothing);
    expect(find.byKey(const ValueKey('rail-tool-nodes')), findsNothing);
    for (final id in primaryIds) {
      final expectedPill = pillById[id]!;
      expect(
        find.descendant(
          of: expectedPill,
          matching: find.byKey(ValueKey('rail-tool-$id')),
        ),
        findsOneWidget,
        reason: '$id doit être dans sa pilule principale',
      );
      for (final other in primaryIds.where((other) => other != id)) {
        expect(
          find.descendant(
            of: pillById[other]!,
            matching: find.byKey(ValueKey('rail-tool-$id')),
          ),
          findsNothing,
          reason: '$id ne doit pas être dans la pilule de $other',
        );
      }
      expect(
        find.descendant(
          of: drawingPill,
          matching: find.byKey(ValueKey('rail-tool-$id')),
        ),
        findsNothing,
      );
      expect(
        find.descendant(
          of: photoPill,
          matching: find.byKey(ValueKey('rail-tool-$id')),
        ),
        findsNothing,
      );
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('rail-pill-vector-tools')),
          matching: find.byKey(ValueKey('rail-tool-$id')),
        ),
        findsNothing,
      );
    }
    // Chaque pilule respecte son ordre vertical : Sélection de calque puis
    // Sélection de pixels.
    expect(
      tester.getTopLeft(find.byKey(const ValueKey('rail-tool-layerSelect'))).dy,
      lessThan(
        tester.getTopLeft(find.byKey(const ValueKey('rail-tool-select'))).dy,
      ),
    );
    expect(find.byKey(const ValueKey('rail-tool-select')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-tool-wand')), findsNothing);
    expect(
      find.descendant(
        of: layerSelectPill,
        matching: find.byKey(const ValueKey('rail-tool-crop')),
      ),
      findsNothing,
    );
    expect(
      find.descendant(
        of: selectionPill,
        matching: find.byKey(const ValueKey('rail-tool-crop')),
      ),
      findsNothing,
    );

    // Plus de panneau couleur global ni de pastilles globales.
    expect(find.byKey(const ValueKey('rail-panel-Couleur')), findsNothing);
    expect(find.byKey(const ValueKey('rail-pill-colors')), findsNothing);
    // Le bouton « Réglages de l'outil » du rail a disparu.
    expect(find.byKey(const ValueKey('rail-panel-Outils')), findsNothing);
    // Revenir à la Main pour que Dessin ne soit plus déjà sélectionné, puis
    // cliquer le pinceau ouvre ses propriétés dans le panneau Propriétés ;
    // le rail d'outils reste visible.
    session.selectTool('hand');
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
    await tester.pumpAndSettle();
    expect(find.byType(BottomToolPill), findsNothing);
    expect(find.byKey(const ValueKey('bottom-pill-draw-mode')), findsNothing);
    expect(find.byKey(const ValueKey('bottom-pill-draw')), findsNothing);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.byKey(const ValueKey('draw-properties-panel')), findsOneWidget);

    // L'outil Pipette a été retiré du rail.
    expect(find.byKey(const ValueKey('rail-tool-eyedropper')), findsNothing);
    // L'outil Dégradé a été retiré du rail : les dégradés vivent dans le
    // sélecteur de couleur flottant.
    expect(find.byKey(const ValueKey('rail-tool-gradient')), findsNothing);

    // Chaque outil porte sa propre couleur : le sélecteur est ouvert depuis
    // le contrôle de l'outil, pas depuis un panneau global.
    session.selectLayer('l-title');
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-text')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.byType(BottomToolPill), findsNothing);
    expect(find.byKey(const ValueKey('bottom-pill-text')), findsNothing);
    expect(find.byKey(const ValueKey('text-properties-panel')), findsOneWidget);
    final textColorRow = find.byKey(
      const ValueKey('control-color-tool:text-color'),
    );
    await tester.ensureVisible(textColorRow);
    await tester.pumpAndSettle();
    await tester.tap(textColorRow);
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
    expect(find.byTooltip('Pipette'), findsOneWidget);
    await tester.tap(
      find.byKey(const ValueKey('color-picker-swatch-${0xFFE4572E}')),
    );
    await tester.pumpAndSettle();
    final textColor = catalog
        .toolById('text')!
        .options
        .firstWhere((option) => option.id == 'color');
    final brushColor = catalog
        .toolById('draw')!
        .options
        .firstWhere((option) => option.id == 'color');
    expect(session.numberValue('tool:text', textColor).toInt(), 0xFFE4572E);
    expect(
      session.numberValue('tool:draw', brushColor).toInt(),
      catalog.defaultToolColor,
      reason: 'la couleur du pinceau reste indépendante',
    );
    await tester.tap(find.byTooltip('Fermer').last);
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('color-picker-sheet')), findsNothing);

    // Ouvrir un autre panneau puis cliquer sur le pinceau : l'autre panneau
    // ferme, les réglages du pinceau s'ouvrent.
    session.selectLayer('l-bg');
    await tester.pumpAndSettle();
    await _openPhotoPanel(tester, 'Réglages');
    expect(find.byType(AdjustmentsPanel), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    // Réglages vit dans les options de Photo : son panneau s'ouvre dans le
    // panneau Propriétés en bas à droite.
    expect(find.byKey(const ValueKey('editor-panel-left')), findsNothing);
    expect(
      find.byKey(const ValueKey('photo-panel-sheet-Réglages')),
      findsNothing,
    );
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('layers-bottom-properties-content')),
        matching: find.byType(AdjustmentsPanel),
      ),
      findsOneWidget,
    );
    expect(
      tester.getCenter(find.byType(AdjustmentsPanel)).dx,
      greaterThan(600),
    );

    // Fermer les options réaffiche le rail, puis l'outil Texte (migré) ouvre
    // ses pilules dédiées dans la colonne du bas, sans panneau latéral.
    await tester.tap(find.byKey(const ValueKey('bottom-options-close-button')));
    await tester.pumpAndSettle();
    session.selectLayer('l-title');
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-text')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsNothing);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.byKey(const ValueKey('editor-panel-left')), findsNothing);
    expect(find.byKey(const ValueKey('photo-panel-sheet-Outil')), findsNothing);
    expect(find.byType(BottomToolPill), findsNothing);
    expect(find.byType(BottomPill), findsNothing);
    expect(find.byKey(const ValueKey('bottom-pill-text')), findsNothing);
    expect(find.byKey(const ValueKey('text-properties-panel')), findsOneWidget);
    expect(find.byKey(const ValueKey('text-align-button')), findsOneWidget);
    expect(
      find.byKey(const ValueKey('bottom-pill-text-actions')),
      findsNothing,
    );
    expect(find.byKey(const ValueKey('bottom-pill-text-values')), findsNothing);
    expect(session.activeToolId, 'text');

    // Le rail reste affiché avec Texte ; sélectionner un calque puis cliquer
    // Disposition remplace les propriétés Texte par celles de Disposition.
    session.selectLayer('l-bg');
    await tester.pumpAndSettle();
    final arrangeButton = find.byKey(const ValueKey('rail-tool-arrange'));
    await tester.ensureVisible(arrangeButton);
    await tester.pumpAndSettle();
    await tester.tap(arrangeButton);
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.byType(BottomToolPill), findsNothing);
    expect(
      find.byKey(const ValueKey('bottom-pill-arrange-mode')),
      findsNothing,
    );
    expect(session.activeToolId, 'arrange');
    expect(
      find.byKey(const ValueKey('arrange-properties-panel')),
      findsOneWidget,
    );
    expect(
      find.byKey(const ValueKey('arrange-options-carousel')),
      findsOneWidget,
    );
    expect(find.byKey(const ValueKey('bottom-pill-arrange')), findsNothing);
    expect(
      find.byKey(const ValueKey('bottom-pill-arrange-reset')),
      findsNothing,
    );
    expect(find.byKey(const ValueKey('bottom-pill-warp')), findsNothing);
    expect(
      find.byKey(const ValueKey('bottom-pill-warp-actions')),
      findsNothing,
    );

    // La barre d'outils reste affichée avec Disposition ; l'outil de
    // sélection y est distinct dans la pilule principale.
    expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
    final selectRailButton = find.byKey(const ValueKey('rail-tool-select'));
    expect(selectRailButton, findsOneWidget);
    final selectToolIcon = tester.widget<BlenderSelectIcon>(
      find.descendant(
        of: selectRailButton,
        matching: find.byType(BlenderSelectIcon),
      ),
    );
    expect(selectToolIcon.kind, BlenderSelectIconKind.selectSet);
    for (final legacy in ['selectRect', 'selectEllipse', 'lasso', 'polygon']) {
      expect(find.byKey(ValueKey('rail-tool-$legacy')), findsNothing);
    }
    final arrangeRailButton = find.byKey(const ValueKey('rail-tool-arrange'));
    // Un second appui sur Disposition (déjà actif) désélectionne vers Main.
    await tester.ensureVisible(arrangeRailButton);
    await tester.pumpAndSettle();
    await tester.tap(arrangeRailButton);
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'hand');
    await tester.ensureVisible(selectRailButton);
    await tester.pumpAndSettle();
    await tester.tap(selectRailButton);
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'select');
    expect(find.byType(BottomToolPill), findsNothing);
    expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
    expect(
      find.byKey(const ValueKey('select-properties-panel')),
      findsOneWidget,
    );
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(
      find.byKey(const ValueKey('control-choice-tool:select-shape')),
      findsNothing,
    );
    expect(find.text('Forme'), findsNothing);
    expect(find.byKey(const ValueKey('select-shape-switch')), findsOneWidget);
    expect(
      find.byKey(const ValueKey('select-shape-Rectangle')),
      findsOneWidget,
    );
    expect(find.byKey(const ValueKey('select-shape-Couleur')), findsOneWidget);
    final modeChoice = find.byKey(
      const ValueKey('control-choice-tool:select-mode'),
    );
    expect(modeChoice, findsOneWidget);
    expect(find.text('Mode'), findsNothing);
    final modeIcons = find.descendant(
      of: modeChoice,
      matching: find.byType(BlenderSelectIcon),
    );
    expect(modeIcons, findsNWidgets(3));
    for (final (index, kind) in const [
      BlenderSelectIconKind.selectSet,
      BlenderSelectIconKind.selectExtend,
      BlenderSelectIconKind.selectSubtract,
    ].indexed) {
      expect(tester.widget<BlenderSelectIcon>(modeIcons.at(index)).kind, kind);
    }
    final addMode = modeIcons.at(1);
    await tester.ensureVisible(addMode);
    await tester.pumpAndSettle();
    await tester.tap(addMode);
    await tester.pumpAndSettle();
    final modeOption = catalog
        .toolById('select')!
        .options
        .firstWhere((option) => option.id == 'mode');
    expect(session.choiceValue('tool:select', modeOption), 'Ajouter');

    // Un second appui sur Sélection (actif) le désélectionne vers la Main.
    await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-select')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-select')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'hand');
    // Ouvrir puis fermer les options de Photo, puis choisir un outil migré
    // ouvre son panneau Propriétés, sans pilule latérale.
    await _openPhotoPanel(tester, 'Réglages');
    await tester.tap(find.byKey(const ValueKey('bottom-options-close-button')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-arrange')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsNothing);
    expect(find.byType(BottomToolPill), findsNothing);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(
      find.byKey(const ValueKey('arrange-properties-panel')),
      findsOneWidget,
    );

    // Changer d'outil garde la configuration ; la barre d'outils reste
    // accessible avec Disposition, dont les options vivent dans Propriétés.
    session.setChoice('tool:select', 'mode', 'Soustraire');
    await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-crop')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-crop')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'crop');
    expect(find.byType(BottomToolPill), findsNothing);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.byKey(const ValueKey('crop-properties-panel')), findsOneWidget);
    expect(
      find.byKey(const ValueKey('control-choice-tool:crop-ratio')),
      findsOneWidget,
    );
    expect(find.byKey(const ValueKey('crop-validate-button')), findsOneWidget);
    await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-arrange')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-arrange')));
    await tester.pumpAndSettle();
    expect(find.byType(BottomToolPill), findsNothing);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(session.activeToolId, 'arrange');
    expect(
      find.byKey(const ValueKey('arrange-properties-panel')),
      findsOneWidget,
    );
    expect(session.choiceValue('tool:select', modeOption), 'Soustraire');
  });

  testWidgets(
    'la Plume regroupe le dessin et l\'édition de tracé dans le rail',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      expect(catalog.toolById('pen')?.name, 'Plume');
      expect(catalog.toolById('shape')?.name, 'Forme');
      expect(catalog.toolById('freePen'), isNull);
      expect(catalog.toolById('nodes'), isNull);

      final pen = find.byKey(const ValueKey('rail-tool-pen'));
      final shape = find.byKey(const ValueKey('rail-tool-shape'));
      expect(pen, findsOneWidget);
      expect(shape, findsOneWidget);
      expect(find.byKey(const ValueKey('rail-tool-nodes')), findsNothing);
      final vectorPill = find.byKey(const ValueKey('rail-pill-vector-tools'));
      final shapePill = find.byKey(const ValueKey('rail-pill-shape-tools'));
      expect(find.descendant(of: vectorPill, matching: pen), findsOneWidget);
      expect(find.descendant(of: vectorPill, matching: shape), findsNothing);
      expect(find.descendant(of: shapePill, matching: shape), findsOneWidget);
      // Forme vit dans sa propre pilule, sous celle de la Plume.
      expect(
        tester.getTopLeft(shapePill).dy,
        greaterThan(tester.getTopLeft(vectorPill).dy),
      );
      expect(
        find.descendant(of: pen, matching: find.byType(PenToolIcon)),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'la pilule vectorielle expose la Plume et Forme a sa propre pilule',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      final pill = find.byKey(const ValueKey('rail-pill-vector-tools'));
      expect(pill, findsOneWidget);
      expect(
        find.descendant(
          of: pill,
          matching: find.byKey(const ValueKey('rail-tool-pen')),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: pill,
          matching: find.byKey(const ValueKey('rail-tool-shape')),
        ),
        findsNothing,
      );
      final shapePill = find.byKey(const ValueKey('rail-pill-shape-tools'));
      expect(shapePill, findsOneWidget);
      expect(
        find.descendant(
          of: shapePill,
          matching: find.byKey(const ValueKey('rail-tool-shape')),
        ),
        findsOneWidget,
      );
      expect(
        tester.getTopLeft(shapePill).dy,
        greaterThan(tester.getTopLeft(pill).dy),
      );
      expect(find.byKey(const ValueKey('rail-tool-nodes')), findsNothing);
    },
  );

  testWidgets('le switch de mode Dessin utilise les icônes PhotoCraft', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 900);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);
    session.selectLayer('l-bg');
    session.selectTool('hand');

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
    await tester.pumpAndSettle();

    final eraserOption = find.byKey(const ValueKey('draw-mode-Gomme'));
    expect(eraserOption, findsOneWidget);
    expect(
      find.descendant(of: eraserOption, matching: find.byType(EraserIcon)),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: eraserOption,
        matching: find.byIcon(Icons.cleaning_services_outlined),
      ),
      findsNothing,
    );
    final eraserIcon = tester.widget<EraserIcon>(
      find.descendant(of: eraserOption, matching: find.byType(EraserIcon)),
    );
    expect(eraserIcon.size, 18);

    final smudgeOption = find.byKey(const ValueKey('draw-mode-Estompe'));
    expect(smudgeOption, findsOneWidget);
    expect(
      find.descendant(of: smudgeOption, matching: find.byType(SmudgeIcon)),
      findsOneWidget,
    );
    expect(
      find.descendant(of: smudgeOption, matching: find.byIcon(Icons.blur_on)),
      findsNothing,
    );
    final smudgeIcon = tester.widget<SmudgeIcon>(
      find.descendant(of: smudgeOption, matching: find.byType(SmudgeIcon)),
    );
    expect(smudgeIcon.size, 18);
  });

  testWidgets('la Plume utilise l’icône Pen tool issue de PhotoCraft', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 900);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);
    session.addLayer(kind: LayerKind.vector, name: 'Vecteur');

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byKey(const ValueKey('rail-tool-freePen')), findsNothing);
    final pen = find.byKey(const ValueKey('rail-tool-pen'));
    expect(pen, findsOneWidget);
    expect(
      find.descendant(of: pen, matching: find.byType(PenToolIcon)),
      findsOneWidget,
    );
    expect(
      find.descendant(of: pen, matching: find.byIcon(Icons.draw)),
      findsNothing,
    );
    final icon = tester.widget<PenToolIcon>(
      find.descendant(of: pen, matching: find.byType(PenToolIcon)),
    );
    expect(icon.size, 18);
  });

  testWidgets('la Main est en tête, sans panneau, et l\'outil Zoom a disparu', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 900);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);
    session.selectLayer('l-bg');

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byKey(const ValueKey('rail-tool-zoom')), findsNothing);
    expect(find.byKey(const ValueKey('rail-tool-hand')), findsNothing);
    final layerSelectTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-tool-layerSelect')))
        .dy;
    final nextTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-tool-select')))
        .dy;
    expect(layerSelectTop, lessThan(nextTop));

    // À l'ouverture, seuls les outils sont visibles ; les options n'apparaissent
    // qu'après sélection d'un outil.
    expect(find.byType(BottomToolPill), findsNothing);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(
      find.byKey(const ValueKey('rail-pill-drawing-tools')),
      findsOneWidget,
    );
    await _openPhotoPanel(tester, 'Réglages');
    expect(find.byType(AdjustmentsPanel), findsOneWidget);

    // Fermer les options sélectionne la Main, referme le panneau et laisse
    // la barre d'outils visible.
    await tester.tap(find.byKey(const ValueKey('bottom-options-close-button')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'hand');
    expect(find.byType(AdjustmentsPanel), findsNothing);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.byType(BottomToolPill), findsNothing);
    expect(
      find.byKey(const ValueKey('rail-pill-layer-select-tools')),
      findsOneWidget,
    );
    expect(find.byKey(const ValueKey('rail-tool-layerSelect')), findsOneWidget);
    expect(
      find.byKey(const ValueKey('rail-pill-drawing-tools')),
      findsOneWidget,
    );
  });

  testWidgets('ouvrir un projet en Main n\'ouvre aucun panneau d\'options', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 900);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Projet', width: 800, height: 600),
    );
    expect(session.activeToolId, 'hand');

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.byKey(const ValueKey('editor-panel-left')), findsNothing);
    expect(find.byKey(const ValueKey('editor-panel-right')), findsNothing);
    expect(find.text('Aucun réglage'), findsNothing);
  });

  testWidgets('Sélection de calque a sa propre pilule sous celle de la Main', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 900);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);
    session.selectTool('hand');
    session.selectLayer('l-bg');

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();

    final layerSelectPill = find.byKey(
      const ValueKey('rail-pill-layer-select-tools'),
    );
    expect(layerSelectPill, findsOneWidget);
    expect(find.byKey(const ValueKey('rail-tool-hand')), findsNothing);
    expect(
      find.descendant(
        of: layerSelectPill,
        matching: find.byKey(const ValueKey('rail-tool-layerSelect')),
      ),
      findsOneWidget,
    );

    // Sélectionner la Sélection de calque ouvre ses options dans le panneau
    // Propriétés sans remplacer la barre d'outils.
    await tester.tap(find.byKey(const ValueKey('rail-tool-layerSelect')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'layerSelect');
    expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
    expect(find.byKey(const ValueKey('editor-options-row')), findsNothing);
    expect(
      find.byKey(const ValueKey('layer-select-properties-panel')),
      findsOneWidget,
    );

    // Un second appui sur l'outil actif revient à la Main.
    await tester.tap(find.byKey(const ValueKey('rail-tool-layerSelect')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'hand');
    expect(find.byKey(const ValueKey('editor-options-row')), findsNothing);
    expect(
      find.byKey(const ValueKey('layer-select-properties-panel')),
      findsNothing,
    );
    expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-tool-hand')), findsNothing);
    expect(layerSelectPill, findsOneWidget);
  });

  testWidgets('le défilement de la liste des outils survit aux clics', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(500, 400);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);
    session.selectLayer('l-bg');

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();

    final rail = find.byKey(const ValueKey('editor-rail'));
    final scrollable = find.descendant(
      of: rail,
      matching: find.byType(Scrollable),
    );
    expect(scrollable, findsOneWidget);
    final scrollView = tester.widget<SingleChildScrollView>(
      find.descendant(of: rail, matching: find.byType(SingleChildScrollView)),
    );
    expect(scrollView.clipBehavior, Clip.none);
    expect(scrollView.physics, isA<ClampingScrollPhysics>());
    // Aucun masque ancêtre ne doit casser le BackdropFilter des pilules.
    expect(
      find.ancestor(
        of: find.descendant(of: rail, matching: find.byType(BackdropFilter)),
        matching: find.byType(ShaderMask),
      ),
      findsNothing,
    );
    expect(
      find.ancestor(
        of: find.byWidget(scrollView),
        matching: find.byType(
          NotificationListener<OverscrollIndicatorNotification>,
        ),
      ),
      findsOneWidget,
    );
    for (final key in const [
      'rail-pill-crop-tools',
      'rail-pill-text-tools',
      'rail-pill-vector-tools',
      'rail-pill-shape-tools',
      'rail-pill-drawing-tools',
      'rail-pill-photo-tools',
    ]) {
      expect(
        find.descendant(
          of: find.byKey(ValueKey(key)),
          matching: find.byType(Scrollable),
        ),
        findsNothing,
        reason: '$key ne doit pas défiler intérieurement',
      );
    }
    await tester.scrollUntilVisible(
      find.byKey(const ValueKey('rail-tool-select')),
      120,
      scrollable: scrollable,
    );
    await tester.pumpAndSettle();
    final before = tester.state<ScrollableState>(scrollable).position.pixels;
    expect(before, greaterThan(0));

    // Sélectionner l'outil ouvre son panneau Propriétés sans masquer la
    // colonne d'outils.
    await tester.tap(find.byKey(const ValueKey('rail-tool-select')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'select');
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.byType(BottomToolPill), findsNothing);
    expect(find.byKey(const ValueKey('editor-options-row')), findsNothing);
    expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
    expect(
      find.byKey(const ValueKey('select-properties-panel')),
      findsOneWidget,
    );

    // Un second appui sur l'outil actif le désélectionne vers la Main.
    await tester.tap(find.byKey(const ValueKey('rail-tool-select')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'hand');
    expect(find.byKey(const ValueKey('editor-options-row')), findsNothing);
    expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
  });

  testWidgets(
    'le Dessin expose tous ses modes dans la pilule et ses réglages dans Propriétés',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      session.selectTool('hand');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-draw')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
      await tester.pumpAndSettle();

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byType(BottomPill), findsNothing);
      final properties = find.byKey(const ValueKey('draw-properties-panel'));
      expect(properties, findsOneWidget);
      final carousel = find.byKey(const ValueKey('draw-mode-carousel'));
      expect(carousel, findsOneWidget);

      final brushTool = catalog.tools.firstWhere((tool) => tool.id == 'draw');
      double value(String id) => session
          .numberValue(
            'tool:draw',
            brushTool.options.firstWhere((option) => option.id == id),
          )
          .toDouble();

      expect(find.byKey(const ValueKey('draw-mode-switch')), findsOneWidget);
      expect(find.byKey(const ValueKey('draw-more-button')), findsNothing);
      for (final mode in const [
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
      ]) {
        final option = find.byKey(ValueKey('draw-mode-$mode'));
        expect(option, findsOneWidget);
        expect(find.descendant(of: carousel, matching: option), findsOneWidget);
        expect(tester.getSize(option), const Size(40, 40));
      }
      final selector = find.byKey(const ValueKey('brush-type-selector'));
      final sizeRow = find.byKey(
        const ValueKey('control-slider-tool:draw-size'),
      );
      final colorRow = find.byKey(
        const ValueKey('control-color-tool:draw-color'),
      );
      final opacityRow = find.byKey(
        const ValueKey('control-slider-tool:draw-opacity'),
      );
      final hardnessRow = find.byKey(
        const ValueKey('control-slider-tool:draw-hardness'),
      );
      final ordered = [selector, colorRow, sizeRow, opacityRow, hardnessRow];
      for (final finder in ordered) {
        expect(
          find.descendant(of: properties, matching: finder),
          findsOneWidget,
          reason: '$finder dans le panneau Propriétés',
        );
      }
      for (var i = 1; i < ordered.length; i++) {
        expect(
          tester.getCenter(ordered[i - 1]).dy,
          lessThan(tester.getCenter(ordered[i]).dy),
          reason: 'ordre des réglages dans Propriétés',
        );
      }
      final waveIcon = find.byKey(const ValueKey('brush-type-wave-icon'));
      expect(
        find.descendant(of: properties, matching: waveIcon),
        findsOneWidget,
      );
      expect(find.descendant(of: selector, matching: waveIcon), findsNothing);
      expect(
        tester.getCenter(waveIcon).dx,
        lessThan(tester.getCenter(selector).dx),
      );
      expect(find.byTooltip('Type de pinceau'), findsOneWidget);
      for (final hidden in const [
        'control-choice-tool:draw-blend',
        'control-slider-tool:draw-flow',
        'control-slider-tool:draw-smoothing',
        'control-slider-tool:draw-spacing',
        'control-slider-tool:draw-pressure',
        'control-slider-tool:draw-strength',
        'control-toggle-tool:draw-restore',
        'control-slider-tool:draw-tilt',
      ]) {
        expect(find.byKey(ValueKey(hidden)), findsNothing, reason: hidden);
      }
      expect(find.byType(PillSlider), findsNothing);

      // Type de pinceau : la fenêtre flottante de préréglages reste partagée.
      await tester.tap(selector);
      await tester.pumpAndSettle();
      final typeCard = find.byKey(const ValueKey('brush-type-panel'));
      expect(find.byKey(const ValueKey('brush-type-sheet')), findsOneWidget);
      expect(typeCard, findsOneWidget);
      expect(
        tester.widget<FloatingCard>(typeCard).backgroundColor,
        Pal.surfaceAlt,
      );
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('brush-type-sheet')),
          matching: find.text('Type de pinceau'),
        ),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('brush-type-close')), findsOneWidget);
      for (final name in const ['Douce ronde', 'Ronde nette', 'Aquarelle']) {
        expect(find.byKey(ValueKey('brush-preset-$name')), findsOneWidget);
      }
      await tester.tap(find.byKey(const ValueKey('brush-preset-Douce ronde')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('brush-type-sheet')), findsNothing);
      expect(value('size'), 80);
      expect(value('hardness'), closeTo(0.1, 0.001));
      expect(value('opacity'), 1);
      expect(value('flow'), closeTo(0.8, 0.001));
      expect(value('smoothing'), closeTo(0.2, 0.001));
      expect(value('spacing'), closeTo(0.08, 0.001));
      expect(
        tester
            .widget<Text>(
              find.byKey(const ValueKey('draw-properties-brush-name')),
            )
            .data,
        'Douce ronde',
      );

      // Taille : curseur en ligne dans Propriétés.
      final sizeSlider = find.descendant(
        of: sizeRow,
        matching: find.byType(Slider),
      );
      expect(sizeSlider, findsOneWidget);
      tester.widget<Slider>(sizeSlider).onChanged!(64);
      await tester.pumpAndSettle();
      expect(value('size'), closeTo(64, 1e-9));

      // Couleur du pinceau : sélecteur de couleur dédié.
      await tester.tap(colorRow);
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
      await tester.tap(
        find.byKey(const ValueKey('color-picker-swatch-${0xFFE4572E}')),
      );
      await tester.pumpAndSettle();
      final colorControl = brushTool.options.firstWhere(
        (option) => option.id == 'color',
      );
      expect(
        session.numberValue('tool:draw', colorControl).toInt(),
        0xFFE4572E,
      );
      await tester.tap(find.byTooltip('Fermer').last);
      await tester.pumpAndSettle();

      // La bibliothèque de formes vit dans l'outil Forme.
      await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
      await tester.pumpAndSettle();
      expect(find.text('Bibliothèque de formes'), findsNothing);
      expect(find.text('Règles'), findsOneWidget);
      expect(find.text('Grille'), findsOneWidget);

      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-shape')));
      await tester.pumpAndSettle();
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
      final shapeCarousel = find.byKey(
        const ValueKey('shape-options-carousel'),
      );
      expect(shapeCarousel, findsOneWidget);
      for (final spec in vector_tools.vectorShapeLibrary) {
        expect(
          find.descendant(
            of: shapeCarousel,
            matching: find.byKey(ValueKey('shape-chip-${spec.kind}')),
          ),
          findsOneWidget,
          reason: spec.kind,
        );
      }
      expect(
        find.byKey(const ValueKey('control-slider-tool:shape-strokeWidth')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('shape-more-button')), findsNothing);
      expect(find.byKey(const ValueKey('vector-boolean-union')), findsNothing);
    },
  );

  testWidgets(
    'le panneau Propriétés Dessin compacte chaque réglage en icône à gauche et commande à droite',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      session.selectTool('hand');
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-draw')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('layers-bottom-header')));
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const ValueKey('layers-bottom-tab-properties')),
      );
      await tester.pumpAndSettle();

      final properties = find.byKey(const ValueKey('draw-properties-panel'));
      expect(properties, findsOneWidget);

      // Aucun libellé superflu : ni titre, ni mode, ni intitulés de propriétés.
      for (final label in const [
        'Propriétés du dessin',
        'Type de pinceau',
        'Couleur',
        'Taille',
        'Opacité',
        'Dureté',
        'Toucher pour choisir',
      ]) {
        expect(
          find.descendant(of: properties, matching: find.text(label)),
          findsNothing,
          reason: label,
        );
      }

      final brushRow = find.byKey(const ValueKey('draw-properties-brush-row'));
      final selector = find.byKey(const ValueKey('brush-type-selector'));
      final brushField = tester.widget<Material>(
        find.byKey(const ValueKey('brush-type-selector-field')),
      );
      final brushShape = brushField.shape! as RoundedRectangleBorder;
      expect(brushShape.side.width, 1, reason: 'fine bordure du champ');
      expect(brushShape.side.color, Pal.border);
      final waveIcon = find.byKey(const ValueKey('brush-type-wave-icon'));
      final colorRow = find.byKey(
        const ValueKey('control-color-tool:draw-color'),
      );
      final colorOption = find.byKey(const ValueKey('draw-color-option'));
      final sizeRow = find.byKey(
        const ValueKey('control-slider-tool:draw-size'),
      );
      final opacityRow = find.byKey(
        const ValueKey('control-slider-tool:draw-opacity'),
      );
      final hardnessRow = find.byKey(
        const ValueKey('control-slider-tool:draw-hardness'),
      );

      // Icône à gauche, commande à droite et même axe vertical sur chaque
      // ligne ; toutes les icônes partagent la même colonne.
      final leadingX = tester.getCenter(waveIcon).dx;
      void expectIconLeftOf(String label, Finder icon, Finder control) {
        final iconCenter = tester.getCenter(icon);
        final controlCenter = tester.getCenter(control);
        expect(controlCenter.dx, greaterThan(iconCenter.dx), reason: label);
        expect(
          (iconCenter.dy - controlCenter.dy).abs(),
          lessThan(1.5),
          reason: '$label aligné verticalement',
        );
        expect(iconCenter.dx, closeTo(leadingX, 0.5), reason: '$label icône');
      }

      expect(brushRow, findsOneWidget);
      expect(find.descendant(of: brushRow, matching: selector), findsOneWidget);
      expectIconLeftOf('type de pinceau', waveIcon, selector);
      expectIconLeftOf(
        'couleur',
        find.descendant(of: colorRow, matching: find.byType(Icon)),
        colorOption,
      );
      expectIconLeftOf(
        'taille',
        find.descendant(of: sizeRow, matching: find.byType(Icon)),
        find.descendant(of: sizeRow, matching: find.byType(Slider)),
      );
      expectIconLeftOf(
        'opacité',
        find.descendant(of: opacityRow, matching: find.byType(Icon)),
        find.descendant(of: opacityRow, matching: find.byType(Slider)),
      );
      expectIconLeftOf(
        'dureté',
        find.descendant(of: hardnessRow, matching: find.byType(Icon)),
        find.descendant(of: hardnessRow, matching: find.byType(Slider)),
      );
    },
  );

  testWidgets(
    'cliquer un outil à propriétés ouvre systématiquement le panneau Propriétés',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      session.selectTool('hand');
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      // Aucun panneau ouvert au départ avec la Main.
      expect(
        find.byKey(const ValueKey('layers-bottom-body-collapsed')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('draw-properties-panel')), findsNothing);

      // Un clic sur Dessin ouvre directement le panneau Propriétés.
      await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('layers-bottom-body-collapsed')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('draw-properties-panel')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('layers-bottom-properties-content')),
        findsOneWidget,
      );

      // Un clic sur l'outil déjà sélectionné le désélectionne : retour Main,
      // fermeture du panneau Propriétés de l'outil.
      await tester.tap(
        find.byKey(const ValueKey('layers-bottom-tab-properties')),
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('layers-bottom-body-collapsed')),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'hand');
      expect(find.byKey(const ValueKey('draw-properties-panel')), findsNothing);

      // L'outil n'étant plus sélectionné, un nouveau clic le resélectionne et
      // rouvre son panneau Propriétés.
      await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'draw');
      expect(
        find.byKey(const ValueKey('draw-properties-panel')),
        findsOneWidget,
      );

      // Si le panneau affiche Calques, cliquer Disposition bascule sur
      // Propriétés et ouvre le panneau de Disposition.
      await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-layers')));
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsOneWidget);
      final arrangeButton = find.byKey(const ValueKey('rail-tool-arrange'));
      await tester.ensureVisible(arrangeButton);
      await tester.pumpAndSettle();
      await tester.tap(arrangeButton);
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsNothing);
      expect(
        find.byKey(const ValueKey('arrange-properties-panel')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('layers-bottom-properties-content')),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'cliquer à nouveau sur un outil déjà sélectionné (Texte, Dessin) le désélectionne',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-title');
      session.selectTool('hand');
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      for (final id in const ['text', 'draw']) {
        session.selectLayer('l-title');
        if (id == 'draw') session.selectLayer('l-bg');
        await tester.pumpAndSettle();
        final button = find.byKey(ValueKey('rail-tool-$id'));
        expect(button, findsOneWidget);
        if (session.activeToolId == id) {
          // Déjà sélectionné : un clic le désélectionne.
          await tester.tap(button);
          await tester.pumpAndSettle();
          expect(session.activeToolId, 'hand', reason: id);
          expect(find.byKey(ValueKey('$id-properties-panel')), findsNothing);
        }
        await tester.tap(button);
        await tester.pumpAndSettle();
        expect(session.activeToolId, id, reason: 'sélection $id');
        expect(find.byKey(ValueKey('$id-properties-panel')), findsOneWidget);

        // Second clic sur l'outil actif : désélection.
        await tester.tap(button);
        await tester.pumpAndSettle();
        expect(session.activeToolId, 'hand', reason: 'désélection $id');
        expect(find.byKey(ValueKey('$id-properties-panel')), findsNothing);
        expect(
          find.byKey(const ValueKey('bottom-options-close-button')),
          findsNothing,
        );
      }
    },
  );

  testWidgets(
    'le panneau Effets s\'ouvre dans le panneau Propriétés depuis la pilule photo',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      await _openPhotoPanel(tester, 'Effets');
      expect(find.byType(EffectsPanel), findsOneWidget);
      expect(find.byKey(const ValueKey('editor-panel-left')), findsNothing);
      expect(
        find.byKey(const ValueKey('photo-panel-sheet-Effets')),
        findsNothing,
      );
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('layers-bottom-properties-content')),
          matching: find.byType(EffectsPanel),
        ),
        findsOneWidget,
      );
      expect(
        tester
            .widget<FloatingCard>(
              find.byKey(const ValueKey('photo-panel-Effets')),
            )
            .embedded,
        isTrue,
      );
      expect(tester.getCenter(find.byType(EffectsPanel)).dx, greaterThan(600));
      expect(find.byType(ToolSettingsPanel), findsNothing);
    },
  );

  testWidgets('retour en pastille à gauche et document sous le header', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(430, 900);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();

    final backPill = find.byKey(const ValueKey('editor-back-pill'));
    expect(backPill, findsOneWidget);
    expect(find.byKey(const ValueKey('editor-layers-pill')), findsNothing);
    expect(find.byKey(const ValueKey('rail-panel-Calques')), findsNothing);
    expect(find.byTooltip('Retour aux documents'), findsOneWidget);
    final backRect = tester.getRect(backPill);
    expect(backRect.left, lessThan(100));
    expect(backRect.width, 46);
    expect(backRect.top, lessThan(50), reason: 'pastilles accrochées en haut');

    final docPill = find.byKey(const ValueKey('editor-document-pill'));
    expect(docPill, findsOneWidget);
    final docRect = tester.getRect(docPill);
    expect(docRect.left, closeTo(60, 1));
    expect(docRect.top, lessThan(50));
    expect(docRect.right, lessThanOrEqualTo(430 - 8));
    expect(
      tester.getSize(find.byKey(const ValueKey('editor-document-button'))),
      const Size(40, 40),
    );
    expect(
      find.descendant(
        of: docPill,
        matching: find.byIcon(Icons.insert_drive_file_outlined),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(of: docPill, matching: find.text('Painted Hills')),
      findsOneWidget,
    );
    final docSubtitle = find.descendant(
      of: docPill,
      matching: find.textContaining('5472 × 2736 px'),
    );
    expect(docSubtitle, findsOneWidget);
    // Le texte conserve une petite marge avant le bord droit de la pilule.
    expect(
      docRect.right - tester.getRect(docSubtitle).right,
      greaterThanOrEqualTo(8),
    );
  });

  testWidgets(
    'annuler est une pastille sous le header ; appui long ouvre l\'historique',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(430, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byTooltip('Rétablir'), findsNothing);
      final undoPill = find.byKey(const ValueKey('editor-undo-pill'));
      final undoButton = find.byKey(const ValueKey('editor-undo-button'));
      final docPill = find.byKey(const ValueKey('editor-document-pill'));
      final zoomChip = find.byKey(const ValueKey('editor-zoom-chip'));
      expect(undoPill, findsOneWidget);
      expect(find.byKey(const ValueKey('editor-more-button')), findsNothing);
      expect(docPill, findsOneWidget);
      expect(zoomChip, findsOneWidget);
      expect(find.descendant(of: undoPill, matching: zoomChip), findsOneWidget);
      final rect = tester.getRect(undoPill);
      expect(rect.top, lessThan(50));
      expect(rect.width, greaterThan(40));
      expect(rect.right, lessThanOrEqualTo(430));
      expect(
        find.descendant(
          of: undoPill,
          matching: find.byKey(const ValueKey('editor-undo-button')),
        ),
        findsOneWidget,
      );
      expect(find.descendant(of: undoPill, matching: docPill), findsNothing);
      // Les boutons de la pastille ont la taille standard des boutons de
      // pilule (40 × 40) ; le zoom n'a pas de fond décoré.
      final standardButtonSize = tester.getSize(
        find.byKey(const ValueKey('rail-tool-layerSelect')),
      );
      expect(tester.getSize(undoButton), standardButtonSize);
      expect(tester.getSize(zoomChip), standardButtonSize);
      expect(
        find.descendant(of: zoomChip, matching: find.byType(DecoratedBox)),
        findsNothing,
      );
      final undoCenter = tester.getCenter(undoButton);
      final zoomCenter = tester.getCenter(zoomChip);
      expect((undoCenter.dy - zoomCenter.dy).abs(), lessThan(1));
      expect(undoCenter.dx, lessThan(zoomCenter.dx));

      final before = session.historyIndex;
      await tester.longPress(undoButton);
      await tester.pumpAndSettle();
      expect(find.byType(HistoryPanel), findsOneWidget);
      expect(session.historyIndex, before);
      await tester.tap(find.byTooltip('Fermer'));
      await tester.pumpAndSettle();
      expect(find.byType(HistoryPanel), findsNothing);

      await tester.tap(undoButton);
      await tester.pumpAndSettle();
      expect(session.historyIndex, before - 1);

      // L'entrée Historique a quitté le menu Plus.
      await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
      await tester.pumpAndSettle();
      expect(find.text('Historique'), findsNothing);
      expect(find.text('Exporter le document'), findsOneWidget);
    },
  );

  testWidgets(
    'la pilule principale est en tête de la colonne d\'outils à droite',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 1400);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      final layerSelectRect = tester.getRect(
        find.byKey(const ValueKey('rail-pill-layer-select-tools')),
      );
      final selectionRect = tester.getRect(
        find.byKey(const ValueKey('rail-pill-selection-tools')),
      );
      final docRect = tester.getRect(
        find.byKey(const ValueKey('editor-document-pill')),
      );
      final arrangeRect = tester.getRect(
        find.byKey(const ValueKey('rail-pill-arrange-tools')),
      );
      final cropRect = tester.getRect(
        find.byKey(const ValueKey('rail-pill-crop-tools')),
      );
      final textRect = tester.getRect(
        find.byKey(const ValueKey('rail-pill-text-tools')),
      );
      final vectorRect = tester.getRect(
        find.byKey(const ValueKey('rail-pill-vector-tools')),
      );
      final shapeRect = tester.getRect(
        find.byKey(const ValueKey('rail-pill-shape-tools')),
      );
      final warpRect = tester.getRect(
        find.byKey(const ValueKey('rail-pill-warp-tools')),
      );
      final drawingRect = tester.getRect(
        find.byKey(const ValueKey('rail-pill-drawing-tools')),
      );
      // La pilule Sélection de calque est en tête (la Main n'a pas de
      // bouton), suivie de Disposition, Recadrage, Plume, Forme, Texte,
      // Déformation, sélection pixel puis dessin.
      expect(layerSelectRect.width, 46);
      expect(layerSelectRect.height, 40 + 6);
      expect(layerSelectRect.left, closeTo(8, 0.5));
      expect(layerSelectRect.top, greaterThan(60));
      expect(selectionRect.width, 46);
      expect(selectionRect.height, 40 + 6);
      expect(arrangeRect.width, 46);
      expect(arrangeRect.height, 40 + 6);
      expect(cropRect.width, 46);
      expect(cropRect.height, 40 + 6);
      expect(warpRect.width, 46);
      expect(warpRect.height, 40 + 6);
      expect(layerSelectRect.bottom, lessThan(arrangeRect.top));
      expect(arrangeRect.bottom, lessThan(cropRect.top));
      expect(cropRect.top, lessThan(vectorRect.top));
      expect(vectorRect.top, lessThan(shapeRect.top));
      expect(shapeRect.top, lessThan(textRect.top));
      expect(textRect.top, lessThan(warpRect.top));
      expect(warpRect.top, lessThan(selectionRect.top));
      expect(selectionRect.top, lessThan(drawingRect.top));
      expect(arrangeRect.top - layerSelectRect.bottom, closeTo(6, 0.5));
      expect(cropRect.top - arrangeRect.bottom, closeTo(6, 0.5));
      expect(vectorRect.top - cropRect.bottom, closeTo(6, 0.5));
      expect(shapeRect.top - vectorRect.bottom, closeTo(6, 0.5));
      expect(textRect.top - shapeRect.bottom, closeTo(6, 0.5));
      expect(warpRect.top - textRect.bottom, closeTo(6, 0.5));
      expect(selectionRect.top - warpRect.bottom, closeTo(6, 0.5));
      expect(docRect.center.dx, lessThan(600));
      for (final key in const [
        'rail-pill-layer-select-tools',
        'rail-pill-arrange-tools',
        'rail-pill-crop-tools',
        'rail-pill-selection-tools',
      ]) {
        expect(
          find.ancestor(
            of: find.byKey(ValueKey(key)),
            matching: find.byType(Scrollable),
          ),
          findsOneWidget,
          reason: key,
        );
      }
      final railRect = tester.getRect(
        find.byKey(const ValueKey('editor-rail')),
      );
      expect(railRect.left, closeTo(8, 0.5));
      expect(railRect.right, closeTo(8 + 46, 0.5));
      expect(railRect.width, 46);
      expect(railRect.top, closeTo(62, 0.5));
      expect(railRect.bottom, closeTo(1400 - 8, 0.5));
    },
  );
  testWidgets(
    'le panneau Calques se déploie depuis son en-tête permanent en bas',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      // L'en-tête du panneau Calques est visible en permanence ; le corps est
      // replié par défaut.
      expect(find.byKey(const ValueKey('rail-panel-Calques')), findsNothing);
      expect(find.byKey(const ValueKey('editor-layers-pill')), findsNothing);
      expect(
        find.byKey(const ValueKey('layers-bottom-header')),
        findsOneWidget,
      );
      expect(find.byType(LayersPanel), findsNothing);

      // Un appui sur l'onglet Calques déroule la liste des calques.
      await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-layers')));
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsOneWidget);
      expect(find.byType(ToolSettingsPanel), findsNothing);

      // Le « + » d'ajout est dans l'en-tête permanent en bas ; la liste n'a
      // plus de tuile d'ajout.
      final addButton = find.byKey(const ValueKey('layers-bottom-add'));
      expect(addButton, findsOneWidget);
      expect(
        find.descendant(
          of: find.byType(LayersPanel),
          matching: find.byKey(const ValueKey('layer-add-button')),
        ),
        findsNothing,
      );
      expect(
        find.descendant(
          of: addButton,
          matching: find.byIcon(Icons.add_rounded),
        ),
        findsOneWidget,
      );

      // Le « + » ouvre le choix du type et ajoute le calque.
      final layerCount = session.layers.length;
      await tester.tap(addButton);
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('add-layer-type-dialog')),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const ValueKey('add-layer-type-vector')));
      await tester.pumpAndSettle();
      expect(session.layers.length, layerCount + 1);
      expect(session.layers.first.kind, LayerKind.vector);

      // Un second appui sur l'onglet actif replie le corps, sans faire
      // disparaître l'en-tête.
      await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-layers')));
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsNothing);
      expect(
        find.byKey(const ValueKey('layers-bottom-header')),
        findsOneWidget,
      );

      // L'en-tête reste présent quel que soit l'outil actif.
      await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'draw');
      expect(
        find.byKey(const ValueKey('layers-bottom-header')),
        findsOneWidget,
      );
      expect(find.byType(LayersPanel), findsNothing);
    },
  );
  testWidgets(
    'la pilule Fichier se réduit au bouton icône quand le header est étroit',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(280, 700);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      final docPill = find.byKey(const ValueKey('editor-document-pill'));
      expect(docPill, findsOneWidget);
      expect(tester.getSize(docPill), const Size(46, 46));
      expect(
        find.descendant(
          of: docPill,
          matching: find.byKey(const ValueKey('editor-document-button')),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: docPill,
          matching: find.byIcon(Icons.insert_drive_file_outlined),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(of: docPill, matching: find.text('Painted Hills')),
        findsNothing,
      );
      expect(
        find.descendant(
          of: docPill,
          matching: find.textContaining('5472 × 2736 px'),
        ),
        findsNothing,
      );
      await tester.tap(docPill);
      await tester.pumpAndSettle();
      await tester.scrollUntilVisible(
        find.text('Exporter le document'),
        120,
        scrollable: find.descendant(
          of: find.byType(FloatingCard),
          matching: find.byType(Scrollable),
        ),
      );
      expect(find.text('Exporter le document'), findsOneWidget);
    },
  );

  testWidgets(
    'tous les outils de base restent affichés et sont désactivés si indisponibles',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      const basePillKeys = [
        'rail-pill-layer-select-tools',
        'rail-pill-arrange-tools',
        'rail-pill-crop-tools',
        'rail-pill-text-tools',
        'rail-pill-vector-tools',
        'rail-pill-shape-tools',
        'rail-pill-warp-tools',
        'rail-pill-selection-tools',
        'rail-pill-drawing-tools',
        'rail-pill-photo-tools',
      ];
      const baseToolIds = [
        'layerSelect',
        'arrange',
        'crop',
        'text',
        'shape',
        'pen',
        'warp',
        'select',
        'draw',
        'photo',
      ];

      void expectBaseToolsVisible() {
        for (final key in basePillKeys) {
          expect(find.byKey(ValueKey(key)), findsOneWidget, reason: key);
        }
        for (final id in baseToolIds) {
          expect(
            find.byKey(ValueKey('rail-tool-$id')),
            findsOneWidget,
            reason: id,
          );
        }
        expect(find.byKey(const ValueKey('rail-tool-hand')), findsNothing);
        // Les options de deuxième niveau et les anciens outils fusionnés ne
        // reviennent pas dans le rail.
        for (final id in const [
          'pathText',
          'boolean',
          'fill',
          'patch',
          'detailBrush',
          'wand',
        ]) {
          expect(
            find.byKey(ValueKey('rail-tool-$id')),
            findsNothing,
            reason: id,
          );
        }
        for (final key in const [
          'rail-pill-primary-tools',
          'rail-pill-boolean-tools',
        ]) {
          expect(find.byKey(ValueKey(key)), findsNothing, reason: key);
        }
        // La Déformation est à la racine, après la pilule Forme et avant la
        // Sélection de pixels.
        final penPill = find.byKey(const ValueKey('rail-pill-vector-tools'));
        final shapePill = find.byKey(const ValueKey('rail-pill-shape-tools'));
        final warpPill = find.byKey(const ValueKey('rail-pill-warp-tools'));
        final selectPill = find.byKey(
          const ValueKey('rail-pill-selection-tools'),
        );
        expect(
          tester.getTopLeft(penPill).dy,
          lessThan(tester.getTopLeft(shapePill).dy),
        );
        expect(
          tester.getTopLeft(shapePill).dy,
          lessThan(tester.getTopLeft(warpPill).dy),
        );
        expect(
          tester.getTopLeft(warpPill).dy,
          lessThan(tester.getTopLeft(selectPill).dy),
        );
      }

      void expectToolEnabled(String id, bool enabled) {
        final button = tester.widget<PillButton>(
          find.byKey(ValueKey('rail-tool-$id')),
        );
        expect(
          button.onTap != null,
          enabled,
          reason: '$id disponible=$enabled',
        );
        if (!enabled) {
          expect(button.active, isFalse, reason: '$id ne doit pas être actif');
        }
      }

      // Aucun calque sélectionné : tous les outils restent visibles, seuls
      // Sélection de calque, Texte et Plume sont disponibles.
      session.clearLayerSelection();
      session.selectTool('hand');
      await tester.pumpAndSettle();
      expectBaseToolsVisible();
      for (final id in const ['layerSelect', 'text', 'shape', 'pen']) {
        expectToolEnabled(id, true);
      }
      for (final id in const [
        'arrange',
        'crop',
        'select',
        'draw',
        'photo',
        'warp',
      ]) {
        expectToolEnabled(id, false);
      }
      await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'hand');

      // Calque raster : tous les outils de base sont disponibles.
      session.selectLayer('l-bg');
      await tester.pumpAndSettle();
      expectBaseToolsVisible();
      for (final id in baseToolIds) {
        expectToolEnabled(id, true);
      }

      // Calque vectoriel : Disposition/Recadrage restent disponibles, Dessin,
      // Photo, Déformation et Sélection de pixels sont désactivés.
      session.addLayer(kind: LayerKind.vector, name: 'Forme');
      final vectorId = session.selectedLayer!.id;
      await tester.pumpAndSettle();
      expectBaseToolsVisible();
      for (final id in const [
        'layerSelect',
        'arrange',
        'crop',
        'text',
        'shape',
        'pen',
      ]) {
        expectToolEnabled(id, true);
      }
      for (final id in const ['select', 'draw', 'photo', 'warp']) {
        expectToolEnabled(id, false);
      }

      // Calque texte : mêmes disponibilités que le calque vectoriel.
      session.selectLayer('l-title');
      await tester.pumpAndSettle();
      expectBaseToolsVisible();
      for (final id in const [
        'layerSelect',
        'arrange',
        'crop',
        'text',
        'shape',
        'pen',
      ]) {
        expectToolEnabled(id, true);
      }
      for (final id in const ['select', 'draw', 'photo', 'warp']) {
        expectToolEnabled(id, false);
      }

      // Calque de réglage : seuls Sélection de calque, Texte et Plume restent
      // disponibles.
      session.selectLayer('l-adjust');
      await tester.pumpAndSettle();
      expectBaseToolsVisible();
      for (final id in const ['layerSelect', 'text', 'shape', 'pen']) {
        expectToolEnabled(id, true);
      }
      for (final id in const [
        'arrange',
        'crop',
        'select',
        'draw',
        'photo',
        'warp',
      ]) {
        expectToolEnabled(id, false);
      }
      await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'hand');

      // Calque de groupe : pas une cible d'outil de contenu.
      session.selectLayer('l-group');
      await tester.pumpAndSettle();
      expectBaseToolsVisible();
      for (final id in const ['layerSelect', 'text', 'shape', 'pen']) {
        expectToolEnabled(id, true);
      }
      for (final id in const [
        'arrange',
        'crop',
        'select',
        'draw',
        'photo',
        'warp',
      ]) {
        expectToolEnabled(id, false);
      }

      // Sélection mixte raster + vectoriel : Disposition/Recadrage restent
      // disponibles, les outils réservés au pixel sont désactivés.
      session.selectLayers({'l-bg', vectorId}, primary: 'l-bg');
      await tester.pumpAndSettle();
      expectBaseToolsVisible();
      for (final id in const [
        'layerSelect',
        'arrange',
        'crop',
        'text',
        'shape',
        'pen',
      ]) {
        expectToolEnabled(id, true);
      }
      for (final id in const ['select', 'draw', 'photo', 'warp']) {
        expectToolEnabled(id, false);
      }

      // Sélection mixte raster + réglage : Disposition/Recadrage ne sont plus
      // applicables non plus.
      session.selectLayers({'l-bg', 'l-adjust'}, primary: 'l-bg');
      await tester.pumpAndSettle();
      expectBaseToolsVisible();
      for (final id in const ['layerSelect', 'text', 'shape', 'pen']) {
        expectToolEnabled(id, true);
      }
      for (final id in const [
        'arrange',
        'crop',
        'select',
        'draw',
        'photo',
        'warp',
      ]) {
        expectToolEnabled(id, false);
      }
    },
  );

  testWidgets(
    'la Plume expose dessin et édition de nœuds sur un tracé vectoriel',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.addVectorLayer(
        const VectorData(
          path: VectorPathData([
            SubpathData(
              nodes: [
                PathNodeData(point: VectorPointData(10, 10)),
                PathNodeData(point: VectorPointData(40, 10)),
                PathNodeData(point: VectorPointData(40, 40)),
              ],
            ),
          ]),
          stroke: PathStrokeData(colorArgb: 0xFFFFFFFF, width: 2),
        ),
        name: 'Tracé',
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'pen');
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byKey(const ValueKey('editor-options-row')), findsNothing);
      expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byKey(const ValueKey('rail-tool-nodes')), findsNothing);
      expect(
        find.byKey(const ValueKey('pen-properties-panel')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('control-color-tool:pen-fill')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('bottom-pill-nodes')), findsNothing);
      expect(
        find.byKey(const ValueKey('pen-options-carousel')),
        findsOneWidget,
      );
      for (final key in const [
        'vector-node-add',
        'vector-node-delete',
        'vector-node-type',
        'vector-node-position',
        'vector-node-round',
      ]) {
        expect(
          find.descendant(
            of: find.byKey(const ValueKey('pen-properties-panel')),
            matching: find.byKey(ValueKey(key)),
          ),
          findsOneWidget,
          reason: key,
        );
      }
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('pen-properties-panel')),
          matching: find.byKey(const ValueKey('pen-terminate-path')),
        ),
        findsOneWidget,
      );
      expect(find.text('Terminer tracé'), findsOneWidget);
      expect(find.byKey(const ValueKey('vector-boolean-union')), findsNothing);
      expect(
        find.byKey(const ValueKey('control-toggle-tool:nodes-showHandles')),
        findsNothing,
      );
    },
  );

  testWidgets(
    'EditorScreen Plume : calque vecteur vide, Terminer tracé depuis Propriétés',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(
          name: 'Plume',
          width: 100,
          height: 100,
          background: 'Transparent',
        ),
      );
      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
      session.selectTool('layerSelect');
      final historyBefore = session.history.length;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();

      expect(session.activeToolId, 'pen');
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byKey(const ValueKey('editor-options-row')), findsNothing);
      expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(PenPropertiesPanel), findsOneWidget);
      expect(
        find.byKey(const ValueKey('pen-properties-panel')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('pen-bottom-pill')), findsNothing);
      // Le bouton « Terminer tracé » est dans le bas du panneau Propriétés,
      // désactivé sans ébauche.
      final finish = find.byKey(const ValueKey('pen-validate-path'));
      expect(finish, findsOneWidget);
      expect(find.text('Terminer tracé'), findsOneWidget);
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('pen-properties-panel')),
          matching: finish,
        ),
        findsOneWidget,
      );
      expect(tester.widget<FilledButton>(finish).onPressed, isNull);
      expect(
        tester.getCenter(finish).dy,
        greaterThan(
          tester
              .getCenter(
                find.byKey(
                  const ValueKey('control-slider-tool:pen-strokeWidth'),
                ),
              )
              .dy,
        ),
      );

      // Le canevas occupe tout l'écran, document 100×100 centré avec 28 px de
      // marge de chaque côté : échelle 8,44, origine (178, 28).
      const fit = (900.0 - 56.0) / 100.0;
      Offset screenOf(double x, double y) =>
          Offset(178.0 + x * fit, 28.0 + y * fit);
      for (final point in const [
        Offset(50, 20),
        Offset(70, 30),
        Offset(60, 60),
      ]) {
        await tester.tapAt(screenOf(point.dx, point.dy));
        await tester.pump(const Duration(milliseconds: 400));
      }

      final activeFinish = find.byKey(const ValueKey('pen-validate-path'));
      expect(activeFinish, findsOneWidget);
      expect(
        tester.widget<FilledButton>(activeFinish).onPressed,
        isNotNull,
        reason: 'Terminer tracé est actif dès que le tracé est assez long',
      );
      await tester.tap(activeFinish);
      await tester.pumpAndSettle();

      final layers = session.layers.where((l) => l.kind == LayerKind.vector);
      expect(layers.length, 2, reason: 'calque vide + nouveau tracé de Plume');
      final created = layers.first;
      expect(created.vector!.path.subpaths.single.nodes.length, 3);
      expect(session.history.length, greaterThan(historyBefore));
    },
  );

  testWidgets(
    'EditorScreen Plume : Annuler retire le dernier nœud de l\'ébauche',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(
          name: 'Plume',
          width: 100,
          height: 100,
          background: 'Transparent',
        ),
      );
      session.selectTool('layerSelect');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();

      const fit = (900.0 - 56.0) / 100.0;
      Offset screenOf(double x, double y) =>
          Offset(178.0 + x * fit, 28.0 + y * fit);
      for (final point in const [
        Offset(50, 20),
        Offset(70, 30),
        Offset(60, 60),
      ]) {
        await tester.tapAt(screenOf(point.dx, point.dy));
        await tester.pump(const Duration(milliseconds: 400));
      }

      final historyBefore = session.history.length;
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyZ);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await tester.pumpAndSettle();
      expect(session.history.length, historyBefore);

      await tester.tap(find.byKey(const ValueKey('pen-validate-path')));
      await tester.pumpAndSettle();
      final vectors = session.layers
          .where((layer) => layer.kind == LayerKind.vector)
          .toList();
      expect(vectors, hasLength(1));
      final nodes = vectors.single.vector!.path.subpaths.single.nodes;
      expect(nodes, hasLength(2));
      expect(nodes.first.point.x, closeTo(50, 2));
      expect(nodes.last.point.x, closeTo(70, 2));
    },
  );

  testWidgets('panneau Propriétés Plume : bouton Terminer tracé permanent', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 900);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);
    session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
    final controller = PenDraftController();
    addTearDown(controller.dispose);
    var finished = false;

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: Center(
            child: SizedBox(
              width: 320,
              height: 520,
              child: PenPropertiesPanel(session: session, draft: controller),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byType(BottomToolPill), findsNothing);
    expect(find.byType(PenPropertiesPanel), findsOneWidget);
    expect(find.byKey(const ValueKey('pen-properties-panel')), findsOneWidget);
    expect(find.byKey(const ValueKey('pen-terminate-path')), findsOneWidget);
    expect(find.byKey(const ValueKey('pen-bottom-pill')), findsNothing);
    expect(find.byKey(const ValueKey('pen-validate-pill')), findsNothing);
    expect(find.text('Terminer tracé'), findsOneWidget);
    expect(find.text('Valider'), findsNothing);

    // Le bouton est placé dans le bas du panneau, sous l'épaisseur.
    final validate = find.byKey(const ValueKey('pen-validate-path'));
    expect(
      tester.getCenter(validate).dy,
      greaterThan(
        tester
            .getCenter(
              find.byKey(const ValueKey('control-slider-tool:pen-strokeWidth')),
            )
            .dy,
      ),
    );
    expect(tester.widget<FilledButton>(validate).onPressed, isNull);

    controller.sync(pointCount: 2, onFinish: () => finished = true);
    await tester.pump();
    expect(tester.widget<FilledButton>(validate).onPressed, isNotNull);
    await tester.tap(validate);
    await tester.pump();
    expect(finished, isTrue);
  });

  testWidgets(
    'panneau Propriétés Plume : couleurs et trait modifient le tracé sélectionné',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      final strokeWidthSpec = catalog
          .toolById('pen')!
          .options
          .firstWhere((option) => option.id == 'strokeWidth');
      session.addVectorLayer(
        const VectorData(
          path: VectorPathData([
            SubpathData(
              nodes: [
                PathNodeData(point: VectorPointData(20, 20)),
                PathNodeData(point: VectorPointData(50, 20)),
                PathNodeData(point: VectorPointData(50, 50)),
              ],
              closed: false,
            ),
          ]),
          fill: FillData.solid(0xFFFFFFFF),
          stroke: PathStrokeData(colorArgb: 0xFFFFFFFF, width: 2),
        ),
        name: 'Tracé',
      );
      final layerId = session.selectedLayer!.id;
      session.selectTool('hand');
      final penFill = catalog
          .toolById('pen')!
          .options
          .firstWhere((option) => option.id == 'fill');
      final shapeFill = catalog
          .toolById('pen')!
          .options
          .firstWhere((option) => option.id == 'fill');
      final shapeFillBefore = session.numberValue('tool:shape', shapeFill);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();

      expect(find.byType(PenPropertiesPanel), findsOneWidget);
      expect(find.byKey(const ValueKey('pen-bottom-pill')), findsNothing);
      final properties = find.byKey(const ValueKey('pen-properties-panel'));
      for (final label in const ['Remplissage', 'Contour', 'Épaisseur']) {
        expect(
          find.descendant(of: properties, matching: find.text(label)),
          findsNothing,
          reason: label,
        );
      }

      await tester.tap(
        find.byKey(const ValueKey('control-color-tool:pen-fill')),
      );
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
      // Le sélecteur de la Plume est compatible avec les dégradés.
      expect(
        find.byKey(const ValueKey('color-picker-mode-linear')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('color-picker-mode-radial')),
        findsOneWidget,
      );
      await tester.tap(
        find.byKey(const ValueKey('color-picker-swatch-${0xFFE4572E}')),
      );
      await tester.pumpAndSettle();

      expect(session.numberValue('tool:pen', penFill).toInt(), 0xFFE4572E);
      expect(
        session.numberValue('tool:shape', shapeFill),
        shapeFillBefore,
        reason: 'le remplissage de Forme ne doit pas changer',
      );
      final layer = session.layers.firstWhere((l) => l.id == layerId);
      expect(layer.vector!.fill!.colorArgb, 0xFFE4572E);
      await tester.tap(find.byTooltip('Fermer').last);
      await tester.pumpAndSettle();

      // Contour : la couleur choisie s'applique au tracé sélectionné.
      await tester.tap(
        find.byKey(const ValueKey('control-color-tool:pen-stroke')),
      );
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const ValueKey('color-picker-swatch-${0xFF3F88C5}')),
      );
      await tester.pumpAndSettle();
      expect(
        session.layers
            .firstWhere((l) => l.id == layerId)
            .vector!
            .stroke!
            .colorArgb,
        0xFF3F88C5,
      );
      await tester.tap(find.byTooltip('Fermer').last);
      await tester.pumpAndSettle();

      // Épaisseur : curseur élastique en ligne dans Propriétés, sans popup.
      final thicknessRow = find.byKey(
        const ValueKey('control-slider-tool:pen-strokeWidth'),
      );
      final slider = find.descendant(
        of: thicknessRow,
        matching: find.byType(ElasticSlider),
      );
      expect(slider, findsOneWidget);
      expect(find.byType(PillSlider), findsNothing);
      final travel = tester.getSize(slider).width - 16;
      await tester.drag(slider, Offset(travel * (8 / 500), 0));
      await tester.pumpAndSettle();
      final strokeValue = session.layers
          .firstWhere((l) => l.id == layerId)
          .vector!
          .stroke!
          .width;
      expect(strokeValue, closeTo(8, 1e-9));
      expect(
        session.numberValue('tool:pen', strokeWidthSpec),
        closeTo(8, 1e-9),
      );
      expect(
        find.descendant(of: thicknessRow, matching: find.text('8 px')),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'panneau Propriétés Plume : épaisseur en ligne et outil Forme distinct',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
      session.selectTool('hand');
      final penStrokeWidth = catalog
          .toolById('pen')!
          .options
          .firstWhere((option) => option.id == 'strokeWidth');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();

      // Clic sur la Plume : le panneau Propriétés s'ouvre avec les options
      // de style en ligne.
      expect(
        find.byKey(const ValueKey('pen-properties-panel')),
        findsOneWidget,
      );
      final penRow = find.byKey(
        const ValueKey('control-slider-tool:pen-strokeWidth'),
      );
      final penSlider = find.descendant(
        of: penRow,
        matching: find.byType(ElasticSlider),
      );
      expect(penSlider, findsOneWidget);
      expect(tester.widget<ElasticSlider>(penSlider).max, 500);
      expect(find.byType(PillSlider), findsNothing);
      final penTravel = tester.getSize(penSlider).width - 16;
      await tester.drag(penSlider, Offset(penTravel * (12 / 500), 0));
      await tester.pumpAndSettle();
      expect(
        session.numberValue('tool:pen', penStrokeWidth),
        closeTo(12, 1e-9),
      );
      expect(
        find.descendant(of: penRow, matching: find.text('12 px')),
        findsOneWidget,
      );

      // L'outil Forme est séparé : le rail reste visible avec la Plume et
      // Forme ouvre ses propres réglages `shape`.
      expect(find.byType(BottomToolPill), findsNothing);
      final shapeButton = find.byKey(const ValueKey('rail-tool-shape'));
      await tester.ensureVisible(shapeButton);
      await tester.pumpAndSettle();
      await tester.tap(shapeButton);
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'shape');
      expect(
        find.byKey(const ValueKey('shape-properties-panel')),
        findsOneWidget,
      );
      final shapeRow = find.byKey(
        const ValueKey('control-slider-tool:shape-strokeWidth'),
      );
      final shapeSlider = find.descendant(
        of: shapeRow,
        matching: find.byType(ElasticSlider),
      );
      expect(shapeSlider, findsOneWidget);
      expect(tester.widget<ElasticSlider>(shapeSlider).max, 500);
      final shapeTravel = tester.getSize(shapeSlider).width - 16;
      await tester.drag(shapeSlider, Offset(shapeTravel * (6 / 500), 0));
      await tester.pumpAndSettle();
      expect(
        session.numberValue('tool:shape', penStrokeWidth),
        closeTo(6, 1e-9),
      );
      expect(
        session.numberValue('tool:pen', penStrokeWidth),
        closeTo(12, 1e-9),
      );

      // Retour sur la Plume : le rail reste visible avec Forme active.
      expect(find.byType(BottomToolPill), findsNothing);
      final penButton = find.byKey(const ValueKey('rail-tool-pen'));
      await tester.ensureVisible(penButton);
      await tester.pumpAndSettle();
      await tester.tap(penButton);
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('pen-properties-panel')),
        findsOneWidget,
      );
      final restoredRow = find.byKey(
        const ValueKey('control-slider-tool:pen-strokeWidth'),
      );
      expect(restoredRow, findsOneWidget);
      expect(
        tester
            .widget<ElasticSlider>(
              find.descendant(
                of: restoredRow,
                matching: find.byType(ElasticSlider),
              ),
            )
            .value,
        closeTo(12, 1e-9),
      );
    },
  );
}
