import 'package:material_ui/material_ui.dart';

import '../../core/choice_pill.dart';
import '../../core/l10n.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../data/platform_io.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/export_rules.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';

Future<String?> showExportSheet(BuildContext context, ImaginSession session) {
  final strings = AppStrings.forLanguage(session.language);
  return showModalBottomSheet<String>(
    context: context,
    isScrollControlled: true,
    useSafeArea: true,
    backgroundColor: Pal.surface,
    builder: (_) => AppStringsScope(
      strings: strings,
      child: FractionallySizedBox(
        heightFactor: 0.86,
        child: ExportSheet(session: session),
      ),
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
  String? _error;

  ExportFormat get _current => catalog.exportFormats.firstWhere((f) => f.id == _format);
  bool get _lossy => exportFormatIsLossy(_format);
  bool get _supportsAlpha => exportFormatSupportsAlpha(_format);

  int get _pixels {
    final doc = widget.session.document;
    if (doc == null) return 0;
    return (doc.width * _scale).round() * (doc.height * _scale).round();
  }

  String get _estimate {
    final bytes = estimateExportBytes(
      format: _format,
      pixels: _pixels,
      quality: _quality,
    );
    if (bytes > 1024 * 1024) return '≈ ${(bytes / (1024 * 1024)).toStringAsFixed(1)} Mo';
    return '≈ ${(bytes / 1024).round()} Ko';
  }

  ExportSettings get _settings => ExportSettings(
        format: _format,
        quality: _quality,
        scale: _scale,
        profile: _profile,
        keepMetadata: _metadata,
        transparent: _transparent,
      );

  @override
  Widget build(BuildContext context) {
    final strings = AppStrings.forLanguage(widget.session.language);
    final doc = widget.session.document;
    final width = doc == null ? 0 : (doc.width * _scale).round();
    final height = doc == null ? 0 : (doc.height * _scale).round();

    return SafeArea(
      top: false,
      child: Padding(
        padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(context).bottom),
        child: Column(
          children: [
            const SheetGrabber(),
            PanelHeader(
              title: strings.t('exportTitle'),
              subtitle: '${_current.name} · $width × $height px · $_estimate',
              onClose: () => Navigator.pop(context),
            ),
            const Divider(height: 1),
            Expanded(
              child: ListView(
                padding: const EdgeInsets.only(bottom: Gaps.m),
                children: [
                  SectionTitle(strings.t('exportFormat')),
                  Padding(
                    padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                    child: Wrap(
                      spacing: Gaps.xs,
                      runSpacing: Gaps.xs,
                      children: [
                        for (final f in catalog.exportFormats)
                          ChoicePill(
                            selected: _format == f.id,
                            fontSize: 11.5,
                            onSelected: () => setState(() {
                              _format = f.id;
                              _error = null;
                            }),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                Text(f.name),
                                if (f.experimental) ...[
                                  const SizedBox(width: 4),
                                  const BadgeTag('V2', color: Pal.warn),
                                ],
                              ],
                            ),
                          ),
                      ],
                    ),
                  ),
                  if (_current.experimental)
                    Padding(
                      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, 0),
                      child: Text(
                        '${_current.name} : format expérimental non pris en charge en M6.',
                        key: const ValueKey('export-experimental-warning'),
                        style: const TextStyle(fontSize: 11, color: Pal.warn),
                      ),
                    ),
                  SectionTitle(strings.t('exportSizePreset')),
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
                        return ChoicePill(
                          label: p.name,
                          selected: active,
                          onSelected: () => setState(() {
                            _preset = i;
                            _scale = exportScaleForWidthPreset(
                              presetWidth: p.width,
                              documentWidth: doc?.width,
                            );
                          }),
                        );
                      },
                    ),
                  ),
                  if (_lossy)
                    SliderRow(
                      label: strings.t('exportQuality'),
                      value: _quality,
                      min: 0.1,
                      max: 1,
                      step: 0.01,
                      display: '${(_quality * 100).round()} %',
                      defaultValue: 0.9,
                      onChanged: (v) => setState(() => _quality = v),
                    ),
                  SliderRow(
                    label: strings.t('exportScale'),
                    value: _scale,
                    min: 0.1,
                    max: 2,
                    step: 0.01,
                    display: '${(_scale * 100).round()} %',
                    defaultValue: 1,
                    onChanged: (v) => setState(() => _scale = v),
                  ),
                  ChoiceRow(
                    label: strings.t('exportProfile'),
                    options: catalog.colorProfiles,
                    value: _profile,
                    onChanged: (v) => setState(() => _profile = v),
                  ),
                  ToggleRow(
                    label: strings.t('exportKeepMetadata'),
                    hint: strings.t('exportMetadataHint'),
                    value: _metadata,
                    onChanged: (v) => setState(() => _metadata = v),
                  ),
                  if (_supportsAlpha)
                    ToggleRow(
                      label: strings.t('exportKeepTransparency'),
                      hint: strings.t('exportTransparencyHint'),
                      value: _transparent,
                      onChanged: (v) => setState(() => _transparent = v),
                    ),
                  SectionTitle(strings.t('exportDestination')),
                  ActionRow(
                    key: const ValueKey('export-save-device'),
                    label: strings.t('exportSaveDevice'),
                    icon: Icons.save_alt,
                    hint: strings.t('exportSaveDeviceHint'),
                    onTap: _saveToDevice,
                  ),
                  ActionRow(
                    key: const ValueKey('export-share'),
                    label: strings.t('exportShareOther'),
                    icon: Icons.share_outlined,
                    hint: strings.t('exportShareOtherHint'),
                    onTap: _share,
                  ),
                  ActionRow(
                    key: const ValueKey('export-copy'),
                    label: strings.t('exportCopy'),
                    icon: Icons.copy_all_outlined,
                    hint: strings.t('exportCopyHint'),
                    onTap: () => showToast(
                      context,
                      'Copie d\'image dans le presse-papiers — V1',
                    ),
                  ),
                  if (_error != null)
                    Container(
                      key: const ValueKey('export-error'),
                      margin: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, 0),
                      padding: const EdgeInsets.all(Gaps.m),
                      decoration: BoxDecoration(
                        color: Pal.danger.withValues(alpha: 0.12),
                        borderRadius: BorderRadius.circular(Radii.m),
                        border: Border.all(color: Pal.danger.withValues(alpha: 0.35)),
                      ),
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          const Icon(Icons.error_outline, size: 17, color: Pal.danger),
                          const SizedBox(width: Gaps.s),
                          Expanded(
                            child: Text(
                              _error!,
                              style: const TextStyle(fontSize: 12, color: Pal.danger),
                            ),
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
                key: const ValueKey('export-submit'),
                label: _busy
                    ? strings.t('exportBusy')
                    : strings.format('exportSubmit', {'estimate': _estimate}),
                icon: Icons.file_download_outlined,
                expanded: true,
                onPressed: _busy ? null : _export,
              ),
            ),
          ],
        ),
      ),
    );
  }

  /// Lance l'encodage réel. En cas de format non supporté ou d'artefact nul,
  /// affiche une erreur dans la feuille et renvoie `null`.
  Future<ExportArtifact?> _produce() async {
    if (_busy) return null;
    if (_current.experimental) {
      setState(
        () => _error = 'Format ${_current.name} non pris en charge en M6.',
      );
      return null;
    }
    if (widget.session.document == null) {
      setState(() => _error = 'Aucun document ouvert.');
      return null;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    ExportArtifact? artifact;
    String? failure;
    try {
      artifact = await widget.session.exportDocumentFile(_settings);
      if (artifact == null) {
        failure = 'Export ${_current.name} impossible : format non pris en charge ou document indisponible.';
      }
    } catch (error) {
      failure = 'Export impossible : $error';
    }
    if (!mounted) return null;
    setState(() {
      _busy = false;
      _error = failure;
    });
    return failure == null ? artifact : null;
  }

  Future<void> _export() async {
    final artifact = await _produce();
    if (artifact == null || !mounted) return;
    final message = artifact.width > 0 && artifact.height > 0
        ? '${artifact.message} · ${artifact.width} × ${artifact.height} px'
        : artifact.message;
    Navigator.pop(context, message);
  }

  Future<void> _saveToDevice() async {
    final artifact = await _produce();
    if (artifact == null || !mounted) return;
    try {
      final saved = await PlatformIo.instance.saveDocument(
        name: artifact.fileName,
        bytes: artifact.bytes,
        mimeType: artifact.mimeType,
      );
      if (!mounted) return;
      if (saved == null) {
        showToast(context, 'Enregistrement annulé');
        return;
      }
      showToast(context, 'Document enregistré');
      Navigator.pop(context);
    } catch (error) {
      if (mounted) setState(() => _error = 'Enregistrement impossible : $error');
    }
  }

  Future<void> _share() async {
    final artifact = await _produce();
    if (artifact == null || !mounted) return;
    try {
      final shared = await PlatformIo.instance.shareDocument(
        name: artifact.fileName,
        bytes: artifact.bytes,
        mimeType: artifact.mimeType,
      );
      if (!mounted) return;
      if (!shared) {
        showToast(context, 'Partage annulé');
        return;
      }
      showToast(context, '${artifact.fileName} partagé');
      Navigator.pop(context);
    } catch (error) {
      if (mounted) setState(() => _error = 'Partage impossible : $error');
    }
  }
}
