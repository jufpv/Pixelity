import 'controls.dart';
import 'session.dart';

/// Presse-papiers de réglages en session (ADJ-14).
///
/// Copie les valeurs courantes d'un réglage appliqué ou d'un brouillon, et les
/// recolle sur un autre propriétaire en respectant les identifiants de
/// contrôles communs. Les contrôles PSD structurés (`psd.*`) sont transportés
/// en plus des contrôles standard, et les clés PSD obsolètes du propriétaire
/// cible sont retirées au collage.
class AdjustmentClipboard {
  AdjustmentClipboard._();

  static AdjustmentSpec? _spec;
  static Map<String, num> _numbers = const {};
  static Map<String, String> _choices = const {};

  static bool get hasData => _spec != null;
  static AdjustmentSpec? get spec => _spec;
  static int get count => _numbers.length + _choices.length;

  static void clear() {
    _spec = null;
    _numbers = const {};
    _choices = const {};
  }

  static void copy(
    PixelitySession session,
    String ownerId,
    AdjustmentSpec spec,
  ) {
    final values = adjustmentValuesOf(session, ownerId, spec);
    _spec = spec;
    _numbers = Map.unmodifiable(values.numbers);
    _choices = Map.unmodifiable(values.choices);
  }

  /// Colle les valeurs compatibles sur [ownerId] et renvoie le nombre de
  /// contrôles écrits.
  static int paste(
    PixelitySession session,
    String ownerId,
    AdjustmentSpec target,
  ) {
    if (_spec == null) return 0;
    var applied = 0;
    final written = <String>{};
    for (final control in target.controls) {
      switch (control.kind) {
        case ControlKind.choice:
          final value = _choices[control.id];
          if (value != null) {
            session.setChoice(ownerId, control.id, value);
            written.add(control.id);
            applied++;
          }
        case ControlKind.slider:
        case ControlKind.toggle:
        case ControlKind.color:
          final value = _numbers[control.id];
          if (value != null) {
            session.setNumber(ownerId, control.id, value);
            written.add(control.id);
            applied++;
          }
        case ControlKind.action:
          break;
      }
    }

    final psdNumbers = <String, num>{};
    for (final entry in _numbers.entries) {
      if (entry.key.startsWith('psd.') && !written.contains(entry.key)) {
        psdNumbers[entry.key] = entry.value;
      }
    }
    final psdChoices = <String, String>{};
    for (final entry in _choices.entries) {
      if (entry.key.startsWith('psd.') && !written.contains(entry.key)) {
        psdChoices[entry.key] = entry.value;
      }
    }
    final clipboardPsdIds = <String>{...psdNumbers.keys, ...psdChoices.keys};
    final currentPsd = _readPsdValues(session, ownerId);
    final remove = <String>[
      for (final id in {...currentPsd.numbers.keys, ...currentPsd.choices.keys})
        if (!clipboardPsdIds.contains(id)) id,
    ];
    if (psdNumbers.isNotEmpty || psdChoices.isNotEmpty || remove.isNotEmpty) {
      session.setControls(
        ownerId,
        numbers: psdNumbers,
        choices: psdChoices,
        remove: remove,
      );
      applied += psdNumbers.length + psdChoices.length;
    }
    return applied;
  }
}

/// Valeurs courantes d'un réglage pour [ownerId], réparties entre contrôles
/// numériques et contrôles de choix.
///
/// Les contrôles standard proviennent du descripteur [spec] ; les contrôles
/// PSD structurés (`psd.*`) explicitement stockés pour [ownerId] sont ajoutés
/// pour que la copie, l'enregistrement en preset et l'application d'un
/// brouillon les conservent tous.
({Map<String, num> numbers, Map<String, String> choices}) adjustmentValuesOf(
  PixelitySession session,
  String ownerId,
  AdjustmentSpec spec,
) {
  final numbers = <String, num>{};
  final choices = <String, String>{};
  for (final control in spec.controls) {
    switch (control.kind) {
      case ControlKind.slider:
      case ControlKind.toggle:
      case ControlKind.color:
        numbers[control.id] = session.numberValue(ownerId, control);
      case ControlKind.choice:
        choices[control.id] = session.choiceValue(ownerId, control);
      case ControlKind.action:
        break;
    }
  }
  final psd = _readPsdValues(session, ownerId);
  numbers.addAll(psd.numbers);
  choices.addAll(psd.choices);
  return (numbers: numbers, choices: choices);
}

const String _missingChoice = '\u0000__pixelity_missing_choice__';

/// Schéma complet des contrôles PSD structurés connus.
///
/// Sert de repli pour les sessions qui n'exposent pas directement leurs
/// dérogations explicites : chaque clé est lue avec une valeur par défaut
/// sentinelle pour ne retenir que les clés réellement présentes.
List<ControlSpec> _buildPsdControlSpecs() {
  ControlSpec number(String id) => ControlSpec(
    id: id,
    label: id,
    kind: ControlKind.slider,
    defaultValue: double.nan,
  );

  final specs = <ControlSpec>[];
  const curveChannels = ['rgb', 'red', 'green', 'blue'];
  for (final channel in curveChannels) {
    for (var index = 0; index < 64; index++) {
      specs
        ..add(number('psd.curves.$channel.$index.x'))
        ..add(number('psd.curves.$channel.$index.y'));
    }
  }
  const levelParams = ['inBlack', 'inWhite', 'gamma', 'outBlack', 'outWhite'];
  for (final channel in curveChannels) {
    for (final param in levelParams) {
      specs.add(number('psd.levels.$channel.$param'));
    }
  }
  const hslBands = [
    'master',
    'reds',
    'yellows',
    'greens',
    'cyans',
    'blues',
    'magentas',
  ];
  const hslComponents = ['hue', 'saturation', 'luminance'];
  for (final band in hslBands) {
    for (final component in hslComponents) {
      specs.add(number('psd.hsl.$band.$component'));
    }
  }
  const rgbChannels = ['red', 'green', 'blue'];
  for (final output in rgbChannels) {
    for (final input in rgbChannels) {
      specs.add(number('psd.mixer.$output.$input'));
    }
  }
  for (final input in rgbChannels) {
    specs.add(number('psd.mixer.gray.$input'));
  }
  specs.add(number('psd.mixer.monochrome'));
  const colorBalanceRanges = ['shadows', 'midtones', 'highlights'];
  const colorBalanceComponents = ['cyanRed', 'magentaGreen', 'yellowBlue'];
  for (final range in colorBalanceRanges) {
    for (final component in colorBalanceComponents) {
      specs.add(number('psd.colorBalance.$range.$component'));
    }
  }
  specs.add(number('psd.colorBalance.preserveLuminosity'));
  const bwRanges = ['red', 'yellow', 'green', 'cyan', 'blue', 'magenta'];
  for (final range in bwRanges) {
    specs.add(number('psd.bw.$range'));
  }
  return specs;
}

final List<ControlSpec> _allPsdControls = List.unmodifiable(
  _buildPsdControlSpecs(),
);

/// Lit les dérogations `psd.*` explicites de [ownerId].
///
/// Trois sources sont essayées dans l'ordre :
/// 1. [ControlEntrySource] (doubles de test, implémentations exposant leurs
///    entrées) pour transporter numériques et choix sans schéma figé ;
/// 2. l'instantané public `snapshot.controls` quand la session en expose un
///    (`FfiSession`), avec la même couverture numériques/choix ;
/// 3. le schéma PSD connu lu via `numberValue`/`choiceValue`, pour les
///    sessions qui n'exposent que le contrat de base.
({Map<String, num> numbers, Map<String, String> choices}) _readPsdValues(
  PixelitySession session,
  String ownerId,
) {
  if (session is ControlEntrySource) {
    final source = session as ControlEntrySource;
    return _psdValuesFromEntries(
      source
          .controlEntriesOf(ownerId)
          .where(
            (entry) =>
                entry.ownerId == ownerId && entry.controlId.startsWith('psd.'),
          ),
    );
  }
  final snapshotEntries = _snapshotControlEntries(session, ownerId);
  if (snapshotEntries != null) {
    return _psdValuesFromEntries(snapshotEntries);
  }

  final numbers = <String, num>{};
  final choices = <String, String>{};
  for (final control in _allPsdControls) {
    if (control.kind == ControlKind.choice) {
      final probe = ControlSpec(
        id: control.id,
        label: control.label,
        kind: ControlKind.choice,
        defaultChoice: _missingChoice,
      );
      final value = session.choiceValue(ownerId, probe);
      if (value != _missingChoice) choices[control.id] = value;
    } else {
      final value = session.numberValue(ownerId, control).toDouble();
      if (!value.isNaN) numbers[control.id] = value;
    }
  }
  return (numbers: numbers, choices: choices);
}

({Map<String, num> numbers, Map<String, String> choices}) _psdValuesFromEntries(
  Iterable<ControlEntryValue> entries,
) {
  final numbers = <String, num>{};
  final choices = <String, String>{};
  for (final entry in entries) {
    if (!entry.controlId.startsWith('psd.')) continue;
    final number = entry.number;
    if (number != null) numbers[entry.controlId] = number;
    final choice = entry.choice;
    if (choice != null) choices[entry.controlId] = choice;
  }
  return (numbers: numbers, choices: choices);
}

/// Lecture structurelle de `snapshot.controls` pour les sessions qui exposent
/// un instantané public sans que le contrat [PixelitySession] en dépende.
Iterable<ControlEntryValue>? _snapshotControlEntries(
  PixelitySession session,
  String ownerId,
) {
  try {
    // ignore: avoid_dynamic_calls
    final dynamic snapshot = (session as dynamic).snapshot;
    // ignore: avoid_dynamic_calls
    final dynamic controls = snapshot.controls;
    if (controls is! Iterable) return null;
    final entries = <ControlEntryValue>[];
    for (final dynamic raw in controls) {
      // ignore: avoid_dynamic_calls
      final dynamic owner = raw.ownerId;
      if (owner != ownerId) continue;
      // ignore: avoid_dynamic_calls
      final dynamic controlId = raw.controlId;
      if (controlId is! String) continue;
      // ignore: avoid_dynamic_calls
      final dynamic number = raw.number;
      // ignore: avoid_dynamic_calls
      final dynamic choice = raw.choice;
      entries.add(
        ControlEntryValue(
          ownerId: ownerId,
          controlId: controlId,
          number: number is num ? number : null,
          choice: choice is String ? choice : null,
        ),
      );
    }
    return entries;
  } on NoSuchMethodError {
    return null;
  } on TypeError {
    return null;
  }
}
