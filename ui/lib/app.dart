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
        theme: buildTheme(),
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
