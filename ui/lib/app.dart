import 'dart:ui' show PointerDeviceKind;

import 'package:material_ui/material_ui.dart';

import 'core/l10n.dart';
import 'core/startup.dart';
import 'core/theme.dart';
import 'domain/session.dart';
import 'features/documents/documents_screen.dart';

class ImaginApp extends StatefulWidget {
  const ImaginApp({super.key, required this.session});

  final ImaginSession session;

  @override
  State<ImaginApp> createState() => _ImaginAppState();
}

class _ImaginAppState extends State<ImaginApp> {
  bool _recovered = false;

  @override
  void initState() {
    super.initState();
    _restoreStorage();
  }

  @override
  void didUpdateWidget(covariant ImaginApp oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      _recovered = false;
      _restoreStorage();
    }
  }

  Future<void> _restoreStorage() async {
    final recovered = await initializeSessionStorage(widget.session);
    if (!mounted || !recovered) return;
    setState(() => _recovered = true);
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: widget.session,
      builder: (context, _) => MaterialApp(
        title: 'ImagIN',
        debugShowCheckedModeBanner: false,
        theme: _buildLightTheme(),
        darkTheme: buildTheme(),
        themeMode: _themeModeFor(widget.session.themeName),
        scrollBehavior: const _AppScrollBehavior(),
        builder: (context, child) => AppStringsScope(
          strings: AppStrings.forLanguage(widget.session.language),
          child: child ?? const SizedBox.shrink(),
        ),
        home: DocumentsScreen(
          session: widget.session,
          recovered: _recovered,
        ),
      ),
    );
  }
}

ThemeMode _themeModeFor(String themeName) {
  final normalized = themeName.trim().toLowerCase();
  if (normalized == 'clair' || normalized == 'light') {
    return ThemeMode.light;
  }
  if (normalized == 'système' ||
      normalized == 'systeme' ||
      normalized == 'system') {
    return ThemeMode.system;
  }
  return ThemeMode.dark;
}

/// Variante claire du thème Material pour le réglage « Clair ».
///
/// Les jetons `Pal` historiques restent majoritairement sombres dans les
/// écrans métier ; ce thème clair aligne au minimum la couleur de surface, la
/// typographie et les composants Material lus par `Theme.of(context)`.
ThemeData _buildLightTheme() {
  final base = buildTheme();
  const ink = Color(0xFF171A22);
  final scheme = ColorScheme.fromSeed(
    seedColor: Pal.accent,
    brightness: Brightness.light,
  ).copyWith(
    primary: Pal.accent,
    onPrimary: Colors.white,
    secondary: Pal.good,
    surface: const Color(0xFFF7F8FC),
    onSurface: ink,
    outline: const Color(0xFFD7DBE6),
    error: Pal.danger,
  );
  return base.copyWith(
    brightness: Brightness.light,
    colorScheme: scheme,
    scaffoldBackgroundColor: const Color(0xFFF2F3F8),
    canvasColor: const Color(0xFFF2F3F8),
    dividerColor: const Color(0xFFD7DBE6),
    textTheme: base.textTheme.apply(bodyColor: ink, displayColor: ink),
  );
}

/// Autorise le glissement à la souris / au trackpad sur les listes.
class _AppScrollBehavior extends MaterialScrollBehavior {
  const _AppScrollBehavior();

  @override
  Set<PointerDeviceKind> get dragDevices => {
        PointerDeviceKind.touch,
        PointerDeviceKind.mouse,
        PointerDeviceKind.trackpad,
        PointerDeviceKind.stylus,
      };
}
