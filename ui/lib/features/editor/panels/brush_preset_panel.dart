import 'package:material_ui/material_ui.dart';

import '../../../core/choice_pill.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart' as catalog;
import '../../../domain/models.dart';
import '../../../domain/session.dart';
import 'control_list.dart';

/// Contenu du panneau de l'outil Pinceau : pinceaux préconfigurés, gestion,
/// puis personnalisation des réglages du pinceau actif.
class BrushPresetPanel extends StatefulWidget {
  const BrushPresetPanel({super.key, required this.session});

  final ImaginSession session;

  @override
  State<BrushPresetPanel> createState() => _BrushPresetPanelState();
}

class _BrushPresetPanelState extends State<BrushPresetPanel> {
  String _family = 'Tous';

  static const String _owner = 'tool:brush';

  ToolSpec get _brushTool =>
      catalog.tools.firstWhere((tool) => tool.id == 'brush');

  double _value(String controlId) {
    final control = _brushTool.options.firstWhere((c) => c.id == controlId);
    return widget.session.numberValue(_owner, control).toDouble();
  }

  bool _matches(BrushSpec brush) {
    bool close(String id, double expected) =>
        (_value(id) - expected).abs() < 0.001;
    return close('size', brush.size) &&
        close('hardness', brush.hardness) &&
        close('opacity', brush.opacity) &&
        close('flow', brush.flow) &&
        close('spacing', brush.spacing);
  }

  void _applyPreset(BrushSpec brush) {
    widget.session.setNumber(_owner, 'size', brush.size);
    widget.session.setNumber(_owner, 'hardness', brush.hardness);
    widget.session.setNumber(_owner, 'opacity', brush.opacity);
    widget.session.setNumber(_owner, 'flow', brush.flow);
    widget.session.setNumber(_owner, 'spacing', brush.spacing);
  }

  @override
  Widget build(BuildContext context) {
    final families = ['Tous', ...catalog.brushFamilies];
    final brushes = catalog.brushes
        .where((b) => _family == 'Tous' || b.family == _family)
        .toList();
    final activePreset = catalog.brushes
        .where(_matches)
        .map((b) => b.name)
        .firstOrNull;

    return ListView(
      key: const ValueKey('brush-preset-list'),
      padding: const EdgeInsets.only(bottom: Gaps.l),
      children: [
        ChoicePillScroller(
          options: families,
          value: _family,
          fontSize: 10.5,
          height: 30,
          onChanged: (f) => setState(() => _family = f),
        ),
        const SizedBox(height: Gaps.s),
        for (final brush in brushes)
          _BrushTile(
            key: ValueKey('brush-preset-${brush.name}'),
            brush: brush,
            selected: activePreset == brush.name,
            onTap: () => _applyPreset(brush),
          ),
        const Padding(
          padding: EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, 0),
          child: Text(
            'Sélectionnez un pinceau prédéfini, puis ajustez ses réglages '
            'ci-dessous pour le personnaliser.',
            style: TextStyle(fontSize: 10.5, color: Pal.textFaint, height: 1.3),
          ),
        ),
        const SectionTitle('Gestion'),
        ActionRow(
          label: 'Créer un pinceau',
          icon: Icons.add,
          hint: 'À partir des réglages courants',
          onTap: () => showToast(context, 'Création de pinceau — V1'),
        ),
        ActionRow(
          label: 'Importer un pinceau (.imgnbrush)',
          icon: Icons.file_open_outlined,
          onTap: () => showToast(context, 'Import de pinceau — V1'),
        ),
        const SectionTitle(
          'Personnaliser le pinceau',
          key: ValueKey('brush-customize-title'),
        ),
        ControlList(
          key: const ValueKey('brush-customize'),
          session: widget.session,
          ownerId: _owner,
          controls: _brushTool.options,
        ),
      ],
    );
  }
}

class _BrushTile extends StatelessWidget {
  const _BrushTile({
    super.key,
    required this.brush,
    required this.selected,
    required this.onTap,
  });

  final BrushSpec brush;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      onTap: onTap,
      child: Container(
        margin: const EdgeInsets.symmetric(horizontal: Gaps.m, vertical: 2),
        padding: const EdgeInsets.all(7),
        decoration: BoxDecoration(
          color: selected ? Pal.accentSoft : Colors.transparent,
          borderRadius: BorderRadius.circular(Radii.s),
          border: Border.all(
            color: selected ? Pal.accent.withValues(alpha: 0.5) : Pal.border,
          ),
        ),
        child: Row(
          children: [
            SizedBox(
              width: 58,
              height: 28,
              child: CustomPaint(painter: _StrokePainter(brush)),
            ),
            const SizedBox(width: Gaps.s),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(
                    brush.name,
                    style: const TextStyle(
                      fontSize: 12,
                      fontWeight: FontWeight.w500,
                    ),
                  ),
                  Text(
                    brush.family,
                    style: const TextStyle(fontSize: 10, color: Pal.textFaint),
                  ),
                ],
              ),
            ),
            Text(
              brush.size.round().toString(),
              style: const TextStyle(
                fontSize: 10,
                color: Pal.textFaint,
                fontFeatures: [FontFeature.tabularFigures()],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _StrokePainter extends CustomPainter {
  _StrokePainter(this.brush);
  final BrushSpec brush;

  @override
  void paint(Canvas canvas, Size size) {
    final y = size.height / 2;
    final paint = Paint()
      ..strokeCap = StrokeCap.round
      ..strokeWidth = (brush.size / 6).clamp(2.0, 18.0)
      ..color = Pal.text.withValues(alpha: 0.35 + brush.opacity * 0.5);
    for (var i = 0; i < 3; i++) {
      final path = Path()
        ..moveTo(2, y)
        ..quadraticBezierTo(size.width * 0.35, y - 7 + i * 3, size.width * 0.65, y + 4 - i * 2)
        ..quadraticBezierTo(size.width * 0.85, y + 10 - i * 4, size.width - 2, y - 3 + i * 2);
      canvas.drawPath(path, paint..strokeWidth = (paint.strokeWidth * 0.9).clamp(1.0, 18.0));
    }
  }

  @override
  bool shouldRepaint(_StrokePainter old) => old.brush.name != brush.name;
}
