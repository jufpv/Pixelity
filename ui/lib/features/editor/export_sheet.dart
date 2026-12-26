import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/choice_pill.dart';
import '../../core/floating_card.dart';
import '../../core/floating_dialog.dart';
import '../../core/l10n.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../data/platform_io.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/export_rules.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';

Future<void> showExportSheet(BuildContext context, PixelitySession session) {
  final strings = AppStrings.forLanguage(session.language);
  return showFloatingCardWindow(
    context: context,
    barrierLabel: strings.t('exportTitle'),
    windowKey: const ValueKey('export-window'),
    builder: (context, close) => AppStringsScope(
      strings: strings,
      child: ExportSheet(session: session, onClose: close),
    ),
  );
}

class ExportSheet extends StatefulWidget {
  const ExportSheet({super.key, required this.session, this.onClose});

  final PixelitySession session;

  /// Ferme la fenêtre flottante ; par défaut dépile la route courante.
  final VoidCallback? onClose;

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
  List<String> _warnings = const [];

  ExportFormat get _current =>
      catalog.exportFormats.firstWhere((f) => f.id == _format);
  bool get _lossy => exportFormatIsLossy(_format);
  bool get _supportsAlpha => exportFormatSupportsAlpha(_format);
  AppStrings get _strings => AppStrings.forLanguage(widget.session.language);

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
    if (bytes > 1024 * 1024) {
      return '≈ ${(bytes / (1024 * 1024)).toStringAsFixed(1)} Mo';
    }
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

    final sizing = FloatingCardSizing.insetAware(context);
    final bodyHeight = math.max(160.0, math.min(560.0, sizing.maxHeight - 72));

    return FloatingCard(
      key: const ValueKey('export-card'),
      title: strings.t('exportTitle'),
      subtitle: '${_current.name} · $width × $height px · $_estimate',
      width: sizing.width,
      maxHeight: sizing.maxHeight,
      dragHandleKey: const ValueKey('export-window-drag-handle'),
      closeButtonKey: const ValueKey('export-window-close'),
      closeTooltip: strings.t('close'),
      onClose: widget.onClose ?? () => Navigator.of(context).maybePop(),
      contentPadding: EdgeInsets.zero,
      child: SizedBox(
        height: bodyHeight,
        child: Column(
          children: [
            Expanded(
              child: SingleChildScrollView(
                key: const ValueKey('export-scroll'),
                padding: const EdgeInsets.only(bottom: Gaps.m),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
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
                                _warnings = const [];
                              }),
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  Text(f.name),
                                  if (f.experimental) ...[
                                    const SizedBox(width: 4),
                                    BadgeTag(
                                      strings.t('exportExperimentalBadge'),
                                      color: Pal.warn,
                                    ),
                                  ],
                                ],
                              ),
                            ),
                        ],
                      ),
                    ),
                    if (_current.experimental)
                      Padding(
                        padding: const EdgeInsets.fromLTRB(
                          Gaps.m,
                          Gaps.s,
                          Gaps.m,
                          0,
                        ),
                        child: Text(
                          strings.format('exportExperimentalWarning', {
                            'name': _current.name,
                          }),
                          key: const ValueKey('export-experimental-warning'),
                          style: const TextStyle(fontSize: 11, color: Pal.warn),
                        ),
                      ),
                    if (_format == 'psd')
                      Padding(
                        padding: const EdgeInsets.fromLTRB(
                          Gaps.m,
                          Gaps.s,
                          Gaps.m,
                          0,
                        ),
                        child: Text(
                          strings.t('exportPsdCompatibilityHint'),
                          key: const ValueKey(
                            'export-psd-compatibility-warning',
                          ),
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
                        separatorBuilder: (_, _) =>
                            const SizedBox(width: Gaps.xs),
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
                        strings.t('exportCopyUnavailable'),
                      ),
                    ),
                    if (_warnings.isNotEmpty)
                      Container(
                        key: const ValueKey('export-warnings'),
                        margin: const EdgeInsets.fromLTRB(
                          Gaps.m,
                          Gaps.s,
                          Gaps.m,
                          0,
                        ),
                        padding: const EdgeInsets.all(Gaps.m),
                        decoration: BoxDecoration(
                          color: Pal.warn.withValues(alpha: 0.12),
                          borderRadius: BorderRadius.circular(Radii.m),
                          border: Border.all(
                            color: Pal.warn.withValues(alpha: 0.35),
                          ),
                        ),
                        child: Row(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            const Icon(
                              Icons.warning_amber_rounded,
                              size: 17,
                              color: Pal.warn,
                            ),
                            const SizedBox(width: Gaps.s),
                            Expanded(
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  for (final warning in _warnings)
                                    Padding(
                                      padding: const EdgeInsets.only(bottom: 3),
                                      child: Text(
                                        warning,
                                        style: const TextStyle(
                                          fontSize: 11,
                                          color: Pal.warn,
                                        ),
                                      ),
                                    ),
                                ],
                              ),
                            ),
                          ],
                        ),
                      ),
                    if (_error != null)
                      Container(
                        key: const ValueKey('export-error'),
                        margin: const EdgeInsets.fromLTRB(
                          Gaps.m,
                          Gaps.s,
                          Gaps.m,
                          0,
                        ),
                        padding: const EdgeInsets.all(Gaps.m),
                        decoration: BoxDecoration(
                          color: Pal.danger.withValues(alpha: 0.12),
                          borderRadius: BorderRadius.circular(Radii.m),
                          border: Border.all(
                            color: Pal.danger.withValues(alpha: 0.35),
                          ),
                        ),
                        child: Row(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            const Icon(
                              Icons.error_outline,
                              size: 17,
                              color: Pal.danger,
                            ),
                            const SizedBox(width: Gaps.s),
                            Expanded(
                              child: Text(
                                _error!,
                                style: const TextStyle(
                                  fontSize: 12,
                                  color: Pal.danger,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                  ],
                ),
              ),
            ),
            const Divider(height: 1),
            Padding(
              padding: const EdgeInsets.all(Gaps.m),
              child: PrimaryButton(
                key: const ValueKey('export-submit'),
                label: _busy
                    ? strings.t('exportBusy')
                    : strings.format('exportSubmit', {'estimate': _estimate}),
                icon: Icons.file_download_outlined,
                expanded: true,
                onPressed: _busy ? null : _saveToDevice,
              ),
            ),
          ],
        ),
      ),
    );
  }

  void _dismiss() {
    final onClose = widget.onClose;
    if (onClose != null) {
      onClose();
      return;
    }
    Navigator.of(context).maybePop();
  }

  /// Lance l'encodage réel. En cas de format non supporté ou d'artefact nul,
  /// affiche une erreur dans la feuille et renvoie `null`.
  Future<ExportArtifact?> _produce() async {
    if (_busy) return null;
    final strings = _strings;
    if (_current.experimental) {
      setState(
        () => _error = strings.format('exportExperimentalError', {
          'name': _current.name,
        }),
      );
      return null;
    }
    if (widget.session.document == null) {
      setState(() => _error = strings.t('exportNoDocument'));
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
        failure = strings.format('exportFailed', {'format': _current.name});
      }
    } catch (error) {
      failure = strings.format('exportError', {'error': '$error'});
    }
    if (!mounted) return null;
    final warnings = failure == null
        ? (artifact?.warnings ?? const <String>[])
        : const <String>[];
    setState(() {
      _busy = false;
      _error = failure;
      _warnings = warnings;
    });
    return failure == null ? artifact : null;
  }

  Future<void> _saveToDevice() async {
    final artifact = await _produce();
    if (artifact == null || !mounted) return;
    final strings = _strings;
    try {
      final saved = await PlatformIo.instance.saveDocument(
        name: artifact.fileName,
        bytes: artifact.bytes,
        mimeType: artifact.mimeType,
      );
      if (!mounted) return;
      if (saved == null) {
        showToast(context, strings.t('saveCancelled'));
        return;
      }
      showToast(context, strings.t('savedOk'));
      if (artifact.warnings.isEmpty) _dismiss();
    } catch (error) {
      if (mounted) {
        setState(
          () => _error = strings.format('saveError', {'error': '$error'}),
        );
      }
    }
  }

  Future<void> _share() async {
    final artifact = await _produce();
    if (artifact == null || !mounted) return;
    final strings = _strings;
    try {
      final shared = await PlatformIo.instance.shareDocument(
        name: artifact.fileName,
        bytes: artifact.bytes,
        mimeType: artifact.mimeType,
      );
      if (!mounted) return;
      if (!shared) {
        showToast(context, strings.t('shareCancelled'));
        return;
      }
      showToast(
        context,
        strings.format('sharedOk', {'name': artifact.fileName}),
      );
      if (artifact.warnings.isEmpty) _dismiss();
    } catch (error) {
      if (mounted) {
        setState(
          () => _error = strings.format('shareError', {'error': '$error'}),
        );
      }
    }
  }
}
