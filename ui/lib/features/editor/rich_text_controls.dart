import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/choice_pill.dart';
import '../../core/format.dart';
import '../../core/theme.dart';
import '../../domain/catalog.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'panels/color_picker.dart';

// ---------------------------------------------------------------------------
// Plages UTF-16 : fonctions pures, testables indépendamment du widget.
// ---------------------------------------------------------------------------

/// Borne [start] et [length] dans `[0, contentLength]` (unités UTF-16).
TextRangeData boundedTextRange(int start, int length, int contentLength) {
  final maxLength = math.max(0, contentLength);
  final safeStart = start.clamp(0, maxLength).toInt();
  final remaining = maxLength - safeStart;
  final safeLength = length.clamp(0, remaining).toInt();
  return TextRangeData(start: safeStart, length: safeLength);
}

bool _sameCharacterStyle(TextCharacterStyleData a, TextCharacterStyleData b) =>
    a.fontFamily == b.fontFamily &&
    a.fontSize == b.fontSize &&
    a.fontWeight == b.fontWeight &&
    a.italic == b.italic &&
    a.colorArgb == b.colorArgb &&
    a.tracking == b.tracking &&
    a.kerning == b.kerning &&
    a.baselineShift == b.baselineShift &&
    a.horizontalScale == b.horizontalScale &&
    a.verticalScale == b.verticalScale &&
    a.ligatures == b.ligatures &&
    a.underline == b.underline &&
    a.strikethrough == b.strikethrough;

bool _sameParagraphStyle(TextParagraphStyleData a, TextParagraphStyleData b) =>
    a.align == b.align &&
    a.lineHeight == b.lineHeight &&
    a.spaceBefore == b.spaceBefore &&
    a.spaceAfter == b.spaceAfter &&
    a.firstLineIndent == b.firstLineIndent &&
    a.startIndent == b.startIndent &&
    a.endIndent == b.endIndent &&
    a.hyphenation == b.hyphenation &&
    a.direction == b.direction;

/// Normalise une liste de runs de caractère : plages bornées, vides retirées,
/// triées par début, chevauchements résolus en faveur du run le plus précoce
/// (le suivant est tronqué) et runs adjacents de style identique fusionnés.
List<TextCharacterRunData> normalizeCharacterRuns(
  List<TextCharacterRunData> runs,
  int contentLength,
) {
  final bounded = <TextCharacterRunData>[];
  for (final run in runs) {
    final range = boundedTextRange(
      run.range.start,
      run.range.length,
      contentLength,
    );
    if (range.isEmpty) continue;
    bounded.add(TextCharacterRunData(range: range, style: run.style));
  }
  bounded.sort((a, b) {
    final byStart = a.range.start.compareTo(b.range.start);
    if (byStart != 0) return byStart;
    return a.range.end.compareTo(b.range.end);
  });
  final result = <TextCharacterRunData>[];
  var cursor = 0;
  for (final run in bounded) {
    final start = math.max(run.range.start, cursor);
    final end = run.range.end;
    if (start >= end) continue;
    final range = TextRangeData(start: start, length: end - start);
    if (result.isNotEmpty &&
        result.last.range.end == start &&
        _sameCharacterStyle(result.last.style, run.style)) {
      final previous = result.removeLast();
      result.add(
        TextCharacterRunData(
          range: TextRangeData(
            start: previous.range.start,
            length: end - previous.range.start,
          ),
          style: previous.style,
        ),
      );
    } else {
      result.add(TextCharacterRunData(range: range, style: run.style));
    }
    cursor = end;
  }
  return result;
}

/// Même normalisation pour les runs de paragraphe.
List<TextParagraphRunData> normalizeParagraphRuns(
  List<TextParagraphRunData> runs,
  int contentLength,
) {
  final bounded = <TextParagraphRunData>[];
  for (final run in runs) {
    final range = boundedTextRange(
      run.range.start,
      run.range.length,
      contentLength,
    );
    if (range.isEmpty) continue;
    bounded.add(TextParagraphRunData(range: range, style: run.style));
  }
  bounded.sort((a, b) {
    final byStart = a.range.start.compareTo(b.range.start);
    if (byStart != 0) return byStart;
    return a.range.end.compareTo(b.range.end);
  });
  final result = <TextParagraphRunData>[];
  var cursor = 0;
  for (final run in bounded) {
    final start = math.max(run.range.start, cursor);
    final end = run.range.end;
    if (start >= end) continue;
    final range = TextRangeData(start: start, length: end - start);
    if (result.isNotEmpty &&
        result.last.range.end == start &&
        _sameParagraphStyle(result.last.style, run.style)) {
      final previous = result.removeLast();
      result.add(
        TextParagraphRunData(
          range: TextRangeData(
            start: previous.range.start,
            length: end - previous.range.start,
          ),
          style: previous.style,
        ),
      );
    } else {
      result.add(TextParagraphRunData(range: range, style: run.style));
    }
    cursor = end;
  }
  return result;
}

/// Applique un style de caractère sur [range] en préservant les morceaux des
/// runs existants hors de la plage :
/// - les runs qui chevauchent la plage sont découpés : la partie gauche
///   `[run.start, range.start)` et la partie droite `[range.end, run.end)`
///   conservent leur style d'origine ;
/// - la plage `[range.start, range.end)` reçoit le nouveau style ;
/// - les runs adjacents de style identique sont fusionnés.
List<TextCharacterRunData> applyCharacterRun({
  required List<TextCharacterRunData> runs,
  required TextRangeData range,
  required TextCharacterStyleData style,
  required int contentLength,
}) {
  final boundedRange = boundedTextRange(
    range.start,
    range.length,
    contentLength,
  );
  final normalized = normalizeCharacterRuns(runs, contentLength);
  if (boundedRange.isEmpty) return normalized;
  final result = <TextCharacterRunData>[];
  for (final run in normalized) {
    final runStart = run.range.start;
    final runEnd = run.range.end;
    if (runEnd <= boundedRange.start || runStart >= boundedRange.end) {
      result.add(run);
      continue;
    }
    if (runStart < boundedRange.start) {
      result.add(
        TextCharacterRunData(
          range: TextRangeData(
            start: runStart,
            length: boundedRange.start - runStart,
          ),
          style: run.style,
        ),
      );
    }
    if (runEnd > boundedRange.end) {
      result.add(
        TextCharacterRunData(
          range: TextRangeData(
            start: boundedRange.end,
            length: runEnd - boundedRange.end,
          ),
          style: run.style,
        ),
      );
    }
  }
  result.add(TextCharacterRunData(range: boundedRange, style: style));
  return normalizeCharacterRuns(result, contentLength);
}

/// Retire les surcharges de caractère qui recouvrent [range] sans toucher aux
/// morceaux hors plage.
List<TextCharacterRunData> clearCharacterRunsInRange({
  required List<TextCharacterRunData> runs,
  required TextRangeData range,
  required int contentLength,
}) {
  final boundedRange = boundedTextRange(
    range.start,
    range.length,
    contentLength,
  );
  final normalized = normalizeCharacterRuns(runs, contentLength);
  if (boundedRange.isEmpty) return normalized;
  final result = <TextCharacterRunData>[];
  for (final run in normalized) {
    final runStart = run.range.start;
    final runEnd = run.range.end;
    if (runEnd <= boundedRange.start || runStart >= boundedRange.end) {
      result.add(run);
      continue;
    }
    if (runStart < boundedRange.start) {
      result.add(
        TextCharacterRunData(
          range: TextRangeData(
            start: runStart,
            length: boundedRange.start - runStart,
          ),
          style: run.style,
        ),
      );
    }
    if (runEnd > boundedRange.end) {
      result.add(
        TextCharacterRunData(
          range: TextRangeData(
            start: boundedRange.end,
            length: runEnd - boundedRange.end,
          ),
          style: run.style,
        ),
      );
    }
  }
  return normalizeCharacterRuns(result, contentLength);
}

/// Applique un style de paragraphe sur [range] avec la même règle de découpe
/// que [applyCharacterRun].
List<TextParagraphRunData> applyParagraphRun({
  required List<TextParagraphRunData> runs,
  required TextRangeData range,
  required TextParagraphStyleData style,
  required int contentLength,
}) {
  final boundedRange = boundedTextRange(
    range.start,
    range.length,
    contentLength,
  );
  final normalized = normalizeParagraphRuns(runs, contentLength);
  if (boundedRange.isEmpty) return normalized;
  final result = <TextParagraphRunData>[];
  for (final run in normalized) {
    final runStart = run.range.start;
    final runEnd = run.range.end;
    if (runEnd <= boundedRange.start || runStart >= boundedRange.end) {
      result.add(run);
      continue;
    }
    if (runStart < boundedRange.start) {
      result.add(
        TextParagraphRunData(
          range: TextRangeData(
            start: runStart,
            length: boundedRange.start - runStart,
          ),
          style: run.style,
        ),
      );
    }
    if (runEnd > boundedRange.end) {
      result.add(
        TextParagraphRunData(
          range: TextRangeData(
            start: boundedRange.end,
            length: runEnd - boundedRange.end,
          ),
          style: run.style,
        ),
      );
    }
  }
  result.add(TextParagraphRunData(range: boundedRange, style: style));
  return normalizeParagraphRuns(result, contentLength);
}

/// Retire les surcharges de paragraphe qui recouvrent [range].
List<TextParagraphRunData> clearParagraphRunsInRange({
  required List<TextParagraphRunData> runs,
  required TextRangeData range,
  required int contentLength,
}) {
  final boundedRange = boundedTextRange(
    range.start,
    range.length,
    contentLength,
  );
  final normalized = normalizeParagraphRuns(runs, contentLength);
  if (boundedRange.isEmpty) return normalized;
  final result = <TextParagraphRunData>[];
  for (final run in normalized) {
    final runStart = run.range.start;
    final runEnd = run.range.end;
    if (runEnd <= boundedRange.start || runStart >= boundedRange.end) {
      result.add(run);
      continue;
    }
    if (runStart < boundedRange.start) {
      result.add(
        TextParagraphRunData(
          range: TextRangeData(
            start: runStart,
            length: boundedRange.start - runStart,
          ),
          style: run.style,
        ),
      );
    }
    if (runEnd > boundedRange.end) {
      result.add(
        TextParagraphRunData(
          range: TextRangeData(
            start: boundedRange.end,
            length: runEnd - boundedRange.end,
          ),
          style: run.style,
        ),
      );
    }
  }
  return normalizeParagraphRuns(result, contentLength);
}

// ---------------------------------------------------------------------------
// Styles de base et utilitaires d'affichage.
// ---------------------------------------------------------------------------

TextCharacterStyleData characterStyleFromTextData(TextData data) =>
    TextCharacterStyleData(
      fontFamily: data.fontFamily,
      fontSize: data.fontSize,
      fontWeight: data.fontWeight,
      italic: data.italic,
      colorArgb: data.colorArgb,
      tracking: data.tracking,
      kerning: data.kerning,
      baselineShift: data.baselineShift,
      horizontalScale: data.horizontalScale,
      verticalScale: data.verticalScale,
      ligatures: data.ligatures,
      underline: data.underline,
      strikethrough: data.strikethrough,
    );

TextParagraphStyleData paragraphStyleFromTextData(TextData data) =>
    TextParagraphStyleData(
      align: data.align,
      lineHeight: data.lineHeight,
      spaceBefore: data.spaceBefore,
      spaceAfter: data.spaceAfter,
      firstLineIndent: data.firstLineIndent,
      startIndent: data.startIndent,
      endIndent: data.endIndent,
      hyphenation: data.hyphenation,
      direction: data.direction,
    );

/// Copie partielle d'un style de paragraphe (le modèle n'expose pas encore
/// `copyWith` sur [TextParagraphStyleData]).
TextParagraphStyleData _copyParagraph(
  TextParagraphStyleData style, {
  String? align,
  double? lineHeight,
  double? spaceBefore,
  double? spaceAfter,
  double? firstLineIndent,
  double? startIndent,
  double? endIndent,
  bool? hyphenation,
  String? direction,
}) => TextParagraphStyleData(
  align: align ?? style.align,
  lineHeight: lineHeight ?? style.lineHeight,
  spaceBefore: spaceBefore ?? style.spaceBefore,
  spaceAfter: spaceAfter ?? style.spaceAfter,
  firstLineIndent: firstLineIndent ?? style.firstLineIndent,
  startIndent: startIndent ?? style.startIndent,
  endIndent: endIndent ?? style.endIndent,
  hyphenation: hyphenation ?? style.hyphenation,
  direction: direction ?? style.direction,
);

String _formatNumber(double value) {
  if (!value.isFinite) return '';
  if (value == value.roundToDouble()) return value.round().toString();
  final fixed = value.toStringAsFixed(2);
  return fixed
      .replaceFirst(RegExp(r'0+$'), '')
      .replaceFirst(RegExp(r'\.$'), '');
}

String _argbHex(int argb) =>
    (argb & 0xFFFFFFFF).toRadixString(16).padLeft(8, '0').toUpperCase();

int? _parseArgb(String raw) {
  var hex = raw.trim();
  if (hex.startsWith('#')) hex = hex.substring(1);
  if (hex.startsWith('0x') || hex.startsWith('0X')) hex = hex.substring(2);
  if (hex.length == 6) hex = 'FF$hex';
  if (hex.length != 8 || !RegExp(r'^[0-9a-fA-F]{8}$').hasMatch(hex)) {
    return null;
  }
  return int.parse(hex, radix: 16);
}

TextCharacterRunData? _characterRunAt(
  List<TextCharacterRunData> runs,
  int position,
) {
  for (final run in runs) {
    if (run.range.start <= position && position < run.range.end) return run;
  }
  return null;
}

TextParagraphRunData? _paragraphRunAt(
  List<TextParagraphRunData> runs,
  int position,
) {
  for (final run in runs) {
    if (run.range.start <= position && position < run.range.end) return run;
  }
  return null;
}

PixelityLayer? _selectedTextLayer(PixelitySession session) {
  final layer = session.selectedLayer;
  if (layer == null || layer.kind != LayerKind.text) return null;
  return layer;
}

// ---------------------------------------------------------------------------
// Widget d'édition des plages riches.
// ---------------------------------------------------------------------------

/// Éditeur de texte riche d'un calque texte sélectionné.
///
/// L'éditeur expose une plage UTF-16 `début / longueur` (bornée au contenu),
/// un raccourci « Tout le texte », les surcharges de caractère et de paragraphe
/// et l'effacement des surcharges. Chaque modification écrit immédiatement
/// dans la session via `updateTextLayer` : l'UI se rafraîchit par le listener
/// de session, comme les autres contrôles de l'outil Texte.
class RichTextControls extends StatefulWidget {
  const RichTextControls({super.key, required this.session});

  final PixelitySession session;

  @override
  State<RichTextControls> createState() => _RichTextControlsState();
}

class _RichTextControlsState extends State<RichTextControls> {
  final TextEditingController _startController = TextEditingController();
  final TextEditingController _lengthController = TextEditingController();

  String? _layerId;
  int _contentLength = 0;
  int _start = 0;
  int _length = 0;
  TextCharacterStyleData _characterStyle = const TextCharacterStyleData();
  TextParagraphStyleData _paragraphStyle = const TextParagraphStyleData();

  PixelitySession get session => widget.session;

  @override
  void initState() {
    super.initState();
    session.addListener(_onSessionChanged);
    _loadForCurrentLayer(notify: false);
  }

  @override
  void didUpdateWidget(covariant RichTextControls oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      oldWidget.session.removeListener(_onSessionChanged);
      widget.session.addListener(_onSessionChanged);
      _loadForCurrentLayer(notify: false);
    }
  }

  @override
  void dispose() {
    session.removeListener(_onSessionChanged);
    _startController.dispose();
    _lengthController.dispose();
    super.dispose();
  }

  void _onSessionChanged() {
    if (!mounted) return;
    final layer = _selectedTextLayer(session);
    final id = layer?.id;
    if (id != _layerId) {
      _loadForCurrentLayer(notify: true);
      return;
    }
    final length = (layer?.text?.content ?? '').length;
    if (length != _contentLength) {
      _contentLength = length;
      _clampRange();
    }
    setState(() {});
  }

  void _loadForCurrentLayer({required bool notify}) {
    final layer = _selectedTextLayer(session);
    final data = layer?.text ?? const TextData();
    _layerId = layer?.id;
    _contentLength = data.content.length;
    _start = 0;
    _length = _contentLength;
    _syncRangeControllers();
    _characterStyle = characterStyleFromTextData(data);
    _paragraphStyle = paragraphStyleFromTextData(data);
    if (notify && mounted) setState(() {});
  }

  void _syncRangeControllers() {
    final startText = '$_start';
    final lengthText = '$_length';
    if (_startController.text != startText) _startController.text = startText;
    if (_lengthController.text != lengthText) {
      _lengthController.text = lengthText;
    }
  }

  void _clampRange() {
    final range = boundedTextRange(_start, _length, _contentLength);
    _start = range.start;
    _length = range.length;
    _syncRangeControllers();
  }

  void _syncDraftFromRange() {
    final layer = _selectedTextLayer(session);
    if (layer == null) return;
    final data = layer.text ?? const TextData();
    final characterRun = _characterRunAt(data.characterRuns, _start);
    _characterStyle = characterRun?.style ?? characterStyleFromTextData(data);
    final paragraphRun = _paragraphRunAt(data.paragraphRuns, _start);
    _paragraphStyle = paragraphRun?.style ?? paragraphStyleFromTextData(data);
  }

  void _onStartChanged(String raw) {
    final parsed = int.tryParse(raw.trim());
    if (parsed == null) return;
    final maxStart = _contentLength;
    final nextStart = parsed.clamp(0, maxStart).toInt();
    var nextLength = _length;
    if (nextStart + nextLength > maxStart) {
      nextLength = maxStart - nextStart;
    }
    setState(() {
      _start = nextStart;
      _length = nextLength;
      if (int.tryParse(_startController.text.trim()) != nextStart) {
        _startController.text = '$nextStart';
      }
      if (int.tryParse(_lengthController.text.trim()) != nextLength) {
        _lengthController.text = '$nextLength';
      }
      _syncDraftFromRange();
    });
  }

  void _onLengthChanged(String raw) {
    final parsed = int.tryParse(raw.trim());
    if (parsed == null) return;
    final maxLength = _contentLength - _start;
    final nextLength = parsed.clamp(0, maxLength).toInt();
    setState(() {
      _length = nextLength;
      if (int.tryParse(_lengthController.text.trim()) != nextLength) {
        _lengthController.text = '$nextLength';
      }
      _syncDraftFromRange();
    });
  }

  void _selectAll() {
    setState(() {
      _start = 0;
      _length = _contentLength;
      _syncRangeControllers();
      _syncDraftFromRange();
    });
  }

  TextRangeData _currentRange(TextData data) =>
      boundedTextRange(_start, _length, data.content.length);

  void _updateCharacter(TextCharacterStyleData next) {
    final layer = _selectedTextLayer(session);
    if (layer == null) return;
    final data = layer.text ?? const TextData();
    final contentLength = data.content.length;
    final range = _currentRange(data);
    if (range.isEmpty) return;
    setState(() => _characterStyle = next);
    session.updateTextLayer(
      layer.id,
      data.copyWith(
        characterRuns: applyCharacterRun(
          runs: data.characterRuns,
          range: range,
          style: next,
          contentLength: contentLength,
        ),
      ),
    );
  }

  void _updateParagraph(TextParagraphStyleData next) {
    final layer = _selectedTextLayer(session);
    if (layer == null) return;
    final data = layer.text ?? const TextData();
    final contentLength = data.content.length;
    final range = _currentRange(data);
    if (range.isEmpty) return;
    setState(() => _paragraphStyle = next);
    session.updateTextLayer(
      layer.id,
      data.copyWith(
        paragraphRuns: applyParagraphRun(
          runs: data.paragraphRuns,
          range: range,
          style: next,
          contentLength: contentLength,
        ),
      ),
    );
  }

  void _removeCharacterRun() {
    final layer = _selectedTextLayer(session);
    if (layer == null) return;
    final data = layer.text ?? const TextData();
    final contentLength = data.content.length;
    final range = _currentRange(data);
    if (range.isEmpty) return;
    setState(() {
      _characterStyle = characterStyleFromTextData(data);
    });
    session.updateTextLayer(
      layer.id,
      data.copyWith(
        characterRuns: clearCharacterRunsInRange(
          runs: data.characterRuns,
          range: range,
          contentLength: contentLength,
        ),
      ),
    );
  }

  void _removeParagraphRun() {
    final layer = _selectedTextLayer(session);
    if (layer == null) return;
    final data = layer.text ?? const TextData();
    final contentLength = data.content.length;
    final range = _currentRange(data);
    if (range.isEmpty) return;
    setState(() {
      _paragraphStyle = paragraphStyleFromTextData(data);
    });
    session.updateTextLayer(
      layer.id,
      data.copyWith(
        paragraphRuns: clearParagraphRunsInRange(
          runs: data.paragraphRuns,
          range: range,
          contentLength: contentLength,
        ),
      ),
    );
  }

  void _clearAllRuns() {
    final layer = _selectedTextLayer(session);
    if (layer == null) return;
    final data = layer.text ?? const TextData();
    setState(() {
      _characterStyle = characterStyleFromTextData(data);
      _paragraphStyle = paragraphStyleFromTextData(data);
    });
    session.updateTextLayer(
      layer.id,
      data.copyWith(characterRuns: const [], paragraphRuns: const []),
    );
  }

  @override
  Widget build(BuildContext context) {
    final layer = _selectedTextLayer(session);
    if (layer == null) {
      return const Padding(
        key: ValueKey('rich-text-no-layer'),
        padding: EdgeInsets.symmetric(vertical: Gaps.l),
        child: Text(
          'Sélectionnez un calque texte pour éditer ses plages.',
          style: TextStyle(
            fontFamily: UiFont.family,
            fontSize: 12,
            color: Pal.textDim,
          ),
        ),
      );
    }
    final colorArgb = _characterStyle.colorArgb;
    return SingleChildScrollView(
      key: const ValueKey('rich-text-scroll'),
      padding: const EdgeInsets.only(bottom: Gaps.m),
      child: Column(
        key: const ValueKey('rich-text-editor'),
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          _sectionTitle('Plage'),
          Row(
            children: [
              Expanded(
                child: _RichField(
                  fieldKey: const ValueKey('rich-text-start'),
                  label: 'Début',
                  value: '$_start',
                  keyboardType: TextInputType.number,
                  onChanged: _onStartChanged,
                ),
              ),
              const SizedBox(width: Gaps.xs),
              Expanded(
                child: _RichField(
                  fieldKey: const ValueKey('rich-text-length'),
                  label: 'Longueur',
                  value: '$_length',
                  keyboardType: TextInputType.number,
                  onChanged: _onLengthChanged,
                ),
              ),
            ],
          ),
          const SizedBox(height: Gaps.xs),
          Row(
            children: [
              Expanded(
                child: _RichActionButton(
                  buttonKey: const ValueKey('rich-text-select-all'),
                  label: 'Tout le texte',
                  icon: Icons.select_all,
                  onTap: _selectAll,
                ),
              ),
              const SizedBox(width: Gaps.xs),
              Expanded(
                child: _RichActionButton(
                  buttonKey: const ValueKey('rich-text-clear-all'),
                  label: 'Tout effacer',
                  icon: Icons.format_clear,
                  onTap: _clearAllRuns,
                ),
              ),
            ],
          ),
          const SizedBox(height: Gaps.xs),
          Text(
            'Sélection $_start–${_start + _length} / $_contentLength',
            key: const ValueKey('rich-text-selection-summary'),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(
              fontFamily: UiFont.family,
              fontSize: 10.5,
              color: Pal.textFaint,
            ),
          ),
          const SizedBox(height: Gaps.s),
          _sectionTitle('Caractère'),
          Wrap(
            spacing: Gaps.xs,
            runSpacing: Gaps.xs,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              _iconToggle(
                toggleKey: const ValueKey('rich-text-bold'),
                icon: Icons.format_bold,
                tooltip: 'Gras',
                selected: _characterStyle.fontWeight >= 600,
                onTap: () => _updateCharacter(
                  _characterStyle.copyWith(
                    fontWeight: _characterStyle.fontWeight >= 600 ? 400 : 700,
                  ),
                ),
              ),
              _iconToggle(
                toggleKey: const ValueKey('rich-text-italic'),
                icon: Icons.format_italic,
                tooltip: 'Italique',
                selected: _characterStyle.italic,
                onTap: () => _updateCharacter(
                  _characterStyle.copyWith(italic: !_characterStyle.italic),
                ),
              ),
              _iconToggle(
                toggleKey: const ValueKey('rich-text-underline'),
                icon: Icons.format_underlined,
                tooltip: 'Souligné',
                selected: _characterStyle.underline,
                onTap: () => _updateCharacter(
                  _characterStyle.copyWith(
                    underline: !_characterStyle.underline,
                  ),
                ),
              ),
              _iconToggle(
                toggleKey: const ValueKey('rich-text-strike'),
                icon: Icons.format_strikethrough,
                tooltip: 'Barré',
                selected: _characterStyle.strikethrough,
                onTap: () => _updateCharacter(
                  _characterStyle.copyWith(
                    strikethrough: !_characterStyle.strikethrough,
                  ),
                ),
              ),
              Tooltip(
                message: 'Ligatures',
                child: ChoicePill(
                  key: const ValueKey('rich-text-ligatures'),
                  label: 'Ligatures',
                  selected: _characterStyle.ligatures,
                  fontSize: 10.5,
                  onSelected: () => _updateCharacter(
                    _characterStyle.copyWith(
                      ligatures: !_characterStyle.ligatures,
                    ),
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: Gaps.xs),
          Row(
            crossAxisAlignment: CrossAxisAlignment.end,
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    _fieldLabel('Police'),
                    const SizedBox(height: 2),
                    Container(
                      height: 30,
                      padding: const EdgeInsets.symmetric(horizontal: 8),
                      decoration: BoxDecoration(
                        color: Colors.white.withValues(alpha: 0.05),
                        borderRadius: BorderRadius.circular(Radii.s),
                        border: Border.all(color: Pal.border),
                      ),
                      child: DropdownButtonHideUnderline(
                        child: DropdownButton<String>(
                          key: const ValueKey('rich-text-font'),
                          value: _characterStyle.fontFamily,
                          isExpanded: true,
                          isDense: true,
                          dropdownColor: Pal.surfaceHigh,
                          style: const TextStyle(
                            fontFamily: UiFont.family,
                            fontSize: 11.5,
                            color: Pal.text,
                          ),
                          items: [
                            for (final family in <String>{
                              if (!textFontFamilies.contains(
                                _characterStyle.fontFamily,
                              ))
                                _characterStyle.fontFamily,
                              ...textFontFamilies,
                            })
                              DropdownMenuItem<String>(
                                value: family,
                                child: Text(
                                  family,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                ),
                              ),
                          ],
                          onChanged: (value) {
                            if (value == null) return;
                            _updateCharacter(
                              _characterStyle.copyWith(fontFamily: value),
                            );
                          },
                        ),
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(width: Gaps.xs),
              SizedBox(
                width: 68,
                child: _RichField(
                  fieldKey: const ValueKey('rich-text-size'),
                  label: 'Corps',
                  value: _formatNumber(_characterStyle.fontSize),
                  keyboardType: const TextInputType.numberWithOptions(
                    decimal: true,
                  ),
                  onChanged: (raw) {
                    final value = double.tryParse(raw.trim());
                    if (value == null || value <= 0) return;
                    _updateCharacter(_characterStyle.copyWith(fontSize: value));
                  },
                ),
              ),
            ],
          ),
          const SizedBox(height: Gaps.xs),
          Wrap(
            spacing: Gaps.xs,
            runSpacing: Gaps.xs,
            children: [
              for (final weight in const [300, 400, 500, 600, 700, 900])
                ChoicePill(
                  key: ValueKey('rich-text-weight-$weight'),
                  label: '$weight',
                  selected: _characterStyle.fontWeight == weight,
                  fontSize: 10.5,
                  onSelected: () => _updateCharacter(
                    _characterStyle.copyWith(fontWeight: weight),
                  ),
                ),
            ],
          ),
          const SizedBox(height: Gaps.xs),
          Row(
            crossAxisAlignment: CrossAxisAlignment.end,
            children: [
              Tooltip(
                message: 'Couleur du caractère',
                child: Material(
                  color: Colors.transparent,
                  borderRadius: BorderRadius.circular(Radii.s),
                  clipBehavior: Clip.antiAlias,
                  child: InkWell(
                    key: const ValueKey('rich-text-color-button'),
                    onTap: () => showColorPicker(
                      context,
                      title: 'Couleur du caractère',
                      initialColor: colorArgb,
                      onChanged: (value) => _updateCharacter(
                        _characterStyle.copyWith(colorArgb: value),
                      ),
                    ),
                    child: Container(
                      width: 34,
                      height: 30,
                      decoration: BoxDecoration(
                        color: Color(colorArgb),
                        borderRadius: BorderRadius.circular(Radii.s),
                        border: Border.all(color: Pal.border),
                      ),
                    ),
                  ),
                ),
              ),
              const SizedBox(width: Gaps.xs),
              Expanded(
                child: _RichField(
                  fieldKey: const ValueKey('rich-text-color-field'),
                  label: 'Couleur ARGB (${hexOf(Color(colorArgb))})',
                  value: _argbHex(colorArgb),
                  onChanged: (raw) {
                    final argb = _parseArgb(raw);
                    if (argb == null) return;
                    _updateCharacter(_characterStyle.copyWith(colorArgb: argb));
                  },
                ),
              ),
            ],
          ),
          const SizedBox(height: Gaps.xs),
          _RichSliderRow(
            label: 'Interlettrage',
            sliderKey: const ValueKey('rich-text-tracking'),
            value: _characterStyle.tracking,
            min: -0.1,
            max: 0.5,
            display: _formatNumber(_characterStyle.tracking),
            onChanged: (value) =>
                _updateCharacter(_characterStyle.copyWith(tracking: value)),
          ),
          _RichSliderRow(
            label: 'Crénage',
            sliderKey: const ValueKey('rich-text-kerning'),
            value: _characterStyle.kerning,
            min: -0.2,
            max: 0.5,
            display: _formatNumber(_characterStyle.kerning),
            onChanged: (value) =>
                _updateCharacter(_characterStyle.copyWith(kerning: value)),
          ),
          _RichSliderRow(
            label: 'Décalage ligne de base',
            sliderKey: const ValueKey('rich-text-baseline-shift'),
            value: _characterStyle.baselineShift
                .clamp(-100.0, 100.0)
                .toDouble(),
            min: -100,
            max: 100,
            display: _formatNumber(_characterStyle.baselineShift),
            onChanged: (value) => _updateCharacter(
              _characterStyle.copyWith(baselineShift: value),
            ),
          ),
          _RichSliderRow(
            label: 'Échelle horizontale',
            sliderKey: const ValueKey('rich-text-horizontal-scale'),
            value: _characterStyle.horizontalScale.clamp(0.5, 2.0).toDouble(),
            min: 0.5,
            max: 2,
            display: _formatNumber(_characterStyle.horizontalScale),
            onChanged: (value) => _updateCharacter(
              _characterStyle.copyWith(horizontalScale: value),
            ),
          ),
          _RichSliderRow(
            label: 'Échelle verticale',
            sliderKey: const ValueKey('rich-text-vertical-scale'),
            value: _characterStyle.verticalScale.clamp(0.5, 2.0).toDouble(),
            min: 0.5,
            max: 2,
            display: _formatNumber(_characterStyle.verticalScale),
            onChanged: (value) => _updateCharacter(
              _characterStyle.copyWith(verticalScale: value),
            ),
          ),
          const SizedBox(height: Gaps.xs),
          _RichActionButton(
            buttonKey: const ValueKey('rich-text-remove-character'),
            label: 'Supprimer le style de caractère sur la plage',
            icon: Icons.format_color_reset,
            onTap: _removeCharacterRun,
          ),
          const SizedBox(height: Gaps.m),
          _sectionTitle('Paragraphe'),
          Wrap(
            spacing: Gaps.xs,
            runSpacing: Gaps.xs,
            children: [
              for (final (value, label, icon) in const [
                ('left', 'Gauche', Icons.format_align_left),
                ('center', 'Centré', Icons.format_align_center),
                ('right', 'Droite', Icons.format_align_right),
                ('justify', 'Justifié', Icons.format_align_justify),
              ])
                _iconToggle(
                  toggleKey: ValueKey('rich-text-align-$value'),
                  icon: icon,
                  tooltip: label,
                  selected: _paragraphStyle.align == value,
                  onTap: () => _updateParagraph(
                    _copyParagraph(_paragraphStyle, align: value),
                  ),
                ),
            ],
          ),
          const SizedBox(height: Gaps.xs),
          Wrap(
            spacing: Gaps.xs,
            runSpacing: Gaps.xs,
            children: [
              for (final (value, label) in const [
                ('ltr', 'LTR'),
                ('rtl', 'RTL'),
              ])
                ChoicePill(
                  key: ValueKey('rich-text-direction-$value'),
                  label: label,
                  selected: _paragraphStyle.direction == value,
                  fontSize: 10.5,
                  onSelected: () => _updateParagraph(
                    _copyParagraph(_paragraphStyle, direction: value),
                  ),
                ),
              Tooltip(
                message: 'Césure',
                child: ChoicePill(
                  key: const ValueKey('rich-text-hyphenation'),
                  label: 'Césure',
                  selected: _paragraphStyle.hyphenation,
                  fontSize: 10.5,
                  onSelected: () => _updateParagraph(
                    _copyParagraph(
                      _paragraphStyle,
                      hyphenation: !_paragraphStyle.hyphenation,
                    ),
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: Gaps.xs),
          _RichSliderRow(
            label: 'Interligne',
            sliderKey: const ValueKey('rich-text-line-height'),
            value: _paragraphStyle.lineHeight.clamp(0.8, 2.4).toDouble(),
            min: 0.8,
            max: 2.4,
            display: _formatNumber(_paragraphStyle.lineHeight),
            onChanged: (value) => _updateParagraph(
              _copyParagraph(_paragraphStyle, lineHeight: value),
            ),
          ),
          Row(
            children: [
              Expanded(
                child: _RichField(
                  fieldKey: const ValueKey('rich-text-space-before'),
                  label: 'Espace avant',
                  value: _formatNumber(_paragraphStyle.spaceBefore),
                  keyboardType: const TextInputType.numberWithOptions(
                    decimal: true,
                    signed: true,
                  ),
                  onChanged: (raw) {
                    final value = double.tryParse(raw.trim());
                    if (value == null) return;
                    _updateParagraph(
                      _copyParagraph(_paragraphStyle, spaceBefore: value),
                    );
                  },
                ),
              ),
              const SizedBox(width: Gaps.xs),
              Expanded(
                child: _RichField(
                  fieldKey: const ValueKey('rich-text-space-after'),
                  label: 'Espace après',
                  value: _formatNumber(_paragraphStyle.spaceAfter),
                  keyboardType: const TextInputType.numberWithOptions(
                    decimal: true,
                    signed: true,
                  ),
                  onChanged: (raw) {
                    final value = double.tryParse(raw.trim());
                    if (value == null) return;
                    _updateParagraph(
                      _copyParagraph(_paragraphStyle, spaceAfter: value),
                    );
                  },
                ),
              ),
            ],
          ),
          const SizedBox(height: Gaps.xs),
          Row(
            children: [
              Expanded(
                child: _RichField(
                  fieldKey: const ValueKey('rich-text-first-line-indent'),
                  label: 'Retrait 1re ligne',
                  value: _formatNumber(_paragraphStyle.firstLineIndent),
                  keyboardType: const TextInputType.numberWithOptions(
                    decimal: true,
                    signed: true,
                  ),
                  onChanged: (raw) {
                    final value = double.tryParse(raw.trim());
                    if (value == null) return;
                    _updateParagraph(
                      _copyParagraph(_paragraphStyle, firstLineIndent: value),
                    );
                  },
                ),
              ),
              const SizedBox(width: Gaps.xs),
              Expanded(
                child: _RichField(
                  fieldKey: const ValueKey('rich-text-start-indent'),
                  label: 'Retrait début',
                  value: _formatNumber(_paragraphStyle.startIndent),
                  keyboardType: const TextInputType.numberWithOptions(
                    decimal: true,
                    signed: true,
                  ),
                  onChanged: (raw) {
                    final value = double.tryParse(raw.trim());
                    if (value == null) return;
                    _updateParagraph(
                      _copyParagraph(_paragraphStyle, startIndent: value),
                    );
                  },
                ),
              ),
            ],
          ),
          const SizedBox(height: Gaps.xs),
          Row(
            children: [
              Expanded(
                child: _RichField(
                  fieldKey: const ValueKey('rich-text-end-indent'),
                  label: 'Retrait fin',
                  value: _formatNumber(_paragraphStyle.endIndent),
                  keyboardType: const TextInputType.numberWithOptions(
                    decimal: true,
                    signed: true,
                  ),
                  onChanged: (raw) {
                    final value = double.tryParse(raw.trim());
                    if (value == null) return;
                    _updateParagraph(
                      _copyParagraph(_paragraphStyle, endIndent: value),
                    );
                  },
                ),
              ),
            ],
          ),
          const SizedBox(height: Gaps.xs),
          _RichActionButton(
            buttonKey: const ValueKey('rich-text-remove-paragraph'),
            label: 'Supprimer le style de paragraphe sur la plage',
            icon: Icons.format_color_reset,
            onTap: _removeParagraphRun,
          ),
        ],
      ),
    );
  }

  Widget _sectionTitle(String text) => Padding(
    padding: const EdgeInsets.only(top: Gaps.xs, bottom: Gaps.xs),
    child: Text(
      text.toUpperCase(),
      style: const TextStyle(
        fontFamily: UiFont.family,
        fontSize: 10,
        fontWeight: FontWeight.w700,
        letterSpacing: 0.7,
        color: Pal.textFaint,
      ),
    ),
  );

  Widget _fieldLabel(String text) => Text(
    text,
    maxLines: 1,
    overflow: TextOverflow.ellipsis,
    style: const TextStyle(
      fontFamily: UiFont.family,
      fontSize: 10.5,
      fontWeight: FontWeight.w500,
      color: Pal.textDim,
    ),
  );

  Widget _iconToggle({
    required Key toggleKey,
    required IconData icon,
    required String tooltip,
    required bool selected,
    required VoidCallback onTap,
  }) {
    return Tooltip(
      message: tooltip,
      child: ChoicePill(
        key: toggleKey,
        label: tooltip,
        selected: selected,
        onSelected: onTap,
        child: Icon(
          icon,
          size: 15,
          color: selected ? Colors.white : Pal.textDim,
        ),
      ),
    );
  }
}

class _RichField extends StatefulWidget {
  const _RichField({
    required this.fieldKey,
    required this.label,
    required this.value,
    required this.onChanged,
    this.keyboardType,
  });

  final Key fieldKey;
  final String label;
  final String value;
  final ValueChanged<String> onChanged;
  final TextInputType? keyboardType;

  @override
  State<_RichField> createState() => _RichFieldState();
}

class _RichFieldState extends State<_RichField> {
  late final TextEditingController _controller;
  final FocusNode _focusNode = FocusNode();

  @override
  void initState() {
    super.initState();
    _controller = TextEditingController(text: widget.value);
    _focusNode.addListener(_onFocusChanged);
  }

  @override
  void didUpdateWidget(covariant _RichField oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.value != oldWidget.value &&
        !_focusNode.hasFocus &&
        _controller.text != widget.value) {
      _controller.text = widget.value;
    }
  }

  @override
  void dispose() {
    _focusNode.removeListener(_onFocusChanged);
    _focusNode.dispose();
    _controller.dispose();
    super.dispose();
  }

  void _onFocusChanged() {
    if (!_focusNode.hasFocus && _controller.text != widget.value && mounted) {
      _controller.text = widget.value;
    }
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          widget.label,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: const TextStyle(
            fontFamily: UiFont.family,
            fontSize: 10.5,
            fontWeight: FontWeight.w500,
            color: Pal.textDim,
          ),
        ),
        const SizedBox(height: 2),
        SizedBox(
          height: 30,
          child: TextField(
            key: widget.fieldKey,
            controller: _controller,
            focusNode: _focusNode,
            keyboardType: widget.keyboardType,
            onChanged: widget.onChanged,
            textInputAction: TextInputAction.done,
            style: const TextStyle(
              fontFamily: UiFont.family,
              fontSize: 11.5,
              color: Pal.text,
              fontFeatures: [FontFeature.tabularFigures()],
            ),
            decoration: InputDecoration(
              isDense: true,
              filled: true,
              fillColor: Colors.white.withValues(alpha: 0.05),
              contentPadding: const EdgeInsets.symmetric(
                horizontal: 8,
                vertical: 6,
              ),
              border: OutlineInputBorder(
                borderRadius: BorderRadius.circular(Radii.s),
                borderSide: const BorderSide(color: Pal.border),
              ),
              enabledBorder: OutlineInputBorder(
                borderRadius: BorderRadius.circular(Radii.s),
                borderSide: const BorderSide(color: Pal.border),
              ),
              focusedBorder: OutlineInputBorder(
                borderRadius: BorderRadius.circular(Radii.s),
                borderSide: const BorderSide(color: Pal.accent),
              ),
            ),
          ),
        ),
      ],
    );
  }
}

class _RichSliderRow extends StatelessWidget {
  const _RichSliderRow({
    required this.label,
    required this.sliderKey,
    required this.value,
    required this.min,
    required this.max,
    required this.display,
    required this.onChanged,
  });

  final String label;
  final Key sliderKey;
  final double value;
  final double min;
  final double max;
  final String display;
  final ValueChanged<double> onChanged;

  @override
  Widget build(BuildContext context) {
    final safeValue = value.clamp(min, max).toDouble();
    return Padding(
      padding: const EdgeInsets.only(top: 2),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            children: [
              Expanded(
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontFamily: UiFont.family,
                    fontSize: 10.5,
                    fontWeight: FontWeight.w500,
                    color: Pal.textDim,
                  ),
                ),
              ),
              const SizedBox(width: Gaps.xs),
              Text(
                display,
                style: const TextStyle(
                  fontFamily: UiFont.family,
                  fontSize: 10.5,
                  fontWeight: FontWeight.w600,
                  color: Pal.text,
                  fontFeatures: [FontFeature.tabularFigures()],
                ),
              ),
            ],
          ),
          SizedBox(
            height: 24,
            child: SliderTheme(
              data: SliderTheme.of(context).copyWith(
                trackHeight: 2.5,
                thumbShape: const RoundSliderThumbShape(
                  enabledThumbRadius: 5.5,
                ),
                overlayShape: const RoundSliderOverlayShape(overlayRadius: 12),
                inactiveTrackColor: Pal.glassBorder,
                activeTrackColor: Colors.white,
                thumbColor: Colors.white,
                overlayColor: Colors.white24,
              ),
              child: Slider(
                key: sliderKey,
                value: safeValue,
                min: min,
                max: max,
                onChanged: onChanged,
                semanticFormatterCallback: (_) => '$label $display',
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _RichActionButton extends StatelessWidget {
  const _RichActionButton({
    required this.buttonKey,
    required this.label,
    required this.icon,
    required this.onTap,
  });

  final Key buttonKey;
  final String label;
  final IconData icon;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Colors.white.withValues(alpha: 0.05),
      borderRadius: BorderRadius.circular(Radii.s),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        key: buttonKey,
        onTap: onTap,
        child: Container(
          constraints: const BoxConstraints(minHeight: 34),
          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 5),
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(Radii.s),
            border: Border.all(color: Pal.border),
          ),
          child: Row(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              Icon(icon, size: 14, color: Pal.textDim),
              const SizedBox(width: 4),
              Flexible(
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontFamily: UiFont.family,
                    fontSize: 10.5,
                    fontWeight: FontWeight.w600,
                    color: Pal.text,
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
