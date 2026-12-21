import 'dart:ui' show PointerDeviceKind;

import 'package:material_ui/material_ui.dart';

import 'core/l10n.dart';
import 'core/screen_sampler.dart';
import 'core/startup.dart';
import 'core/theme.dart';
import 'domain/session.dart';
import 'features/documents/documents_screen.dart';
import 'features/startup/startup_error_screen.dart';

class PixelityApp extends StatefulWidget {
  const PixelityApp({super.key, required this.session, this.onRetry});

  final PixelitySession session;

  /// Relance le démarrage depuis l'écran d'erreur bloquant (optionnel).
  final Future<PixelitySession> Function()? onRetry;

  @override
  State<PixelityApp> createState() => _PixelityAppState();
}

class _PixelityAppState extends State<PixelityApp> {
  bool _recovered = false;
  bool _retrying = false;
  late String _appSignature;
  late PixelitySession _session;

  void _attach(PixelitySession session) {
    _session = session;
    _appSignature = _signatureOf(session);
    session.addListener(_onSessionChanged);
  }

  @override
  void initState() {
    super.initState();
    _attach(widget.session);
    _restoreStorage();
  }

  @override
  void didUpdateWidget(covariant PixelityApp oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      _session.removeListener(_onSessionChanged);
      _attach(widget.session);
      _recovered = false;
      _retrying = false;
      _restoreStorage();
    }
  }

  @override
  void dispose() {
    _session.removeListener(_onSessionChanged);
    super.dispose();
  }

  /// Seuls le thème et la langue pilotent la reconstruction de `MaterialApp`.
  String _signatureOf(PixelitySession session) =>
      '${session.themeName}\u0000${session.language}';

  void _onSessionChanged() {
    final signature = _signatureOf(_session);
    if (signature == _appSignature) return;
    if (!mounted) return;
    setState(() => _appSignature = signature);
  }

  Future<void> _restoreStorage() async {
    final session = _session;
    if (session.startupFailure != null) return;
    final recovered = await initializeSessionStorage(session);
    if (!mounted || _session != session || !recovered) return;
    setState(() => _recovered = true);
  }

  Future<void> _retryStartup() async {
    final retry = widget.onRetry;
    if (retry == null || _retrying) return;
    setState(() => _retrying = true);
    try {
      final next = await retry();
      if (!mounted) {
        next.dispose();
        return;
      }
      final previous = _session;
      previous.removeListener(_onSessionChanged);
      _attach(next);
      _recovered = false;
      if (!identical(previous, next)) previous.dispose();
      setState(() {});
      _restoreStorage();
    } catch (error) {
      debugPrint('Nouvelle tentative de démarrage impossible : $error');
    } finally {
      if (mounted) setState(() => _retrying = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final themeMode = _themeModeFor(_session.themeName);
    final strings = AppStrings.forLanguage(_session.language);
    final failure = _session.startupFailure;
    return MaterialApp(
      title: 'Pixelity',
      debugShowCheckedModeBanner: false,
      theme: _buildLightTheme(),
      darkTheme: buildTheme(),
      themeMode: themeMode,
      scrollBehavior: const _AppScrollBehavior(),
      builder: (context, child) => RepaintBoundary(
        key: colorPickerScreenBoundaryKey,
        child: AppStringsScope(
          strings: strings,
          child: child ?? const SizedBox.shrink(),
        ),
      ),
      home: failure != null
          ? StartupErrorScreen(
              failure: failure,
              onRetry: widget.onRetry == null || _retrying
                  ? null
                  : _retryStartup,
            )
          : DocumentsScreen(session: _session, recovered: _recovered),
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
  final scheme =
      ColorScheme.fromSeed(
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
