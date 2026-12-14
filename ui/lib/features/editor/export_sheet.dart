import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/models.dart';
import '../../domain/session.dart';

void _noop() {}

Future<String?> showExportSheet(BuildContext context, ImaginSession session) {
  return showModalBottomSheet<String>(
    context: context,
    isScrollControlled: true,
    backgroundColor: Pal.surface,
    builder: (_) => FractionallySizedBox(
      heightFactor: 0.86,
      child: ExportSheet(session: session),
    ),
  );
}

class ExportSheet extends StatefulWidget {
  const ExportSheet({super.key, required this.session});

  final ImaginSession session;

  @override
  State<ExportSheet> createState() => _ExportSheetState();
}

class _ExportSheetState extends State<ExportSheet> {
  String _format = 'png';
  double _quality = 0.9;
  double _scale = 1;
  String _profile = 'sRGB';
  bool _metadata = true;
  bool _transparent = true;
  int _preset = 0;
  bool _busy = false;

  ExportFormat get _current => catalog.exportFormats.firstWhere((f) => f.id == _format);
  bool get _lossy => _format == 'jpeg' || _format == 'webp' || _format == 'heic';
  bool get _supportsAlpha => _format == 'png' || _format == 'webp' || _format == 'tiff';

  int get _pixels {
    final doc = widget.session.document;
    if (doc == null) return 0;
    return (doc.width * _scale).round() * (doc.height * _scale).round();
  }

  String get _estimate {
    final p = _pixels;
    final bytes = switch (_format) {
      'png' => p * 0.95,
      'jpeg' => p * 0.22 * (0.4 + _quality),
      'webp' => p * 0.16 * (0.4 + _quality),
      'tiff' => p * 3.0,
      'psd' => p * 0.7,
      _ => p * 0.5,
    };
    if (bytes > 1024 * 1024) return '≈ ${(bytes / (1024 * 1024)).toStringAsFixed(1)} Mo';
    return '≈ ${(bytes / 1024).round()} Ko';
  }

  @override
  Widget build(BuildContext context) {
    final doc = widget.session.document;
    final width = doc == null ? 0 : (doc.width * _scale).round();
    final height = doc == null ? 0 : (doc.height * _scale).round();

    return Column(
      children: [
        const SheetGrabber(),
        PanelHeader(
          title: 'Exporter',
          subtitle: '${_current.name} · $width × $height px · $_estimate',
          onClose: () => Navigator.pop(context),
        ),
        const Divider(height: 1),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.only(bottom: Gaps.m),
            children: [
              const SectionTitle('Format'),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                child: Wrap(
                  spacing: Gaps.xs,
                  runSpacing: Gaps.xs,
                  children: [
                    for (final f in catalog.exportFormats)
                      ChoiceChip(
                        label: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Text(f.name),
                            if (f.experimental) ...[
                              const SizedBox(width: 4),
                              const BadgeTag('V2', color: Pal.warn),
                            ],
                          ],
                        ),
                        selected: _format == f.id,
                        onSelected: (_) => setState(() => _format = f.id),
                        showCheckmark: false,
                        labelStyle: TextStyle(fontFamily: UiFont.family, fontSize: 11.5, color: _format == f.id ? Colors.white : Pal.textDim),
                        backgroundColor: Pal.surfaceAlt,
                        selectedColor: Pal.accent,
                        side: BorderSide(color: _format == f.id ? Pal.accent : Pal.border),
                        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.pill)),
                        visualDensity: VisualDensity.compact,
                      ),
                  ],
                ),
              ),
              const SectionTitle('Préréglage de taille'),
              SizedBox(
                height: 30,
                child: ListView.separated(
                  scrollDirection: Axis.horizontal,
                  padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                  itemCount: catalog.exportPresets.length,
                  separatorBuilder: (_, _) => const SizedBox(width: Gaps.xs),
                  itemBuilder: (context, i) {
                    final p = catalog.exportPresets[i];
                    final active = i == _preset;
                    return ChoiceChip(
                      label: Text(p.name),
                      selected: active,
                      showCheckmark: false,
                      onSelected: (_) => setState(() {
                        _preset = i;
                        _scale = p.width == 0 ? 1 : (p.width / (doc?.width ?? p.width)).clamp(0.05, 2);
                      }),
                      labelStyle: TextStyle(fontFamily: UiFont.family, fontSize: 11, color: active ? Colors.white : Pal.textDim),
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
              if (_lossy)
                SliderRow(
                  label: 'Qualité',
                  value: _quality,
                  min: 0.1,
                  max: 1,
                  step: 0.01,
                  display: '${(_quality * 100).round()} %',
                  defaultValue: 0.9,
                  onChanged: (v) => setState(() => _quality = v),
                ),
              SliderRow(
                label: 'Échelle',
                value: _scale,
                min: 0.1,
                max: 2,
                step: 0.01,
                display: '${(_scale * 100).round()} %',
                defaultValue: 1,
                onChanged: (v) => setState(() => _scale = v),
              ),
              ChoiceRow(
                label: 'Profil colorimétrique',
                options: catalog.colorProfiles,
                value: _profile,
                onChanged: (v) => setState(() => _profile = v),
              ),
              ToggleRow(
                label: 'Conserver les métadonnées',
                hint: 'EXIF, XMP, position GPS',
                value: _metadata,
                onChanged: (v) => setState(() => _metadata = v),
              ),
              if (_supportsAlpha)
                ToggleRow(
                  label: 'Conserver la transparence',
                  hint: 'Fond alpha',
                  value: _transparent,
                  onChanged: (v) => setState(() => _transparent = v),
                ),
              const SectionTitle('Destination'),
              const ActionRow(label: 'Enregistrer sur l\'appareil', icon: Icons.save_alt, hint: 'Stockage via SAF', onTap: _noop),
              const ActionRow(label: 'Partager vers une autre application', icon: Icons.share_outlined, onTap: _noop),
              const ActionRow(label: 'Copier dans le presse-papiers', icon: Icons.copy_all_outlined, onTap: _noop),
            ],
          ),
        ),
        const Divider(height: 1),
        Padding(
          padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.m, Gaps.m, Gaps.l),
          child: PrimaryButton(
            label: _busy ? 'Export en cours…' : 'Exporter · $_estimate',
            icon: Icons.file_download_outlined,
            expanded: true,
            onPressed: _busy ? null : _export,
          ),
        ),
      ],
    );
  }

  Future<void> _export() async {
    setState(() => _busy = true);
    final result = await widget.session.exportDocument(
      ExportSettings(
        format: _format,
        quality: _quality,
        scale: _scale,
        profile: _profile,
        keepMetadata: _metadata,
        transparent: _transparent,
      ),
    );
    if (!mounted) return;
    Navigator.pop(context, result);
  }
}
