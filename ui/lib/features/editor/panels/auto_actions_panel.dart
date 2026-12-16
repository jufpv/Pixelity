import 'package:material_ui/material_ui.dart';

import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/session.dart';

/// Panneau minimal des actions automatiques classiques M8 (AIM-01/02/03/05).
class AutoActionsPanel extends StatefulWidget {
  const AutoActionsPanel({super.key, required this.session, this.onClose});

  final ImaginSession session;
  final VoidCallback? onClose;

  @override
  State<AutoActionsPanel> createState() => _AutoActionsPanelState();
}

class _AutoActionsPanelState extends State<AutoActionsPanel> {
  double _enhanceStrength = 0.7;
  bool _preserveTone = true;

  double _backgroundTolerance = 0.1;
  bool _edgeRefine = true;
  double _feather = 1;
  bool _sampleAll = false;

  bool _detectAngle = true;
  double _manualAngle = 0;
  bool _autoCrop = true;
  String _ratio = 'Libre';

  String _factorLabel = '×2';
  bool _denoise = true;
  bool _face = true;
  String _engine = 'Local (recommandé)';
  bool _busy = false;

  static const Map<String, double> _factors = {
    '×1,5': 1.5,
    '×2': 2.0,
    '×3': 3.0,
    '×4': 4.0,
  };

  static const List<String> _ratios = [
    'Libre',
    'Original',
    '1:1',
    '4:3',
    '3:2',
    '16:9',
    '9:16',
  ];

  Future<void> _run(Future<bool> Function() action, String success) async {
    if (_busy) return;
    setState(() => _busy = true);
    final ok = await action();
    if (!mounted) return;
    setState(() => _busy = false);
    showToast(
      context,
      ok ? success : (widget.session.lastErrorMessage ?? 'Action refusée'),
    );
  }

  Widget _actionButton(
    Key key,
    String label,
    IconData icon,
    VoidCallback onPressed,
  ) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.s),
      child: SizedBox(
        width: double.infinity,
        child: FilledButton.icon(
          key: key,
          onPressed: _busy ? null : onPressed,
          icon: Icon(icon, size: 17),
          label: Text(label),
          style: FilledButton.styleFrom(
            minimumSize: const Size.fromHeight(48),
            backgroundColor: Pal.accent,
            foregroundColor: Colors.white,
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final session = widget.session;
    final selected = session.selectedLayer;
    final doc = session.document;

    return Column(
      key: const ValueKey('auto-actions-panel'),
      children: [
        PanelHeader(
          title: 'Actions automatiques',
          subtitle: 'Traitements classiques locaux · déterministes',
          onClose: widget.onClose,
        ),
        if (_busy) const LinearProgressIndicator(minHeight: 2),
        const Divider(height: 1),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.only(bottom: Gaps.xl),
            children: [
              const SectionTitle('Amélioration automatique'),
              SliderRow(
                key: const ValueKey('auto-enhance-strength'),
                label: 'Intensité',
                value: _enhanceStrength,
                min: 0,
                max: 1,
                step: 0.01,
                display: '${(_enhanceStrength * 100).round()} %',
                defaultValue: 0.7,
                onChanged: (v) => setState(() => _enhanceStrength = v),
              ),
              ToggleRow(
                key: const ValueKey('auto-enhance-preserve-tone'),
                label: 'Préserver les tons',
                hint: 'Limite l\'écrêtage des hautes lumières et des ombres',
                value: _preserveTone,
                onChanged: (v) => setState(() => _preserveTone = v),
              ),
              _actionButton(
                const ValueKey('auto-enhance-run'),
                'Améliorer automatiquement',
                Icons.auto_awesome,
                () => _run(
                  () => session.autoEnhance(
                    strength: _enhanceStrength,
                    preserveTone: _preserveTone,
                  ),
                  'Amélioration automatique appliquée',
                ),
              ),
              const Divider(height: 1),
              const SectionTitle('Suppression de fond'),
              Padding(
                padding: const EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, Gaps.xs),
                child: Text(
                  selected == null
                      ? 'Aucun calque sélectionné'
                      : 'Calque cible : ${selected.name}',
                  style: const TextStyle(fontSize: 11.5, color: Pal.textDim),
                ),
              ),
              SliderRow(
                key: const ValueKey('remove-background-tolerance'),
                label: 'Tolérance',
                value: _backgroundTolerance,
                min: 0.02,
                max: 0.4,
                step: 0.01,
                display: _backgroundTolerance.toStringAsFixed(2),
                defaultValue: 0.1,
                onChanged: (v) => setState(() => _backgroundTolerance = v),
              ),
              SliderRow(
                key: const ValueKey('remove-background-feather'),
                label: 'Adoucir le masque',
                value: _feather,
                min: 0,
                max: 4,
                step: 0.1,
                display: '${_feather.toStringAsFixed(1)} px',
                defaultValue: 1,
                onChanged: (v) => setState(() => _feather = v),
              ),
              ToggleRow(
                key: const ValueKey('remove-background-edge-refine'),
                label: 'Raffiner les bords',
                value: _edgeRefine,
                onChanged: (v) => setState(() => _edgeRefine = v),
              ),
              ToggleRow(
                key: const ValueKey('remove-background-sample-all'),
                label: 'Analyser le composite visible',
                value: _sampleAll,
                onChanged: (v) => setState(() => _sampleAll = v),
              ),
              _actionButton(
                const ValueKey('remove-background-run'),
                'Supprimer le fond',
                Icons.masks_outlined,
                () => _run(
                  () => session.removeBackground(
                    tolerance: _backgroundTolerance,
                    edgeRefine: _edgeRefine,
                    feather: _feather,
                    sampleAll: _sampleAll,
                  ),
                  'Fond supprimé — masque éditable',
                ),
              ),
              const Divider(height: 1),
              const SectionTitle('Recadrage et redressement'),
              ToggleRow(
                key: const ValueKey('auto-crop-detect-angle'),
                label: 'Détecter l\'horizon',
                value: _detectAngle,
                onChanged: (v) => setState(() => _detectAngle = v),
              ),
              if (!_detectAngle)
                SliderRow(
                  key: const ValueKey('auto-crop-manual-angle'),
                  label: 'Angle',
                  value: _manualAngle,
                  min: -45,
                  max: 45,
                  step: 0.5,
                  display: '${_manualAngle.toStringAsFixed(1)}°',
                  defaultValue: 0,
                  onChanged: (v) => setState(() => _manualAngle = v),
                ),
              ToggleRow(
                key: const ValueKey('auto-crop-trim'),
                label: 'Rogner les bords uniformes',
                value: _autoCrop,
                onChanged: (v) => setState(() => _autoCrop = v),
              ),
              ChoiceRow(
                key: const ValueKey('auto-crop-ratio'),
                label: 'Proportions',
                options: _ratios,
                value: _ratio,
                onChanged: (v) => setState(() => _ratio = v),
              ),
              _actionButton(
                const ValueKey('auto-crop-run'),
                'Recadrer automatiquement',
                Icons.crop,
                () => _run(
                  () => session.autoCrop(
                    angleDegrees: _detectAngle ? null : _manualAngle,
                    autoCrop: _autoCrop,
                    ratio: _ratio,
                  ),
                  'Recadrage automatique appliqué',
                ),
              ),
              const Divider(height: 1),
              const SectionTitle('Super-résolution'),
              ChoiceRow(
                key: const ValueKey('super-resolution-factor'),
                label: 'Facteur',
                options: _factors.keys.toList(growable: false),
                value: _factorLabel,
                onChanged: (v) => setState(() => _factorLabel = v),
              ),
              ToggleRow(
                key: const ValueKey('super-resolution-denoise'),
                label: 'Réduire le bruit',
                value: _denoise,
                onChanged: (v) => setState(() => _denoise = v),
              ),
              ToggleRow(
                key: const ValueKey('super-resolution-face'),
                label: 'Améliorer les visages',
                hint: 'Sans effet en M8 (compatibilité M11)',
                value: _face,
                onChanged: (v) => setState(() => _face = v),
              ),
              ChoiceRow(
                key: const ValueKey('super-resolution-engine'),
                label: 'Moteur',
                options: const ['Local (recommandé)', 'Serveur'],
                value: _engine,
                onChanged: (v) => setState(() => _engine = v),
              ),
              if (doc != null)
                Padding(
                  padding: const EdgeInsets.fromLTRB(
                    Gaps.m,
                    0,
                    Gaps.m,
                    Gaps.xs,
                  ),
                  child: Text(
                    'Taille actuelle : ${doc.sizeLabel}',
                    style: const TextStyle(fontSize: 11.5, color: Pal.textDim),
                  ),
                ),
              _actionButton(
                const ValueKey('super-resolution-run'),
                'Super-résolution…',
                Icons.zoom_in,
                () => _run(
                  () => session.superResolution(
                    factor: _factors[_factorLabel] ?? 2,
                    denoise: _denoise,
                    face: _face,
                    engine: _engine,
                  ),
                  'Super-résolution appliquée',
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }
}
