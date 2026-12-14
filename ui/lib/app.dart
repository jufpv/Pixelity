import 'dart:ui' show PointerDeviceKind;

import 'package:material_ui/material_ui.dart';

import 'core/theme.dart';
import 'domain/session.dart';
import 'features/documents/documents_screen.dart';

class ImaginApp extends StatelessWidget {
  const ImaginApp({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) => MaterialApp(
        title: 'ImagIN',
        debugShowCheckedModeBanner: false,
        theme: buildTheme(),
        scrollBehavior: const _AppScrollBehavior(),
        home: DocumentsScreen(session: session),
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
