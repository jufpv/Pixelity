import 'package:material_ui/material_ui.dart';

import 'floating_panel_host.dart';

/// Affiche une carte flottante ([FloatingCard]) dans une route transparente,
/// centrée et déplaçable via [FloatingPanelHost], sans fond assombri comme les
/// fenêtres flottantes de l'éditeur.
///
/// Le callback [builder] reçoit une fonction `close` qui joue l'animation de
/// fermeture du panneau avant de dépiler la route. Un appui hors de la carte
/// ou le bouton retour dépile directement la route.
Future<void> showFloatingCardWindow({
  required BuildContext context,
  required String barrierLabel,
  required Widget Function(BuildContext context, VoidCallback close) builder,
  Key? windowKey,
}) {
  return showGeneralDialog<void>(
    context: context,
    barrierDismissible: true,
    barrierLabel: barrierLabel,
    barrierColor: Colors.transparent,
    transitionDuration: Duration.zero,
    pageBuilder: (dialogContext, animation, secondaryAnimation) => Material(
      type: MaterialType.transparency,
      child: _FloatingCardWindow(
        windowKey: windowKey,
        builder: (close) => builder(dialogContext, close),
      ),
    ),
  );
}

class _FloatingCardWindow extends StatefulWidget {
  const _FloatingCardWindow({required this.windowKey, required this.builder});

  final Key? windowKey;
  final Widget Function(VoidCallback close) builder;

  @override
  State<_FloatingCardWindow> createState() => _FloatingCardWindowState();
}

class _FloatingCardWindowState extends State<_FloatingCardWindow> {
  final FloatingPanelHostController _host = FloatingPanelHostController();
  bool _popped = false;

  void _close() {
    _host.close(
      fallback: () {
        if (!mounted) return;
        final navigator = Navigator.of(context);
        if (navigator.canPop()) navigator.pop();
      },
    );
  }

  void _onDismissed() {
    if (_popped || !mounted) return;
    _popped = true;
    final navigator = Navigator.of(context);
    if (navigator.canPop()) navigator.pop();
  }

  @override
  Widget build(BuildContext context) {
    final bottomInset = MediaQuery.viewInsetsOf(context).bottom;
    return AnimatedPadding(
      duration: const Duration(milliseconds: 100),
      curve: Curves.easeOut,
      padding: EdgeInsets.only(bottom: bottomInset),
      child: FloatingPanelHost(
        controller: _host,
        windowKey: widget.windowKey,
        onDismissed: _onDismissed,
        child: widget.builder(_close),
      ),
    );
  }
}
