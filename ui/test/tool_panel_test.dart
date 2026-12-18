import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/bottom_tool_pill.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/domain/models.dart';
import 'package:imagin/features/editor/panels/adjustments_panel.dart';
import 'package:imagin/features/editor/panels/effects_panel.dart';
import 'package:imagin/features/editor/panels/history_panel.dart';
import 'package:imagin/features/editor/panels/layers_panel.dart';
import 'package:imagin/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

void main() {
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

    // Sur un calque raster : principale, Disposition + Rognage, dessin puis
    // photo ; les pilules texte et vectoriel ne sont pas proposées.
    expect(
      find.byKey(const ValueKey('rail-pill-drawing-tools')),
      findsOneWidget,
    );
    expect(
      find.byKey(const ValueKey('rail-pill-selection-tools')),
      findsNothing,
    );
    expect(find.byKey(const ValueKey('rail-pill-photo-tools')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-pill-image-tools')), findsNothing);
    expect(find.byKey(const ValueKey('rail-pill-vector-tools')), findsNothing);
    expect(find.byKey(const ValueKey('rail-pill-text-tools')), findsNothing);
    expect(find.byKey(const ValueKey('rail-pill-crop-tools')), findsOneWidget);
    expect(
      find.byKey(const ValueKey('rail-pill-primary-tools')),
      findsOneWidget,
    );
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
        matching: find.byIcon(Icons.open_with),
      ),
      findsNothing,
    );
    expect(find.byKey(const ValueKey('editor-layers-pill')), findsOneWidget);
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
    final primarySize = tester.getSize(
      find.byKey(const ValueKey('rail-pill-primary-tools')),
    );
    final panelsSize = tester.getSize(
      find.byKey(const ValueKey('editor-layers-pill')),
    );
    expect(drawingSize.width, 46);
    expect(photoSize.width, drawingSize.width);
    expect(cropSize.width, drawingSize.width);
    // La pilule principale est verticale, en tête de la zone scrollable.
    expect(primarySize.width, drawingSize.width);
    expect(primarySize.height, 126);
    // La pilule d'en-tête Calques + ajout de calque contient deux boutons.
    expect(panelsSize.width, 40 * 2 + 6);
    // Ordre vertical à droite : principale, Disposition + Recadrage, dessin,
    // photo.
    final photoTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-pill-photo-tools')))
        .dy;
    final drawingTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-pill-drawing-tools')))
        .dy;
    final cropTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-pill-crop-tools')))
        .dy;
    final primaryTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-pill-primary-tools')))
        .dy;
    expect(primaryTop, lessThan(cropTop));
    expect(cropTop, lessThan(drawingTop));
    expect(drawingTop, lessThan(photoTop));
    // Dans l'en-tête, la pilule Calques est juste à droite de Quitter ; la
    // pilule des outils principaux est en tête du rail droit scrollable.
    final backTopLeft = tester.getTopLeft(
      find.byKey(const ValueKey('editor-back-pill')),
    );
    final layersTopLeft = tester.getTopLeft(
      find.byKey(const ValueKey('editor-layers-pill')),
    );
    final primaryRect = tester.getRect(
      find.byKey(const ValueKey('rail-pill-primary-tools')),
    );
    final docRect = tester.getRect(
      find.byKey(const ValueKey('editor-document-pill')),
    );
    final railLeft = tester
        .getTopLeft(find.byKey(const ValueKey('rail-pill-photo-tools')))
        .dx;
    expect(layersTopLeft.dx, greaterThan(backTopLeft.dx));
    expect(layersTopLeft.dy, backTopLeft.dy);
    expect(backTopLeft.dx, lessThan(railLeft));
    expect(
      primaryRect.center.dx,
      closeTo(
        tester
            .getCenter(find.byKey(const ValueKey('rail-pill-photo-tools')))
            .dx,
        1,
      ),
    );
    final cropTopLeft = tester.getTopLeft(
      find.byKey(const ValueKey('rail-pill-crop-tools')),
    );
    expect(primaryRect.top, greaterThanOrEqualTo(62));
    expect(cropTopLeft.dy, greaterThan(primaryRect.top));
    expect(docRect.left, closeTo(152, 1));
    expect(docRect.center.dx, lessThan(600));
    // La pilule secondaire gauche a disparu ; Réglages vit dans la pilule photo.
    final photoPill = find.byKey(const ValueKey('rail-pill-photo-tools'));
    expect(
      find.descendant(
        of: photoPill,
        matching: find.byKey(const ValueKey('rail-panel-Réglages')),
      ),
      findsOneWidget,
    );
    final cropPill = find.byKey(const ValueKey('rail-pill-crop-tools'));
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
        matching: find.byWidgetPredicate(
          (widget) =>
              widget.key is ValueKey<String> &&
              (widget.key! as ValueKey<String>).value.startsWith('rail-'),
        ),
      ),
      findsNWidgets(2),
      reason: 'la pillule du haut contient le Recadrage et la Disposition',
    );
    expect(
      find.descendant(
        of: cropPill,
        matching: find.byKey(const ValueKey('rail-tool-arrange')),
      ),
      findsOneWidget,
    );
    expect(
      tester.getTopLeft(find.byKey(const ValueKey('rail-tool-arrange'))).dy,
      lessThan(
        tester.getTopLeft(find.byKey(const ValueKey('rail-tool-crop'))).dy,
      ),
      reason: 'Disposition précède le Recadrage dans la pilule',
    );
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('editor-layers-pill')),
        matching: find.byKey(const ValueKey('rail-panel-Réglages')),
      ),
      findsNothing,
    );
    // Les outils pixels sont répartis en deux pilules : dessin puis photo.
    final drawingPill = find.byKey(const ValueKey('rail-pill-drawing-tools'));
    expect(
      find.descendant(
        of: drawingPill,
        matching: find.byKey(const ValueKey('rail-tool-brush')),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: photoPill,
        matching: find.byKey(const ValueKey('rail-tool-brush')),
      ),
      findsNothing,
    );
    for (final id in const ['wand']) {
      expect(
        find.descendant(
          of: photoPill,
          matching: find.byKey(ValueKey('rail-tool-$id')),
        ),
        findsOneWidget,
        reason: '$id doit être dans la pilule photo',
      );
      expect(
        find.descendant(
          of: drawingPill,
          matching: find.byKey(ValueKey('rail-tool-$id')),
        ),
        findsNothing,
        reason: '$id ne doit pas être dans la pilule dessin',
      );
    }
    // Le panneau Effets est dans la pilule photo, plus à gauche.
    expect(
      find.descendant(
        of: photoPill,
        matching: find.byKey(const ValueKey('rail-panel-Effets')),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('editor-layers-pill')),
        matching: find.byKey(const ValueKey('rail-panel-Effets')),
      ),
      findsNothing,
    );
    // La pilule dessin contient Gomme, Pinceau, Dégradé et Remplissage,
    // avec Gomme nº1 et Pinceau nº2 en tête.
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
      const ValueKey('rail-tool-erase'),
      const ValueKey('rail-tool-brush'),
      const ValueKey('rail-tool-gradient'),
      const ValueKey('rail-tool-fill'),
    ]);
    // Les outils vectoriels et texte sont masqués sur un calque raster.
    expect(find.byKey(const ValueKey('rail-tool-pen')), findsNothing);
    expect(find.byKey(const ValueKey('rail-tool-shape')), findsNothing);
    expect(find.byKey(const ValueKey('rail-tool-text')), findsNothing);
    expect(find.byKey(const ValueKey('rail-tool-pathText')), findsNothing);
    // Les boutons inactifs ont une icône blanche ; l'outil actif (pinceau)
    // a un fond rond blanc et une icône noire.
    for (final key in const [
      'rail-tool-hand',
      'rail-tool-erase',
      'rail-panel-Effets',
    ]) {
      final icon = tester.widget<Icon>(
        find.descendant(
          of: find.byKey(ValueKey(key)),
          matching: find.byType(Icon),
        ),
      );
      expect(icon.color, Colors.white, reason: 'icône non blanche pour $key');
    }
    // Le panneau Calques est ouvert par défaut : son bouton est actif.
    final activeLayers = find.byKey(const ValueKey('rail-panel-Calques'));
    expect(
      tester
          .widget<Icon>(
            find.descendant(of: activeLayers, matching: find.byType(Icon)),
          )
          .color,
      Colors.black,
    );
    final activeBrush = find.byKey(const ValueKey('rail-tool-brush'));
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
    final handSize = tester.getSize(
      find.byKey(const ValueKey('rail-tool-hand')),
    );
    for (final key in const [
      'rail-tool-arrange',
      'rail-tool-brush',
      'rail-panel-Calques',
      'rail-panel-Réglages',
    ]) {
      final size = tester.getSize(find.byKey(ValueKey(key)));
      expect(size, handSize, reason: 'taille de bouton différente pour $key');
    }
    // La pilule principale contient Main, Sélection de calque et Sélection,
    // dans cet ordre, sans doublon ailleurs.
    final primaryPill = find.byKey(const ValueKey('rail-pill-primary-tools'));
    final primaryIds = ['hand', 'layerSelect', 'select'];
    expect(find.byKey(const ValueKey('rail-tool-nodes')), findsNothing);
    for (final id in primaryIds) {
      expect(
        find.descendant(
          of: primaryPill,
          matching: find.byKey(ValueKey('rail-tool-$id')),
        ),
        findsOneWidget,
      );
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
    for (var i = 1; i < primaryIds.length; i++) {
      final prev = tester
          .getTopLeft(find.byKey(ValueKey('rail-tool-${primaryIds[i - 1]}')))
          .dy;
      final curr = tester
          .getTopLeft(find.byKey(ValueKey('rail-tool-${primaryIds[i]}')))
          .dy;
      expect(prev, lessThan(curr));
    }
    expect(
      find.descendant(
        of: primaryPill,
        matching: find.byKey(const ValueKey('rail-tool-crop')),
      ),
      findsNothing,
    );

    // Plus de panneau couleur global ni de pastilles globales.
    expect(find.byKey(const ValueKey('rail-panel-Couleur')), findsNothing);
    expect(find.byKey(const ValueKey('rail-pill-colors')), findsNothing);
    // Le bouton « Réglages de l'outil » du rail a disparu.
    expect(find.byKey(const ValueKey('rail-panel-Outils')), findsNothing);
    // L'outil actif (pinceau) expose son volet par défaut.
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    expect(find.text('Pinceau'), findsOneWidget);

    // L'outil Pipette a été retiré du rail.
    expect(find.byKey(const ValueKey('rail-tool-eyedropper')), findsNothing);

    // Chaque outil porte sa propre couleur : le sélecteur est ouvert depuis
    // le contrôle de l'outil, pas depuis un panneau global.
    session.selectLayer('l-title');
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-text')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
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
        .toolById('brush')!
        .options
        .firstWhere((option) => option.id == 'color');
    expect(session.numberValue('tool:text', textColor).toInt(), 0xFFE4572E);
    expect(
      session.numberValue('tool:brush', brushColor).toInt(),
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
    await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    // Réglages vit dans la pilule photo : son panneau s'ouvre à droite.
    expect(
      tester.getCenter(find.byType(AdjustmentsPanel)).dx,
      greaterThan(600),
    );

    await tester.tap(find.byKey(const ValueKey('rail-tool-brush')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsNothing);
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    // Le panneau d'outil s'ouvre à droite.
    expect(
      tester.getCenter(find.byType(ToolSettingsPanel)).dx,
      greaterThan(600),
    );
    expect(find.text('Pinceau'), findsOneWidget);
    expect(session.activeToolId, 'brush');

    // Deuxième clic sur le pinceau : le volet se ferme, l'outil reste actif.
    await tester.tap(find.byKey(const ValueKey('rail-tool-brush')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(session.activeToolId, 'brush');

    // Rouvrir un panneau de droite (pinceau) puis cliquer un outil de la
    // pilule gauche : le panneau de droite se ferme et celui de gauche s'ouvre.
    await tester.tap(find.byKey(const ValueKey('rail-tool-brush')));
    await tester.pumpAndSettle();
    expect(
      tester.getCenter(find.byType(ToolSettingsPanel)).dx,
      greaterThan(600),
    );

    // L'outil de sélection est un outil distinct dans la pilule principale,
    // avec sa propre pilule du bas ; Disposition n'a plus de bascule Sélection.
    final selectRailButton = find.byKey(const ValueKey('rail-tool-select'));
    expect(selectRailButton, findsOneWidget);
    for (final legacy in ['selectRect', 'selectEllipse', 'lasso', 'polygon']) {
      expect(find.byKey(ValueKey('rail-tool-$legacy')), findsNothing);
    }
    final arrangeRailButton = find.byKey(const ValueKey('rail-tool-arrange'));
    await tester.ensureVisible(arrangeRailButton);
    await tester.pumpAndSettle();
    await tester.tap(arrangeRailButton);
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'arrange');
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(
      find.byKey(const ValueKey('arrange-selection-toggle')),
      findsNothing,
    );
    expect(
      find.byKey(const ValueKey('control-action-tool:arrange-align')),
      findsOneWidget,
    );
    expect(
      find.byKey(const ValueKey('bottom-tool-pill-secondary-surface')),
      findsNothing,
    );
    await tester.ensureVisible(selectRailButton);
    await tester.pumpAndSettle();
    await tester.tap(selectRailButton);
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'select');
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(
      find.byKey(const ValueKey('bottom-tool-pill-secondary-surface')),
      findsNothing,
    );
    expect(
      find.byKey(const ValueKey('control-choice-tool:select-shape')),
      findsNothing,
    );
    expect(find.text('Forme'), findsNothing);
    final modeChoice = find.byKey(
      const ValueKey('control-choice-tool:select-mode'),
    );
    expect(modeChoice, findsOneWidget);
    expect(find.text('Mode'), findsNothing);
    for (final icon in const [Icons.drag_handle, Icons.add, Icons.remove]) {
      expect(
        find.descendant(of: modeChoice, matching: find.byIcon(icon)),
        findsOneWidget,
      );
    }
    final addMode = find.descendant(
      of: modeChoice,
      matching: find.byIcon(Icons.add),
    );
    await tester.ensureVisible(addMode);
    await tester.pumpAndSettle();
    await tester.tap(addMode);
    await tester.pumpAndSettle();
    final modeOption = catalog
        .toolById('select')!
        .options
        .firstWhere((option) => option.id == 'mode');
    expect(session.choiceValue('tool:select', modeOption), 'Ajouter');

    // Un panneau ouvert est remplacé par la pilule de l'outil cliqué, même
    // s'il s'agit de l'outil déjà actif.
    await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-arrange')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsNothing);
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);

    // Changer d'outil garde la configuration ; un second clic sur l'outil
    // migré conserve la pilule du bas sans ouvrir de panneau latéral.
    session.setChoice('tool:select', 'mode', 'Soustraire');
    await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-crop')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-crop')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'crop');
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(
      find.byKey(const ValueKey('control-choice-tool:crop-ratio')),
      findsOneWidget,
    );
    await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-arrange')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-arrange')));
    await tester.pumpAndSettle();
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(session.choiceValue('tool:select', modeOption), 'Soustraire');

    await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-arrange')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-arrange')));
    await tester.pumpAndSettle();
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(session.activeToolId, 'arrange');
    expect(session.choiceValue('tool:select', modeOption), 'Soustraire');
  });

  testWidgets(
    'l\'édition de tracés est retirée des pilules et Plume reprend son icône',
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

      // L'outil Édition de tracés n'est plus dans aucune pilule.
      expect(find.byKey(const ValueKey('rail-tool-nodes')), findsNothing);
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('rail-pill-vector-tools')),
          matching: find.byKey(const ValueKey('rail-tool-nodes')),
        ),
        findsNothing,
      );
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('rail-pill-primary-tools')),
          matching: find.byKey(const ValueKey('rail-tool-nodes')),
        ),
        findsNothing,
      );
      // La Plume utilise l'icône d'Édition de tracés.
      final pen = find.byKey(const ValueKey('rail-tool-pen'));
      expect(pen, findsOneWidget);
      expect(
        find.descendant(of: pen, matching: find.byIcon(Icons.timeline)),
        findsOneWidget,
      );
    },
  );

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
    expect(find.byKey(const ValueKey('rail-tool-hand')), findsOneWidget);
    final handTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-tool-hand')))
        .dy;
    final nextTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-tool-layerSelect')))
        .dy;
    expect(handTop, lessThan(nextTop));

    // L'outil par défaut (pinceau) expose son panneau ; cliquer la Main la
    // sélectionne et ferme le panneau sans en ouvrir un autre.
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    await tester.tap(find.byKey(const ValueKey('rail-tool-hand')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'hand');
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.byType(BottomToolPill), findsNothing);

    // La Main referme aussi un panneau non lié à un outil.
    await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsOneWidget);
    await tester.tap(find.byKey(const ValueKey('rail-tool-hand')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsNothing);
    expect(find.byType(BottomToolPill), findsNothing);
    expect(session.activeToolId, 'hand');
  });

  testWidgets('le défilement de la liste des outils survit aux clics', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 560);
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

    final rightRail = find.byKey(const ValueKey('editor-rail'));
    final scrollable = find.descendant(
      of: rightRail,
      matching: find.byType(Scrollable),
    );
    expect(scrollable, findsOneWidget);
    final scrollView = tester.widget<SingleChildScrollView>(
      find.descendant(
        of: rightRail,
        matching: find.byType(SingleChildScrollView),
      ),
    );
    expect(scrollView.clipBehavior, Clip.none);
    expect(scrollView.physics, isA<ClampingScrollPhysics>());
    // Aucun masque ancêtre ne doit casser le BackdropFilter des pilules.
    expect(
      find.ancestor(
        of: find.descendant(
          of: rightRail,
          matching: find.byType(BackdropFilter),
        ),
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
      find.byKey(const ValueKey('rail-tool-warp')),
      120,
      scrollable: scrollable,
    );
    await tester.pumpAndSettle();
    final before = tester.state<ScrollableState>(scrollable).position.pixels;
    expect(before, greaterThan(0));

    // Sélectionner l'outil (ouverture du panneau) ne remonte pas la liste.
    await tester.tap(find.byKey(const ValueKey('rail-tool-warp')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'warp');
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    expect(
      tester.state<ScrollableState>(scrollable).position.pixels,
      closeTo(before, 0.5),
    );

    // Second clic (fermeture du panneau) : la position reste inchangée.
    await tester.tap(find.byKey(const ValueKey('rail-tool-warp')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(
      tester.state<ScrollableState>(scrollable).position.pixels,
      closeTo(before, 0.5),
    );
  });

  testWidgets('le panneau Pinceau expose préréglages et personnalisation', (
    tester,
  ) async {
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

    // Le panneau Pinceau contient les pinceaux préconfigurés.
    expect(
      find.byKey(const ValueKey('brush-preset-Douce ronde')),
      findsOneWidget,
    );
    expect(
      find.byKey(const ValueKey('brush-preset-Ronde nette')),
      findsOneWidget,
    );
    expect(
      find.byKey(const ValueKey('brush-preset-Aquarelle')),
      findsOneWidget,
    );

    // Choisir un préréglage configure réellement l'outil Pinceau.
    await tester.tap(find.byKey(const ValueKey('brush-preset-Douce ronde')));
    await tester.pumpAndSettle();
    final brushTool = catalog.tools.firstWhere((tool) => tool.id == 'brush');
    double value(String id) => session
        .numberValue(
          'tool:brush',
          brushTool.options.firstWhere((option) => option.id == id),
        )
        .toDouble();
    expect(value('size'), 80);
    expect(value('hardness'), closeTo(0.1, 0.001));
    expect(value('opacity'), 1);
    expect(value('flow'), closeTo(0.8, 0.001));
    expect(value('spacing'), closeTo(0.08, 0.001));

    // La personnalisation est proposée en bas du panneau.
    final panelScrollable = find.descendant(
      of: find.byType(ToolSettingsPanel),
      matching: find.byWidgetPredicate(
        (widget) =>
            widget is Scrollable && widget.axisDirection == AxisDirection.down,
      ),
    );
    await tester.scrollUntilVisible(
      find.byKey(const ValueKey('brush-customize')),
      200,
      scrollable: panelScrollable,
    );
    expect(find.byKey(const ValueKey('brush-customize')), findsOneWidget);
    expect(
      find.byKey(const ValueKey('control-slider-tool:brush-size')),
      findsOneWidget,
    );

    // La bibliothèque de formes n'est plus un panneau séparé : elle vit dans
    // la pilule du bas de l'outil Forme.
    await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
    await tester.pumpAndSettle();
    expect(find.text('Bibliothèque de formes'), findsNothing);
    expect(find.text('Règles'), findsOneWidget);
    expect(find.text('Grille'), findsOneWidget);

    // Les outils vectoriels n'apparaissent que pour un calque vectoriel.
    session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-shape')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(
      find.byKey(const ValueKey('control-slider-tool:shape-strokeWidth')),
      findsOneWidget,
    );
    expect(find.byKey(const ValueKey('shape-chip-rectangle')), findsOneWidget);
    expect(find.byKey(const ValueKey('vector-boolean-union')), findsNothing);

    // La pilule booléens vit désormais dans Sélection de calque.
    await tester.tap(find.byKey(const ValueKey('rail-tool-layerSelect')));
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('vector-boolean-union')), findsOneWidget);
    expect(find.byKey(const ValueKey('shape-chip-rectangle')), findsNothing);
  });

  testWidgets('le panneau Effets s\'ouvre à droite depuis la pilule photo', (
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

    await tester.tap(find.byKey(const ValueKey('rail-panel-Effets')));
    await tester.pumpAndSettle();
    expect(find.byType(EffectsPanel), findsOneWidget);
    expect(tester.getCenter(find.byType(EffectsPanel)).dx, greaterThan(600));
    expect(find.byType(ToolSettingsPanel), findsNothing);
  });

  testWidgets(
    'retour en pastille au-dessus du rail gauche et document centré sous le header',
    (tester) async {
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
      final layersPill = find.byKey(const ValueKey('editor-layers-pill'));
      expect(backPill, findsOneWidget);
      expect(layersPill, findsOneWidget);
      expect(find.byTooltip('Retour aux documents'), findsOneWidget);
      final backRect = tester.getRect(backPill);
      final layersRect = tester.getRect(layersPill);
      expect(backRect.left, lessThan(100));
      expect(backRect.width, 46);
      expect(
        backRect.top,
        lessThan(50),
        reason: 'pastilles accrochées en haut',
      );
      expect(layersRect.left, closeTo(backRect.right + 6, 0.5));
      expect(layersRect.top, closeTo(backRect.top, 0.5));
      expect(
        find.descendant(
          of: layersPill,
          matching: find.byKey(const ValueKey('rail-panel-Calques')),
        ),
        findsOneWidget,
      );

      final docPill = find.byKey(const ValueKey('editor-document-pill'));
      expect(docPill, findsOneWidget);
      final docRect = tester.getRect(docPill);
      expect(docRect.left, closeTo(152, 1));
      expect(docRect.top, lessThan(50));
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
      expect(
        find.descendant(
          of: docPill,
          matching: find.textContaining('5472 × 2736 px'),
        ),
        findsOneWidget,
      );
    },
  );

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
        find.byKey(const ValueKey('rail-tool-hand')),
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
    'la pilule principale est en tête de la zone scrollable du rail droit',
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

      final primaryRect = tester.getRect(
        find.byKey(const ValueKey('rail-pill-primary-tools')),
      );
      final docRect = tester.getRect(
        find.byKey(const ValueKey('editor-document-pill')),
      );
      final cropRect = tester.getRect(
        find.byKey(const ValueKey('rail-pill-crop-tools')),
      );
      // La pilule principale ouvre le rail, le groupe Disposition + Rognage
      // suit en deuxième position, dans la même zone scrollable.
      expect(primaryRect.center.dx, closeTo(1200 - 8 - 23, 1));
      expect(primaryRect.height, 126);
      expect(cropRect.height, 86);
      expect(primaryRect.top, lessThan(cropRect.top));
      expect(docRect.left, closeTo(152, 1));
      expect(docRect.center.dx, lessThan(600));
      expect(
        find.ancestor(
          of: find.byKey(const ValueKey('rail-pill-primary-tools')),
          matching: find.byType(Scrollable),
        ),
        findsOneWidget,
      );

      // Le bloc complet des pilules est centré verticalement dans le rail.
      const contentCenter = (62.0 + 1392.0) / 2;
      final rightBottom = tester
          .getBottomLeft(find.byKey(const ValueKey('rail-pill-photo-tools')))
          .dy;
      expect((primaryRect.top + rightBottom) / 2, closeTo(contentCenter, 1.5));
    },
  );
  testWidgets(
    'le bouton Calques est un interrupteur indépendant des panneaux outils',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectTool('erase');
      session.selectLayer('l-bg');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      final layersButton = find.byKey(const ValueKey('rail-panel-Calques'));
      // À l'ouverture d'un projet, les calques sont affichés par défaut.
      expect(find.byType(ToolSettingsPanel), findsOneWidget);
      expect(find.byType(LayersPanel), findsOneWidget);

      // Changer d'outil ne ferme pas les calques.
      await tester.tap(find.byKey(const ValueKey('rail-tool-brush')));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'brush');
      expect(find.byType(LayersPanel), findsOneWidget);
      expect(find.byType(ToolSettingsPanel), findsOneWidget);

      // Un appui sur la pastille Calques ne ferme que les calques.
      await tester.tap(layersButton);
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsNothing);
      expect(find.byType(ToolSettingsPanel), findsOneWidget);

      // Rouvrir les calques puis changer d'outil sans effet de bord.
      await tester.tap(layersButton);
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsOneWidget);
      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'pen');
      expect(find.byType(LayersPanel), findsOneWidget);
      expect(find.byType(ToolSettingsPanel), findsOneWidget);
    },
  );
  testWidgets(
    'la pilule Fichier se réduit au bouton icône quand le header est étroit',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(320, 700);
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
      expect(find.text('Exporter le document'), findsOneWidget);
    },
  );

  testWidgets(
    'le rail droit n\'affiche que les outils du type de calque sélectionné',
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

      // Aucun calque sélectionné : seul le premier groupe reste disponible.
      session.clearLayerSelection();
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('rail-pill-primary-tools')),
        findsOneWidget,
      );
      for (final key in const [
        'rail-pill-crop-tools',
        'rail-pill-text-tools',
        'rail-pill-vector-tools',
        'rail-pill-drawing-tools',
        'rail-pill-photo-tools',
      ]) {
        expect(find.byKey(ValueKey(key)), findsNothing, reason: key);
      }

      // Calque raster : dessin + photo + Disposition/Rognage uniquement.
      session.selectLayer('l-bg');
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('rail-pill-drawing-tools')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('rail-pill-photo-tools')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('rail-pill-crop-tools')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('rail-pill-text-tools')), findsNothing);
      expect(
        find.byKey(const ValueKey('rail-pill-vector-tools')),
        findsNothing,
      );

      // Calque vectoriel : seule la pilule vectorielle est proposée.
      session.addLayer(kind: LayerKind.vector, name: 'Forme');
      final vectorId = session.selectedLayer!.id;
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('rail-pill-vector-tools')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('rail-pill-drawing-tools')),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('rail-pill-photo-tools')), findsNothing);
      expect(find.byKey(const ValueKey('rail-pill-text-tools')), findsNothing);
      expect(find.byKey(const ValueKey('rail-tool-shape')), findsOneWidget);

      // Calque texte : seule la pilule texte est proposée.
      session.selectLayer('l-title');
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('rail-pill-text-tools')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('rail-pill-vector-tools')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('rail-pill-drawing-tools')),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('rail-pill-photo-tools')), findsNothing);
      expect(find.byKey(const ValueKey('rail-tool-crop')), findsOneWidget);

      // Calque de réglage sans type de contenu : premier groupe seulement.
      session.selectLayer('l-adjust');
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('rail-pill-crop-tools')), findsNothing);
      expect(
        find.byKey(const ValueKey('rail-pill-drawing-tools')),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('rail-pill-photo-tools')), findsNothing);
      expect(find.byKey(const ValueKey('rail-pill-text-tools')), findsNothing);
      expect(
        find.byKey(const ValueKey('rail-pill-vector-tools')),
        findsNothing,
      );

      // Sélection mixte raster + vectoriel : seuls les outils partagés par
      // les deux types restent (principale + Disposition/Rognage).
      session.selectLayers({'l-bg', vectorId}, primary: 'l-bg');
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('rail-pill-crop-tools')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('rail-pill-drawing-tools')),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('rail-pill-photo-tools')), findsNothing);
      expect(
        find.byKey(const ValueKey('rail-pill-vector-tools')),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('rail-pill-text-tools')), findsNothing);
    },
  );

  testWidgets(
    'ouvrir Plume sur un tracé vectoriel déclenche l\'édition de tracé',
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
      expect(session.activeToolId, 'nodes');
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byKey(const ValueKey('rail-tool-pen')), findsOneWidget);

      // Sur un calque vectoriel vide (sans tracé), la Plume reste l'outil
      // de création.
      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'pen');
      expect(find.byType(ToolSettingsPanel), findsOneWidget);
    },
  );
}
