import 'dart:math' as math;
import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';

import '../../core/app_info.dart';
import '../../core/l10n.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../data/platform_io.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import '../editor/editor_screen.dart';
import '../settings/settings_screen.dart';
import 'new_document_sheet.dart';

class DocumentsScreen extends StatefulWidget {
  const DocumentsScreen({
    super.key,
    required this.session,
    this.recovered = false,
  });

  final PixelitySession session;

  /// Vrai si une session d'autosave a été reprise au démarrage.
  final bool recovered;

  @override
  State<DocumentsScreen> createState() => _DocumentsScreenState();
}

class _DocumentsScreenState extends State<DocumentsScreen> {
  PixelitySession get session => widget.session;
  late String _signature;

  String _computeSignature() {
    final s = session;
    final buffer = StringBuffer()
      ..write(s.language)
      ..write('|')
      ..write(s.usesRustCore ? 1 : 0);
    for (final recent in s.recents) {
      buffer.write(
        '|${recent.name}:${recent.size}:${recent.age}:${recent.seed}:'
        '${recent.location}:${recent.temporary}',
      );
    }
    return buffer.toString();
  }

  @override
  void initState() {
    super.initState();
    _signature = _computeSignature();
    widget.session.addListener(_onSessionChanged);
  }

  @override
  void didUpdateWidget(covariant DocumentsScreen oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      oldWidget.session.removeListener(_onSessionChanged);
      widget.session.addListener(_onSessionChanged);
      _signature = _computeSignature();
    }
  }

  @override
  void dispose() {
    widget.session.removeListener(_onSessionChanged);
    super.dispose();
  }

  /// L'accueil ne se met à jour que lorsqu'il est la route visible et que les
  /// données affichées (langue, récents) ont réellement changé ; l'éditeur et
  /// les préférences le rafraîchissent à leur retour.
  void _onSessionChanged() {
    if (!mounted) return;
    if (!(ModalRoute.of(context)?.isCurrent ?? true)) return;
    final next = _computeSignature();
    if (next == _signature) return;
    _signature = next;
    setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    final recents = session.recents;
    final l10n = AppStrings.forLanguage(session.language);
    final recovered = widget.recovered;

    return AppStringsScope(
      strings: l10n,
      child: Scaffold(
        backgroundColor: Pal.bg,
        body: DecoratedBox(
          decoration: const BoxDecoration(
            gradient: LinearGradient(
              begin: Alignment.topLeft,
              end: Alignment.bottomRight,
              colors: [Color(0xFF101A2B), Color(0xFF0B0E14), Color(0xFF090B10)],
              stops: [0, 0.55, 1],
            ),
          ),
          child: LayoutBuilder(
            builder: (context, constraints) {
              final wide = constraints.maxWidth >= 760;
              final hero = _HeroContent(
                session: session,
                strings: l10n,
                onCreate: () => _createDocument(context),
                onImport: () => _importDocument(context),
              );
              final recentsPanel = _RecentsPanel(
                session: session,
                recents: recents,
                strings: l10n,
                standalone: !wide,
                recovered: recovered,
                onSearch: () => _openSearch(context),
                onPreferences: () => _openSettings(context),
                onOpen: (recent) => _openRecent(context, recent),
              );
              if (!wide) {
                return SafeArea(
                  child: SingleChildScrollView(
                    padding: const EdgeInsets.only(bottom: Gaps.xl),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        Padding(
                          padding: const EdgeInsets.fromLTRB(
                            Gaps.l,
                            Gaps.m,
                            Gaps.l,
                            Gaps.l,
                          ),
                          child: hero,
                        ),
                        recentsPanel,
                      ],
                    ),
                  ),
                );
              }
              final panelWidth = (constraints.maxWidth * 0.38).clamp(
                300.0,
                430.0,
              );
              return Row(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Expanded(
                    child: SafeArea(
                      right: false,
                      child: LayoutBuilder(
                        builder: (context, heroConstraints) {
                          return SingleChildScrollView(
                            padding: const EdgeInsets.symmetric(
                              horizontal: Gaps.xl,
                              vertical: Gaps.l,
                            ),
                            child: ConstrainedBox(
                              constraints: BoxConstraints(
                                minHeight: math.max(
                                  0,
                                  heroConstraints.maxHeight - Gaps.l * 2,
                                ),
                              ),
                              child: Center(
                                child: ConstrainedBox(
                                  constraints: const BoxConstraints(
                                    maxWidth: 440,
                                  ),
                                  child: hero,
                                ),
                              ),
                            ),
                          );
                        },
                      ),
                    ),
                  ),
                  SizedBox(width: panelWidth, child: recentsPanel),
                ],
              );
            },
          ),
        ),
      ),
    );
  }

  Future<void> _openEditor(
    BuildContext context, {
    bool waitForCanvasFrame = false,
  }) async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => EditorScreen(
          session: session,
          waitForCanvasFrame: waitForCanvasFrame,
        ),
      ),
    );
    if (mounted) setState(() {});
  }

  Future<void> _openRecent(BuildContext context, RecentDocument recent) async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => EditorScreen(session: session, initialRecent: recent),
      ),
    );
    if (mounted) setState(() {});
  }

  Future<void> _openSettings(BuildContext context) async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(builder: (_) => SettingsScreen(session: session)),
    );
    if (mounted) setState(() {});
  }

  Future<void> _openSearch(BuildContext context) async {
    final l10n = AppStrings.forLanguage(session.language);
    final selected = await showDialog<RecentDocument>(
      context: context,
      builder: (_) => _SearchDialog(recents: session.recents, strings: l10n),
    );
    if (selected == null || !context.mounted) return;
    await _openRecent(context, selected);
  }

  Future<void> _createDocument(BuildContext context) async {
    final l10n = AppStrings.forLanguage(session.language);
    final spec = await showNewDocumentSheet(context, strings: l10n);
    if (spec == null) return;
    await session.createDocumentAsync(spec);
    if (context.mounted) {
      await _openEditor(context, waitForCanvasFrame: true);
    }
  }

  Future<void> _importDocument(BuildContext context) async {
    final l10n = AppStrings.forLanguage(session.language);
    final picked = await PlatformIo.instance.pickDocument();
    if (picked == null) return;
    final isPsd = _looksLikePsdNameOrBytes(picked.name, picked.bytes);
    PsdImportReport? inspected;
    var allowPsdDestructive = true;
    if (isPsd) {
      inspected = await session.inspectPsdImport(
        picked.bytes,
        name: picked.name,
        policy: 'visual',
      );
      if (!context.mounted) return;
      if (inspected != null && inspected.requiresConfirmation) {
        final confirmed = await _confirmPsdImport(
          context,
          l10n,
          inspected,
        );
        if (!context.mounted || !confirmed) return;
      }
      allowPsdDestructive = inspected?.requiresConfirmation ?? true;
    }
    final opened = await session.openDocumentBytes(
      picked.bytes,
      name: picked.name,
      allowPsdDestructive: allowPsdDestructive,
    );
    if (opened &&
        picked.location != null &&
        _isNativeArchiveName(picked.name)) {
      await session.setDocumentLocation(picked.location);
    }
    if (!context.mounted) return;
    if (!opened) {
      showToast(context, l10n.format('importFailed', {'name': picked.name}));
      return;
    }
    final report = session.lastImportReport ?? inspected;
    if (isPsd && report != null) {
      await _showPsdImportReport(context, l10n, report);
      if (!context.mounted) return;
    }
    showToast(context, l10n.format('imported', {'name': picked.name}));
    _openEditor(context, waitForCanvasFrame: true);
  }
}

bool _isNativeArchiveName(String name) {
  final lower = name.trim().toLowerCase();
  return lower.endsWith('.pixelity') || lower.endsWith('.imgn');
}

bool _looksLikePsdNameOrBytes(String name, Uint8List bytes) {
  if (name.trim().toLowerCase().endsWith('.psd')) return true;
  return bytes.length >= 4 &&
      bytes[0] == 0x38 &&
      bytes[1] == 0x42 &&
      bytes[2] == 0x50 &&
      bytes[3] == 0x53;
}

String _psdPolicyLabel(AppStrings l10n, String policy) => switch (policy) {
  'strict' => l10n.t('psdPolicyStrict'),
  'automatic' => l10n.t('psdPolicyAutomatic'),
  _ => l10n.t('psdPolicyVisual'),
};

Widget _psdIssueRow(PsdImportIssue issue, int index) {
  final warning = issue.severity == 'warning' || issue.severity == 'error';
  return Container(
    key: ValueKey('psd-import-issue-$index'),
    margin: const EdgeInsets.only(bottom: Gaps.xs),
    padding: const EdgeInsets.all(Gaps.s),
    decoration: BoxDecoration(
      color: (warning ? Pal.warn : Pal.accent).withValues(alpha: 0.12),
      borderRadius: BorderRadius.circular(Radii.s),
      border: Border.all(
        color: (warning ? Pal.warn : Pal.accent).withValues(alpha: 0.3),
      ),
    ),
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Icon(
          warning ? Icons.warning_amber_rounded : Icons.check_circle_outline,
          size: 16,
          color: warning ? Pal.warn : Pal.accent,
        ),
        const SizedBox(width: Gaps.s),
        Expanded(
          child: Text(
            issue.message,
            style: TextStyle(
              fontSize: 11.5,
              color: warning ? Pal.warn : Pal.text,
            ),
          ),
        ),
      ],
    ),
  );
}

Future<bool> _confirmPsdImport(
  BuildContext context,
  AppStrings l10n,
  PsdImportReport report,
) async {
  final result = await showDialog<bool>(
    context: context,
    builder: (dialogContext) => AlertDialog(
      key: const ValueKey('psd-import-confirm-dialog'),
      title: Text(l10n.t('psdImportConfirmTitle')),
      content: SizedBox(
        width: 420,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              l10n.t('psdImportConfirmMessage'),
              style: const TextStyle(fontSize: 12, color: Pal.textDim),
            ),
            const SizedBox(height: Gaps.s),
            ConstrainedBox(
              constraints: const BoxConstraints(maxHeight: 280),
              child: SingleChildScrollView(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    for (var i = 0; i < report.issues.length; i++)
                      _psdIssueRow(report.issues[i], i),
                  ],
                ),
              ),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          key: const ValueKey('psd-import-cancel'),
          onPressed: () => Navigator.pop(dialogContext, false),
          child: Text(l10n.t('cancel')),
        ),
        TextButton(
          key: const ValueKey('psd-import-confirm'),
          onPressed: () => Navigator.pop(dialogContext, true),
          child: Text(l10n.t('psdImportConfirmConvert')),
        ),
      ],
    ),
  );
  return result ?? false;
}

Future<void> _showPsdImportReport(
  BuildContext context,
  AppStrings l10n,
  PsdImportReport report,
) async {
  await showDialog<void>(
    context: context,
    builder: (dialogContext) => AlertDialog(
      key: const ValueKey('psd-import-report-dialog'),
      title: Text(l10n.t('psdImportReportTitle')),
      content: SizedBox(
        width: 420,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              l10n.format('psdImportReportSummary', {
                'name': report.fileName,
                'width': '${report.width}',
                'height': '${report.height}',
                'layers': '${report.layersRead}',
                'groups': '${report.groupsRead}',
                'policy': _psdPolicyLabel(l10n, report.policy),
              }),
              style: const TextStyle(fontSize: 11.5, color: Pal.textDim),
            ),
            const SizedBox(height: Gaps.s),
            if (report.issues.isEmpty)
              Text(
                l10n.t('psdImportReportNative'),
                style: const TextStyle(fontSize: 12, color: Pal.text),
              )
            else
              ConstrainedBox(
                constraints: const BoxConstraints(maxHeight: 280),
                child: SingleChildScrollView(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      for (var i = 0; i < report.issues.length; i++)
                        _psdIssueRow(report.issues[i], i),
                    ],
                  ),
                ),
              ),
            const SizedBox(height: Gaps.s),
            Text(
              l10n.t('psdImportReportSourceIntact'),
              style: const TextStyle(fontSize: 11, color: Pal.textDim),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          key: const ValueKey('psd-import-report-close'),
          onPressed: () => Navigator.pop(dialogContext),
          child: Text(l10n.t('psdImportCloseReport')),
        ),
      ],
    ),
  );
}

class _SearchDialog extends StatefulWidget {
  const _SearchDialog({required this.recents, required this.strings});

  final List<RecentDocument> recents;
  final AppStrings strings;

  @override
  State<_SearchDialog> createState() => _SearchDialogState();
}

class _SearchDialogState extends State<_SearchDialog> {
  String _query = '';

  List<RecentDocument> get _results {
    final query = _query.trim().toLowerCase();
    if (query.isEmpty) return widget.recents;
    return widget.recents
        .where((recent) => recent.name.toLowerCase().contains(query))
        .toList();
  }

  @override
  Widget build(BuildContext context) {
    final results = _results;
    return AlertDialog(
      title: Text(widget.strings.t('search')),
      content: SizedBox(
        width: 360,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            TextField(
              key: const ValueKey('documents-search-field'),
              autofocus: true,
              onChanged: (value) => setState(() => _query = value),
              style: const TextStyle(fontSize: 13),
              decoration: InputDecoration(
                isDense: true,
                hintText: widget.strings.t('searchHint'),
                prefixIcon: const Icon(Icons.search, size: 18),
              ),
            ),
            const SizedBox(height: Gaps.s),
            if (results.isEmpty)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: Gaps.m),
                child: Text(
                  widget.strings.t('searchNoResults'),
                  key: const ValueKey('documents-search-empty'),
                  style: const TextStyle(fontSize: 12, color: Pal.textDim),
                ),
              )
            else
              ConstrainedBox(
                constraints: const BoxConstraints(maxHeight: 260),
                child: ListView(
                  shrinkWrap: true,
                  children: [
                    for (final recent in results)
                      ListTile(
                        key: ValueKey('documents-search-result-${recent.name}'),
                        dense: true,
                        leading: const Icon(Icons.image_outlined, size: 18),
                        title: Text(
                          recent.name,
                          style: const TextStyle(fontSize: 13),
                        ),
                        subtitle: Text('${recent.size} · ${recent.age}'),
                        onTap: () => Navigator.of(context).pop(recent),
                      ),
                  ],
                ),
              ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: Text(widget.strings.t('close')),
        ),
      ],
    );
  }
}

class _RecoveredBanner extends StatelessWidget {
  const _RecoveredBanner({required this.strings});
  final AppStrings strings;

  @override
  Widget build(BuildContext context) {
    return Container(
      key: const ValueKey('recovered-banner'),
      padding: const EdgeInsets.symmetric(horizontal: Gaps.m, vertical: Gaps.s),
      decoration: BoxDecoration(
        color: Pal.good.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(Radii.m),
        border: Border.all(color: Pal.good.withValues(alpha: 0.35)),
      ),
      child: Row(
        children: [
          const Icon(Icons.restore, size: 18, color: Pal.good),
          const SizedBox(width: Gaps.s),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(
                  strings.t('recoveredTitle'),
                  style: const TextStyle(
                    fontSize: 12.5,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                Text(
                  strings.t('recoveredMessage'),
                  style: Theme.of(context).textTheme.bodySmall
                      ?.copyWith(fontSize: 10.5),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _HeroContent extends StatelessWidget {
  const _HeroContent({
    required this.session,
    required this.strings,
    required this.onCreate,
    required this.onImport,
  });

  final PixelitySession session;
  final AppStrings strings;
  final VoidCallback onCreate;
  final VoidCallback onImport;

  @override
  Widget build(BuildContext context) {
    final screenHeight = MediaQuery.sizeOf(context).height;
    final compact = screenHeight < 560;
    final tight = screenHeight < 480;
    final iconSize = tight ? 48.0 : (compact ? 84.0 : 112.0);
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        Container(
          key: const ValueKey('home-app-logo'),
          width: iconSize,
          height: iconSize,
          clipBehavior: Clip.antiAlias,
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(
              tight ? 14 : (compact ? 22 : 28),
            ),
            boxShadow: [
              BoxShadow(
                color: const Color(0xFFB22035).withValues(alpha: 0.38),
                blurRadius: 36,
                spreadRadius: -4,
                offset: const Offset(0, 14),
              ),
            ],
          ),
          child: Image.asset('assets/brand/app_icon.png', fit: BoxFit.cover),
        ),
        SizedBox(height: tight ? 8 : (compact ? 18 : 28)),
        Text(
          appName,
          textAlign: TextAlign.center,
          style: TextStyle(
            fontFamily: UiFont.family,
            fontSize: tight ? 26 : (compact ? 34 : 44),
            fontWeight: FontWeight.w800,
            letterSpacing: -1.2,
            color: Pal.text,
          ),
        ),
        if (!tight) ...[
          const SizedBox(height: 6),
          Text(
            appTagline,
            textAlign: TextAlign.center,
            style: const TextStyle(
              fontFamily: UiFont.family,
              fontSize: 14,
              color: Pal.textDim,
            ),
          ),
        ],
        const SizedBox(height: 4),
        Text(
          'Version $appVersion',
          textAlign: TextAlign.center,
          style: TextStyle(
            fontFamily: UiFont.family,
            fontSize: tight ? 10.5 : 12,
            color: Pal.textFaint,
          ),
        ),
        SizedBox(height: tight ? 10 : (compact ? 20 : 34)),
        ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 440),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              _HomeActionButton(
                key: const ValueKey('documents-new-button'),
                icon: Icons.add,
                label: strings.t('newDocument'),
                onTap: onCreate,
              ),
              SizedBox(height: tight ? 6 : 10),
              _HomeActionButton(
                key: const ValueKey('documents-open-button'),
                icon: Icons.folder_open_outlined,
                label: strings.t('openProject'),
                onTap: onImport,
              ),
            ],
          ),
        ),
        if (!tight) ...[
          const SizedBox(height: 26),
          ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 440),
            child: Text(
              '$projectNotice ${strings.t(session.usesRustCore ? 'footerRustCore' : 'footerLocalSession')}',
              textAlign: TextAlign.center,
              style: const TextStyle(
                fontFamily: UiFont.family,
                fontSize: 10.5,
                color: Pal.textFaint,
              ),
            ),
          ),
        ],
      ],
    );
  }
}

class _HomeActionButton extends StatelessWidget {
  const _HomeActionButton({
    super.key,
    required this.icon,
    required this.label,
    required this.onTap,
  });

  final IconData icon;
  final String label;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final radius = BorderRadius.circular(15);
    return Material(
      color: Colors.white.withValues(alpha: 0.06),
      borderRadius: radius,
      child: InkWell(
        onTap: onTap,
        borderRadius: radius,
        hoverColor: Colors.white.withValues(alpha: 0.07),
        child: Container(
          height: MediaQuery.sizeOf(context).height < 480 ? 44 : 54,
          padding: const EdgeInsets.symmetric(horizontal: Gaps.l),
          decoration: BoxDecoration(
            borderRadius: radius,
            border: Border.all(color: Colors.white.withValues(alpha: 0.09)),
          ),
          child: Row(
            children: [
              Icon(icon, size: 20, color: Pal.text),
              const SizedBox(width: Gaps.m),
              Expanded(
                child: Text(
                  label,
                  style: const TextStyle(
                    fontFamily: UiFont.family,
                    fontSize: 15,
                    fontWeight: FontWeight.w600,
                    color: Pal.text,
                  ),
                ),
              ),
              const Icon(Icons.chevron_right, size: 18, color: Pal.textFaint),
            ],
          ),
        ),
      ),
    );
  }
}

class _RecentsPanel extends StatelessWidget {
  const _RecentsPanel({
    required this.session,
    required this.recents,
    required this.strings,
    required this.onOpen,
    required this.recovered,
    required this.onSearch,
    required this.onPreferences,
    this.standalone = false,
  });

  final PixelitySession session;
  final List<RecentDocument> recents;
  final AppStrings strings;
  final ValueChanged<RecentDocument> onOpen;
  final bool recovered;
  final VoidCallback onSearch;
  final VoidCallback onPreferences;
  final bool standalone;

  @override
  Widget build(BuildContext context) {
    final safe = standalone ? EdgeInsets.zero : MediaQuery.paddingOf(context);
    final content = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: EdgeInsets.fromLTRB(
            Gaps.l,
            safe.top + Gaps.s,
            Gaps.s + safe.right,
            Gaps.s,
          ),
          child: Row(
            children: [
              Text(
                strings.t('recent'),
                style: const TextStyle(
                  fontFamily: UiFont.family,
                  fontSize: 16,
                  fontWeight: FontWeight.w700,
                  color: Pal.text,
                ),
              ),
              const SizedBox(width: Gaps.s),
              if (recents.isNotEmpty)
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 7,
                    vertical: 1.5,
                  ),
                  decoration: BoxDecoration(
                    color: Colors.white.withValues(alpha: 0.07),
                    borderRadius: BorderRadius.circular(Radii.pill),
                  ),
                  child: Text(
                    '${recents.length}',
                    style: const TextStyle(
                      fontFamily: UiFont.family,
                      fontSize: 10.5,
                      fontWeight: FontWeight.w600,
                      color: Pal.textDim,
                    ),
                  ),
                ),
              const Spacer(),
              IconAction(
                key: const ValueKey('documents-search-button'),
                icon: Icons.search,
                tooltip: strings.t('search'),
                onPressed: onSearch,
              ),
              IconAction(
                icon: Icons.tune,
                tooltip: strings.t('preferences'),
                onPressed: onPreferences,
              ),
            ],
          ),
        ),
        if (recovered)
          Padding(
            padding: EdgeInsets.fromLTRB(
              Gaps.m,
              0,
              Gaps.m + safe.right,
              Gaps.s,
            ),
            child: _RecoveredBanner(strings: strings),
          ),
        if (recents.isEmpty)
          Padding(
            padding: EdgeInsets.fromLTRB(
              Gaps.l,
              Gaps.l,
              Gaps.l + safe.right,
              Gaps.l,
            ),
            child: Text(
              strings.t('searchNoResults'),
              style: const TextStyle(fontSize: 12, color: Pal.textFaint),
            ),
          )
        else if (standalone)
          ListView.separated(
            shrinkWrap: true,
            physics: const NeverScrollableScrollPhysics(),
            padding: EdgeInsets.fromLTRB(
              Gaps.m,
              0,
              Gaps.m + safe.right,
              Gaps.l + safe.bottom,
            ),
            itemCount: recents.length,
            separatorBuilder: (_, _) => const SizedBox(height: Gaps.s),
            itemBuilder: (context, i) => _RecentRow(
              session: session,
              recent: recents[i],
              onTap: () => onOpen(recents[i]),
            ),
          )
        else
          Expanded(
            child: ListView.separated(
              padding: EdgeInsets.fromLTRB(
                Gaps.m,
                0,
                Gaps.m + safe.right,
                Gaps.l + safe.bottom,
              ),
              itemCount: recents.length,
              separatorBuilder: (_, _) => const SizedBox(height: Gaps.s),
              itemBuilder: (context, i) => _RecentRow(
                session: session,
                recent: recents[i],
                onTap: () => onOpen(recents[i]),
              ),
            ),
          ),
      ],
    );
    return Container(
      key: const ValueKey('documents-recents-panel'),
      decoration: BoxDecoration(color: Colors.white.withValues(alpha: 0.035)),
      child: content,
    );
  }
}

class _RecentRow extends StatelessWidget {
  const _RecentRow({
    required this.session,
    required this.recent,
    required this.onTap,
  });

  final PixelitySession session;
  final RecentDocument recent;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final radius = BorderRadius.circular(14);
    return Material(
      color: Colors.transparent,
      borderRadius: radius,
      child: InkWell(
        key: ValueKey('documents-recent-${recent.name}'),
        onTap: onTap,
        borderRadius: radius,
        hoverColor: Colors.white.withValues(alpha: 0.06),
        child: Container(
          padding: const EdgeInsets.all(10),
          decoration: BoxDecoration(
            color: Colors.white.withValues(alpha: 0.045),
            borderRadius: radius,
            border: Border.all(color: Colors.white.withValues(alpha: 0.06)),
          ),
          child: Row(
            children: [
              _RecentThumbnail(session: session, recent: recent),
              const SizedBox(width: Gaps.m),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(
                      recent.name,
                      style: const TextStyle(
                        fontFamily: UiFont.family,
                        fontSize: 14,
                        fontWeight: FontWeight.w600,
                        color: Pal.text,
                      ),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                    const SizedBox(height: 3),
                    Text(
                      '${recent.size} · ${recent.age}',
                      style: const TextStyle(
                        fontFamily: UiFont.family,
                        fontSize: 11.5,
                        color: Pal.textDim,
                      ),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                    if (recent.temporary) ...[
                      const SizedBox(height: 3),
                      Row(
                        key: ValueKey(
                          'documents-recent-warning-${recent.name}',
                        ),
                        children: [
                          const Icon(
                            Icons.warning_amber_rounded,
                            size: 12,
                            color: Pal.warn,
                          ),
                          const SizedBox(width: 4),
                          Expanded(
                            child: Text(
                              AppStrings.of(context).t('recentTemporaryWarning'),
                              style: const TextStyle(
                                fontFamily: UiFont.family,
                                fontSize: 10.5,
                                fontWeight: FontWeight.w600,
                                color: Pal.warn,
                              ),
                              maxLines: 2,
                              overflow: TextOverflow.ellipsis,
                            ),
                          ),
                        ],
                      ),
                    ],
                  ],
                ),
              ),
              const Icon(Icons.chevron_right, size: 18, color: Pal.textFaint),
            ],
          ),
        ),
      ),
    );
  }
}

class _RecentThumbnail extends StatefulWidget {
  const _RecentThumbnail({required this.session, required this.recent});

  final PixelitySession session;
  final RecentDocument recent;

  @override
  State<_RecentThumbnail> createState() => _RecentThumbnailState();
}

class _RecentThumbnailState extends State<_RecentThumbnail> {
  Future<Uint8List?>? _future;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(covariant _RecentThumbnail oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session ||
        oldWidget.recent.name != widget.recent.name ||
        oldWidget.recent.size != widget.recent.size ||
        oldWidget.recent.age != widget.recent.age ||
        oldWidget.recent.location != widget.recent.location ||
        oldWidget.recent.temporary != widget.recent.temporary) {
      _load();
    }
  }

  void _load() {
    _future = widget.session.recentThumbnail(widget.recent.name, size: 96);
  }

  @override
  Widget build(BuildContext context) {
    return ClipRRect(
      borderRadius: BorderRadius.circular(10),
      child: SizedBox(
        width: 54,
        height: 54,
        child: ColoredBox(
          color: Pal.surfaceHigh,
          child: FutureBuilder<Uint8List?>(
            future: _future,
            builder: (context, snapshot) {
              final bytes = snapshot.data;
              if (bytes != null && bytes.isNotEmpty) {
                return Image.memory(
                  bytes,
                  key: ValueKey(
                    'documents-recent-thumbnail-${widget.recent.name}',
                  ),
                  fit: BoxFit.cover,
                  gaplessPlayback: true,
                  errorBuilder: (_, _, _) =>
                      CustomPaint(painter: _ThumbPainter(widget.recent.seed)),
                );
              }
              return CustomPaint(painter: _ThumbPainter(widget.recent.seed));
            },
          ),
        ),
      ),
    );
  }
}

class _ThumbPainter extends CustomPainter {
  _ThumbPainter(this.seed);
  final int seed;

  @override
  void paint(Canvas canvas, Size size) {
    final rnd = math.Random(seed * 131 + 7);
    final baseHue = (seed * 47) % 360;
    final rect = Offset.zero & size;

    canvas.drawRect(
      rect,
      Paint()
        ..shader = LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [
            HSLColor.fromAHSL(1, baseHue.toDouble(), 0.45, 0.32).toColor(),
            HSLColor.fromAHSL(1, (baseHue + 55) % 360, 0.5, 0.16).toColor(),
          ],
        ).createShader(rect),
    );

    for (var i = 0; i < 3; i++) {
      final path = Path()..moveTo(0, size.height);
      final baseY = size.height * (0.45 + i * 0.16);
      path.lineTo(0, baseY);
      for (var x = 0.0; x <= size.width; x += size.width / 8) {
        path.lineTo(
          x,
          baseY +
              math.sin(x / size.width * math.pi * 2 + i * 1.4) *
                  size.height *
                  0.06,
        );
      }
      path
        ..lineTo(size.width, size.height)
        ..close();
      canvas.drawPath(
        path,
        Paint()
          ..color = HSLColor.fromAHSL(
            1,
            (baseHue + 20 + i * 12) % 360,
            0.35,
            0.22 + i * 0.05,
          ).toColor(),
      );
    }

    final sun = Offset(
      size.width * (0.2 + rnd.nextDouble() * 0.6),
      size.height * 0.28,
    );
    canvas.drawCircle(
      sun,
      size.width * 0.06,
      Paint()..color = Colors.white.withValues(alpha: 0.5),
    );
  }

  @override
  bool shouldRepaint(_ThumbPainter old) => old.seed != seed;
}
