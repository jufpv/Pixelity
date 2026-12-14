import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/app_info.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../data/platform_io.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import '../editor/editor_screen.dart';
import '../settings/settings_screen.dart';
import 'new_document_sheet.dart';

class DocumentsScreen extends StatelessWidget {
  const DocumentsScreen({
    super.key,
    required this.session,
    this.recovered = false,
  });

  final ImaginSession session;

  /// Vrai si une session d'autosave a été reprise au démarrage (M6).
  final bool recovered;

  @override
  Widget build(BuildContext context) {
    final recents = session.recents;

    return Scaffold(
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
                    SliverToBoxAdapter(child: _Header(session: session)),
                    if (recovered)
                      const SliverPadding(
                        padding: EdgeInsets.fromLTRB(Gaps.l, 0, Gaps.l, Gaps.m),
                        sliver: SliverToBoxAdapter(child: _RecoveredBanner()),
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
                              'Récents',
                              style: Theme.of(context).textTheme.titleMedium,
                            ),
                            const Spacer(),
                            TextButton.icon(
                              onPressed: () => _importDocument(context),
                              icon: const Icon(Icons.add, size: 15),
                              label: const Text('Importer'),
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
                        gridDelegate: SliverGridDelegateWithMaxCrossAxisExtent(
                          maxCrossAxisExtent: constraints.maxWidth < 600
                              ? 240
                              : 300,
                          mainAxisSpacing: Gaps.m,
                          crossAxisSpacing: Gaps.m,
                          childAspectRatio: 1.18,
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
                            Row(
                              children: [
                                Text(
                                  'Modèles et mockups',
                                  style: Theme.of(context)
                                      .textTheme
                                      .titleMedium,
                                ),
                                const SizedBox(width: Gaps.s),
                                const BadgeTag('V2', color: Pal.warn),
                              ],
                            ),
                            const SizedBox(height: Gaps.s),
                            SizedBox(
                              height: 74,
                              child: ListView(
                                scrollDirection: Axis.horizontal,
                                children: [
                                  for (final t in [
                                    'Réseaux sociaux',
                                    'Affiche',
                                    'Print',
                                    'Mockup',
                                    'Présentation',
                                  ])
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
                                            style: const TextStyle(
                                              fontSize: 12,
                                              fontWeight: FontWeight.w600,
                                            ),
                                          ),
                                          const SizedBox(height: 2),
                                          const Text(
                                            'Modèles livrés avec l\'app',
                                            style: TextStyle(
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
                      child: _Footer(usesRustCore: session.usesRustCore),
                    ),
                  ],
                ),
              ),
            );
          },
        ),
      ),
    );
  }

  void _openEditor(BuildContext context) {
    Navigator.of(context).push(
      MaterialPageRoute<void>(builder: (_) => EditorScreen(session: session)),
    );
  }

  Future<void> _createDocument(BuildContext context) async {
    final spec = await showNewDocumentSheet(context);
    if (spec == null) return;
    session.createDocument(spec);
    if (context.mounted) _openEditor(context);
  }

  Future<void> _importDocument(BuildContext context) async {
    final picked = await PlatformIo.instance.pickDocument();
    if (picked == null) return;
    final opened = await session.openDocumentBytes(
      picked.bytes,
      name: picked.name,
    );
    if (!context.mounted) return;
    if (!opened) {
      showToast(context, 'Impossible d\'ouvrir ${picked.name}');
      return;
    }
    showToast(context, '${picked.name} importé');
    _openEditor(context);
  }
}

class _RecoveredBanner extends StatelessWidget {
  const _RecoveredBanner();

  @override
  Widget build(BuildContext context) {
    return Container(
      key: const ValueKey('recovered-banner'),
      padding: const EdgeInsets.symmetric(
        horizontal: Gaps.m,
        vertical: Gaps.s,
      ),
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
                const Text(
                  'Session récupérée',
                  style: TextStyle(fontSize: 12.5, fontWeight: FontWeight.w600),
                ),
                Text(
                  'Le document en cours a été restauré depuis l\'autosave locale.',
                  style: Theme.of(context)
                      .textTheme
                      .bodySmall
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
  const _Header({required this.session});
  final ImaginSession session;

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
                  '$appTagline · ${session.layers.isEmpty ? 'aucun document' : 'workspace ${session.workspace}'}',
                  style: Theme.of(context).textTheme.bodySmall
                      ?.copyWith(fontSize: 11),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ],
            ),
          ),
          IconAction(
            icon: Icons.search,
            tooltip: 'Rechercher',
            onPressed: () => showToast(context, 'Recherche globale — V1'),
          ),
          IconAction(
            icon: Icons.tune,
            tooltip: 'Préférences',
            onPressed: () => Navigator.of(context).push(
              MaterialPageRoute<void>(
                builder: (_) => SettingsScreen(session: session),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _NewDocumentCard extends StatelessWidget {
  const _NewDocumentCard({required this.onTap});
  final VoidCallback onTap;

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
              const Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(
                      'Nouveau document',
                      style: TextStyle(
                        fontSize: 15,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                    SizedBox(height: 2),
                    Text(
                      'Photo, réseaux sociaux, impression ou écran',
                      style: TextStyle(fontSize: 11.5, color: Pal.textDim),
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
  const _Footer({required this.usesRustCore});

  final bool usesRustCore;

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
                  '$cleanRoomNotice Interface M1 alimentée par '
                  '${usesRustCore ? 'le cœur Rust' : 'une session locale'}.',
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
