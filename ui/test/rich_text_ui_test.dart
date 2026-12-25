import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/rich_text_controls.dart';

import 'support/mock_session.dart';

const _charBase = TextCharacterStyleData();
const _charBold = TextCharacterStyleData(fontWeight: 700);
const _charRed = TextCharacterStyleData(colorArgb: 0xFFFF0000);

Future<MockSession> _pumpEditor(
  WidgetTester tester, {
  TextData? textData,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(800, 600);
  addTearDown(tester.view.reset);
  final session = MockSession();
  addTearDown(session.dispose);
  if (textData != null) session.addTextLayer(textData);
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: EditorScreen(session: session),
    ),
  );
  await tester.pumpAndSettle();
  return session;
}

Future<void> _openRichEditor(WidgetTester tester) async {
  final rail = find.byKey(const ValueKey('rail-tool-text'));
  await tester.ensureVisible(rail);
  await tester.pumpAndSettle();
  await tester.tap(rail);
  await tester.pumpAndSettle();

  final fontButton = find.byKey(const ValueKey('text-font-button'));
  await tester.ensureVisible(fontButton);
  await tester.pumpAndSettle();
  await tester.tap(fontButton);
  await tester.pumpAndSettle();
  expect(find.byKey(const ValueKey('text-font-window')), findsOneWidget);

  final richEntry = find.byKey(const ValueKey('rich-text-open-button'));
  await tester.ensureVisible(richEntry);
  await tester.pumpAndSettle();
  await tester.tap(richEntry);
  await tester.pumpAndSettle();

  expect(find.byKey(const ValueKey('rich-text-window')), findsOneWidget);
  expect(find.byKey(const ValueKey('rich-text-editor')), findsOneWidget);
}

Future<void> _tapRich(WidgetTester tester, String key) async {
  final finder = find.byKey(ValueKey(key));
  await tester.ensureVisible(finder);
  await tester.pumpAndSettle();
  await tester.tap(finder);
  await tester.pumpAndSettle();
}

Future<void> _enterRich(WidgetTester tester, String key, String value) async {
  final finder = find.byKey(ValueKey(key));
  await tester.ensureVisible(finder);
  await tester.pumpAndSettle();
  await tester.enterText(finder, value);
  await tester.pumpAndSettle();
}

Future<void> _setRange(
  WidgetTester tester, {
  required int start,
  required int length,
}) async {
  await _enterRich(tester, 'rich-text-start', '$start');
  await _enterRich(tester, 'rich-text-length', '$length');
}

List<(int, int)> _charRanges(TextData data) => [
  for (final run in data.characterRuns) (run.range.start, run.range.length),
];

List<(int, int)> _paragraphRanges(TextData data) => [
  for (final run in data.paragraphRuns) (run.range.start, run.range.length),
];

void main() {
  test('plages : normalisation, découpe et bornage UTF-16', () {
    var runs = applyCharacterRun(
      runs: const [],
      range: const TextRangeData(start: 0, length: 10),
      style: _charBase,
      contentLength: 10,
    );
    expect(_charRangesFrom(runs), [(0, 10)]);

    // Appliquer au milieu découpe la run existante et préserve le reste.
    runs = applyCharacterRun(
      runs: runs,
      range: const TextRangeData(start: 2, length: 4),
      style: _charBold,
      contentLength: 10,
    );
    expect(_charRangesFrom(runs), [(0, 2), (2, 4), (6, 4)]);
    expect(runs[0].style.fontWeight, 400);
    expect(runs[1].style.fontWeight, 700);
    expect(runs[2].style.fontWeight, 400);

    // Chevauchement partiel des deux runs existantes : chaque côté hors plage
    // est conservé avec son style d'origine.
    runs = applyCharacterRun(
      runs: runs,
      range: const TextRangeData(start: 3, length: 3),
      style: _charRed,
      contentLength: 10,
    );
    expect(_charRangesFrom(runs), [(0, 2), (2, 1), (3, 3), (6, 4)]);
    expect(runs[1].style.fontWeight, 700);
    expect(runs[2].style.colorArgb, 0xFFFF0000);
    expect(runs[3].style.fontWeight, 400);

    // Plage hors bornes : tronquée à la fin du contenu.
    runs = applyCharacterRun(
      runs: runs,
      range: const TextRangeData(start: 8, length: 99),
      style: _charBold,
      contentLength: 10,
    );
    expect(_charRangesFrom(runs), [(0, 2), (2, 1), (3, 3), (6, 2), (8, 2)]);
    expect(runs.last.style.fontWeight, 700);

    // Plage vide : aucune nouvelle run, texte inchangé.
    final untouched = applyCharacterRun(
      runs: runs,
      range: const TextRangeData(start: 5, length: 0),
      style: _charRed,
      contentLength: 10,
    );
    expect(_charRangesFrom(untouched), _charRangesFrom(runs));

    // Effacer une plage recouvrante conserve les morceaux hors plage.
    final cleared = clearCharacterRunsInRange(
      runs: runs,
      range: const TextRangeData(start: 2, length: 3),
      contentLength: 10,
    );
    expect(_charRangesFrom(cleared), [(0, 2), (5, 1), (6, 2), (8, 2)]);
    expect(cleared[1].style.colorArgb, 0xFFFF0000);

    // Normalisation d'entrées qui se chevauchent : le run le plus précoce
    // gagne, le suivant est tronqué ; deux runs adjacents identiques fusionnent.
    final normalized = normalizeCharacterRuns(const [
      TextCharacterRunData(
        range: TextRangeData(start: 0, length: 5),
        style: _charBase,
      ),
      TextCharacterRunData(
        range: TextRangeData(start: 3, length: 5),
        style: _charBold,
      ),
      TextCharacterRunData(
        range: TextRangeData(start: 8, length: 2),
        style: _charBold,
      ),
    ], 10);
    expect(_charRangesFrom(normalized), [(0, 5), (5, 5)]);
    expect(normalized.last.style.fontWeight, 700);
  });

  test('plages de paragraphe : découpe, bornage et suppression', () {
    const paragraphBase = TextParagraphStyleData();
    const paragraphCenter = TextParagraphStyleData(
      align: 'center',
      lineHeight: 1.5,
    );
    var runs = applyParagraphRun(
      runs: const [],
      range: const TextRangeData(start: 0, length: 8),
      style: paragraphBase,
      contentLength: 8,
    );
    runs = applyParagraphRun(
      runs: runs,
      range: const TextRangeData(start: 2, length: 4),
      style: paragraphCenter,
      contentLength: 8,
    );
    expect(_paragraphRangesFrom(runs), [(0, 2), (2, 4), (6, 2)]);

    runs = applyParagraphRun(
      runs: runs,
      range: const TextRangeData(start: 4, length: 99),
      style: const TextParagraphStyleData(align: 'right'),
      contentLength: 8,
    );
    expect(_paragraphRangesFrom(runs), [(0, 2), (2, 2), (4, 4)]);
    expect(runs.last.style.align, 'right');

    final cleared = clearParagraphRunsInRange(
      runs: runs,
      range: const TextRangeData(start: 3, length: 2),
      contentLength: 8,
    );
    expect(_paragraphRangesFrom(cleared), [(0, 2), (2, 1), (5, 3)]);
  });

  testWidgets(
    'texte riche : gras, couleur et corps sur une plage, puis découpe bornée',
    (tester) async {
      final session = await _pumpEditor(
        tester,
        textData: const TextData(
          content: 'Bonjour',
          fontFamily: 'Inter',
          fontWeight: 400,
          fontSize: 48,
          colorArgb: 0xFFFFFFFF,
        ),
      );
      final layerId = session.selectedLayer!.id;

      await _openRichEditor(tester);
      expect(tester.takeException(), isNull);
      expect(
        find.byKey(const ValueKey('rich-text-selection-summary')),
        findsOneWidget,
      );
      expect(find.text('Sélection 0–7 / 7'), findsOneWidget);

      // Plage partielle : « Bonj » (0..4).
      await _setRange(tester, start: 0, length: 4);
      expect(find.text('Sélection 0–4 / 7'), findsOneWidget);

      // Gras + couleur via le sélecteur existant + corps.
      await _tapRich(tester, 'rich-text-bold');
      await _tapRich(tester, 'rich-text-color-button');
      final swatch = find.byKey(
        const ValueKey('color-picker-swatch-${0xFFE4572E}'),
      );
      await tester.ensureVisible(swatch);
      await tester.pumpAndSettle();
      await tester.tap(swatch);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('color-picker-close')));
      await tester.pumpAndSettle();
      await _enterRich(tester, 'rich-text-size', '32');

      var data = session.layers.firstWhere((l) => l.id == layerId).text!;
      expect(data.characterRuns, hasLength(1));
      var run = data.characterRuns.single;
      expect(run.range.start, 0);
      expect(run.range.length, 4);
      expect(run.style.fontWeight, 700);
      expect(run.style.colorArgb, 0xFFE4572E);
      expect(run.style.fontSize, 32);
      expect(run.style.fontFamily, 'Inter');
      expect(tester.takeException(), isNull);

      // Modification sur [2, 4) : la run existante est découpée, le morceau
      // gauche garde l'ancien style, la nouvelle plage reçoit l'italique.
      await _setRange(tester, start: 2, length: 2);
      await _tapRich(tester, 'rich-text-italic');
      data = session.layers.firstWhere((l) => l.id == layerId).text!;
      expect(_charRanges(data), [(0, 2), (2, 2)]);
      expect(data.characterRuns[0].style.fontWeight, 700);
      expect(data.characterRuns[0].style.italic, isFalse);
      expect(data.characterRuns[0].style.colorArgb, 0xFFE4572E);
      expect(data.characterRuns[1].style.fontWeight, 700);
      expect(data.characterRuns[1].style.italic, isTrue);
      expect(data.characterRuns[1].style.colorArgb, 0xFFE4572E);
      expect(data.characterRuns[1].style.fontSize, 32);

      // Plage hors bornes : début 6, longueur 99 est bornée à 6..7.
      await _enterRich(tester, 'rich-text-start', '6');
      await _enterRich(tester, 'rich-text-length', '99');
      expect(find.text('Sélection 6–7 / 7'), findsOneWidget);
      await _tapRich(tester, 'rich-text-underline');
      data = session.layers.firstWhere((l) => l.id == layerId).text!;
      expect(_charRanges(data), [(0, 2), (2, 2), (6, 1)]);
      expect(data.characterRuns.last.style.underline, isTrue);
      final sorted = [...data.characterRuns]
        ..sort((a, b) => a.range.start.compareTo(b.range.start));
      var cursor = 0;
      for (final item in sorted) {
        expect(item.range.start, greaterThanOrEqualTo(cursor));
        expect(item.range.end, lessThanOrEqualTo(data.content.length));
        cursor = item.range.end;
      }
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'texte riche : surcharges de paragraphe, suppression ciblée et effacement total',
    (tester) async {
      final session = await _pumpEditor(
        tester,
        textData: const TextData(content: 'Bonjour', align: 'left'),
      );
      final layerId = session.selectedLayer!.id;

      await _openRichEditor(tester);
      await _setRange(tester, start: 0, length: 5);

      await _tapRich(tester, 'rich-text-align-center');
      final lineHeightSlider = find.byKey(
        const ValueKey('rich-text-line-height'),
      );
      await tester.ensureVisible(lineHeightSlider);
      await tester.pumpAndSettle();
      tester.widget<Slider>(lineHeightSlider).onChanged!(1.5);
      await tester.pumpAndSettle();
      await _enterRich(tester, 'rich-text-space-before', '8');
      await _enterRich(tester, 'rich-text-first-line-indent', '12');
      await _enterRich(tester, 'rich-text-start-indent', '4');
      await _enterRich(tester, 'rich-text-end-indent', '6');
      await _enterRich(tester, 'rich-text-space-after', '10');
      await _tapRich(tester, 'rich-text-direction-rtl');
      await _tapRich(tester, 'rich-text-hyphenation');

      var data = session.layers.firstWhere((l) => l.id == layerId).text!;
      expect(data.paragraphRuns, hasLength(1));
      var run = data.paragraphRuns.single;
      expect(run.range.start, 0);
      expect(run.range.length, 5);
      expect(run.style.align, 'center');
      expect(run.style.lineHeight, 1.5);
      expect(run.style.spaceBefore, 8);
      expect(run.style.spaceAfter, 10);
      expect(run.style.firstLineIndent, 12);
      expect(run.style.startIndent, 4);
      expect(run.style.endIndent, 6);
      expect(run.style.direction, 'rtl');
      expect(run.style.hyphenation, isTrue);
      expect(tester.takeException(), isNull);

      // Suppression ciblée de [1, 3) : la run est découpée en deux morceaux.
      await _setRange(tester, start: 1, length: 2);
      await _tapRich(tester, 'rich-text-remove-paragraph');
      data = session.layers.firstWhere((l) => l.id == layerId).text!;
      expect(_paragraphRanges(data), [(0, 1), (3, 2)]);
      expect(data.paragraphRuns.first.style.align, 'center');

      // Ajoute une surcharge de caractère puis supprime-la sur la plage.
      await _setRange(tester, start: 0, length: 3);
      await _tapRich(tester, 'rich-text-bold');
      data = session.layers.firstWhere((l) => l.id == layerId).text!;
      expect(_charRanges(data), [(0, 3)]);
      await _setRange(tester, start: 1, length: 1);
      await _tapRich(tester, 'rich-text-remove-character');
      data = session.layers.firstWhere((l) => l.id == layerId).text!;
      expect(_charRanges(data), [(0, 1), (2, 1)]);

      // Effacement de toutes les surcharges.
      await _tapRich(tester, 'rich-text-clear-all');
      data = session.layers.firstWhere((l) => l.id == layerId).text!;
      expect(data.characterRuns, isEmpty);
      expect(data.paragraphRuns, isEmpty);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('texte riche : absent pour un calque non texte', (tester) async {
    final session = await _pumpEditor(tester);
    session.selectLayer('l-bg');
    await tester.pumpAndSettle();

    final rail = find.byKey(const ValueKey('rail-tool-text'));
    await tester.ensureVisible(rail);
    await tester.pumpAndSettle();
    await tester.tap(rail);
    await tester.pumpAndSettle();
    final fontButton = find.byKey(const ValueKey('text-font-button'));
    await tester.ensureVisible(fontButton);
    await tester.pumpAndSettle();
    await tester.tap(fontButton);
    await tester.pumpAndSettle();

    expect(find.byKey(const ValueKey('text-font-window')), findsOneWidget);
    expect(find.byKey(const ValueKey('rich-text-open-button')), findsNothing);
    expect(find.byKey(const ValueKey('rich-text-editor')), findsNothing);

    // Le widget seul n'affiche pas l'éditeur sans calque texte sélectionné.
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(body: RichTextControls(session: session)),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('rich-text-no-layer')), findsOneWidget);
    expect(find.byKey(const ValueKey('rich-text-editor')), findsNothing);
  });

  testWidgets(
    'texte riche : calque texte désélectionné pendant l\'édition, éditeur masqué',
    (tester) async {
      final session = await _pumpEditor(
        tester,
        textData: const TextData(content: 'Bonjour'),
      );
      final textLayerId = session.selectedLayer!.id;
      await _openRichEditor(tester);
      expect(find.byKey(const ValueKey('rich-text-editor')), findsOneWidget);

      session.selectLayer('l-bg');
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('rich-text-editor')), findsNothing);
      expect(find.byKey(const ValueKey('rich-text-no-layer')), findsOneWidget);

      session.selectLayer(textLayerId);
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('rich-text-editor')), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );
}

List<(int, int)> _charRangesFrom(List<TextCharacterRunData> runs) => [
  for (final run in runs) (run.range.start, run.range.length),
];

List<(int, int)> _paragraphRangesFrom(List<TextParagraphRunData> runs) => [
  for (final run in runs) (run.range.start, run.range.length),
];
