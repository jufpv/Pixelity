import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/models.dart';

Future<NewDocumentSpec?> showNewDocumentSheet(BuildContext context) {
  return showModalBottomSheet<NewDocumentSpec>(
    context: context,
    isScrollControlled: true,
    backgroundColor: Pal.surface,
    builder: (_) => const FractionallySizedBox(heightFactor: 0.9, child: NewDocumentSheet()),
  );
}

class NewDocumentSheet extends StatefulWidget {
  const NewDocumentSheet({super.key});

  @override
  State<NewDocumentSheet> createState() => _NewDocumentSheetState();
}

class _NewDocumentSheetState extends State<NewDocumentSheet> {
  final _name = TextEditingController(text: 'Sans titre');
  final _width = TextEditingController(text: '4032');
  final _height = TextEditingController(text: '3024');
  final _resolution = TextEditingController(text: '72');

  String _category = 'Photo';
  String _profile = 'sRGB';
  String _background = 'Transparent';
  int _depth = 8;

  @override
  void dispose() {
    _name.dispose();
    _width.dispose();
    _height.dispose();
    _resolution.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final presets = catalog.documentPresets.where((p) => p.category == _category).toList();

    return Column(
      children: [
        const SheetGrabber(),
        const PanelHeader(title: 'Nouveau document', subtitle: 'Taille, résolution et profil'),
        const Divider(height: 1),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.only(bottom: Gaps.m),
            children: [
              Padding(
                padding: const EdgeInsets.all(Gaps.m),
                child: TextField(
                  controller: _name,
                  style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w600),
                  decoration: InputDecoration(
                    labelText: 'Nom',
                    isDense: true,
                    border: OutlineInputBorder(borderRadius: BorderRadius.circular(Radii.s)),
                  ),
                ),
              ),
              SizedBox(
                height: 34,
                child: ListView(
                  scrollDirection: Axis.horizontal,
                  padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                  children: [
                    for (final c in ['Photo', 'Réseaux', 'Impression', 'Écran'])
                      Padding(
                        padding: const EdgeInsets.only(right: Gaps.xs),
                        child: ChoiceChip(
                          label: Text(c),
                          selected: c == _category,
                          onSelected: (_) => setState(() => _category = c),
                          showCheckmark: false,
                          labelStyle: TextStyle(fontFamily: UiFont.family, fontSize: 11, color: c == _category ? Colors.white : Pal.textDim),
                          backgroundColor: Pal.surfaceAlt,
                          selectedColor: Pal.accent,
                          side: BorderSide(color: c == _category ? Pal.accent : Pal.border),
                          shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.pill)),
                          visualDensity: VisualDensity.compact,
                          materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
                        ),
                      ),
                  ],
                ),
              ),
              const SizedBox(height: Gaps.s),
              GridView.builder(
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(
                  maxCrossAxisExtent: 190,
                  mainAxisSpacing: Gaps.s,
                  crossAxisSpacing: Gaps.s,
                  childAspectRatio: 2.1,
                ),
                itemCount: presets.length,
                itemBuilder: (context, i) {
                  final p = presets[i];
                  final selected = _width.text == '${p.width}' && _height.text == '${p.height}';
                  return Material(
                    color: selected ? Pal.accentSoft : Pal.surfaceAlt,
                    borderRadius: BorderRadius.circular(Radii.m),
                    child: InkWell(
                      onTap: () => setState(() {
                        _width.text = '${p.width}';
                        _height.text = '${p.height}';
                        _resolution.text = p.resolution.round().toString();
                      }),
                      borderRadius: BorderRadius.circular(Radii.m),
                      child: Container(
                        padding: const EdgeInsets.symmetric(horizontal: 10),
                        decoration: BoxDecoration(
                          borderRadius: BorderRadius.circular(Radii.m),
                          border: Border.all(color: selected ? Pal.accent : Pal.border),
                        ),
                        child: Column(
                          mainAxisAlignment: MainAxisAlignment.center,
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(p.name, style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w600)),
                            Text(
                              '${p.width} × ${p.height} · ${p.resolution.round()} dpi',
                              style: const TextStyle(fontSize: 10, color: Pal.textFaint, fontFeatures: [FontFeature.tabularFigures()]),
                            ),
                          ],
                        ),
                      ),
                    ),
                  );
                },
              ),
              const SectionTitle('Dimensions'),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                child: Row(
                  children: [
                    Expanded(child: _NumberField(controller: _width, label: 'Largeur', suffix: 'px')),
                    const Padding(
                      padding: EdgeInsets.symmetric(horizontal: Gaps.s),
                      child: Text('×', style: TextStyle(color: Pal.textFaint)),
                    ),
                    Expanded(child: _NumberField(controller: _height, label: 'Hauteur', suffix: 'px')),
                    const SizedBox(width: Gaps.s),
                    Expanded(child: _NumberField(controller: _resolution, label: 'Résolution', suffix: 'dpi')),
                  ],
                ),
              ),
              const SectionTitle('Profil colorimétrique'),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                child: Wrap(
                  spacing: Gaps.xs,
                  runSpacing: Gaps.xs,
                  children: [
                    for (final p in catalog.colorProfiles)
                      ChoiceChip(
                        label: Text(p),
                        selected: p == _profile,
                        onSelected: (_) => setState(() => _profile = p),
                        showCheckmark: false,
                        labelStyle: TextStyle(fontFamily: UiFont.family, fontSize: 11, color: p == _profile ? Colors.white : Pal.textDim),
                        backgroundColor: Pal.surfaceAlt,
                        selectedColor: Pal.accent,
                        side: BorderSide(color: p == _profile ? Pal.accent : Pal.border),
                        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.pill)),
                        visualDensity: VisualDensity.compact,
                      ),
                  ],
                ),
              ),
              const SectionTitle('Profondeur'),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                child: Row(
                  children: [
                    for (final d in [8, 16, 32])
                      Padding(
                        padding: const EdgeInsets.only(right: Gaps.xs),
                        child: ChoiceChip(
                          label: Text('$d bits'),
                          selected: d == _depth,
                          onSelected: (_) => setState(() => _depth = d),
                          showCheckmark: false,
                          labelStyle: TextStyle(fontFamily: UiFont.family, fontSize: 11, color: d == _depth ? Colors.white : Pal.textDim),
                          backgroundColor: Pal.surfaceAlt,
                          selectedColor: Pal.accent,
                          side: BorderSide(color: d == _depth ? Pal.accent : Pal.border),
                          shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.pill)),
                          visualDensity: VisualDensity.compact,
                        ),
                      ),
                  ],
                ),
              ),
              const SectionTitle('Fond'),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                child: Wrap(
                  spacing: Gaps.xs,
                  runSpacing: Gaps.xs,
                  children: [
                    for (final b in catalog.backgrounds)
                      ChoiceChip(
                        label: Text(b),
                        selected: b == _background,
                        onSelected: (_) => setState(() => _background = b),
                        showCheckmark: false,
                        labelStyle: TextStyle(fontFamily: UiFont.family, fontSize: 11, color: b == _background ? Colors.white : Pal.textDim),
                        backgroundColor: Pal.surfaceAlt,
                        selectedColor: Pal.accent,
                        side: BorderSide(color: b == _background ? Pal.accent : Pal.border),
                        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.pill)),
                        visualDensity: VisualDensity.compact,
                      ),
                  ],
                ),
              ),
            ],
          ),
        ),
        const Divider(height: 1),
        Padding(
          padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.m, Gaps.m, Gaps.l),
          child: PrimaryButton(
            label: 'Créer le document',
            icon: Icons.add,
            expanded: true,
            onPressed: () {
              final w = int.tryParse(_width.text) ?? 1920;
              final h = int.tryParse(_height.text) ?? 1080;
              final dpi = double.tryParse(_resolution.text) ?? 72;
              Navigator.pop(
                context,
                NewDocumentSpec(
                  name: _name.text.trim().isEmpty ? 'Sans titre' : _name.text.trim(),
                  width: w.clamp(1, 30000),
                  height: h.clamp(1, 30000),
                  resolution: dpi.clamp(1, 1200),
                  colorSpace: _profile,
                  bitDepth: _depth,
                  background: _background,
                ),
              );
            },
          ),
        ),
      ],
    );
  }
}

class _NumberField extends StatelessWidget {
  const _NumberField({required this.controller, required this.label, required this.suffix});

  final TextEditingController controller;
  final String label;
  final String suffix;

  @override
  Widget build(BuildContext context) {
    return TextField(
      controller: controller,
      keyboardType: TextInputType.number,
      style: const TextStyle(fontSize: 13, fontFeatures: [FontFeature.tabularFigures()]),
      decoration: InputDecoration(
        labelText: label,
        suffixText: suffix,
        isDense: true,
        labelStyle: const TextStyle(fontFamily: UiFont.family, fontSize: 11),
        border: OutlineInputBorder(borderRadius: BorderRadius.circular(Radii.s)),
        contentPadding: const EdgeInsets.symmetric(horizontal: 8, vertical: 10),
      ),
    );
  }
}
