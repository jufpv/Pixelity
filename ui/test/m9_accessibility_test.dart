import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/core/widgets.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/features/editor/bottom_crop_controls.dart';
import 'package:pixelity/features/editor/bottom_tool_controls.dart';
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/color_picker.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

void _useSurface(WidgetTester tester, Size size) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
}

double _relativeLuminance(Color color) {
  double linear(double channel) {
    return channel <= 0.04045
        ? channel / 12.92
        : math.pow((channel + 0.055) / 1.055, 2.4).toDouble();
  }

  return 0.2126 * linear(color.r) +
      0.7152 * linear(color.g) +
      0.0722 * linear(color.b);
}

double _contrast(Color a, Color b) {
  final la = _relativeLuminance(a);
  final lb = _relativeLuminance(b);
  final light = math.max(la, lb);
  final dark = math.min(la, lb);
  return (light + 0.05) / (dark + 0.05);
}

void main() {
  test('la palette texte atteint le contraste AA et le focus est visible', () {
    expect(_contrast(Pal.text, Pal.surface), greaterThanOrEqualTo(4.5));
    expect(_contrast(Pal.textDim, Pal.surface), greaterThanOrEqualTo(4.5));
    expect(_contrast(Pal.textFaint, Pal.surface), greaterThanOrEqualTo(4.5));
    expect(_contrast(Pal.textFaint, Pal.bg), greaterThanOrEqualTo(4.5));

    final theme = buildTheme();
    expect(theme.focusColor.a, greaterThan(0.2));
    expect(theme.hoverColor.a, greaterThan(0.0));
  });

  testWidgets('les contrôles critiques exposent 48 dp, tooltip et sémantique', (
    tester,
  ) async {
    _useSurface(tester, const Size(500, 700));
    final semantics = tester.ensureSemantics();

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              PanelHeader(title: 'Panneau', onClose: () {}),
              IconAction(
                key: const ValueKey('m9-icon-action'),
                icon: Icons.tune,
                tooltip: 'Action critique',
                onPressed: () {},
              ),
              Padding(
                padding: const EdgeInsets.all(Gaps.m),
                child: PrimaryButton(
                  key: const ValueKey('m9-primary'),
                  label: 'Appliquer',
                  onPressed: () {},
                ),
              ),
              Padding(
                padding: const EdgeInsets.all(Gaps.m),
                child: SecondaryButton(
                  key: const ValueKey('m9-secondary'),
                  label: 'Réinitialiser',
                  onPressed: () {},
                ),
              ),
              BottomActionControl(
                key: const ValueKey('m9-bottom-action'),
                label: 'Valider',
                icon: Icons.check,
                onTap: () {},
              ),
              BottomColorControl(
                key: const ValueKey('m9-bottom-color'),
                label: 'Couleur',
                colorArgb: 0xFFE4572E,
                onChanged: (_) {},
              ),
            ],
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    for (final key in const [
      'panel-close-button',
      'm9-icon-action',
      'm9-primary',
      'm9-secondary',
      'm9-bottom-action',
    ]) {
      final size = tester.getSize(find.byKey(ValueKey(key)));
      expect(size.width, greaterThanOrEqualTo(48), reason: '$key largeur');
      expect(size.height, greaterThanOrEqualTo(48), reason: '$key hauteur');
    }
    expect(
      tester.getSize(find.byKey(const ValueKey('m9-bottom-color'))).height,
      greaterThanOrEqualTo(48),
    );
    expect(find.byTooltip('Action critique'), findsOneWidget);

    expect(
      tester.getSemantics(find.byKey(const ValueKey('m9-icon-action'))),
      isSemantics(label: 'Action critique', isButton: true, isEnabled: true),
    );
    semantics.dispose();
  });

  testWidgets('les pastilles de rail exposent bouton, sélection et libellé', (
    tester,
  ) async {
    _useSurface(tester, const Size(1200, 900));
    final semantics = tester.ensureSemantics();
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

    final layerSelect = catalog.toolById(catalog.layerSelectToolId)!;
    final handTooltip = layerSelect.shortcut == null
        ? layerSelect.name
        : '${layerSelect.name}  ·  ${layerSelect.shortcut}';
    expect(
      tester.getSemantics(find.byKey(const ValueKey('rail-tool-layerSelect'))),
      isSemantics(
        label: handTooltip,
        isButton: true,
        isSelected: true,
        isEnabled: true,
      ),
    );
    final back = tester.getSemantics(
      find.byKey(const ValueKey('editor-back-button')),
    );
    expect(back.label, 'Retour aux documents');
    expect(back.getSemanticsData().flagsCollection.isButton, isTrue);
    semantics.dispose();
  });

  testWidgets(
    'la validation de recadrage suit les boutons de pilule 40 dp et le nuancier compact reste cliquable',
    (tester) async {
      _useSurface(tester, const Size(430, 900));
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectTool('crop');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Align(
              alignment: Alignment.bottomCenter,
              child: BottomToolPill(
                children: [
                  BottomCropValidateControls(
                    session: session,
                    onValidate: () {},
                  ),
                ],
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final validate = find.byKey(const ValueKey('crop-validate-button'));
      expect(tester.getSize(validate), const Size(40, 40));
      expect(find.byTooltip('Valider le rognage'), findsOneWidget);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: ColorPicker(
              title: 'Couleur',
              initialColor: 0xFFF2E6D8,
              onChanged: (_) {},
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      final swatch = find.byKey(
        const ValueKey('color-picker-swatch-${0xFFE4572E}'),
      );
      final swatchSize = tester.getSize(swatch);
      expect(swatchSize.width, greaterThanOrEqualTo(32));
      expect(swatchSize.height, greaterThanOrEqualTo(32));
    },
  );

  testWidgets('raccourcis clavier : Échap ferme le volet, Ctrl+Z annule', (
    tester,
  ) async {
    _useSurface(tester, const Size(1200, 900));
    final session = MockSession();
    addTearDown(session.dispose);
    session.selectTool('text');
    session.addLayer(name: 'Calque test');

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session, migratedBottomPillTools: const {}),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsNothing);

    final before = session.historyIndex;
    expect(session.canUndo, isTrue);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyZ);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await tester.pumpAndSettle();
    expect(session.historyIndex, before - 1);
  });
}
