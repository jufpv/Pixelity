import 'package:material_ui/material_ui.dart';

import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart' as catalog;
import '../../../domain/controls.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';
import 'control_list.dart';

class LibraryPanel extends StatefulWidget {
  const LibraryPanel({super.key, required this.session, this.onClose});

  final ImaginSession session;
  final VoidCallback? onClose;

  @override
  State<LibraryPanel> createState() => _LibraryPanelState();
}

class _LibraryPanelState extends State<LibraryPanel> {
  int _tab = 0;
  String _family = 'Tous';
  String _brush = 'Douce ronde';

  static final List<ControlSpec> _brushControls = [
    sld('size', 'Taille', 1, 500, 40, unit: 'px'),
    sld('hardness', 'Dureté', 0, 1, 0.7, unit: '%'),
    sld('opacity', 'Opacité', 0, 1, 1, unit: '%'),
    sld('flow', 'Flux', 0, 1, 0.8, unit: '%'),
    sld('spacing', 'Espacement', 0.01, 1, 0.08, unit: '%'),
    sld('angle', 'Angle', 0, 360, 0, unit: '°'),
    sld('scatter', 'Dispersion', 0, 1, 0, unit: '%'),
    sld('wet', 'Humidité', 0, 1, 0, unit: '%'),
    cho('tip', 'Pointe', ['Ronde', 'Carrée', 'Biseautée', 'Custom']),
    tog('pressure', 'Sensibilité à la pression', value: true),
  ];

  BrushSpec get _selectedBrush =>
      catalog.brushes.firstWhere((b) => b.name == _brush, orElse: () => catalog.brushes.first);

  @override
  Widget build(BuildContext context) {
    final families = ['Tous', ...catalog.brushFamilies];
    final brushes = catalog.brushes.where((b) => _family == 'Tous' || b.family == _family).toList();

    return Column(
      children: [
        PanelHeader(
          title: 'Bibliothèque',
          subtitle: _tab == 0 ? '${catalog.brushes.length} pinceaux · ${_selectedBrush.family}' : '${catalog.shapes.length} formes',
          onClose: widget.onClose,
        ),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
          child: Row(
            children: [
              _TabChip(label: 'Pinceaux', icon: Icons.brush, active: _tab == 0, onTap: () => setState(() => _tab = 0)),
              const SizedBox(width: Gaps.xs),
              _TabChip(label: 'Formes', icon: Icons.category_outlined, active: _tab == 1, onTap: () => setState(() => _tab = 1)),
            ],
          ),
        ),
        const Divider(height: Gaps.l),
        Expanded(
          child: _tab == 0
              ? ListView(
                  padding: const EdgeInsets.only(bottom: Gaps.xl),
                  children: [
                    SizedBox(
                      height: 30,
                      child: ListView.separated(
                        scrollDirection: Axis.horizontal,
                        padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                        itemCount: families.length,
                        separatorBuilder: (_, _) => const SizedBox(width: Gaps.xs),
                        itemBuilder: (context, i) {
                          final f = families[i];
                          final active = f == _family;
                          return ChoiceChip(
                            label: Text(f),
                            selected: active,
                            onSelected: (_) => setState(() => _family = f),
                            showCheckmark: false,
                            labelStyle: TextStyle(fontFamily: UiFont.family, fontSize: 10.5, color: active ? Colors.white : Pal.textDim),
                            backgroundColor: Pal.surfaceAlt,
                            selectedColor: Pal.accent,
                            side: BorderSide(color: active ? Pal.accent : Pal.border),
                            shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.pill)),
                            visualDensity: VisualDensity.compact,
                            materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
                          );
                        },
                      ),
                    ),
                    const SizedBox(height: Gaps.s),
                    for (final b in brushes)
                      _BrushTile(
                        brush: b,
                        selected: b.name == _brush,
                        onTap: () => setState(() => _brush = b.name),
                      ),
                    const SectionTitle('Réglages du pinceau'),
                    ControlList(session: widget.session, ownerId: 'brush:$_brush', controls: _brushControls),
                    const SectionTitle('Gestion'),
                    ActionRow(label: 'Créer un pinceau', icon: Icons.add, hint: 'À partir des réglages courants', onTap: () {}),
                    ActionRow(label: 'Importer un pinceau (.imgnbrush)', icon: Icons.file_open_outlined, onTap: () {}),
                  ],
                )
              : GridView.builder(
                  padding: const EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, Gaps.xl),
                  gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(
                    maxCrossAxisExtent: 98,
                    mainAxisSpacing: Gaps.s,
                    crossAxisSpacing: Gaps.s,
                    childAspectRatio: 0.92,
                  ),
                  itemCount: catalog.shapes.length,
                  itemBuilder: (context, i) {
                    final s = catalog.shapes[i];
                    return Material(
                      color: Pal.surfaceAlt,
                      borderRadius: BorderRadius.circular(Radii.m),
                      child: InkWell(
                        onTap: () {
                          widget.session.pushHistory('Forme — ${s.name}', Icons.category_outlined);
                          showToast(context, 'Forme « ${s.name} » insérée au centre');
                        },
                        borderRadius: BorderRadius.circular(Radii.m),
                        child: Container(
                          decoration: BoxDecoration(
                            borderRadius: BorderRadius.circular(Radii.m),
                            border: Border.all(color: Pal.border),
                          ),
                          child: Column(
                            mainAxisAlignment: MainAxisAlignment.center,
                            children: [
                              Icon(s.icon, size: 24, color: Pal.textDim),
                              const SizedBox(height: 6),
                              Text(
                                s.name,
                                style: const TextStyle(fontSize: 9.5, color: Pal.textDim),
                                textAlign: TextAlign.center,
                                maxLines: 2,
                                overflow: TextOverflow.ellipsis,
                              ),
                            ],
                          ),
                        ),
                      ),
                    );
                  },
                ),
        ),
      ],
    );
  }
}

class _TabChip extends StatelessWidget {
  const _TabChip({required this.label, required this.icon, required this.active, required this.onTap});

  final String label;
  final IconData icon;
  final bool active;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Expanded(
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(Radii.s),
        child: Container(
          padding: const EdgeInsets.symmetric(vertical: 7),
          decoration: BoxDecoration(
            color: active ? Pal.accentSoft : Pal.surfaceAlt,
            borderRadius: BorderRadius.circular(Radii.s),
            border: Border.all(color: active ? Pal.accent : Pal.border),
          ),
          child: Row(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              Icon(icon, size: 14, color: active ? Pal.accent : Pal.textDim),
              const SizedBox(width: 6),
              Text(label, style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w600, color: active ? Pal.text : Pal.textDim)),
            ],
          ),
        ),
      ),
    );
  }
}

class _BrushTile extends StatelessWidget {
  const _BrushTile({required this.brush, required this.selected, required this.onTap});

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
          border: Border.all(color: selected ? Pal.accent.withValues(alpha: 0.5) : Pal.border),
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
                  Text(brush.name, style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w500)),
                  Text(brush.family, style: const TextStyle(fontSize: 10, color: Pal.textFaint)),
                ],
              ),
            ),
            Text(
              brush.size.round().toString(),
              style: const TextStyle(fontSize: 10, color: Pal.textFaint, fontFeatures: [FontFeature.tabularFigures()]),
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
