import 'package:material_ui/material_ui.dart';

import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/controls.dart';
import '../../../domain/session.dart';

/// Rend une liste de descripteurs. Ajouter un réglage côté cœur revient à
/// ajouter un descripteur : aucun widget à écrire.
class ControlList extends StatelessWidget {
  const ControlList({
    super.key,
    required this.session,
    required this.ownerId,
    required this.controls,
    this.dense = false,
  });

  final ImaginSession session;
  final String ownerId;
  final List<ControlSpec> controls;
  final bool dense;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final c in controls) _buildControl(context, c),
      ],
    );
  }

  Widget _buildControl(BuildContext context, ControlSpec control) {
    switch (control.kind) {
      case ControlKind.slider:
        final value = session.numberValue(ownerId, control).toDouble();
        return SliderRow(
          label: control.label,
          value: value,
          min: control.min,
          max: control.max,
          step: control.step,
          display: control.format(value),
          defaultValue: control.defaultValue,
          onChanged: (v) => session.setNumber(ownerId, control.id, v),
        );

      case ControlKind.toggle:
        final on = session.numberValue(ownerId, control) > 0;
        return ToggleRow(
          label: control.label,
          hint: control.hint,
          value: on,
          onChanged: (v) => session.setNumber(ownerId, control.id, v ? 1 : 0),
        );

      case ControlKind.choice:
        return ChoiceRow(
          label: control.label,
          options: control.options,
          value: session.choiceValue(ownerId, control),
          onChanged: (v) => session.setChoice(ownerId, control.id, v),
        );

      case ControlKind.color:
        final argb = session.numberValue(ownerId, control).toInt();
        return ColorRow(
          label: control.label,
          color: Color(argb),
          subtitle: 'Toucher pour choisir',
          onTap: () async {
            final picked = await showDialog<int>(
              context: context,
              builder: (context) => _PaletteDialog(initial: argb),
            );
            if (picked != null) session.setNumber(ownerId, control.id, picked);
          },
        );

      case ControlKind.action:
        return ActionRow(
          label: control.label,
          hint: control.hint,
          icon: Icons.play_circle_outline,
          onTap: () => showToast(context, '${control.label} — exécuté par le cœur en M2'),
        );

      case ControlKind.info:
        return Padding(
          padding: const EdgeInsets.all(Gaps.m),
          child: Text(control.label, style: const TextStyle(fontSize: 12, color: Pal.textDim)),
        );
    }
  }
}

class _PaletteDialog extends StatefulWidget {
  const _PaletteDialog({required this.initial});
  final int initial;

  @override
  State<_PaletteDialog> createState() => _PaletteDialogState();
}

class _PaletteDialogState extends State<_PaletteDialog> {
  static const _swatches = [
    Color(0xFF000000), Color(0xFF3A3A3C), Color(0xFF7F7F7F), Color(0xFFFFFFFF),
    Color(0xFFFF5A6E), Color(0xFFFFB020), Color(0xFFF5E663), Color(0xFF7BD88F),
    Color(0xFF2DD4BF), Color(0xFF4FA9FF), Color(0xFF7C5CFF), Color(0xFFD46BFF),
  ];

  Color _current = Colors.white;

  @override
  void initState() {
    super.initState();
    _current = Color(widget.initial);
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Choisir une couleur'),
      content: SizedBox(
        width: 320,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Container(
              height: 54,
              decoration: BoxDecoration(
                color: _current,
                borderRadius: BorderRadius.circular(Radii.s),
                border: Border.all(color: Pal.border),
              ),
            ),
            const SizedBox(height: Gaps.m),
            Wrap(
              spacing: Gaps.s,
              runSpacing: Gaps.s,
              children: [
                for (final c in _swatches)
                  GestureDetector(
                    onTap: () => setState(() => _current = c),
                    child: Container(
                      width: 38,
                      height: 38,
                      decoration: BoxDecoration(
                        color: c,
                        shape: BoxShape.circle,
                        border: Border.all(
                          color: c.toARGB32() == _current.toARGB32() ? Pal.accent : Pal.border,
                          width: c.toARGB32() == _current.toARGB32() ? 2.5 : 1,
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: const Text('Annuler')),
        FilledButton(
          onPressed: () => Navigator.pop(context, _current.toARGB32()),
          child: const Text('Choisir'),
        ),
      ],
    );
  }
}
