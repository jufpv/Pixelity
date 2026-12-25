/// Descripteurs de contrôles : la même définition pilote l'UI Flutter,
/// la persistance et, plus tard, la génération des panneaux depuis Rust.
library;

import 'package:material_ui/material_ui.dart';

enum ControlKind { slider, toggle, choice, color, action }

class ControlSpec {
  const ControlSpec({
    required this.id,
    required this.label,
    required this.kind,
    this.min = 0,
    this.max = 1,
    this.step = 0.01,
    this.defaultValue = 0,
    this.unit,
    this.options = const [],
    this.optionIcons = const {},
    this.iconOnlyOptions = const {},
    this.defaultChoice = '',
    this.icon,
    this.iconOnly = false,
    this.hideLabel = false,
    this.hint,
  });

  final String id;
  final String label;
  final ControlKind kind;
  final double min;
  final double max;
  final double step;
  final double defaultValue;
  final String? unit;
  final List<String> options;

  /// Icônes illustrant les choix d'un contrôle `choice` (option → icône).
  final Map<String, IconData> optionIcons;

  /// Options affichées avec leur seule icône (sans texte visible).
  final Set<String> iconOnlyOptions;
  final String defaultChoice;

  /// Icône d'un contrôle d'action, et affichage icône seule si demandé.
  final IconData? icon;
  final bool iconOnly;

  /// Masque le libellé du contrôle (par exemple « Mode » pour la Sélection).
  final bool hideLabel;
  final String? hint;

  String format(num v) => _fmt(v);

  String _fmt(num v) {
    if (unit == '%') {
      final pct = (v * 100);
      return '${pct.toStringAsFixed(pct.abs() >= 10 || pct == pct.roundToDouble() ? 0 : 1)} %';
    }
    if (step >= 1) return '${v.round()}${unit != null ? ' $unit' : ''}';
    final digits = step >= 0.1 ? 1 : 2;
    return '${v.toStringAsFixed(digits)}${unit != null ? ' $unit' : ''}';
  }
}

/// Retourne le premier descripteur d'identifiant [id] dans [controls].
ControlSpec? controlById(Iterable<ControlSpec> controls, String id) {
  for (final control in controls) {
    if (control.id == id) return control;
  }
  return null;
}

ControlSpec sld(
  String id,
  String label,
  double min,
  double max,
  double value, {
  double? step,
  String? unit,
  String? hint,
}) =>
    ControlSpec(
      id: id,
      label: label,
      kind: ControlKind.slider,
      min: min,
      max: max,
      defaultValue: value,
      step: step ?? ((max - min) / 100),
      unit: unit,
      hint: hint,
    );

ControlSpec tog(String id, String label, {bool value = false, String? hint}) => ControlSpec(
      id: id,
      label: label,
      kind: ControlKind.toggle,
      defaultValue: value ? 1 : 0,
      hint: hint,
    );

class AdjustmentSpec {
  const AdjustmentSpec({
    required this.id,
    required this.name,
    required this.category,
    required this.controls,
    this.summary = '',
  });

  final String id;
  final String name;
  final String category;
  final List<ControlSpec> controls;
  final String summary;
}

class EffectSpec {
  const EffectSpec({
    required this.id,
    required this.name,
    required this.category,
    required this.controls,
  });

  final String id;
  final String name;
  final String category;
  final List<ControlSpec> controls;
}

/// Valeur explicite d'un contrôle dérogatoire exposée par une session.
class ControlEntryValue {
  const ControlEntryValue({
    required this.ownerId,
    required this.controlId,
    this.number,
    this.choice,
  });

  final String ownerId;
  final String controlId;
  final num? number;
  final String? choice;
}

/// Capacité optionnelle d'une session à lister ses dérogations explicites.
///
/// Permet au presse-papiers de réglages de transporter les contrôles
/// structurés `psd.*` sans dépendre du stockage interne de la session.
abstract interface class ControlEntrySource {
  Iterable<ControlEntryValue> controlEntriesOf(String ownerId);
}
