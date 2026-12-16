import 'dart:math' as math;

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

/// Modèles présentés sur l'accueil (livrés avec l'application).
const List<String> _templateNames = [
  'Réseaux sociaux',
  'Affiche',
  'Print',
  'Mockup',
  'Présentation',
];

class DocumentsScreen extends StatefulWidget {
  const DocumentsScreen({
    super.key,
    required this.session,
    this.recovered = false,
  });

  final ImaginSession session;

  /// Vrai si une session d'autosave a été reprise au démarrage.
  final bool recovered;

  @override
  State<DocumentsScreen> createState() => _DocumentsScreenState();
}

class _DocumentsScreenState extends State<DocumentsScreen> {
  ImaginSession get session => widget.session;

  @override
  void initState() {
    super.initState();
    widget.session.addListener(_onSessionChanged);
  }

  @override
  void didUpdateWidget(covariant DocumentsScreen oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      oldWidget.session.removeListener(_onSessionChanged);
      widget.session.addListener(_onSessionChanged);
    }
  }

  @override
  void dispose() {
    widget.session.removeListener(_onSessionChanged);
    super.dispose();
  }

  /// L'accueil ne se met à jour que lorsqu'il est la route visible ; l'éditeur
  /// et les préférences le rafraîchissent à leur retour.
  void _onSessionChanged() {
    if (!mounted) return;
    if (!(ModalRoute.of(context)?.isCurrent ?? true)) return;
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
        body: SafeArea(
          child: LayoutBuilder(
            builder: (context, constraints) {
              final maxWidth = math.min(constraints.maxWidth, 980.0);
              return Center(
                child: SizedBox(
                  width: maxWidth,
                  child: CustomScrollView(
                    slivers: [
                      SliverToBoxAdapter(
                        child: _Header(
                          session: session,
                          strings: l10n,
                          onSearch: () => _openSearch(context),
                          onPreferences: () => _openSettings(context),
                        ),
                      ),
                      if (recovered)
                        SliverPadding(
                          padding: const EdgeInsets.fromLTRB(
                            Gaps.l,
                            0,
                            Gaps.l,
                            Gaps.m,
                          ),
                          sliver: SliverToBoxAdapter(
                            child: _RecoveredBanner(strings: l10n),
                          ),
                        ),
                      SliverPadding(
                        padding: const EdgeInsets.fromLTRB(
                          Gaps.l,
                          0,
                          Gaps.l,
                          Gaps.l,
                        ),
                        sliver: SliverToBoxAdapter(
                          child: _NewDocumentCard(
                            strings: l10n,
                            onTap: () => _createDocument(context),
                          ),
                        ),
                      ),
                      SliverPadding(
                        padding: const EdgeInsets.symmetric(horizontal: Gaps.l),
                        sliver: SliverToBoxAdapter(
                          child: Row(
                            children: [
                              Text(
                                l10n.t('recent'),
                                style: Theme.of(context).textTheme.titleMedium,
                              ),
                              const Spacer(),
                              TextButton.icon(
                                onPressed: () => _importDocument(context),
                                icon: const Icon(Icons.add, size: 15),
                                label: Text(l10n.t('import')),
                                style: TextButton.styleFrom(
                                  foregroundColor: Pal.accent,
                                  textStyle: const TextStyle(
                                    fontFamily: UiFont.family,
                                    fontSize: 12,
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                      SliverPadding(
                        padding: const EdgeInsets.fromLTRB(
                          Gaps.l,
                          Gaps.s,
                          Gaps.l,
                          Gaps.xl,
                        ),
                        sliver: SliverGrid(
                          gridDelegate:
                              SliverGridDelegateWithMaxCrossAxisExtent(
                                maxCrossAxisExtent: constraints.maxWidth < 600
                                    ? 240
                                    : 300,
                                mainAxisSpacing: Gaps.m,
                                crossAxisSpacing: Gaps.m,
                                childAspectRatio: constraints.maxHeight < 420
                                    ? 1.7
                                    : 1.18,
                              ),
                          delegate: SliverChildBuilderDelegate(
                            (context, i) => _RecentCard(
                              recent: recents[i],
                              onTap: () {
                                session.openRecent(recents[i]);
                                _openEditor(context);
                              },
                            ),
                            childCount: recents.length,
                          ),
                        ),
                      ),
                      SliverPadding(
                        padding: const EdgeInsets.symmetric(horizontal: Gaps.l),
                        sliver: SliverToBoxAdapter(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                l10n.t('templates'),
                                style: Theme.of(context).textTheme.titleMedium,
                              ),
                              const SizedBox(height: Gaps.s),
                              SizedBox(
                                height: 74,
                                child: ListView(
                                  scrollDirection: Axis.horizontal,
                                  children: [
                                    for (final t in _templateNames)
                                      Container(
                                        width: 150,
                                        margin: const EdgeInsets.only(
                                          right: Gaps.s,
                                        ),
                                        padding: const EdgeInsets.all(Gaps.m),
                                        decoration: BoxDecoration(
                                          color: Pal.surface,
                                          borderRadius: BorderRadius.circular(
                                            Radii.m,
                                          ),
                                          border: Border.all(color: Pal.border),
                                        ),
                                        child: Column(
                                          crossAxisAlignment:
                                              CrossAxisAlignment.start,
                                          mainAxisAlignment:
                                              MainAxisAlignment.center,
                                          children: [
                                            Text(
                                              t,
                                              maxLines: 1,
                                              overflow: TextOverflow.ellipsis,
                                              style: const TextStyle(
                                                fontSize: 12,
                                                fontWeight: FontWeight.w600,
                                              ),
                                            ),
                                            const SizedBox(height: 2),
                                            Text(
                                              l10n.t('templatesHint'),
                                              maxLines: 2,
                                              overflow: TextOverflow.ellipsis,
                                              style: const TextStyle(
                                                fontSize: 10,
                                                color: Pal.textFaint,
                                              ),
                                            ),
                                          ],
                                        ),
                                      ),
                                  ],
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                      SliverToBoxAdapter(
                        child: _Footer(
                          usesRustCore: session.usesRustCore,
                          strings: l10n,
                        ),
                      ),
                    ],
                  ),
                ),
              );
            },
          ),
        ),
      ),
    );
  }

  Future<void> _openEditor(BuildContext context) async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(builder: (_) => EditorScreen(session: session)),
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
    session.openRecent(selected);
    _openEditor(context);
  }

  Future<void> _createDocument(BuildContext context) async {
    final l10n = AppStrings.forLanguage(session.language);
    final spec = await showNewDocumentSheet(context, strings: l10n);
    if (spec == null) return;
    session.createDocument(spec);
    if (context.mounted) _openEditor(context);
  }

  Future<void> _importDocument(BuildContext context) async {
    final l10n = AppStrings.forLanguage(session.language);
    final picked = await PlatformIo.instance.pickDocument();
    if (picked == null) return;
    final opened = await session.openDocumentBytes(
      picked.bytes,
      name: picked.name,
    );
    if (!context.mounted) return;
    if (!opened) {
      showToast(context, l10n.format('importFailed', {'name': picked.name}));
      return;
    }
    showToast(context, l10n.format('imported', {'name': picked.name}));
    _openEditor(context);
  }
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

class _Header extends StatelessWidget {
  const _Header({
    required this.session,
    required this.strings,
    required this.onSearch,
    required this.onPreferences,
  });
  final ImaginSession session;
  final AppStrings strings;
  final VoidCallback onSearch;
  final VoidCallback onPreferences;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.l, Gaps.l, Gaps.l, Gaps.l),
      child: Row(
        children: [
          Container(
            width: 40,
            height: 40,
            decoration: BoxDecoration(
              gradient: const LinearGradient(
                begin: Alignment.topLeft,
                end: Alignment.bottomRight,
                colors: [Pal.accent, Color(0xFF2DD4BF)],
              ),
              borderRadius: BorderRadius.circular(Radii.m),
            ),
            child: const Icon(
              Icons.layers_outlined,
              color: Colors.white,
              size: 21,
            ),
          ),
          const SizedBox(width: Gaps.m),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(appName, style: Theme.of(context).textTheme.titleLarge),
                Text(
                  '$appTagline · ${session.layers.isEmpty ? strings.t('noDocumentWorkspace') : 'workspace ${session.workspace}'}',
                  style: Theme.of(context).textTheme.bodySmall
                      ?.copyWith(fontSize: 11),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ],
            ),
          ),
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
    );
  }
}

class _NewDocumentCard extends StatelessWidget {
  const _NewDocumentCard({required this.onTap, required this.strings});
  final VoidCallback onTap;
  final AppStrings strings;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(Radii.l),
        child: Container(
          padding: const EdgeInsets.all(Gaps.l),
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(Radii.l),
            gradient: LinearGradient(
              begin: Alignment.topLeft,
              end: Alignment.bottomRight,
              colors: [Pal.accent.withValues(alpha: 0.32), Pal.surface],
            ),
            border: Border.all(color: Pal.accent.withValues(alpha: 0.35)),
          ),
          child: Row(
            children: [
              Container(
                width: 46,
                height: 46,
                decoration: BoxDecoration(
                  color: Pal.accent,
                  borderRadius: BorderRadius.circular(Radii.m),
                ),
                child: const Icon(Icons.add, color: Colors.white, size: 24),
              ),
              const SizedBox(width: Gaps.m),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(
                      strings.t('newDocument'),
                      style: const TextStyle(
                        fontSize: 15,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      strings.t('newDocumentSubtitle'),
                      style: const TextStyle(
                        fontSize: 11.5,
                        color: Pal.textDim,
                      ),
                    ),
                  ],
                ),
              ),
              const Icon(Icons.chevron_right, color: Pal.textDim),
            ],
          ),
        ),
      ),
    );
  }
}

class _RecentCard extends StatelessWidget {
  const _RecentCard({required this.recent, required this.onTap});

  final RecentDocument recent;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Pal.surface,
      borderRadius: BorderRadius.circular(Radii.m),
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(Radii.m),
        child: Container(
          clipBehavior: Clip.antiAlias,
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(Radii.m),
            border: Border.all(color: Pal.border),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Expanded(child: CustomPaint(painter: _ThumbPainter(recent.seed))),
              Padding(
                padding: const EdgeInsets.all(9),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(
                      recent.name,
                      style: const TextStyle(
                        fontSize: 12,
                        fontWeight: FontWeight.w600,
                      ),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                    const SizedBox(height: 1),
                    Text(
                      '${recent.size} · ${recent.age}',
                      style: const TextStyle(
                        fontSize: 10,
                        color: Pal.textFaint,
                      ),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ],
                ),
              ),
            ],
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

class _Footer extends StatelessWidget {
  const _Footer({required this.usesRustCore, required this.strings});

  final bool usesRustCore;
  final AppStrings strings;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.l, Gaps.xl, Gaps.l, Gaps.xl),
      child: Column(
        children: [
          const Divider(),
          const SizedBox(height: Gaps.m),
          Row(
            children: [
              const BadgeTag('CLEAN ROOM', color: Pal.good),
              const SizedBox(width: Gaps.s),
              Expanded(
                child: Text(
                  '$cleanRoomNotice ${strings.t(usesRustCore ? 'footerRustCore' : 'footerLocalSession')}',
                  style: Theme.of(context).textTheme.bodySmall
                      ?.copyWith(fontSize: 10.5),
                ),
              ),
              const Text(
                'v$appVersion',
                style: TextStyle(fontSize: 10.5, color: Pal.textFaint),
              ),
            ],
          ),
        ],
      ),
    );
  }
}
