import 'controls.dart';
import 'session.dart';

/// Presse-papiers de réglages en session (ADJ-14).
///
/// Copie les valeurs courantes d'un réglage appliqué ou d'un brouillon, et les
/// recolle sur un autre propriétaire en respectant les identifiants de
/// contrôles communs.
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

  static void copy(PixelitySession session, String ownerId, AdjustmentSpec spec) {
    final values = adjustmentValuesOf(session, ownerId, spec);
    _spec = spec;
    _numbers = Map.unmodifiable(values.numbers);
    _choices = Map.unmodifiable(values.choices);
  }

  /// Colle les valeurs compatibles sur [ownerId] et renvoie le nombre de
  /// contrôles écrits.
  static int paste(PixelitySession session, String ownerId, AdjustmentSpec target) {
    if (_spec == null) return 0;
    var applied = 0;
    for (final control in target.controls) {
      switch (control.kind) {
        case ControlKind.choice:
          final value = _choices[control.id];
          if (value != null) {
            session.setChoice(ownerId, control.id, value);
            applied++;
          }
        case ControlKind.slider:
        case ControlKind.toggle:
        case ControlKind.color:
          final value = _numbers[control.id];
          if (value != null) {
            session.setNumber(ownerId, control.id, value);
            applied++;
          }
        case ControlKind.action:
          break;
      }
    }
    return applied;
  }
}

/// Valeurs courantes d'un réglage pour [ownerId], réparties entre contrôles
/// numériques et contrôles de choix.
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
  return (numbers: numbers, choices: choices);
}
