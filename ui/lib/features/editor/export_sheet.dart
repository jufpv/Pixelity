import 'dart:math' as math;

import 'package:flutter/services.dart' show FilteringTextInputFormatter;
import 'package:material_ui/material_ui.dart';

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

enum _ExportDestination { device, share, clipboard }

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
  _ExportDestination _destination = _ExportDestination.device;
  double _quality = 0.9;
  double _scale = 1;
  String _profile = 'sRGB';
  bool _metadata = true;
  bool _transparent = true;
  bool _busy = false;
  String? _error;
  List<String> _warnings = const [];
  late final TextEditingController _widthController;
  late final TextEditingController _heightController;

  @override
  void initState() {
    super.initState();
    final doc = widget.session.document;
    _widthController = TextEditingController(text: '${doc?.width ?? 0}');
    _heightController = TextEditingController(text: '${doc?.height ?? 0}');
  }

  @override
  void dispose() {
    _widthController.dispose();
    _heightController.dispose();
    super.dispose();
  }

  int? get _parsedWidth => int.tryParse(_widthController.text.trim());
  int? get _parsedHeight => int.tryParse(_heightController.text.trim());

  bool get _dimensionsValid {
    final doc = widget.session.document;
    if (doc == null || doc.width <= 0 || doc.height <= 0) return false;
    final width = _parsedWidth;
    final height = _parsedHeight;
    if (width == null || height == null || width < 1 || height < 1) {
      return false;
    }
    if (_scale < 0.01 || _scale > 4.0) return false;
    return (doc.width * _scale).round() == width &&
        (doc.height * _scale).round() == height;
  }

  void _onWidthChanged(String raw) {
    final doc = widget.session.document;
    if (doc == null || doc.width <= 0 || doc.height <= 0) {
      setState(() {});
      return;
    }
    final width = int.tryParse(raw.trim());
    if (width == null || width < 1) {
      setState(() {});
      return;
    }
    final scale = width / doc.width;
    if (!scale.isFinite || scale < 0.01 || scale > 4.0) {
      setState(() {});
      return;
    }
    _scale = scale;
    _heightController.text = '${math.max(1, (doc.height * scale).round())}';
    setState(() {});
  }

  void _onHeightChanged(String raw) {
    final doc = widget.session.document;
    if (doc == null || doc.width <= 0 || doc.height <= 0) {
      setState(() {});
      return;
    }
    final height = int.tryParse(raw.trim());
    if (height == null || height < 1) {
      setState(() {});
      return;
    }
    final scale = height / doc.height;
    if (!scale.isFinite || scale < 0.01 || scale > 4.0) {
      setState(() {});
      return;
    }
    _scale = scale;
    _widthController.text = '${math.max(1, (doc.width * scale).round())}';
    setState(() {});
  }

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
                    _ExportSelect<String>(
                      fieldKey: const ValueKey('export-format-select'),
                      label: strings.t('exportFormat'),
                      value: _format,
                      items: [
                        for (final f in catalog.exportFormats)
                          DropdownMenuItem<String>(
                            key: ValueKey('export-format-${f.id}'),
                            value: f.id,
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                Text(f.name),
                                if (f.experimental) ...[
                                  const SizedBox(width: Gaps.xs),
                                  BadgeTag(
                                    strings.t('exportExperimentalBadge'),
                                    color: Pal.warn,
                                  ),
                                ],
                              ],
                            ),
                          ),
                      ],
                      onChanged: (value) => setState(() {
                        _format = value;
                        _error = null;
                        _warnings = const [];
                      }),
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
                    Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: Gaps.m,
                        vertical: Gaps.xs,
                      ),
                      child: Row(
                        children: [
                          Expanded(
                            child: TextField(
                              key: const ValueKey('export-width-field'),
                              controller: _widthController,
                              keyboardType: TextInputType.number,
                              inputFormatters: [
                                FilteringTextInputFormatter.digitsOnly,
                              ],
                              onChanged: _onWidthChanged,
                              decoration: InputDecoration(
                                labelText: strings.t('exportWidth'),
                                suffixText: 'px',
                                isDense: true,
                                contentPadding: const EdgeInsets.symmetric(
                                  horizontal: Gaps.s,
                                  vertical: Gaps.s,
                                ),
                                border: OutlineInputBorder(
                                  borderRadius: BorderRadius.circular(Radii.s),
                                ),
                              ),
                            ),
                          ),
                          const Padding(
                            padding: EdgeInsets.symmetric(horizontal: Gaps.s),
                            child: Text('×'),
                          ),
                          Expanded(
                            child: TextField(
                              key: const ValueKey('export-height-field'),
                              controller: _heightController,
                              keyboardType: TextInputType.number,
                              inputFormatters: [
                                FilteringTextInputFormatter.digitsOnly,
                              ],
                              onChanged: _onHeightChanged,
                              decoration: InputDecoration(
                                labelText: strings.t('exportHeight'),
                                suffixText: 'px',
                                isDense: true,
                                contentPadding: const EdgeInsets.symmetric(
                                  horizontal: Gaps.s,
                                  vertical: Gaps.s,
                                ),
                                border: OutlineInputBorder(
                                  borderRadius: BorderRadius.circular(Radii.s),
                                ),
                              ),
                            ),
                          ),
                        ],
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
                    _ExportSelect<String>(
                      fieldKey: const ValueKey('export-profile-select'),
                      label: strings.t('exportProfile'),
                      value: _profile,
                      items: [
                        for (final profile in catalog.colorProfiles)
                          DropdownMenuItem<String>(
                            key: ValueKey('export-profile-$profile'),
                            value: profile,
                            child: Text(
                              profile,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                            ),
                          ),
                      ],
                      onChanged: (value) => setState(() => _profile = value),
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
              padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.m, Gaps.m, 0),
              child: _ExportDestinationSwitch(
                value: _destination,
                labels: {
                  _ExportDestination.device: strings.t(
                    'exportDestinationDevice',
                  ),
                  _ExportDestination.share: strings.t('exportDestinationShare'),
                  _ExportDestination.clipboard: strings.t(
                    'exportDestinationClipboard',
                  ),
                },
                onChanged: (destination) => setState(() {
                  _destination = destination;
                  _error = null;
                  _warnings = const [];
                }),
              ),
            ),
            Padding(
              padding: const EdgeInsets.all(Gaps.m),
              child: PrimaryButton(
                key: const ValueKey('export-submit'),
                label: _busy
                    ? strings.t('exportBusy')
                    : strings.format('exportSubmit', {'estimate': _estimate}),
                icon: Icons.file_download_outlined,
                expanded: true,
                onPressed: _busy || !_dimensionsValid ? null : _submit,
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

  Future<void> _submit() async {
    switch (_destination) {
      case _ExportDestination.device:
        await _saveToDevice();
      case _ExportDestination.share:
        await _share();
      case _ExportDestination.clipboard:
        showToast(context, _strings.t('exportCopyUnavailable'));
    }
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
        initialLocation: widget.session.document?.fileLocation,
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

class _ExportSelect<T> extends StatelessWidget {
  const _ExportSelect({
    required this.fieldKey,
    required this.label,
    required this.value,
    required this.items,
    required this.onChanged,
  });

  final Key fieldKey;
  final String label;
  final T value;
  final List<DropdownMenuItem<T>> items;
  final ValueChanged<T> onChanged;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.xs),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(
            label,
            style: Theme.of(context).textTheme.bodySmall
                ?.copyWith(color: Pal.textDim),
          ),
          const SizedBox(height: 6),
          Container(
            height: 38,
            padding: const EdgeInsets.symmetric(horizontal: Gaps.s),
            decoration: BoxDecoration(
              color: Pal.surface,
              borderRadius: BorderRadius.circular(Radii.s),
              border: Border.all(color: Pal.border),
            ),
            child: DropdownButtonHideUnderline(
              child: DropdownButton<T>(
                key: fieldKey,
                value: value,
                isExpanded: true,
                isDense: true,
                dropdownColor: Pal.surfaceHigh,
                borderRadius: BorderRadius.circular(Radii.s),
                icon: const Icon(
                  Icons.expand_more,
                  size: 18,
                  color: Pal.textDim,
                ),
                style: const TextStyle(
                  fontFamily: UiFont.family,
                  fontSize: 12.5,
                  color: Pal.text,
                ),
                items: items,
                onChanged: (selected) {
                  if (selected != null) onChanged(selected);
                },
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _ExportDestinationSwitch extends StatelessWidget {
  const _ExportDestinationSwitch({
    required this.value,
    required this.labels,
    required this.onChanged,
  });

  final _ExportDestination value;
  final Map<_ExportDestination, String> labels;
  final ValueChanged<_ExportDestination> onChanged;

  @override
  Widget build(BuildContext context) {
    const options = _ExportDestination.values;
    final selectedIndex = options.indexOf(value);
    return Container(
      key: const ValueKey('export-destination-switch'),
      height: 40,
      decoration: BoxDecoration(
        color: Pal.surface,
        borderRadius: BorderRadius.circular(Radii.m),
        border: Border.all(color: Pal.border),
      ),
      clipBehavior: Clip.antiAlias,
      child: LayoutBuilder(
        builder: (context, constraints) {
          final segmentWidth = constraints.maxWidth / options.length;
          return Stack(
            children: [
              AnimatedPositioned(
                duration: const Duration(milliseconds: 180),
                curve: Curves.easeOutCubic,
                left: selectedIndex * segmentWidth + 3,
                top: 3,
                bottom: 3,
                width: segmentWidth - 6,
                child: DecoratedBox(
                  decoration: BoxDecoration(
                    color: Pal.accent,
                    borderRadius: BorderRadius.circular(Radii.s),
                  ),
                ),
              ),
              Row(
                children: [
                  for (final option in options)
                    Expanded(
                      child: Semantics(
                        key: ValueKey('export-destination-${option.name}'),
                        button: true,
                        selected: option == value,
                        label: labels[option],
                        excludeSemantics: true,
                        child: Material(
                          type: MaterialType.transparency,
                          child: InkWell(
                            onTap: () => onChanged(option),
                            child: Center(
                              child: Text(
                                labels[option] ?? option.name,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontFamily: UiFont.family,
                                  fontSize: 11.5,
                                  fontWeight: option == value
                                      ? FontWeight.w600
                                      : FontWeight.w500,
                                  color: option == value
                                      ? Colors.white
                                      : Pal.textDim,
                                ),
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                ],
              ),
            ],
          );
        },
      ),
    );
  }
}
